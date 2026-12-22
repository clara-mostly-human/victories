//! The steady flow against the live search (`pvsearch::Search`), with this processor in the GPU's
//! place: whole games with the tree kept from tick to tick, lines while waiting for the next one,
//! shots ahead of a moving target, shots past corners and at a fighter out of sight, a store that
//! runs full, one store for several maps, and a GPU that falls silent.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::State;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, Lead, Lost, Not, Slow};
use victris_gpusearch::tree::{adds_up, adds_up_joined};
use victris_gpusearch::{GPos, Tables};

fn net(map: &str) -> PvNet {
    PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened()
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
/// its store was moved together.
fn game(map: &str, seed: u64, lines: u32, cfg: PvConfig, ways: &[FlowHow]) -> Vec<(u32, f64, u32, u32)> {
    let (e, net) = (Engine::shipped(map), net(map));
    let mut rng = Rng::new(seed);
    let mut by: Vec<Flow<Slow>> = ways.iter().map(|how| Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], how, 256, 3), how)).collect();
    // (batches that wait until they are fuller go with the lines that go down together)
    by.iter_mut().zip(ways).for_each(|(f, how)| f.few = if how.together > 0 { 50 } else { 1 });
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
            let ran = f.run(lines, None, 1, Some(&Lead { e: &e, cfg: &cfg, root: &s })).unwrap();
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

fn as_the_live_search(map: &str, seeds: [u64; 2]) {
    let one = FlowHow { most: 1, kids: 0, walkers: 1, ..FlowHow::with_room(30_000) };
    let many = FlowHow { most: 256, ..FlowHow::with_room(30_000) };
    // (room for four times a tick's lines, and a quarter of them are worked out ahead for nothing)
    let ways = [one, FlowHow { kids: 1, ..one }, many, FlowHow { most: 256, ..FlowHow::with_room(1600) }, FlowHow { again: 1, ..many }, FlowHow { most: 256, again: 3, ..FlowHow::with_room(1600) },
        FlowHow { together: 16, ..many }, FlowHow { most: 256, together: 7, again: 1, ..FlowHow::with_room(1600) }];
    let mut all = vec![(0, 0.0, 0, 0); ways.len()];
    for (g, seed) in seeds.into_iter().enumerate() {
        // the settings the live bots use, and some they do not
        let cfg = PvConfig { lead_at: [256, 100][g], corner: [[2, 2], [1, 0]][g], blind: [[false, false], [true, false]][g], even_root: [0.05, 0.25][g], ..PvConfig::default() };
        for (a, t) in all.iter_mut().zip(game(map, seed, 400, cfg, &ways)) {
            *a = (a.0 + t.0, a.1 + t.1 / 2.0, a.2 + t.2, a.3 + t.3);
        }
    }
    println!("{map}, 20 ticks: {all:?}");
    // One line at a time is the live search, but where two turns score the same: which of them it takes
    // hangs on the order they stand in. From there on the kept trees differ a little.
    assert!(all[..2].iter().all(|a| a.0 >= 8 && a.1 < 0.03), "{map}: one line at a time is not the live search: {all:?}");
    assert!(all[2..].iter().all(|a| a.1 < 0.15), "{map}: many lines at once go elsewhere: {all:?}");
    assert!(all.iter().all(|a| a.2 >= 12) && all[3].3 > 5 && all[0].3 == 0, "{map}: the tree was not kept, or the small store never full: {all:?}");
}

#[test]
fn whole_games_as_the_live_search_on_arena() {
    as_the_live_search("arena-21", [100, 101]);
}
#[test]
fn whole_games_as_the_live_search_on_columns() {
    as_the_live_search("columns-21", [100, 101]);
}
#[test]
fn whole_games_as_the_live_search_on_pillars() {
    as_the_live_search("pillars-21", [100, 101]);
}

#[test]
fn one_store_serves_several_maps_and_comes_back_after_a_silence() {
    let maps = ["columns-21", "pillars-21"];
    let (nets, engines) = (maps.map(net), maps.map(Engine::shipped));
    let how = FlowHow { most: 64, ..FlowHow::with_room(10_000) };
    let cfg = PvConfig::default();
    let part = |m: usize| (&nets[m], Tables::new(&engines[m], true).unwrap());
    // each map in a store of its own
    let alone: Vec<_> = (0..2)
        .map(|m| {
            let mut f = Flow::new(Slow::new(vec![part(m)], &how, 64, 2), &how);
            f.plant(0, &engines[m].new_match(5), &cfg).unwrap();
            f.run(1000, None, 2, None).unwrap();
            f.root()
        })
        .collect();
    let silent = AtomicBool::new(false);
    let mut chip = Slow::new(vec![part(0), part(1)], &how, 64, 2);
    chip.silent = Some(&silent);
    let mut f: Flow<Box<dyn Chip>> = Flow::new(Box::new(chip), &how);
    for m in [0, 1, 1, 0] {
        let s = engines[m].new_match(5);
        f.plant(m, &s, &cfg).unwrap();
        assert_eq!(f.run(1000, None, 2, None), Ok(1000));
        assert_eq!(f.root().map(|l| counts(&l)), alone[m].each_ref().map(|l| counts(l)), "{}", maps[m]);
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
            assert!(by.elapsed() < late(35) && !f.lost());
        }
        silent.store(false, Relaxed);
        f.plant(m, &s, &cfg).unwrap();
        assert_eq!(f.run(1000, None, 2, None), Ok(1000));
        assert_eq!(f.root().map(|l| counts(&l)), alone[m].each_ref().map(|l| counts(l)), "{}", maps[m]);
    }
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
                    let at = f.root_at();
                    let (nodes, pos, acts, _) = f.chip.tree();
                    adds_up_joined(&nodes[..n], acts, at).unwrap_or_else(|why| panic!("{map} turn {turn}: {why}"));
                    // each place that only points leads to a position that goes on alike, and no position is there twice
                    let mut names = std::collections::HashMap::new();
                    for i in (0..n).filter(|&i| i != at && nodes[i].q != 0 && nodes[i].result == 0) {
                        if nodes[i].q == 3 {
                            let same = nodes[i].same as usize;
                            assert_eq!(alike(&pos[i]), alike(&pos[same]), "{map} turn {turn}: {i} is not {same}");
                        } else {
                            let other = names.insert(alike(&pos[i]), i);
                            assert!(other.is_none(), "{map} turn {turn}: {i} is there as {other:?} already");
                        }
                    }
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
/// Everything of a position that counts for what comes after it.
fn alike(p: &GPos) -> String {
    let mut p = *p;
    p.s[p.n_shot as usize..].fill(Default::default());
    p.a[p.n_area as usize..].fill(Default::default());
    for i in 0..p.respawn.len() {
        if p.avail >> i & 1 != 0 {
            p.respawn[i] = 0;
        }
    }
    for f in &mut p.f {
        if f.st == 0 {
            f.st_end = 0;
        }
        f.pad = 0;
    }
    format!("{p:?}")
}

/// How late a search may end: `alone` ms when GPUSEARCH_ALONE is set, for a machine that does nothing else (with
/// `--test-threads=1`); else what one that also builds and plays matches can hold to, still less than waiting for the
/// batches that are out would take.
fn late(alone: u64) -> Duration {
    Duration::from_millis(if std::env::var_os("GPUSEARCH_ALONE").is_some() { alone } else { 100 })
}

#[test]
fn it_ends_on_time_when_the_last_answers_are_late_and_goes_on_from_there() {
    // (room enough that no search ends because the store is full)
    static SILENT: AtomicBool = AtomicBool::new(false);
    late_answers(&SILENT, FlowHow::with_room(80_000), 1);
}
#[test]
fn it_does_so_too_with_lines_that_go_down_together_and_go_on_after_a_stop() {
    static SILENT: AtomicBool = AtomicBool::new(false);
    late_answers(&SILENT, FlowHow { together: 16, again: 2, ..FlowHow::with_room(80_000) }, 40);
}
fn late_answers(silent: &'static AtomicBool, how: FlowHow, few: u32) {
    let (e, net) = (Engine::shipped("arena-21"), net("arena-21"));
    let (cfg, ms) = (PvConfig::default(), Duration::from_millis);
    let mut chip = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2);
    chip.silent = Some(silent);
    let mut f = Flow::new(chip, &how);
    f.few = few;
    let mut s = e.new_match(5);
    f.plant(0, &s, &cfg).unwrap();
    for turn in 0..6 {
        // no answers from 20 ms before the end on
        let until = Instant::now() + ms(80);
        let (took, quiet_at) = std::thread::scope(|t| {
            let quiet = t.spawn(|| {
                std::thread::sleep(ms(60));
                silent.store(true, Relaxed);
                Instant::now()
            });
            f.run(u32::MAX, Some(until), 3, None).expect("a late answer is no lost one");
            (until.elapsed(), quiet.join().unwrap())
        });
        assert!(took < late(35), "it ended {took:?} after its time");
        assert!(!f.lost());
        // (a busy machine may wake that thread too late)
        if quiet_at < until {
            assert!(took >= ms(14) && f.told().2 > 0, "nothing was under way at the end, {took:?} after its time");
        }
        let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
        silent.store(false, Relaxed);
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
}

#[test]
fn it_ends_on_time_where_every_turn_ends_the_game() {
    // the last tick of a match: no line gets further than one turn, and each has its result at once
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    for how in [FlowHow::with_room(10_000), FlowHow { together: 16, again: 1, ..FlowHow::with_room(10_000) }] {
        let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, 2), &how);
        let cfg = PvConfig::default();
        let mut s = e.new_match(5);
        s.tick = e.rules.max_ticks - 1;
        let mut over = s;
        e.step(&mut over, &[RawTurn::IDLE; 2]);
        assert!(over.result.is_some());
        f.plant(0, &s, &cfg).unwrap();
        let (asked, time) = (Instant::now(), Duration::from_millis(100));
        assert!(f.run(u32::MAX, Some(asked + time), 2, None).unwrap() > 1000);
        let ours = f.root()[0].iter().max_by_key(|a| a.1).unwrap().0;
        assert!(f.ponder(0, &ours, u32::MAX, Some(Instant::now() + time), 2).unwrap().unwrap() > 1000);
        assert!(asked.elapsed() < 20 * time, "{:?} for two searches of {time:?}", asked.elapsed());
        let (nodes, at) = (f.told().1, f.root_at());
        let tree = f.chip.tree();
        adds_up(&tree.0[..nodes], tree.2, at).unwrap();
        // and where the game is over there is nothing to search
        f.plant(0, &over, &cfg).unwrap();
        assert_eq!(f.run(100, None, 2, None), Ok(0));
    }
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
