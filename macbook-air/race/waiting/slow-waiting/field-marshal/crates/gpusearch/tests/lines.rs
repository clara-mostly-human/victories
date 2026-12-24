//! The search's loop (`lines`) against the one it takes the place of (`flow`): on real positions of every map both send every line the same way.

use std::collections::{HashMap, HashSet};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, GGot, Kid, Lead, Lost, Slow, SLOTS};
use victris_gpusearch::lines::{At, Lines, Rules};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::{GAims, GPos, Tables};

const MAPS: [&str; 3] = ["arena-21", "columns-21", "pillars-21"];

/// The new loop keeps the network's shares as half floats. So that both have the same ones, this chip gives no others.
struct Halves<'a>(Slow<'a>);
/// `x` with the 11 digits that a half float has.
fn half(x: f32) -> f32 {
    let far = x * 8193.0;
    far - (far - x)
}
impl Chip for Halves<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.0.tree() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.0.start(slot, n);
        let lists: Vec<_> = self.0.answers(slot).1[..n].iter().flat_map(|g| [0, 1].map(|x| (g.acts[x] as usize, g.len[x] as usize))).collect();
        let turns = self.0.tree().2;
        for (from, len) in lists {
            turns[from..from + len].iter_mut().for_each(|a| a.prior = half(a.prior));
        }
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { self.0.done(slot, wait) }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
}

fn net(map: &str) -> PvNet {
    PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened()
}

/// Every position has the same lines, results, value and end in both trees.
fn alike(old: &mut Flow<Halves>, new: &Lines<Halves>, when: &str) {
    let positions = old.told().1;
    assert_eq!(new.positions(), positions, "{when}");
    for (id, d) in old.chip.tree().0[..positions].iter().enumerate() {
        let a = new.at(id);
        assert_eq!((a.n, a.w.to_bits(), a.v.to_bits(), a.result), (d.n, d.w.to_bits(), d.v.to_bits(), d.result), "{when}: position {id} of {positions}, {a:?}");
    }
}

/// The new loop keeps the root's shares as half floats too, after they were changed. So does the old one from here on.
fn round_root(old: &mut Flow<Halves>) {
    let at = old.root_at();
    let (nodes, _, turns, _) = old.chip.tree();
    let d = nodes[at];
    for x in 0..2 {
        turns[d.acts[x] as usize..][..(d.len >> (16 * x) & 0xffff) as usize].iter_mut().filter(|a| a.prior >= 0.0).for_each(|a| a.prior = half(a.prior));
    }
}

/// Both loops search the position with `waiting` lines out at once, and every position of both trees has the same counts.
fn same_lines(e: &Engine, net: &PvNet, s: &State, lines: u32, waiting: u32) {
    let cfg = PvConfig::default();
    let how = FlowHow { most: waiting, walkers: if waiting == 1 { 1 } else { 6 }, kids: 0, together: 8, heavy: 128, ..FlowHow::with_room(4 * lines) };
    let chip = || Halves(Slow::new(vec![(net, Tables::new(e, true).unwrap())], &how, 256, 3));
    let mut old = Flow::new(chip(), &how);
    let mut new = Lines::new(chip(), &Rules::new(&cfg, waiting, how.max_nodes, how.max_acts));
    old.plant(0, s, &cfg).unwrap();
    new.plant(0, s, &cfg).unwrap();
    // (in two parts, so that the second goes on from a tree at rest)
    for part in [lines / 4, lines - lines / 4] {
        assert_eq!(old.run(part, None, 2, None).unwrap(), part);
        assert_eq!(new.run(part, None, 2, None).unwrap(), part);
        let told = old.told().0;
        let t = new.told();
        assert_eq!((t.lines, t.at_once, t.walks, t.held, t.asked, t.deep), (told.lines, told.at_once, told.walks, told.stopped, told.asked, told.deep));
        alike(&mut old, &new, &format!("after {} lines", t.lines));
    }
}

fn on_every_map(lines: u32, waiting: u32, seeds: std::ops::Range<i64>) {
    for map in MAPS {
        let (e, net) = (Engine::shipped(map), net(map));
        for seed in seeds.clone() {
            // (a few ticks of a game that both fighters played well enough)
            let game = victris_gpusearch::game::game(&e, &net, PvConfig::default(), 8);
            let (s, _) = game[(seed as usize) % game.len()];
            same_lines(&e, &net, &s, lines, waiting);
        }
    }
}

#[test]
fn it_picks_the_same_lines_in_batches() { on_every_map(12_000, 512, 0..2) }
#[test]
fn it_picks_the_same_lines_one_by_one() { on_every_map(3_000, 1, 3..5) }
#[test]
fn it_picks_the_same_lines_when_many_wait() { on_every_map(30_000, 2048, 6..7) }

type Root = [Vec<(RawTurn, u32, f32)>; 2];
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
fn best(root: &Root) -> [RawTurn; 2] {
    [0, 1].map(|x| root[x].iter().max_by_key(|a| a.1).unwrap().0)
}

/// Fourteen ticks of a game with both loops: each goes on with its tree from tick to tick, ponders, and prices the pairs of both fighters' best turns.
/// `store`: positions the new loop's has room for. `exact`: every position is to be the same all the way. Returns the part of the lines that went elsewhere, on average and at most, and how often the new
/// loop's store was moved together.
fn game(map: &str, cfg: PvConfig, store: u32, exact: bool) -> (f64, f64, u32) {
    let (e, net) = (Engine::shipped(map), net(map));
    let how = FlowHow { most: 256, kids: 0, together: 8, heavy: 128, ..FlowHow::with_room(100_000) };
    let small = FlowHow::with_room(store);
    let chip = |how: &FlowHow| Halves(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], how, 128, 3));
    let mut old = Flow::new(chip(&how), &how);
    let mut new = Lines::new(chip(&small), &Rules::new(&cfg, how.most, small.max_nodes, small.max_acts));
    let mut s = victris_gpusearch::game::game(&e, &net, PvConfig::default(), 8)[7].0;
    let (mut sum, mut most, ticks) = (0.0, 0f64, 14);
    old.plant(0, &s, &cfg).unwrap();
    new.plant(0, &s, &cfg).unwrap();
    round_root(&mut old);
    for t in 0..ticks {
        let lead = Lead { e: &e, cfg: &cfg, root: &s, net: None };
        assert_eq!(old.run(3000, None, 2, Some(&lead)), Ok(3000));
        assert_eq!(new.run(3000, None, 2, Some(&lead)), Ok(3000));
        if exact { alike(&mut old, &new, &format!("{map} tick {t}, searched")); }
        let (a, b) = (old.root(), new.root());
        let off = apart(&a, &b);
        sum += off / ticks as f64;
        most = most.max(off);
        // every line that the root has went on with a turn of each fighter, and their results are the root's
        for x in 0..2 {
            let (n, w): (u32, f64) = b[x].iter().fold((0, 0.0), |(n, w), t| (n + t.1, w + t.1 as f64 * t.2 as f64));
            let sign = [1.0, -1.0][x];
            assert!(n == new.visits() && (sign * w / n as f64 - new.value() as f64).abs() < 1e-3, "{map} tick {t}: {n} lines of {}, {w}", new.visits());
        }
        let pair = best(&a);
        let me = t % 2;
        // the pairs of the two likeliest turns of each
        let top = |x: usize| { let mut l: Vec<usize> = (0..b[x].len()).collect(); l.sort_by_key(|i| std::cmp::Reverse(b[x][*i].1)); l.truncate(2); l };
        let pairs: Vec<_> = top(0).iter().flat_map(|&i| top(1).into_iter().map(move |j| (i, j))).collect();
        let filled = new.fill_pairs(&pairs, 300, 1200, None, 2).unwrap();
        for &(i, j) in &pairs { assert!(new.pair(i, j).1 >= 300, "{map} tick {t}: a pair has {} lines", new.pair(i, j).1); }
        if off == 0.0 {
            assert_eq!(old.fill_pairs(&pairs, 300, 1200, None, 2), Ok(filled), "{map} tick {t}: lines for the pairs");
            for &(i, j) in &pairs { assert_eq!(old.pair(i, j), new.pair(i, j), "{map} tick {t}: what a pair brought"); }
        }
        if exact { alike(&mut old, &new, &format!("{map} tick {t}, pairs filled")); }
        assert_eq!(old.ponder(me, &pair[me], 1000, None, 2), Ok(Some(1000)));
        assert_eq!(new.ponder(me, &pair[me], 1000, None, 2), Ok(Some(1000)));
        if exact { alike(&mut old, &new, &format!("{map} tick {t}, pondered")); }
        let was = s;
        e.step(&mut s, &pair);
        assert!(s.result.is_none(), "{map}: the game was over after {t} ticks, take another");
        // by the turns played, or by the position alone as the bot does it
        let kept = if t % 2 == 0 { [old.advance(&pair, &cfg), new.advance(&pair, &cfg)] } else { [old.advance_to(&e, &was, &s, &cfg), new.advance_to(&e, &was, &s, &cfg)] };
        assert_eq!(kept, [true; 2], "{map} tick {t}");
        old.aim(&s, &cfg);
        new.aim(&s, &cfg);
        round_root(&mut old);
    }
    (sum, most, new.moved)
}

#[test]
fn a_whole_game_with_the_tree_kept_goes_the_same_way() {
    for map in MAPS {
        assert_eq!(game(map, PvConfig::default(), 100_000, true), (0.0, 0.0, 0), "{map}");
    }
}
#[test]
fn turns_priced_and_ruled_out_at_the_root_count_as_they_did() {
    let price = PvConfig { root_price: [0, 1].map(|x| std::array::from_fn(|go| if go % 3 == x { 0.06 } else { 0.0 })), root_with: [[[-0.04; 17]; 4], [[0.03; 17]; 4]], ..PvConfig::default() };
    for (map, cfg) in [
        ("columns-21", PvConfig { corner: [2, 2], even_root: 0.25, ..PvConfig::default() }),
        ("columns-21", price),
        ("pillars-21", PvConfig { root_gos: [0, 0b1_0010_1001_0110_1001], ..PvConfig::default() }),
    ] {
        assert_eq!(game(map, cfg, 100_000, true), (0.0, 0.0, 0), "{map}");
    }
}
/// Turns that are added in the middle of a search have shares that are rounded here and not there. A line that goes elsewhere once takes others along: today's
/// loop with and without rounded shares parts as much (5.9% of the lines, 24% at the worst tick).
#[test]
fn turns_added_at_the_root_count_as_they_did() {
    for (map, cfg) in [
        ("columns-21", PvConfig { lead_at: 256, corner: [2, 2], even_root: 0.25, ..PvConfig::default() }),
        ("pillars-21", PvConfig { lead_at: 100, lanes: true, reach: true, whole: true, ..PvConfig::default() }),
    ] {
        let (mean, most, _) = game(map, cfg, 100_000, false);
        println!("{map}: {:.1}% of the lines went elsewhere, {:.1}% at most", 100.0 * mean, 100.0 * most);
        assert!(mean < 0.2 && most < 0.6, "{map}: {mean} {most}");
    }
}
/// With room for two ticks' positions the store is moved together again and again. What few lines came to is forgotten then, and nothing else.
#[test]
fn a_small_store_is_moved_together_and_goes_on() {
    for map in MAPS {
        let (mean, most, moved) = game(map, PvConfig::default(), 12_000, false);
        println!("{map}: moved together {moved} times, {:.1}% of the lines went elsewhere, {:.1}% at most", 100.0 * mean, 100.0 * most);
        assert!(moved >= 3 && mean < 0.1, "{map}: {mean} {most} {moved}");
    }
}
/// When everything stays, the tree is the same one after it was moved, position for position in another order.
#[test]
fn what_stays_is_as_it_was() {
    let map = "columns-21";
    let (e, net, cfg) = (Engine::shipped(map), net(map), PvConfig::default());
    let how = FlowHow { most: 256, kids: 0, ..FlowHow::with_room(100_000) };
    let trees = [false, true].map(|moved| {
        let mut l = Lines::new(Halves(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 128, 3)), &Rules::new(&cfg, how.most, how.max_nodes, how.max_acts));
        l.plant(0, &e.new_match(5), &cfg).unwrap();
        l.run(10_000, None, 2, None).unwrap();
        if moved { assert!(l.make_room(None)); }
        l.run(10_000, None, 2, None).unwrap();
        let mut all: Vec<_> = (0..l.positions()).map(|i| l.at(i)).map(|a: At| (a.n, a.w.to_bits(), a.v.to_bits(), a.result)).collect();
        all.sort();
        (l.root(), all)
    });
    assert_eq!(trees[0], trees[1]);
}
/// However many lines are under way, none is lost and each counts for what it found. A line that finds no room where it wants to go waits there, so all that begin
/// end (until Dec 23 2026 such a line was given up when the next answers came, and the turns that most lines wanted got too few). And a position's results are
/// those of the positions after it.
#[test]
fn every_line_that_begins_is_counted_with_what_it_found() {
    for map in MAPS {
        let (e, net, cfg) = (Engine::shipped(map), net(map), PvConfig { lead_at: 256, ..PvConfig::default() });
        // (room for all of it: a store that is moved together gives up what had the fewest lines)
        let how = FlowHow { most: 2048, ..FlowHow::with_room(250_000) };
        let mut l = Lines::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 512, 3), &Rules::new(&cfg, how.most, how.max_nodes, how.max_acts));
        let (mut s, mut waited, mut checked) = (victris_gpusearch::game::game(&e, &net, PvConfig::default(), 8)[3].0, 0, 0);
        l.plant(0, &s, &cfg).unwrap();
        for _ in 0..6 {
            let was = l.told();
            l.run(16_000, None, 2, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
            let now = l.told();
            assert_eq!((now.walks - was.walks, now.lines - was.lines, now.bad), (16_000, 16_000, 0), "{map} tick {}: lines that began, and results", s.tick);
            waited += now.held - was.held;
            let (root, all) = (l.root_id(), (0..l.positions()).map(|id| l.at(id)).collect::<Vec<At>>());
            // (those above the root and beside it are given up)
            let mut lives = vec![false; all.len()];
            // what the positions after each found: lines, results, how the game ended there, and whether it did in several ways
            let mut after = vec![(0, 0.0, None, false); all.len()];
            for (id, d) in all.iter().enumerate().skip(root) {
                lives[id] = id == root || d.from != u32::MAX && lives[d.from as usize];
                if id == root || !lives[id] { continue; }
                let sum = &mut after[d.from as usize];
                if d.result == 0 {
                    *sum = (sum.0 + 1 + d.n, sum.1 + (d.v + d.w) as f64, sum.2, sum.3);
                } else {
                    *sum = (sum.0, sum.1, Some(d.v), sum.3 || sum.2.is_some_and(|v| v != d.v));
                }
            }
            for (id, d) in all.iter().enumerate().filter(|(id, d)| lives[*id] && d.n > 0 && !after[*id].3) {
                let (lines, results, over, _) = after[id];
                let found = results + (d.n - lines) as f64 * over.unwrap_or(0.0) as f64;
                assert!(d.n == lines || d.n > lines && over.is_some(), "{map}: position {id}: {} lines, and {lines} after it", d.n);
                assert!((d.w as f64 - found).abs() < 0.001 + d.n as f64 * 1e-4, "{map} tick {}: position {id}: its {} lines count {}, and found {found}", s.tick, d.n, d.w);
                checked += 1;
            }
            // (in slices, as the bot waits: lines that wait for room go on in the next one)
            let pair = best(&l.root());
            for _ in 0..4 { l.ponder(0, &pair[0], 300, None, 2).unwrap(); }
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            if l.advance_to(&e, &old, &s, &cfg) { l.aim(&s, &cfg) } else { l.plant(0, &s, &cfg).unwrap() }
        }
        println!("{map}: {waited} lines had to wait for room; {checked} positions looked at");
        assert!(waited > 20 && checked > 10_000 && l.moved == 0);
    }
}
