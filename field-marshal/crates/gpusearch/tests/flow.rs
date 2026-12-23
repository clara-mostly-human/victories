//! The steady flow against the live search (`pvsearch::Search`), with this processor in the GPU's
//! place: whole games with the tree kept from tick to tick, lines while waiting for the next one,
//! shots ahead of a moving target, shots past corners and at a fighter out of sight, a store that
//! runs full, one store for several maps, and a GPU that falls silent.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{PvNet, IN, IN_SOON};
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{Since, State};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, GGot, Kid, Lead, Lost, Not, Slow, SLOTS};
use victris_gpusearch::game::game as recorded;
use victris_gpusearch::tree::{adds_up, adds_up_joined, list, once, GAct, GNode, NONE};
use victris_gpusearch::{GAims, GPos, Tables};

fn net(map: &str) -> PvNet {
    PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened()
}
/// One that has learned from how long ago things were seen, as far as the search can tell: those inputs weigh something.
fn net_told(map: &str) -> PvNet {
    let (mut net, mut rng) = (net(map), Rng::new(3));
    let h1 = net.h1;
    net.w[IN_SOON * h1..IN * h1].iter_mut().for_each(|w| *w = rng.unit() as f32 * 0.6 - 0.3);
    assert!(net.reads_since());
    net
}
/// The turns of a root by their code, with their lines.
fn counts(l: &[(RawTurn, u32, f32)]) -> Vec<(u32, u32)> {
    let mut v: Vec<_> = l.iter().map(|a| (a.0.pack().unwrap(), a.1)).collect();
    v.sort();
    v
}
/// The part of the lines that went elsewhere at the root. (Which shots ahead of a target are on offer
/// hangs on the lines so far, so a turn may stand in one of the two only.)
fn apart(a: &[Vec<(RawTurn, u32, f32)>; 2], b: &[Vec<(RawTurn, u32, f32)>; 2]) -> f64 {
    let (mut off, mut all) = (0, 0);
    for x in 0..2 {
        let mut by: std::collections::HashMap<u32, [u32; 2]> = std::collections::HashMap::new();
        counts(&a[x]).iter().for_each(|t| by.entry(t.0).or_default()[0] = t.1);
        counts(&b[x]).iter().for_each(|t| by.entry(t.0).or_default()[1] = t.1);
        off += by.values().map(|n| n[0].abs_diff(n[1])).sum::<u32>();
        all += by.values().map(|n| n[0]).sum::<u32>();
    }
    off as f64 / 2.0 / all as f64
}

/// One game of 10 ticks from tick `from` on, `lines` a tick and a quarter of that while waiting. Returns
/// for each way of running the flow: the ticks with every count at the root the live search's, the
/// part of the lines that went elsewhere, on average, the ticks its tree was kept, and how often
/// its store was moved together. `since`: the positions are one fighter's knowledge, with how long ago it saw each thing.
fn game(map: &str, seed: u64, lines: u32, cfg: PvConfig, ways: &[FlowHow], since: bool) -> Vec<(u32, f64, u32, u32)> {
    let (e, net) = (Engine::shipped(map), if since { net_told(map) } else { net(map) });
    let mut rng = Rng::new(seed);
    let mut by: Vec<Flow<Slow>> = ways.iter().map(|how| Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], how, 256, 3), how)).collect();
    by.iter_mut().for_each(|f| f.pulling(cfg.c));
    let mut told = vec![(0, 0.0, 0, 0); ways.len()];
    let mut s = e.new_match(rng.below(100_000) as i64);
    let from = rng.below(120) as i32;
    while s.tick < from {
        let mut q = Search::new(&e, &net, PvConfig::default());
        q.iterate(&s, 40);
        let r = q.root();
        e.step(&mut s, &[0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.7, &mut rng)));
        if s.result.is_some() {
            s = e.new_match(rng.below(100_000) as i64);
        }
    }
    if since {
        s.since = Since { other: s.tick as i16 - 7, ..Since::new((seed % 2) as usize) };
    }
    let mut live = Search::new(&e, &net, cfg);
    let mut last: Option<(State, [RawTurn; 2])> = None;
    let ticks = 10;
    for t in 0..ticks {
        assert!(s.result.is_none(), "{map} seed {seed}: the game was over after {t} ticks, take another");
        // (the root moves on by the turns played, or by the position alone as the bot does it)
        if let Some((old, pair)) = &last {
            if t % 2 == 0 { live.advance(&pair[0], &pair[1]) } else { live.advance_to(old, &s) };
        }
        live.iterate(&s, lines);
        let real = live.root();
        for (f, told) in by.iter_mut().zip(&mut told) {
            let kept = last.as_ref().is_some_and(|(old, pair)| if t % 2 == 0 { f.advance(pair, &cfg) } else { f.advance_to(&e, old, &s, &cfg) });
            if kept {
                f.aim(&s, &cfg);
            } else {
                f.plant(0, &s, &cfg).unwrap();
            }
            let before = f.visits();
            let ran = f.run(lines, None, 1, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: Some(&net) })).unwrap();
            let (counted, nodes, waiting) = f.told();
            assert!(ran == lines && counted.bad == 0 && waiting == 0 && f.visits() == before + ran, "{map} seed {seed} tick {}: {ran} lines, {before} at the root before and {} after, {} did not fit, {waiting} left waiting", s.tick, f.visits(), counted.bad);
            let at = f.root_at();
            let tree = f.chip.tree();
            adds_up(&tree.0[..nodes], tree.2, at).unwrap_or_else(|why| panic!("{map} seed {seed} tick {}: {why}", s.tick));
            let off = apart(&real, &f.root());
            told.0 += (off == 0.0) as u32;
            told.1 += off / ticks as f64;
            told.2 += kept as u32;
        }
        let pair = [0, 1].map(|x| pick(&real[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
        let me = (seed % 2) as usize;
        live.ponder(&s, me, &pair[me], lines / 4);
        for (f, told) in by.iter_mut().zip(&mut told) {
            assert_eq!(f.ponder(me, &pair[me], lines / 4, None, 1), Ok(Some(lines / 4)));
            told.3 += std::mem::take(&mut f.moved).0;
        }
        last = Some((s, pair));
        e.step(&mut s, &pair);
    }
    told
}

fn as_the_live_search(map: &str, seeds: [u64; 2], since: bool, held: bool) {
    as_the_search_with(map, seeds, since, held, PvConfig::default().c, false, 0, false)
}

fn as_the_search_with(map: &str, seeds: [u64; 2], since: bool, held: bool, c: f32, lanes: bool, odds: u8, dodge: bool) {
    let one = FlowHow { most: 1, kids: 0, walkers: 1, ..FlowHow::with_room(30_000) };
    let many = FlowHow { most: 256, ..FlowHow::with_room(30_000) };
    // (room for four times a tick's lines, and a quarter of them are worked out ahead for nothing)
    let ways = [one, FlowHow { kids: 1, ..one }, many, FlowHow { most: 256, ..FlowHow::with_room(1600) }];
    let mut all = vec![(0, 0.0, 0, 0); ways.len()];
    for (g, seed) in seeds.into_iter().enumerate() {
        // the settings the live bots use, and some they do not
        // (the wider lists, `reach` and `whole`, with the shots into the lanes: the scouts play them together)
        let cfg = PvConfig { lead_at: [256, 100][g], lanes, odds, dodge, reach: lanes, whole: lanes, corner: [[2, 2], [1, 0]][g], blind: [[false, false], [true, false]][g], even_root: [0.05, 0.25][g], c, ..PvConfig::default() };
        // some moves ruled out at the root for one fighter, or a price on some of them and on attacks for both (0.06: some 6 hp)
        let cfg = match (held, g) {
            (true, 0) => PvConfig { root_gos: [0, 0b1_0010_1001_0110_1001], ..cfg },
            (true, _) => PvConfig { root_price: [0, 1].map(|x| std::array::from_fn(|go| if go % 3 == x { 0.06 } else { 0.0 })), root_with: [[[-0.04; 17]; 4], [[0.03; 17]; 4]], ..cfg },
            _ => cfg,
        };
        for (a, t) in all.iter_mut().zip(game(map, seed, 400, cfg, &ways, since)) {
            *a = (a.0 + t.0, a.1 + t.1 / 2.0, a.2 + t.2, a.3 + t.3);
        }
    }
    println!("{map}, 20 ticks, told how long ago things were seen {since}: {all:?}");
    // One line at a time is the live search, but where two turns score the same: which of them it takes
    // hangs on the order they stand in. From there on the kept trees differ a little. (Positions worked out ahead part from it now and then,
    // and with the many shots into the lanes more often, by as little.)
    let same = [8, if lanes { 2 } else { 8 }];
    assert!(all[..2].iter().zip(same).all(|(a, same)| a.0 >= same && a.1 < 0.03), "{map}: one line at a time is not the live search: {all:?}");
    assert!(all[2..].iter().all(|a| a.1 < 0.15), "{map}: many lines at once go elsewhere: {all:?}");
    assert!(all.iter().all(|a| a.2 >= 12) && all[3].3 > 5 && all[0].3 == 0, "{map}: the tree was not kept, or the small store never full: {all:?}");
}

#[test]
fn whole_games_as_the_live_search_on_arena() {
    as_the_live_search("arena-21", [100, 101], false, false);
}
#[test]
fn whole_games_as_the_live_search_on_columns() {
    as_the_live_search("columns-21", [100, 101], false, false);
}
#[test]
fn whole_games_as_the_live_search_on_pillars() {
    as_the_live_search("pillars-21", [100, 101], false, false);
}

#[test]
fn whole_games_with_how_long_ago_things_were_seen() {
    as_the_live_search("columns-21", [102, 103], true, false);
    as_the_live_search("pillars-21", [102, 103], true, false);
}
#[test]
fn whole_games_with_the_root_held_to_some_moves() {
    as_the_live_search("columns-21", [104, 105], false, true);
}
#[test]
fn whole_games_with_a_weaker_pull_of_the_networks_shares() {
    as_the_search_with("pillars-21", [5, 6], false, false, 1.0, false, 0, false);
}
#[test]
fn whole_games_with_shots_into_the_lanes_of_a_fighter_out_of_sight() {
    as_the_search_with("columns-21", [100, 101], false, false, PvConfig::default().c, true, 0, false);
    as_the_search_with("pillars-21", [100, 101], false, false, PvConfig::default().c, true, 0, false);
}
#[test]
fn whole_games_where_a_shot_in_sight_is_got_out_of_the_way_of() {
    as_the_search_with("columns-21", [100, 101], false, false, PvConfig::default().c, true, 0, true);
    as_the_search_with("pillars-21", [100, 101], true, false, PvConfig::default().c, true, 0, true);
}
#[test]
fn whole_games_with_those_shots_shared_out_by_their_odds_to_hit() {
    as_the_search_with("columns-21", [100, 101], false, false, PvConfig::default().c, true, 1, false);
    as_the_search_with("pillars-21", [100, 101], false, false, PvConfig::default().c, true, 2, false);
}
#[test]
fn one_store_serves_several_maps_and_comes_back_after_a_silence() { several_maps(false) }
#[test]
fn it_does_where_the_values_come_first() { several_maps(true) }
fn several_maps(early: bool) {
    let maps = ["columns-21", "pillars-21"];
    let (nets, engines) = (maps.map(net), maps.map(Engine::shipped));
    let how = FlowHow { most: 64, ..FlowHow::with_room(10_000) };
    let cfg = PvConfig::default();
    let part = |m: usize| (&nets[m], Tables::new(&engines[m], true).unwrap());
    // each map in a store of its own
    let own: Vec<_> = (0..2)
        .map(|m| {
            let mut chip = Slow::new(vec![part(m)], &how, 64, 2);
            chip.early = early;
            let mut f = Flow::new(chip, &how);
            f.plant(0, &engines[m].new_match(5), &cfg).unwrap();
            f.run(1000, None, 2, None).unwrap();
            f.root()
        })
        .collect();
    let silent = AtomicBool::new(false);
    let mut chip = Slow::new(vec![part(0), part(1)], &how, 64, 2);
    (chip.silent, chip.early) = (Some(&silent), early);
    let mut f: Flow<Box<dyn Chip>> = Flow::new(Box::new(chip), &how);
    let mut took = Vec::new();
    for m in [0, 1, 1, 0] {
        let s = engines[m].new_match(5);
        f.plant(m, &s, &cfg).unwrap();
        assert_eq!(f.run(1000, None, 2, None), Ok(1000));
        assert_eq!(f.root().map(|l| counts(&l)), own[m].each_ref().map(|l| counts(l)), "{}", maps[m]);
        // it falls silent: the search says so and does nothing more, and what it found so far can be read
        silent.store(true, Relaxed);
        assert_eq!(f.run(1000, None, 2, None), Err(Lost));
        assert!(f.lost() && !f.recover() && f.visits() >= 1000 && f.root()[0].len() > 1);
        assert_eq!(f.plant(m, &s, &cfg), Err(Not::Lost));
        assert_eq!(f.ponder(0, &RawTurn::IDLE, 10, None, 2), Err(Lost));
        silent.store(false, Relaxed);
        assert!(f.recover());
        // with little time left it gives up on a new tree's first answer, and what still comes of it does no harm
        silent.store(true, Relaxed);
        for _ in 0..2 {
            let by = Instant::now() + Duration::from_millis(10);
            assert_eq!(f.plant_by(m, &s, &cfg, Some(by)), Err(Not::Late));
            took.push(by.elapsed());
            assert!(!f.lost());
        }
        silent.store(false, Relaxed);
        f.plant(m, &s, &cfg).unwrap();
        assert_eq!(f.run(1000, None, 2, None), Ok(1000));
        assert_eq!(f.root().map(|l| counts(&l)), own[m].each_ref().map(|l| counts(l)), "{}", maps[m]);
    }
    in_time(took, 35);
}

/// Where a batch with few positions costs as much as a good one (`Chip::good`) the lines wait for others as long as any batch is out and more can go down: far fewer
/// batches bring the same number of lines, and all of them are counted once.
#[test]
fn batches_wait_until_they_are_full_enough() {
    let (map, how) = ("columns-21", FlowHow { most: 512, ..FlowHow::with_room(200_000) });
    let (net, e) = (net(map), Engine::shipped(map));
    let s = e.new_match(4);
    let mut batches = Vec::new();
    for good in [0, 100] {
        let mut chip = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 256, 3);
        chip.good = good;
        let mut f = Flow::new(chip, &how);
        f.plant(0, &s, &PvConfig::default()).unwrap();
        // (a young tree has no room for so many lines at once)
        f.run(5_000, None, 3, None).unwrap();
        let was = (f.batches, f.worked);
        assert_eq!(f.run(20_000, None, 3, None).unwrap(), 20_000);
        assert_eq!((f.visits(), f.told().2), (25_000, 0));
        let many = f.batches - was.0;
        println!("{good}: {many} batches of {:.0} positions", (f.worked - was.1) as f64 / many as f64);
        batches.push(many);
    }
    assert!((batches[1] as f64) < 0.8 * batches[0] as f64, "{batches:?}");
}

#[test]
fn the_ways_to_a_position_share_it() {
    // whole games' worth of searches in a store so small that it is moved together again and again
    std::thread::scope(|t| {
        for (map, join) in [("arena-21", 1), ("columns-21", 1), ("pillars-21", 1), ("columns-21", 2)] {
            t.spawn(move || {
                let (e, net) = (Engine::shipped(map), net(map));
                let how = FlowHow { most: 64, join, ..FlowHow::with_room(9_000) };
                let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), &how);
                let cfg = PvConfig::default();
                let (mut s, mut joined, mut moved, mut kept) = (e.new_match(7), 0, 0, 0);
                f.plant(0, &s, &cfg).unwrap();
                for turn in 0..60 {
                    assert_eq!(f.run(1500, None, 1 + turn % 3, None), Ok(1500), "{map} turn {turn}");
                    let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
                    if turn % 2 == 0 {
                        assert!(f.ponder(turn / 2 % 2, &best[turn / 2 % 2], 700, None, 2).unwrap().unwrap() > 0);
                    }
                    let (told, n, waiting) = f.told();
                    assert!(told.bad == 0 && waiting == 0);
                    (joined, moved) = (joined.max(told.joined), moved.max(f.moved.0));
                    let (at, stayed) = (f.root_at(), f.stayed);
                    let (nodes, pos, acts, _) = f.chip.tree();
                    adds_up_joined(&nodes[..n], acts, at).unwrap_or_else(|why| panic!("{map} turn {turn}: {why}"));
                    once(&nodes[..n], &pos[..n], at, stayed).unwrap_or_else(|why| panic!("{map} turn {turn}: {why}"));
                    let old = s;
                    e.step(&mut s, &best);
                    if s.result.is_some() {
                        s = e.new_match(turn as i64);
                        f.plant(0, &s, &cfg).unwrap();
                    } else if f.advance_to(&e, &old, &s, &cfg) {
                        f.aim(&s, &cfg);
                        kept += 1;
                    } else {
                        f.plant(0, &s, &cfg).unwrap();
                    }
                }
                println!("{map}: up to {joined} positions there before in a tree, its store moved together up to {moved} times, {kept} of 60 trees went on");
                assert!(joined > 500 && moved > 3 && kept > 40, "{map}: {joined} {moved} {kept}");
            });
        }
    });
}
/// The results of a position's lines are its turns' results, of either fighter, however many they are and also in a tree kept from the moves before: large sums are
/// rounded, but not all the same way (`flow_add`). Rounded to the nearest they are off by a multiple of what is allowed here.
#[test]
fn large_sums_of_results_stay_true() {
    let (map, how) = ("columns-21", FlowHow { most: 2048, ..FlowHow::with_room(900_000) });
    let (net, e, cfg) = (net(map), Engine::shipped(map), PvConfig { lead_at: 256, ..PvConfig::default() });
    let game = recorded(&e, &net, cfg, 40);
    let off = [false, true].map(|nearest| {
        let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 512, 2), &how);
        if nearest { f.rounded_to_nearest(); }
        f.plant(0, &game[30].0, &cfg).unwrap();
        let (mut most, mut large) = (0f64, 0);
        for t in 30..33 {
            assert_eq!(f.run(300_000, None, 2, None), Ok(300_000));
            let (_, n, waiting) = f.told();
            assert_eq!(waiting, 0);
            let root = f.root_at();
            let (nodes, _, acts, _) = f.chip.tree();
            // (what does not lie under the root is given up)
            let lives = |mut i: usize| loop { if i == root { return true; } if nodes[i].parent == NONE { return false; } i = nodes[i].parent as usize; };
            for d in (0..n).filter(|&i| nodes[i].n > 50_000 && lives(i)).map(|i| &nodes[i]) {
                for x in 0..2 {
                    let sum: f64 = list(d, acts, x).iter().map(|a| a.w as f64).sum();
                    most = most.max((d.w as f64 - [sum, -sum][x]).abs() / d.n as f64);
                }
                large += 1;
            }
            let ([a, b], pair) = ([game[t].0, game[t + 1].0], game[t].1);
            let mut s = a;
            e.step(&mut s, &pair);
            assert!(s == b && f.advance_to(&e, &a, &b, &cfg), "tick {t}: the tree is not kept");
            f.aim(&b, &cfg);
        }
        println!("{}: {large} positions with 50,000 lines and more, off by {most:.6} a line at most", if nearest { "to the nearest" } else { "by chance" });
        assert!(large > 3);
        most
    });
    assert!(off[0] < 3e-5 && off[1] > 10.0 * off[0], "{off:?}");
}
// `Flow::weighing`: a turn is worth what is known after each of the other fighter's answers, as often as those are given. Where that is worked out once for each
// line and all of them come one after another, a turn's own lines say nearly the same; with many lines under way it is another search, whose counts still add up.
#[test]
fn a_turn_is_worth_what_is_known_after_its_answers() {
    let (mut most, mut checked) = (0.0f32, 0);
    for (map, seed) in [("columns-21", 3), ("pillars-21", 4), ("arena-21", 5)] {
        let (e, net, cfg) = (Engine::shipped(map), net(map), PvConfig { lead_at: 256, ..PvConfig::default() });
        let how = FlowHow { most: 256, ..FlowHow::with_room(8_000) };
        let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 128, 3), &how);
        f.weighing(100);
        let (mut s, mut rng) = (e.new_match(seed), Rng::new(seed as u64));
        for t in 0..12 {
            // (the store is moved together on the way, which gives every position another number)
            if t == 0 { f.plant(0, &s, &cfg).unwrap(); }
            f.run(1500, None, 2, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
            let at = f.root_at();
            f.weigh_now(at as u32);
            let (counted, n, waiting) = f.told();
            assert!(counted.bad == 0 && waiting == 0);
            let (nodes, _, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, at).unwrap_or_else(|why| panic!("{map} tick {}: {why}", s.tick));
            let d = &nodes[at];
            let l = [0, 1].map(|x| &acts[d.acts[x] as usize..][..(d.len >> (16 * x) & 0xffff) as usize]);
            let known: std::collections::HashMap<u32, f32> = nodes[..n].iter().filter(|c| c.parent == at as u32 && (c.q != 0 || c.n > 0)).map(|c| (c.pair, (c.w + c.v) / (c.n + 1) as f32)).collect();
            for x in 0..2 {
                // (all turns of a fighter may be off by the same, so that both fighters' come to one worth of the position)
                let mut by = [f32::MAX, f32::MIN];
                for (i, a) in l[x].iter().enumerate().filter(|a| a.1.n > 0) {
                    let (mut sum, mut all) = (0.0, 0.0);
                    for (j, b) in l[1 - x].iter().enumerate().filter(|b| b.1.n as f32 >= 0.01 * d.n as f32) {
                        let Some(v) = known.get(&(if x == 0 { i << 16 | j } else { j << 16 | i } as u32)) else { all = -1.0; break };
                        (sum, all) = (sum + b.n as f32 * v * [1.0, -1.0][x], all + b.n as f32);
                    }
                    if all > 0.0 { let off = a.w / a.n as f32 - sum / all; by = [by[0].min(off), by[1].max(off)]; }
                }
                if by[0] > by[1] { continue; }
                checked += 1;
                assert!(by[0].abs() < 0.01, "{map} tick {}: off by {by:?}", s.tick);
                most = most.max(by[1] - by[0]);
            }
            let pair = f.root().map(|r| pick(&r.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            f.ponder(0, &pair[0], 300, None, 2).unwrap();
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            if f.advance_to(&e, &old, &s, &cfg) { f.aim(&s, &cfg) } else { f.plant(0, &s, &cfg).unwrap() }
        }
        assert!(f.moved.0 > 0, "{map}: the store was never moved together");
    }
    println!("{checked} mixes checked, off by {most} at most");
    assert!(checked > 30 && most < 1e-4, "{checked} mixes checked, a turn is off by {most}");
}

/// Two fighters who both take what is best by the same counts step in time with each other: some pairs of their turns get far more lines than two who choose for
/// themselves would give them, others far less (`Flow::usually`).
#[test]
fn two_who_take_a_usual_turn_now_and_then_are_not_in_step() {
    let mut in_step = [0.0; 2];
    for (map, seed) in [("columns-21", 3), ("pillars-21", 4), ("arena-21", 5)] {
        let (e, net, cfg) = (Engine::shipped(map), net(map), PvConfig { lead_at: 256, ..PvConfig::default() });
        let how = FlowHow { most: 32, ..FlowHow::with_room(20_000) };
        let mut by = [0.0, 0.5].map(|often| {
            let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 32, 1), &how);
            f.usually(often, 100);
            f
        });
        let (mut s, mut rng) = (e.new_match(seed), Rng::new(seed as u64));
        while s.result.is_none() && s.tick < 40 {
            for (f, sum) in by.iter_mut().zip(&mut in_step) {
                f.plant(0, &s, &cfg).unwrap();
                f.run(4000, None, 2, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                let at = f.root_at();
                let (counted, n, waiting) = f.told();
                assert!(counted.bad == 0 && waiting == 0);
                let (nodes, _, acts, _) = f.chip.tree();
                adds_up(&nodes[..n], acts, at).unwrap_or_else(|why| panic!("{map} tick {}: {why}", s.tick));
                let d = &nodes[at];
                let lines = |x: usize, i: u32| acts[(d.acts[x] + i) as usize].n as f64;
                let pairs = nodes[..n].iter().filter(|c| c.parent == at as u32 && c.n > 0);
                *sum += pairs.map(|c| (c.n as f64 - lines(0, c.pair >> 16) * lines(1, c.pair & 0xffff) / d.n as f64).max(0.0)).sum::<f64>() / d.n as f64;
            }
            let pair = by[0].root().map(|r| pick(&r.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
    }
    println!("lines in step: {in_step:?}");
    assert!(in_step[1] < 0.8 * in_step[0], "lines that go with what the other took: {in_step:?}");
}

/// Whether this machine does nothing else: GPUSEARCH_ALONE is set (with `--test-threads=1`). One that also builds and plays
/// matches takes the core away for a tenth of a second and more, so there no single search is held to its time.
fn alone() -> bool {
    std::env::var_os("GPUSEARCH_ALONE").is_some()
}
/// Checks how late searches ended, all of them on a machine that does nothing else (`most` ms), at least half of them on
/// one that does: within 100 ms, still less than waiting for the batches that are out would take.
fn in_time(mut late: Vec<Duration>, most: u64) {
    late.sort();
    let (at, most) = if alone() { (late.len() - 1, most) } else { ((late.len() - 1) / 2, 100) };
    assert!(late[at] < Duration::from_millis(most), "they ended {late:?} after their time");
}

#[test]
fn it_ends_on_time_when_the_last_answers_are_late_and_goes_on_from_there() { late_answers(false) }
#[test]
fn it_does_where_the_values_come_before_the_lists() { late_answers(true) }
fn late_answers(early: bool) {
    let (e, net) = (Engine::shipped("arena-21"), net("arena-21"));
    // (room enough that no search ends because the store is full, before its time and with nothing under way: a fast machine asks
    // for some 25,000 positions a turn here)
    let (how, cfg, ms) = (FlowHow::with_room(400_000), PvConfig::default(), Duration::from_millis);
    static SILENT: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
    let silent_now = &SILENT[early as usize];
    let mut chip = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2);
    (chip.silent, chip.early) = (Some(silent_now), early);
    let mut f = Flow::new(chip, &how);
    let mut s = e.new_match(5);
    f.plant(0, &s, &cfg).unwrap();
    let mut late = Vec::new();
    for turn in 0..6 {
        // no answers from 20 ms before the end on
        let until = Instant::now() + ms(80);
        let (took, silent) = std::thread::scope(|t| {
            let quiet = t.spawn(|| {
                std::thread::sleep(ms(60));
                silent_now.store(true, Relaxed);
                Instant::now()
            });
            f.run(u32::MAX, Some(until), 3, None).expect("a late answer is no lost one");
            (until.elapsed(), quiet.join().unwrap())
        });
        late.push(took);
        assert!(!f.lost());
        assert_eq!(f.moved.0, 0);
        assert!(f.told().1 < how.max_nodes as usize * 3 / 4, "{} positions: this machine needs more room for the test", f.told().1);
        // (a busy machine may wake that thread too late)
        if silent < until {
            assert!(took >= ms(14) && f.told().2 > 0, "nothing was under way at the end, {took:?} after its time");
        }
        let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
        silent_now.store(false, Relaxed);
        // the tree is whole, whichever way it goes on
        let old = s;
        e.step(&mut s, &best);
        match turn % 3 {
            0 => assert!(f.ponder(0, &best[0], 200, None, 2).unwrap().unwrap() > 0),
            1 => assert_eq!(f.run(200, None, 2, None), Ok(200)),
            _ => {}
        }
        assert!(f.advance_to(&e, &old, &s, &cfg), "the tree has the position its best turns lead to");
        f.aim(&s, &cfg);
        assert_eq!(f.run(200, None, 2, None), Ok(200));
        let (told, n, waiting) = f.told();
        assert!(told.bad == 0 && waiting == 0);
        let at = f.root_at();
        let (nodes, _, acts, _) = f.chip.tree();
        adds_up(&nodes[..n], acts, at).unwrap();
    }
    in_time(late, 35);
}

#[test]
fn it_ends_on_time_where_every_turn_ends_the_game() {
    // the last tick of a match: no line gets further than one turn, and each has its result at once
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    let how = FlowHow::with_room(10_000);
    let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), &how);
    let cfg = PvConfig::default();
    let mut s = e.new_match(5);
    s.tick = e.rules.max_ticks - 1;
    let mut over = s;
    e.step(&mut over, &[RawTurn::IDLE; 2]);
    assert!(over.result.is_some());
    f.plant(0, &s, &cfg).unwrap();
    // (a busy machine may give that time to someone else: one time in ten is enough)
    let mut many = |ours: Option<RawTurn>| {
        (0..10).any(|_| {
            let (asked, time) = (Instant::now(), Duration::from_millis(100));
            let lines = match &ours {
                None => f.run(u32::MAX, Some(asked + time), 2, None).unwrap(),
                Some(ours) => f.ponder(0, ours, u32::MAX, Some(asked + time), 2).unwrap().unwrap(),
            };
            assert!(asked.elapsed() < 20 * time, "{:?} for a search of {time:?}", asked.elapsed());
            lines > 1000
        })
    };
    assert!(many(None), "ten searches without a thousand lines");
    assert!(many(Some(RawTurn::IDLE)), "ten waits without a thousand lines");
    let (nodes, at) = (f.told().1, f.root_at());
    let tree = f.chip.tree();
    adds_up(&tree.0[..nodes], tree.2, at).unwrap();
    // and where the game is over there is nothing to search
    f.plant(0, &over, &cfg).unwrap();
    assert_eq!(f.run(100, None, 2, None), Ok(0));
}

#[test]
fn a_short_wait_that_begins_with_tidying_the_store_still_has_lines() {
    // the bot waits for the next tick in slices of 5 ms, and one without a line ends its wait
    let (e, net) = (Engine::shipped("arena-21"), net("arena-21"));
    let how = FlowHow::with_room(30_000);
    let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), &how);
    let cfg = PvConfig::default();
    // (it has 2 ms for them, which a busy machine may give to someone else: one time in ten is enough)
    for _ in 0..10 {
        f.plant(0, &e.new_match(5), &cfg).unwrap();
        // searches alike, until the store has no room for another one
        let mut had = 1;
        loop {
            f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(100)), 2, None).unwrap();
            let has = f.told().1;
            if has + has.saturating_sub(had) > how.max_nodes as usize {
                break;
            }
            had = has;
        }
        let before = f.moved.0;
        let ours = f.root()[1].iter().max_by_key(|a| a.1).unwrap().0;
        let lines = f.ponder(1, &ours, u32::MAX, Some(Instant::now()), 2).unwrap().unwrap();
        assert_eq!(f.moved.0, before + 1);
        if lines > 0 {
            return;
        }
    }
    panic!("ten waits without a line");
}

#[test]
fn of_many_lines_every_one_comes_back() {
    // (where many have been a few go down as one: each of them has a result all the same, and counts once)
    let (e, net) = (Engine::shipped("arena-21"), net("arena-21"));
    let cfg = PvConfig::default();
    for (seed, tick, together, heavy, early) in [(3, 0, 1, 128, false), (8, 60, 4, 16, false), (3, 0, 16, 2, false), (8, 60, 21, 1, false), (3, 0, 1, 128, true), (8, 60, 8, 32, true)] {
        let how = FlowHow { most: 1024, together, heavy, ..FlowHow::with_room(200_000) };
        let mut s = e.new_match(seed);
        for _ in 0..tick {
            e.step(&mut s, &[RawTurn::IDLE; 2]);
        }
        let mut chip = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 256, 20);
        chip.early = early;
        let mut f = Flow::new(chip, &how);
        f.plant(0, &s, &cfg).unwrap();
        assert_eq!(f.run(30_000, None, 2, None), Ok(30_000));
        assert_eq!(f.run(30_000, None, 2, None), Ok(30_000));
        let ours = f.root()[0].iter().max_by_key(|a| a.1).unwrap().0;
        for first in [0, 1] {
            let turn = if first == 0 { ours } else { f.root()[1].iter().max_by_key(|a| a.1).unwrap().0 };
            assert_eq!(f.ponder(first, &turn, 10_000, None, 2), Ok(Some(10_000)), "fighter {first}");
        }
        let (told, nodes, waiting) = f.told();
        let at = f.root_at();
        assert_eq!(waiting, 0);
        let tree = f.chip.tree();
        assert_eq!(tree.0[at].n, 80_000, "{told:?}");
        adds_up(&tree.0[..nodes], tree.2, at).unwrap();
    }
}

/// A machine that takes the core away while the store is moved together, `long` at a time, as often as `times` says.
struct Stalls<'a> {
    chip: Slow<'a>,
    times: u32,
    long: Duration,
}
impl Chip for Stalls<'_> {
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        if self.times > 0 {
            self.times -= 1;
            std::thread::sleep(self.long);
        }
        self.chip.lists_from(at)
    }
    fn turn_to(&mut self, map: usize) {
        self.chip.turn_to(map)
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        self.chip.tree()
    }
    fn tables(&mut self) -> &mut Tables {
        self.chip.tables()
    }
    fn aims(&mut self) -> &mut GAims {
        self.chip.aims()
    }
    fn batch(&self) -> usize {
        self.chip.batch()
    }
    fn clear(&mut self) {
        self.chip.clear()
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        self.chip.asks(slot)
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.chip.start(slot, n)
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        self.chip.done(slot, wait)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        self.chip.answers(slot)
    }
    fn back(&mut self) -> bool {
        self.chip.back()
    }
}

#[test]
fn a_slow_clearing_costs_its_own_move_and_none_after_it() {
    // moves by time without a wait between them, so that each begins with a store that the one before it left full
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let line = recorded(&e, &net, cfg, 30);
    let think = Duration::from_millis(100);
    let how = FlowHow::with_room(5_000);
    let mut f = Flow::new(Stalls { chip: Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), times: 0, long: 3 * think }, &how);
    let mut early = 0;
    for (t, (s, _)) in line.iter().enumerate() {
        let begun = Instant::now();
        if t > 0 && f.advance_to(&e, &line[t - 1].0, s, &cfg) {
            f.aim(s, &cfg);
        } else {
            f.plant(0, s, &cfg).unwrap();
        }
        // (one is held up, later two in a row: with those the time that it takes as a rule is still the usual one)
        f.chip.times += [0, 1, 2][(t == 5) as usize + 2 * (t == 15) as usize];
        let lines = f.run(u32::MAX, Some(begun + think), 2, Some(&Lead { e: &e, cfg: &cfg, root: s, net: Some(&net) })).unwrap();
        let took = begun.elapsed();
        println!("{t}: {lines} lines in {:.0} ms, the store moved together {} times", took.as_secs_f64() * 1e3, f.moved.0);
        // (before its last quarter; the first move of all still goes by a guess of how long it takes)
        early += (t > 0 && (lines == 0 || took < think * 7 / 10)) as u32;
    }
    assert_eq!(f.chip.times, 0, "the store was never full");
    // (the machine may hold up the test itself: a busy one now and then; were it as before, all after the first long one would)
    println!("{early} moves ended early");
    assert!(early <= if alone() { 2 } else { 10 }, "{early} moves ended early");
}

#[test]
fn a_clearing_that_is_given_up_changes_nothing() {
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let line = recorded(&e, &net, cfg, 10);
    let how = FlowHow::with_room(6_000);
    let new = || Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), &how);
    let mut two = [new(), new()];
    let mut moved = 0;
    // lines by number: with the second, every clearing is given up twice before it is done, move after move
    for (t, (s, pair)) in line.iter().enumerate() {
        let found = [0, 1].map(|i| {
            let f = &mut two[i];
            if t > 0 && f.advance_to(&e, &line[t - 1].0, s, &cfg) {
                f.aim(s, &cfg);
            } else {
                f.plant(0, s, &cfg).unwrap();
            }
            let mut lines = 0;
            for _ in 0..12 {
                f.cut = 2 * i as u32;
                lines += f.run(500, None, 2, Some(&Lead { e: &e, cfg: &cfg, root: s, net: Some(&net) })).unwrap();
            }
            assert_eq!(lines, 6_000);
            f.cut = 0;
            f.ponder(0, &pair[0], 500, None, 2).unwrap();
            (f.root().map(|l| counts(&l)), f.told().1, f.moved.0)
        });
        assert_eq!(found[0], found[1], "move {t}");
        moved += found[0].2;
    }
    assert!(moved > 10, "the store was moved together {moved} times");
    // by time, and none is ever done: a first search has the time to fill the store on a busy machine too, those after it have
    // no line, and the tree adds up; once they are done again the searches go on (a busy machine may hold up some of them)
    let f = &mut two[1];
    let s = &line.last().unwrap().0;
    let mut went_on = 0;
    for t in 0..15 {
        f.cut = if t < 5 { u32::MAX } else { 0 };
        let begun = Instant::now();
        let time = Duration::from_millis(if t == 0 { 2_000 } else { 60 });
        let lines = f.run(u32::MAX, Some(begun + time), 2, Some(&Lead { e: &e, cfg: &cfg, root: s, net: Some(&net) })).unwrap();
        println!("{t}: {lines} lines in {:.0} ms", begun.elapsed().as_secs_f64() * 1e3);
        // (what was late at the end still comes in)
        f.run(0, None, 2, None).unwrap();
        let ((_, nodes, waiting), at) = (f.told(), f.root_at());
        assert_eq!(waiting, 0);
        assert!(!(1..5).contains(&t) || lines == 0, "{lines} lines in a full store");
        went_on += (t >= 5 && lines > 0) as u32;
        let tree = f.chip.tree();
        adds_up(&tree.0[..nodes], tree.2, at).unwrap();
    }
    assert!(went_on >= if alone() { 10 } else { 3 }, "{went_on} of 10 searches went on");
}

/// Lines for given pairs of the root's turns (`mixturn`): one line at a time they are the live search's, and with many at once every pair gets as many as it
/// is to have, hardly one more, and the tree's counts still fit each other.
#[test]
fn pairs_of_turns_get_their_lines() {
    use victris_engine::mixturn::{How, Table};
    let one = FlowHow { most: 1, kids: 0, walkers: 1, ..FlowHow::with_room(30_000) };
    let many = FlowHow { most: 256, ..FlowHow::with_room(30_000) };
    let how = How { floor: 60, gain: 0.0, ..How::default() };
    let (mut tables, mut alike, mut drawn) = (0, 0, 0);
    for (map, seed) in [("columns-21", 1), ("pillars-21", 2), ("arena-21", 3)] {
        let (e, net) = (Engine::shipped(map), net(map));
        let cfg = PvConfig { lead_at: 256, reach: true, whole: true, dodge: true, corner: [3; 2], ..PvConfig::default() };
        let (mut rng, mut s) = (Rng::new(seed), e.new_match(seed as i64));
        // (the last as the Neural Engine does it: a batch's values come before its lists of turns)
        let mut by = [(one, false), (many, false), (many, true)].map(|(how, early)| {
            let mut slow = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 3);
            slow.early = early;
            (how, Flow::new(slow, &how))
        });
        while s.tick < 90 && s.result.is_none() {
            let mut live = Search::new(&e, &net, cfg);
            live.iterate(&s, 600);
            let lists = live.root();
            let me = (s.tick % 2) as usize;
            if let Some(t) = Table::of(&e, &s, &lists, me, &how, &|i, j| live.pair(i, j)).filter(|_| s.tick % 6 < 2) {
                tables += 1;
                let asked = t.pairs();
                let need: u32 = asked.iter().map(|p| how.floor.saturating_sub(live.pair(p.0, p.1).1)).sum();
                assert_eq!(live.fill_pairs(&s, &asked, how.floor, u32::MAX, None), need, "{map} tick {}", s.tick);
                assert!(asked.iter().all(|p| live.pair(p.0, p.1).1 >= how.floor));
                live.adds_up().unwrap();
                drawn += (t.solve(&how, &|i, j| live.pair(i, j)).unwrap().shares.len() > 1) as u32;
                for (how_flow, f) in by.iter_mut() {
                    f.plant(0, &s, &cfg).unwrap();
                    f.run(600, None, 1, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: Some(&net) })).unwrap();
                    // (its lists stand by the shares of the turns, so the same turns have other places)
                    let root = f.root();
                    let place = |x: usize, i: usize| root[x].iter().position(|a| a.0 == lists[x][i].0);
                    let Some(pairs) = asked.iter().map(|p| Some((place(0, p.0)?, place(1, p.1)?))).collect::<Option<Vec<_>>>() else { continue };
                    let was: Vec<u32> = pairs.iter().map(|p| f.pair(p.0, p.1).1).collect();
                    let ran = f.fill_pairs(&pairs, how.floor, u32::MAX, None, 2).unwrap();
                    let now: Vec<u32> = pairs.iter().map(|p| f.pair(p.0, p.1).1).collect();
                    assert!(now.iter().all(|n| *n >= how.floor), "{map} tick {}: {was:?} {now:?}", s.tick);
                    let gave: u32 = was.iter().zip(&now).map(|(a, b)| b - a).sum();
                    assert!(gave >= ran && gave <= ran + pairs.len() as u32, "{map} tick {}: {ran} lines, {gave} came to the pairs", s.tick);
                    // (a line is counted at the position after the pair one step later, so those on their way together may take the same pair)
                    assert!(was.iter().zip(&now).all(|(a, b)| *b <= (*a).max(how.floor + how_flow.walkers - 1)), "{map} tick {}: more lines than asked for: {was:?} {now:?}", s.tick);
                    let (counted, nodes, waiting) = f.told();
                    assert!(waiting == 0 && counted.bad == 0);
                    let at = f.root_at();
                    let tree = f.chip.tree();
                    adds_up(&tree.0[..nodes], tree.2, at).unwrap();
                    if how_flow.most == 1 && [0, 1].iter().all(|x| counts(&root[*x]) == counts(&lists[*x])) {
                        alike += pairs.iter().zip(&asked).all(|(p, q)| {
                            let (a, b) = (f.pair(p.0, p.1), live.pair(q.0, q.1));
                            a.1 == b.1 && (a.0 - b.0).abs() < 1e-3
                        }) as u32;
                    }
                    // lines after it are free to begin with any turn again
                    assert_eq!(f.run(50, None, 1, None).unwrap(), 50);
                }
            }
            let r = live.root();
            e.step(&mut s, &[0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng)));
        }
    }
    println!("{tables} tables, {alike} filled as the live search fills them, {drawn} with a turn to draw");
    assert!(tables >= 20 && alike * 2 > tables && drawn > 3);
}
