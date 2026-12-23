//! Batches that threads on the processor's cores make for a network somewhere else (`cores`): against the same work done one position
//! after another, in whole searches, and where the network stays silent or fails. Here the network is on the threads' own cores.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::cores::{Cores, Nets};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, Lost, Slow, SLOTS};
use victris_gpusearch::tree::{adds_up, GAct, NONE};
use victris_gpusearch::Tables;

const MAPS: [&str; 3] = ["arena-21", "columns-21", "pillars-21"];

fn net(map: &str) -> PvNet {
    PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened()
}
fn tables(e: &Engine) -> Tables {
    Tables::new(e, true).unwrap()
}
/// A batch all the way through; what the chip says of each position: value, how the game stands, both lists with their shares, the position.
fn answered(c: &mut dyn Chip, slot: usize, asks: &[GAsk]) -> Vec<(f32, u32, [Vec<(u32, f32)>; 2], victris_gpusearch::GPos)> {
    c.asks(slot)[..asks.len()].copy_from_slice(asks);
    c.start(slot, asks.len());
    if c.early() {
        while !c.valued(slot, 0.01).unwrap() {}
    }
    while !c.done(slot, 0.01).unwrap() {}
    let got = c.answers(slot).1[..asks.len()].to_vec();
    let (_, pos, acts, _) = c.tree();
    got.iter().zip(asks).map(|(g, a)| (g.v, g.result, [0, 1].map(|x| acts[g.acts[x] as usize..][..g.len[x] as usize].iter().map(|t: &GAct| (t.code, t.prior)).collect()), pos[a.id as usize])).collect()
}

/// Positions, how the game stands, turns: the same. Values and shares: as near as half floats go.
#[test]
fn many_threads_say_what_one_says() {
    let how = FlowHow { known: 1 << 18, ..FlowHow::with_room(20_000) };
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let all = || nets.iter().zip(&engines).map(|(n, e)| (n, tables(e))).collect::<Vec<_>>();
    let (mut one, mut many) = (Slow::new(all(), &how, 256, 0), Cores::new(all(), &how, 256, Box::new(Nets::new(&nets, 256)), 4, 0).unwrap());
    let mut seen = 0;
    for m in [0, 1, 2, 1] {
        let chips: [&mut dyn Chip; 2] = [&mut one, &mut many];
        // (both have the same asked of them: turns of nearly the same share may stand in another order in a list)
        let mut batches: Vec<Vec<GAsk>> = Vec::new();
        let said = chips.map(|c| {
            c.turn_to(m);
            let mut at = c.tables().pack(&engines[m].new_match(3)).unwrap();
            // (as after some 60 ticks, side by side: shots and blasts in the air come from the turns below)
            (at.f[0].px, at.f[0].py, at.f[1].px, at.f[1].py) = (at.f[0].px, at.f[0].py, at.f[0].px + 1, at.f[0].py);
            c.tree().1[0] = at;
            c.clear();
            // the root, 256 after it, and 256 after some of these, one place after another
            let mut out = answered(c, 0, &[GAsk { id: 0, from: NONE, code: [0; 2] }]);
            let mut from = 0..1usize;
            for slot in 1..SLOTS {
                let first = out.len();
                let asks: Vec<GAsk> = if batches.len() == SLOTS - 1 { batches[slot - 1].clone() } else { (0..256 - slot * 7).map(|k| {
                    let p = from.start + k * 5 % from.len();
                    let turn = |x: usize| { let l = &out[p].2[x]; l[(k * 31 + x * 17) % l.len()].0 };
                    GAsk { id: (first + k) as u32, from: p as u32, code: [turn(0), turn(1)] }
                }).collect() };
                if batches.len() < slot { batches.push(asks.clone()); }
                let next = answered(c, slot, &asks);
                from = first..first + next.iter().take_while(|a| a.1 == 0 && !a.2[0].is_empty() && !a.2[1].is_empty()).count().max(1);
                out.extend(next);
            }
            out
        });
        assert_eq!(said[0].len(), said[1].len());
        for (a, b) in said[0].iter().zip(&said[1]) {
            assert_eq!((a.1, a.3), (b.1, b.3));
            assert!((a.0 - b.0).abs() < 4e-3, "{} and {}", a.0, b.0);
            for x in 0..2 {
                assert_eq!(a.2[x].len(), b.2[x].len());
                let mut both = [a.2[x].clone(), b.2[x].clone()];
                both.iter_mut().for_each(|l| l.sort_by_key(|t| t.0));
                for (t, u) in both[0].iter().zip(&both[1]) { assert!(t.0 == u.0 && (t.1 - u.1).abs() < 4e-3, "{t:?} and {u:?}"); }
            }
            seen += 1;
        }
        // the second time on one map every board is known, and nothing that is said of it has changed (above)
        let spared = many.spared();
        println!("{}: {:.0}% of the boards were known", MAPS[m], 100.0 * spared);
        assert!(if seen > 2500 { spared > 0.97 } else { spared < 0.9 }, "{spared}");
    }
    // forgotten boards are read anew
    many.look_up(false);
    many.turn_to(1);
    many.clear();
    answered(&mut many, 0, &[GAsk { id: 0, from: NONE, code: [0; 2] }]);
    assert_eq!(many.spared(), 0.0);
}

/// Whole searches: every line is counted once, the tree holds together, and the lines go where they go when one works alone. Several maps in one store.
#[test]
fn whole_searches() {
    let how = FlowHow { most: 256, known: 1 << 16, ..FlowHow::with_room(120_000) };
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let cfg = PvConfig::default();
    let mut nets_there = Nets::new(&nets, 128);
    nets_there.at_once = 128;
    let chip = Cores::new(nets.iter().zip(&engines).map(|(n, e)| (n, tables(e))).collect(), &how, 128, Box::new(nets_there), 3, 0).unwrap();
    let mut f = Flow::new(chip, &how);
    // (lines one by one, and up to eight that go down as one)
    for (m, together) in [(0, 1), (1, 1), (2, 8), (1, 8)] {
        f.together(together, 128);
        let s = engines[m].new_match(7);
        let mut alone = Flow::new(Slow::new(vec![(&nets[m], tables(&engines[m]))], &how, 128, 2), &how);
        alone.plant(0, &s, &cfg).unwrap();
        alone.run(30_000, None, 2, None).unwrap();
        f.plant(m, &s, &cfg).unwrap();
        assert_eq!(f.run(30_000, None, 3, None), Ok(30_000));
        let (told, n, waiting) = f.told();
        assert!(told.bad == 0 && waiting == 0 && f.visits() == 30_000);
        let at = f.root_at();
        let (nodes, _, acts, _) = f.chip.tree();
        adds_up(&nodes[..n], acts, at).unwrap();
        let worth = |l: &[(RawTurn, u32, f32)]| l.iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / l.iter().map(|t| t.1 as f64).sum::<f64>();
        let (a, b) = (alone.root(), f.root());
        println!("{}, {together} as one: worth {:.4} and {:.4}, {n} positions", MAPS[m], worth(&a[0]), worth(&b[0]));
        assert!((worth(&a[0]) - worth(&b[0])).abs() < 0.03);
        // and it goes on after a turn
        let best = b.map(|l| l.iter().max_by_key(|t| t.1).unwrap().0);
        let (old, mut s) = (s, s);
        engines[m].step(&mut s, &best);
        assert!(f.advance_to(&engines[m], &old, &s, &cfg));
        assert_eq!(f.run(5_000, None, 3, None), Ok(5_000));
    }
}

/// A network that is silent, or fails, ends the search with a word and nothing else; it goes on as before once it is back.
#[test]
fn it_comes_back_after_a_silence_and_after_a_failure() {
    static SILENT: AtomicBool = AtomicBool::new(false);
    static FAILS: AtomicBool = AtomicBool::new(false);
    let how = FlowHow { most: 128, known: 1 << 12, ..FlowHow::with_room(40_000) };
    let (net, e, cfg) = (net("columns-21"), Engine::shipped("columns-21"), PvConfig::default());
    let mut nets = Nets::new([&net], 64);
    nets.fails = Some(&FAILS);
    let mut f = Flow::new(Cores::new(vec![(&net, tables(&e))], &how, 64, Box::new(nets), 3, 0).unwrap().silent_while(&SILENT), &how);
    let s = e.new_match(5);
    for flag in [&SILENT, &FAILS, &SILENT, &FAILS] {
        f.plant(0, &s, &cfg).unwrap();
        assert_eq!(f.run(3_000, None, 3, None), Ok(3_000));
        flag.store(true, Relaxed);
        assert_eq!(f.run(20_000, None, 3, None), Err(Lost));
        assert!(f.lost() && f.visits() >= 3_000 && f.root()[0].len() > 1);
        flag.store(false, Relaxed);
        assert!(f.recover());
    }
    f.plant(0, &s, &cfg).unwrap();
    assert_eq!(f.run(3_000, None, 3, None), Ok(3_000));
}

/// A root whose numbers cannot be true ends the search as a silence does, before a turn is chosen by it.
#[test]
fn a_tree_that_cannot_be_true_is_given_up() {
    let how = FlowHow { most: 128, ..FlowHow::with_room(40_000) };
    let (net, e, cfg) = (net("pillars-21"), Engine::shipped("pillars-21"), PvConfig::default());
    let mut f = Flow::new(Cores::new(vec![(&net, tables(&e))], &how, 64, Box::new(Nets::new([&net], 64)), 2, 0).unwrap(), &how);
    let s = e.new_match(5);
    for spoil in 0..4 {
        f.plant(0, &s, &cfg).unwrap();
        assert_eq!(f.run(3_000, None, 3, None), Ok(3_000));
        let best = f.root().map(|l| l.iter().max_by_key(|t| t.1).unwrap().0);
        let mut next = s;
        e.step(&mut next, &best);
        let at = f.root_at();
        let (nodes, _, acts, _) = f.chip.tree();
        match spoil {
            0 => nodes[at].w = f32::NAN,
            1 => acts[nodes[at].acts[1] as usize].prior = f32::NAN,
            2 => nodes[at].acts[0] = 986_124_728,
            _ => nodes[at].v = f32::INFINITY,
        }
        if spoil == 1 { assert_eq!(f.run(1_000, None, 3, None), Err(Lost)); } else { assert!(!f.advance_to(&e, &s, &next, &cfg)); }
        assert!(f.lost() && !f.sound());
        assert!(f.recover());
    }
    f.plant(0, &s, &cfg).unwrap();
    assert_eq!(f.run(3_000, None, 3, None), Ok(3_000));
    assert!(f.sound());
}
