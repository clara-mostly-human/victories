//! The search's loop (`lines`): with one line at a time it is the plain search of `victris_engine::plain`, line for line, on real positions of every map; with many
//! at once it goes the same ways, keeps its tree through a game, and loses no line.

mod common;
use common::{adds_up, best, net, tables, Root, MAPS};
use std::collections::{HashMap, HashSet};
use victris_engine::offers::Offers;
use victris_engine::plain::{self, Plain};
use victris_engine::pvnet::PvNet;
use victris_engine::state::Since;
use victris_engine::{Engine, Fighter, State};
use victris_gpusearch::chip::{Chip, GAct, GAsk, GGot, Lost, Room, Slow, SLOTS};
use victris_gpusearch::lines::{At, Lead, Lines, Not, Rules};
use victris_gpusearch::{GAims, GPos, Tables};

/// The loop with `waiting` lines out at once, on this processor. `early`: the chip gives a batch's values before its lists of turns, as the Neural Engine does.
fn lines<'a>(net: &'a PvNet, e: &Engine, waiting: u32, positions: u32, early: bool) -> Lines<Slow<'a>> {
    let room = Room::new(positions);
    let mut slow = Slow::new(vec![(net, tables(e))], &room, 256, 3);
    slow.early = early;
    Lines::new(slow, &Rules::new(waiting, room.positions, room.turns))
}
/// Positions of a game that both fighters play well enough.
fn played(e: &Engine, net: &PvNet) -> Vec<State> {
    plain::game(e, net, 300, 8).into_iter().map(|p| p.0).collect()
}

/// Every position has the same lines, results and value in both trees, to the last digit.
fn alike(plain: &Plain, l: &Lines<Slow>, when: &str) {
    for (id, d) in plain.nodes.iter().enumerate() {
        let a = l.at(id);
        assert!((a.n, a.w, a.v) == (d.n, d.w, d.v), "{when}: position {id} of {}, {a:?}, plainly {} {} {}", plain.nodes.len(), d.n, d.w, d.v);
    }
    assert_eq!(l.positions(), plain.nodes.len(), "{when}");
}

/// A game with the tree kept from tick to tick, by both: every position has the same lines all the way. `lead`: with shots ahead of a moving target.
/// (Not for a chip whose values come before its lists: while a list is out the next line goes elsewhere.)
fn same_game(map: &str, offers: Offers, lead: bool) {
    let (e, net) = (Engine::shipped(map), net(map));
    let mut s = played(&e, &net)[7];
    let (mut one, mut many) = (Plain::new(&e, &net, &s, offers), lines(&net, &e, 1, 30_000, false));
    many.plant(0, &s, &offers).unwrap();
    for t in 0..6 {
        // (in two parts, so that the second goes on from a tree at rest)
        for part in [300, 900] {
            one.run(part, lead);
            let ahead = Lead { e: &e, offers: &offers, root: &s, net: &net };
            assert_eq!(many.run(part, None, 2, lead.then_some(&ahead)), Ok(part));
            alike(&one, &many, &format!("{map} tick {t}"));
        }
        assert_eq!(one.root().turns.each_ref().map(|l| l.iter().map(|a| (a.turn(), a.n)).collect::<Vec<_>>()), many.root().map(|l| l.iter().map(|a| (a.0, a.1)).collect::<Vec<_>>()), "{map} tick {t}: the root's turns");
        let (pair, was) = (best(&many.root()), s);
        e.step(&mut s, &pair);
        // by the turns played, or by the position alone as the bot does it
        assert!(if t % 2 == 0 { many.advance(&pair, &offers) } else { many.advance_to(&e, &was, &s, &offers) }, "{map} tick {t}");
        assert!(one.advance(&pair) && one.at == s);
    }
}
#[test]
fn line_for_line_as_the_plain_search_on_the_open_map() {
    same_game("arena-21", Offers { corner: false, dodge: false, ..Offers::default() }, true);
}
#[test]
fn line_for_line_as_the_plain_search_on_columns() {
    same_game("columns-21", Offers::default(), true);
}
#[test]
fn line_for_line_as_the_plain_search_on_pillars() {
    same_game("pillars-21", Offers::default(), true);
}
/// As training plays: a wide root. And as a bot does that is out of sight: turns with a price.
#[test]
fn line_for_line_as_the_plain_search_with_a_wide_root_and_with_prices() {
    same_game("columns-21", Offers { even_root: 0.25, dodge_into: true, ..Offers::default() }, false);
    same_game("pillars-21", Offers { price: [0, 1].map(|x| std::array::from_fn(|go| if go % 3 == x { 0.06 } else { 0.0 })), ..Offers::default() }, false);
}

/// The part of the lines that went elsewhere at the root. (Which shots ahead of a target are on offer hangs on the lines so far, so a turn may stand in one of the two only.)
fn apart(a: &Root, b: &Root) -> f64 {
    let (mut off, mut all) = (0, 0);
    for x in 0..2 {
        let [a, b] = [a, b].map(|r| r[x].iter().map(|t| (t.0.pack().unwrap(), t.1)).collect::<HashMap<_, _>>());
        let turns: HashSet<_> = a.keys().chain(b.keys()).collect();
        off += turns.iter().map(|t| a.get(t).unwrap_or(&0).abs_diff(*b.get(t).unwrap_or(&0))).sum::<u32>();
        all += a.values().sum::<u32>();
    }
    off as f64 / 2.0 / all as f64
}
/// With many lines out at once a position is worth what it is worth one line after the other, and most lines go to the same turns.
#[test]
fn many_lines_at_once_go_where_single_ones_go() {
    let (mut worth, mut off, mut n) = (0.0, 0.0, 0.0);
    for map in MAPS {
        let (e, net) = (Engine::shipped(map), net(map));
        for (k, s) in played(&e, &net).iter().step_by(4).enumerate() {
            let [one, many] = [1, 512].map(|waiting| {
                let mut l = lines(&net, &e, waiting, 40_000, k == 1);
                l.plant(0, s, &Offers::default()).unwrap();
                assert_eq!(l.run(20_000, None, 2, None), Ok(20_000));
                adds_up(&l);
                (l.value(), l.root())
            });
            println!("{map} tick {}: worth {:.4} and {:.4}, {:.1}% of the lines went elsewhere", s.tick, one.0, many.0, 100.0 * apart(&one.1, &many.1));
            (worth, off, n) = (worth + (one.0 - many.0).abs(), off + apart(&one.1, &many.1), n + 1.0);
        }
    }
    println!("on average {:.4}, {:.1}%", worth / n, 100.0 * off / n as f64);
    assert!(worth / n < 0.01 && off / (n as f64) < 0.2, "{} {}", worth / n, off / n as f64);
}

/// What a position is worth does not hang on how many lines are under way. Here either fighter can kill the other at once (a real turn on pillars that was lost: the bot was 99% sure to win and
/// died). Solved as a table of all 1,224 pairs of turns, each played by the engine and searched by 200 lines one after the other, it is worth .36 to fighter 0 for this network. A search that
/// gives up the lines that find no room says .54 with 256 lines under way and .67 with 2,048: the pairs that end the game at once always have room, and one of them, our death, got no line at all.
#[test]
fn it_sees_a_death_however_many_lines_are_under_way() {
    let (e, net) = (Engine::shipped("pillars-21"), net("pillars-21"));
    let mut s = State { tick: 262, since: Since::NOBODY, zone_radius: 9, ..e.new_match(3) };
    for (pad, tick) in s.pads.iter_mut().zip([312, 291, 445, 439]) { (pad.available, pad.respawn_tick) = (false, tick); }
    let fighter = |f: &Fighter, pos, hp, cd_move, cd_attack, power_until| Fighter { pos, hp, cd_move, cd_attack, power_until, ..*f };
    s.fighters[0] = fighter(&s.fighters[0], [10, 12], 7, 0, [0; 4], 288);
    s.fighters[1] = fighter(&s.fighters[1], [8, 10], 12, 1, [5, 5, 0, 0], 294);
    let said = [1, 16, 256, 2048].map(|waiting| {
        let mut l = lines(&net, &e, waiting, 200_000, false);
        l.plant(0, &s, &Offers::default()).unwrap();
        assert_eq!(l.run(60_000, None, 2, None), Ok(60_000));
        adds_up(&l);
        // (all that began have counted)
        assert_eq!((l.told().lines, l.told().walks), (60_000, 60_000));
        l.value()
    });
    println!("worth with 1, 16, 256 and 2,048 lines at once: {said:.3?}");
    assert!(said.iter().all(|v| (0.15..0.46).contains(v)), "{said:?}");
}

/// The same position with the two fighters in each other's place.
fn swapped(s: &State) -> State {
    let mut o = State { since: Since::NOBODY, ..*s };
    o.fighters.swap(0, 1);
    o.projectiles[..s.n_projectiles as usize].iter_mut().for_each(|p| p.owner = 1 - p.owner);
    o.areas[..s.n_areas as usize].iter_mut().for_each(|a| a.owner = 1 - a.owner);
    o
}
/// Neither fighter is looked at differently for being the first or the second: in each other's place they get each other's lines, and the position is worth the opposite. (What a line under way
/// counts as was once taken from fighter 0's average alone. On the open map a sixth of the lines went elsewhere then, and the position was worth .003 more for whoever came first.)
#[test]
fn neither_fighter_looks_better_for_being_the_first() {
    let (e, net) = (Engine::shipped("arena-21"), net("arena-21"));
    let mut off = (0.0, 0.0);
    let places: Vec<State> = played(&e, &net).into_iter().skip(3).map(|s| State { since: Since::NOBODY, ..s }).collect();
    for s in &places {
        let [here, there] = [*s, swapped(s)].map(|s| {
            let mut l = lines(&net, &e, 2048, 60_000, false);
            l.plant(0, &s, &Offers::default()).unwrap();
            assert_eq!(l.run(20_000, None, 2, None), Ok(20_000));
            (l.value(), l.root())
        });
        let [ours, theirs] = there.1;
        let (worth, lines) = ((here.0 + there.0).abs(), apart(&here.1, &[theirs, ours]));
        println!("tick {}: worth {:.4}, from the other side {:.4}, {:.1}% of the lines went elsewhere", s.tick, here.0, -there.0, 100.0 * lines);
        off = (off.0 + worth / places.len() as f32, off.1 + lines / places.len() as f64);
    }
    println!("on average {off:.4?}");
    assert!(off.0 < 0.001 && off.1 < 0.03, "{off:?}");
}

/// Fourteen ticks of a game with batches: the tree is kept from tick to tick, more lines are given to the pairs of both fighters' best turns, and it ponders. `store`: positions it has room
/// for. Returns how often the store was moved together, and each tick's value and lines at the root.
fn game(map: &str, store: u32) -> (u32, Vec<(f32, Root)>) {
    let (e, net, offers) = (Engine::shipped(map), net(map), Offers::default());
    let mut l = lines(&net, &e, 256, store, false);
    let mut s = played(&e, &net)[7];
    let mut ticks = Vec::new();
    l.plant(0, &s, &offers).unwrap();
    for t in 0..14 {
        assert_eq!(l.run(3000, None, 2, Some(&Lead { e: &e, offers: &offers, root: &s, net: &net })), Ok(3000));
        adds_up(&l);
        let root = l.root();
        // the pairs of the two likeliest turns of each
        let top = |x: usize| { let mut l: Vec<usize> = (0..root[x].len()).collect(); l.sort_by_key(|i| std::cmp::Reverse(root[x][*i].1)); l.truncate(2); l };
        let pairs: Vec<_> = top(0).iter().flat_map(|&i| top(1).into_iter().map(move |j| (i, j))).collect();
        l.fill_pairs(&pairs, 300, 1200, None, 2).unwrap();
        for &(i, j) in &pairs { assert!(l.pair(i, j).1 >= 300, "{map} tick {t}: a pair has {} lines", l.pair(i, j).1); }
        // the lines while the other's turn is waited for all begin with ours
        let (pair, me, had) = (best(&root), t % 2, l.visits());
        let ours = |l: &Lines<Slow>| l.root()[me].iter().find(|a| a.0 == pair[me]).unwrap().1;
        let before = ours(&l);
        assert_eq!(l.ponder(me, &pair[me], 1000, None, 2), Ok(Some(1000)));
        assert!(ours(&l) - before == 1000 && l.visits() - had == 1000, "{map} tick {t}");
        adds_up(&l);
        ticks.push((l.value(), root));
        let was = s;
        e.step(&mut s, &pair);
        assert!(s.result.is_none(), "{map}: the game was over after {t} ticks, take another");
        assert!(if t % 2 == 0 { l.advance(&pair, &offers) } else { l.advance_to(&e, &was, &s, &offers) }, "{map} tick {t}");
        l.aim(&offers);
    }
    (l.moved, ticks)
}
/// With room for two ticks' positions the store is moved together again and again. What few lines came to is forgotten then, and nothing else.
#[test]
fn a_small_store_is_moved_together_and_goes_on() {
    for map in MAPS {
        let [(never, large), (moved, small)] = [100_000, 12_000].map(|store| game(map, store));
        // (as long as both games had the same turns)
        let same = large.iter().zip(&small).take_while(|(a, b)| best(&a.1) == best(&b.1)).count();
        let off = large.iter().zip(&small).take(same).map(|(a, b)| apart(&a.1, &b.1)).sum::<f64>() / same.max(1) as f64;
        println!("{map}: moved together {moved} times; {same} ticks with the same turns, {:.1}% of their lines went elsewhere", 100.0 * off);
        assert!(never == 0 && moved >= 3 && same >= 1 && off < 0.1, "{map}: {never} {moved} {same} {off}");
    }
}
/// When everything stays, the tree is the same one after it was moved, position for position in another order.
#[test]
fn what_stays_is_as_it_was() {
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    let trees = [false, true].map(|moved| {
        let mut l = lines(&net, &e, 256, 100_000, false);
        l.plant(0, &e.new_match(5), &Offers::default()).unwrap();
        l.run(10_000, None, 2, None).unwrap();
        if moved { assert!(l.make_room(None)); }
        l.run(10_000, None, 2, None).unwrap();
        let mut all: Vec<_> = (0..l.positions()).map(|i| l.at(i)).map(|a: At| (a.n, a.w.to_bits(), a.v.to_bits(), a.result)).collect();
        all.sort();
        (l.root(), all)
    });
    assert_eq!(trees[0], trees[1]);
}

/// A chip whose next answer is made into one that cannot be true, as a broken driver or a half-written batch would.
struct Spoilt<'a>(Slow<'a>, Option<fn(&mut GGot)>, Vec<GGot>);
impl Chip for Spoilt<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) { self.0.store() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) { self.0.start(slot, n) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let r = self.0.done(slot, wait)?;
        self.2 = self.0.answers(slot).1.to_vec();
        if let Some(spoil) = self.1.take_if(|_| r) { spoil(self.2.iter_mut().find(|g| g.result == 0).unwrap()); }
        Ok(r)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { (self.0.answers(slot).0, &self.2) }
    fn back(&mut self) -> bool { self.0.back() }
}
/// It ends the search as a silence does, before a turn is chosen by it, and the next tree is a good one.
#[test]
fn an_answer_that_cannot_be_true_ends_the_search() {
    let (e, net, room, offers) = (Engine::shipped("pillars-21"), net("pillars-21"), Room::new(40_000), Offers::default());
    let mut l = Lines::new(Spoilt(Slow::new(vec![(&net, tables(&e))], &room, 64, 2), None, Vec::new()), &Rules::new(128, room.positions, room.turns));
    let s = e.new_match(5);
    let spoils: [fn(&mut GGot); 4] = [|g| g.v = f32::NAN, |g| g.v = f32::INFINITY, |g| g.acts[0] = 986_124_728, |g| g.len[1] = 0];
    for (k, spoil) in spoils.into_iter().enumerate() {
        l.plant(0, &s, &offers).unwrap();
        assert_eq!(l.run(3_000, None, 3, None), Ok(3_000));
        l.chip.1 = Some(spoil);
        assert_eq!(l.run(3_000, None, 3, None), Err(Lost), "answer {k} spoilt");
        assert_eq!((l.run(1, None, 3, None), l.plant(0, &s, &offers)), (Err(Lost), Err(Not::Lost)));
        assert!(l.recover());
    }
    l.plant(0, &s, &offers).unwrap();
    assert_eq!(l.run(3_000, None, 3, None), Ok(3_000));
    adds_up(&l);
}
