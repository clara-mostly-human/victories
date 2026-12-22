//! The search in waves on this processor.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::Engine;
use victris_gpusearch::share::{Part, Share};
use victris_gpusearch::wave::{Slow, WaveHow, Waves};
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
fn the_tree_holds_together_through_a_game() { game(None, false) }
/// The same with most boards on a Neural Engine whose answers come three waves later.
#[test]
fn it_holds_together_with_a_neural_engine() { game(Some((1, 3)), false) }
/// The same while the router changes its part of the chip in the middle of its moves.
#[test]
fn it_holds_together_while_its_part_changes() { game(Some((2, 3)), true) }
fn game(engine: Option<(usize, u32)>, shared: bool) {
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
        let r = std::panic::catch_unwind(|| games(engine, share));
        over.store(true, Relaxed);
        r.unwrap();
    });
}
fn games(engine: Option<(usize, u32)>, share: &'static Share) {
    for map in ["arena-21", "columns-21", "pillars-21"] {
        let (e, n) = (Engine::shipped(map), net(map));
        let how = WaveHow { width: 512, nodes: 120_000, grown: 60_000, acts: 700_000, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(1) };
        let mut slow = Slow::new(vec![(&n, Tables::new(&e, false).unwrap())], &how);
        slow.engine = engine;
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
