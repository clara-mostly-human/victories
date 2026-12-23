//! The search in waves on this processor.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::Engine;
use victris_gpusearch::flow::Lost;
use victris_gpusearch::share::{Part, Share};
use victris_gpusearch::wave::{Sea, Slow, WaveHow, Waves, WIDEST};
use victris_gpusearch::Tables;

/// A position some way into a game.
fn start(e: &Engine, net: &PvNet, seed: u64) -> State {
    let mut rng = Rng::new(seed);
    loop {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(200) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(e, net, PvConfig::default());
            q.iterate(&s, 24);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { return s; }
    }
}
fn net(map: &str) -> PvNet { PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened() }

#[test]
fn the_tree_holds_together_through_a_game() { game(None, false, 1) }
/// The same with most boards on a Neural Engine whose answers come three waves later.
#[test]
fn it_holds_together_with_a_neural_engine() { game(Some((1, 3)), false, 1) }
/// The same with some waves in a hand-over: each begins while the one before is put into the tree, and all of them send boards away.
#[test]
fn it_holds_together_with_several_waves_in_a_hand_over() { game(Some((3, 2)), false, 3) }
/// The same while the router changes its part of the chip in the middle of its moves.
#[test]
fn it_holds_together_while_its_part_changes() { game(Some((2, 3)), true, 2) }
fn game(engine: Option<(usize, u32)>, shared: bool, several: u32) {
    let share: &'static Share = Box::leak(Box::new(Share::whole()));
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        if shared {
            s.spawn(|| for k in (0..).take_while(|_| !over.load(Relaxed)) {
                let wave = [1.0, 0.3, 0.7, 0.0][k % 4];
                share.set(Part { gpu: 0.5, wave, out: 1 + (k % 3 == 0) as u8, ane: (k * 3 % 9) as u8, cores: 1 });
                std::thread::sleep(std::time::Duration::from_micros(700));
            });
        }
        let r = std::panic::catch_unwind(|| games(engine, share, several));
        over.store(true, Relaxed);
        r.unwrap();
    });
}
fn games(engine: Option<(usize, u32)>, share: &'static Share, several: u32) {
    for map in ["arena-21", "columns-21", "pillars-21"] {
        let (e, n) = (Engine::shipped(map), net(map));
        let how = WaveHow { width: 512, nodes: 120_000, grown: 60_000, acts: 700_000, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(1) };
        let mut slow = Slow::new(vec![(&n, Tables::new(&e, false).unwrap())], &how);
        (slow.engine, slow.several) = (engine, several);
        slow.mixed = [5, 1];
        let mut w = Waves::new(slow, &how);
        w.share = share;
        let mut rng = Rng::new(5);
        let cfg = PvConfig::default();
        let mut s = start(&e, &n, 11);
        w.plant(0, &s, &cfg).unwrap();
        for t in 0..12 {
            let l = w.run(9_000, None, 2, None).unwrap();
            assert!(l == 9_000, "{map} {t}: {l} lines");
            assert!(w.quiet());
            w.adds_up().unwrap();
            let r = w.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let was = w.visits();
            let after = w.ponder(0, &pair[0], 4_000, None, 2).unwrap();
            assert_eq!(after, Some(4_000));
            assert!(w.quiet());
            w.adds_up().unwrap();
            assert_eq!(w.visits(), was + 4_000);
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            if !w.advance_to(&e, &old, &s, &cfg) { w.plant(0, &s, &cfg).unwrap(); }
            w.adds_up().unwrap();
        }
        let t = w.told();
        println!("{map}: moved {} times, {} waves, {} positions, {} with lists, deepest {}, {} lines ended where a board was away, {} found no room; {} of {} boards with the Neural Engine", w.moved.0, t.waves, t.nodes, t.grown, t.deep, t.stopped, t.capped, t.gone, t.rows);
        assert!(w.moved.0 > 0 && t.bad == 0);
    }
}

/// A wave may begin with more lines than there is room for in the end: some are left out, and the tree still adds up.
#[test]
fn it_holds_together_with_the_widest_waves() {
    for (map, seed) in [("columns-21", 3), ("arena-21", 4)] {
        let (e, n) = (Engine::shipped(map), net(map));
        // (with `cap` and `grow` this large next to none are left out before they are too many)
        for (cap, grow) in [(1.0, 1.0), (64.0, 64.0)] {
            let how = WaveHow { width: WIDEST as u32, first: WIDEST as u32, cap, grow, ring: 1 << 18, ..WaveHow::with_room(300_000) };
            let mut slow = Slow::new(vec![(&n, Tables::new(&e, false).unwrap())], &how);
            slow.mixed = [5, 1];
            let mut w = Waves::new(slow, &how);
            w.plant(0, &start(&e, &n, seed), &PvConfig::default()).unwrap();
            for _ in 0..3 {
                assert_eq!(w.run(20_000, None, 1, None).unwrap(), 20_000);
                w.adds_up().unwrap();
            }
            assert!(w.told().bad == 0);
        }
    }
}

/// Nothing hangs on the order in which a step's items are done, but for the last bit of a sum of floats: that grows into another
/// tree after some thousand lines. So the first waves are the ones to compare, also when the GPU's tree is held against this one.
/// With two waves at once the one finds what the other has brought back by then, so there it holds together and has the same values.
#[test]
fn any_order_makes_the_same_tree() {
    for both in [false, true] { orders(both); }
}
fn orders(both: bool) {
    let (e, n) = (Engine::shipped("columns-21"), net("columns-21"));
    let how = WaveHow { both, width: 1024, ring: 1 << 18, ..WaveHow::with_room(200_000) };
    let s = start(&e, &n, 3);
    let trees = [[0, 1], [1, 1], [77, 1], [0, 8], [9, 8]].map(|mixed| {
        let mut slow = Slow::new(vec![(&n, Tables::new(&e, false).unwrap())], &how);
        slow.mixed = mixed;
        let mut w = Waves::new(slow, &how);
        w.plant(0, &s, &PvConfig::default()).unwrap();
        [100, 200, 700, 4000].map(|lines| {
            w.run(lines, None, 1, None).unwrap();
            w.adds_up().unwrap();
            w.by_path()
        })
    });
    for t in &trees[1..] {
        for (a, b) in t.iter().zip(&trees[0]) {
            if both {
                let (mut same, mut other) = (0, 0);
                for (k, v) in a { if let Some(o) = b.get(k) { if (o.2 - v.2).abs() > 1e-6 { other += 1 } else { same += 1 } } }
                assert!(other == 0 && same * 3 > a.len(), "{same} of {} positions in both trees, {other} with another value", a.len());
                continue;
            }
            assert_eq!(a.len(), b.len());
            let other = a.iter().filter(|(k, v)| b.get(k).is_none_or(|o| o.0 != v.0 || (o.2 - v.2).abs() > 1e-6)).count();
            assert_eq!(other, 0, "of {} positions", a.len());
        }
    }
}

/// A few lines that come to a position go to the turns that are next by the rule, for each fighter, and none to a turn far behind
/// them. (The search for the level at which they are shared out once stopped a line early, and the last line went to any turn: in a
/// group of five a fifth of the lines, at every step down the tree, and dangers were seen late.)
#[test]
fn small_groups_go_to_the_best_turns() {
    let (mut groups, mut stray, mut crowds) = (0, Vec::new(), Vec::new());
    for map in ["columns-21", "pillars-21"] {
        let (e, n) = (Engine::shipped(map), net(map));
        let how = WaveHow { width: 1024, first: 1024, ring: 1 << 18, ..WaveHow::with_room(60_000) };
        for seed in 0..4 {
            let mut w = Waves::new(Slow::new(vec![(&n, Tables::new(&e, false).unwrap())], &how), &how);
            w.plant(0, &start(&e, &n, seed), &PvConfig::default()).unwrap();
            w.set_width(16);
            w.run(1_500, None, 1, None).unwrap();
            for k in 0..100 {
                let q = [5, 6, 8, 11, 16, 24, 40, 64][k % 8];
                w.set_width(q);
                let (value, visits, before, waves) = (w.sea.nodes()[w.at_root() as usize].v, w.visits(), w.root(), w.told().waves);
                w.run(q, None, 1, None).unwrap();
                if w.told().waves > waves + 1 { continue; } // (some found no room further down, and others came after them)
                let after = w.root();
                let priors = w.priors();
                let c = how.c * (visits as f32 + 0.5 * q as f32).sqrt();
                for x in 0..2 {
                    let un = if x == 0 { value } else { -value } - how.fpu;
                    // what the turn's line number `more` from here on is worth (each one before it counts for `sink` less than the average)
                    let worth = |i: usize, more: u32| {
                        let (_, had, mean) = before[x][i];
                        (if had > 0 { mean } else { un }) + (c * priors[x][i] - how.sink * (more - 1) as f32) / (had + more) as f32
                    };
                    // (and none gets more than it has room for)
                    let most = |i: usize| ((1.0 + how.bold * how.cap * before[x][i].1 as f32) as u32).max(how.soon);
                    let mut all: Vec<f32> = (0..before[x].len()).flat_map(|i| (1..=q).map(move |m| (i, m))).map(|(i, m)| worth(i, m)).collect();
                    all.sort_by(|a, b| b.total_cmp(a));
                    let (last, top) = (all[(q as usize).min(all.len()) - 1], all[0]);
                    let slack = 2e-5 + 2e-3 * (top - last).abs();
                    // (one fighter's turns have exactly their lines, the other's are met by them in proportion: with luck, one more or less)
                    for i in 0..before[x].len() {
                        let got = after[x][i].1 - before[x][i].1;
                        // (seldom two)
                        if got > most(i) + 2 { crowds.push((map, seed, q, x, i, got, most(i))); }
                        if got > 0 && worth(i, 1) < last - slack { stray.push((map, seed, q, x, i, got, worth(i, 1), last, top)); }
                    }
                    groups += 1;
                }
            }
        }
    }
    assert!(groups > 200, "{groups} groups");
    assert!(crowds.is_empty(), "{} of {groups} groups: {:?}", crowds.len(), &crowds[..crowds.len().min(4)]);
    assert!(stray.is_empty(), "{} of {groups} groups: {:?}", stray.len(), &stray[..stray.len().min(4)]);
}

/// A root whose numbers cannot be true (a chip that writes too late, a network gone wrong) ends the search as a silence does, before a turn is chosen by it.
#[test]
fn a_tree_that_cannot_be_true_is_given_up() {
    let (e, net, cfg) = (Engine::shipped("columns-21"), net("columns-21"), PvConfig::default());
    let how = WaveHow { width: 256, ..WaveHow::with_room(60_000) };
    let mut w = Waves::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how), &how);
    let s = start(&e, &net, 3);
    for spoil in 0..4 {
        w.plant(0, &s, &cfg).unwrap();
        w.run(3_000, None, 2, None).unwrap();
        let best = w.root().map(|l| l.iter().max_by_key(|t| t.1).unwrap().0);
        let mut next = s;
        e.step(&mut next, &best);
        let root = w.at_root() as usize;
        let k = w.sea.store();
        match spoil {
            0 => k.nodes[root].w = f32::NAN,
            1 => k.acts[k.nodes[root].at[1] as usize * victris_gpusearch::wave::ACT_STEP].w = f32::NAN,
            2 => k.nodes[root].at[0] = 986_124_728,
            _ => k.nodes[root].len |= 0xffff,
        }
        if spoil == 1 { assert_eq!(w.run(1_000, None, 2, None), Err(Lost)); } else { assert!(!w.advance_to(&e, &s, &next, &cfg)); }
        assert!(w.lost() && !w.sound());
        assert!(w.recover());
    }
    w.plant(0, &s, &cfg).unwrap();
    assert!(w.run(3_000, None, 2, None).unwrap() > 0 && w.sound());
    w.adds_up().unwrap();
}
