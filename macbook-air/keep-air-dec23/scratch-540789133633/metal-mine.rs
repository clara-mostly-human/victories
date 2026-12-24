//! The kernels on the GPU against the same functions as C++ (which `kernels.rs` holds against the
//! engine), on every fifth position of searched trees: the turns played, the values, the lists of
//! turns. Says so and passes where there is no such GPU.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lost};
use victris_gpusearch::tree::{adds_up, adds_up_joined, list, NONE};
use victris_gpusearch::{cpu, GPos, Tables, CAPIN, LISTS, OUT};

/// While it is set no answer of the GPU counts.
static SILENT: AtomicBool = AtomicBool::new(false);

#[test]
fn the_gpu_works_positions_out_as_the_processor_does() {
    check(false);
    println!("two batches side by side:");
    check(true);
}

fn check(side: bool) {
    let maps = ["arena-21", "columns-21", "pillars-21"];
    // GPUSEARCH_NETS: another folder of networks, the big ones say
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{dir}/{m}.json"))).unwrap().widened());
    let engines = maps.map(Engine::shipped);
    let how = FlowHow::with_room(40_000);
    let parts = (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect();
    let mut f = match open(parts, &how, 512, side, &SILENT) {
        Ok(chip) => Flow::new(chip, &how),
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    for m in 0..3 {
        let (e, net) = (&engines[m], &nets[m]);
        let mut check = Tables::new(e, true).unwrap();
        // (from the start of a match, and from ticks on, where its own search has led it)
        let mut s = e.new_match(5);
        let (mut looked, mut ends, mut worst) = (0, 0, [0f32; 2]);
        for turn in 0..6 {
            let cfg = PvConfig { corner: [2, 1], blind: [true, false], ..PvConfig::default() };
            f.plant(m, &s, &cfg).unwrap();
            f.least = [0.0, 1.0][turn / 2 % 2];
            f.run(12_000, None, 2 + turn % 3, None).unwrap();
            check.pack(&s).unwrap();
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
            let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
            let aims = *f.chip.aims();
            let (nodes, pos, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, 0).unwrap();
            for i in (0..n).step_by(5) {
                let d = &nodes[i];
                looked += 1;
                if d.parent != NONE {
                    let up = &nodes[d.parent as usize];
                    let codes = [list(up, acts, 0)[(d.pair >> 16) as usize].code, list(up, acts, 1)[(d.pair & 0xffff) as usize].code];
                    assert_eq!(cpu::step(&check, &[pos[d.parent as usize]], &[codes])[0], pos[i], "{} position {i}: the turns {codes:?} played", maps[m]);
                }
                assert_eq!(d.result, pos[i].result as u32);
                if d.result != 0 {
                    ends += 1;
                    continue;
                }
                let (idx, val, cnt) = cpu::encode(&check, &[pos[i]]);
                let mut out = vec![0f32; 2 * OUT];
                for v in 0..2 {
                    let k = cnt[v] as usize;
                    (x.n, x.n0, x.n1) = (k, k, k);
                    x.idx[..k].copy_from_slice(&idx[v * CAPIN..][..k]);
                    x.val[..k].copy_from_slice(&val[v * CAPIN..][..k]);
                    net.forward(&x, &mut p);
                    out[v * OUT] = p.g;
                    out[v * OUT + 1..][..CLASSES].copy_from_slice(&p.logits);
                }
                // half floats on the GPU, whole ones here
                worst[0] = worst[0].max((((out[0] - out[OUT]) * 0.5).tanh() - d.v).abs());
                if i == 0 {
                    continue; // (the root's shares are made more even)
                }
                let (codes, priors, len) = cpu::lists(&check, &[pos[i]], &aims, &out, how.even);
                for v in 0..2 {
                    let mut want: Vec<_> = (v * LISTS..v * LISTS + len[v] as usize).map(|k| (codes[k], priors[k])).collect();
                    let mut have: Vec<_> = list(d, acts, v).iter().map(|a| (a.code, a.prior)).collect();
                    assert!(have.windows(2).all(|w| w[0].1 >= w[1].1), "{} position {i}: the list is not in order", maps[m]);
                    want.sort_by_key(|t| t.0);
                    have.sort_by_key(|t| t.0);
                    assert!(want.iter().map(|t| t.0).eq(have.iter().map(|t| t.0)), "{} position {i}: other turns for fighter {v}", maps[m]);
                    worst[1] = want.iter().zip(&have).map(|(a, b)| (a.1 - b.1).abs()).fold(worst[1], f32::max);
                }
            }
            for _ in 0..12 {
                if s.result.is_none() {
                    e.step(&mut s, &best);
                }
            }
            if s.result.is_some() {
                s = e.new_match(looked as i64);
            }
        }
        println!("{}: {looked} positions as the processor has them, {ends} of them the end of a game; values off by at most {:.4}, shares by {:.4}", maps[m], worst[0], worst[1]);
        assert!(worst[0] < 0.01 && worst[1] < 0.01, "{}: values off by up to {}, shares by {}", maps[m], worst[0], worst[1]);
        // The GPU falls silent in the middle of a search, with batches out that it goes on working on:
        // the search says so, and is of use again once they have ended, with none of them in its tree.
        let (s, cfg) = (e.new_match(9), PvConfig::default());
        for _ in 0..3 {
            f.plant(m, &s, &cfg).unwrap();
            assert_eq!(f.run(3000, None, 3, None), Ok(3000));
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0 && f.visits() == 3000);
            let (nodes, _, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, 0).unwrap();
            std::thread::scope(|t| {
                t.spawn(|| {
                    std::thread::sleep(Duration::from_millis(20));
                    SILENT.store(true, Relaxed);
                });
                assert_eq!(f.run(u32::MAX, Some(Instant::now() + Duration::from_secs(2)), 3, None), Err(Lost));
            });
            assert!(f.lost() && !f.recover() && f.visits() >= 3000);
            assert!(f.plant(m, &s, &cfg).is_err());
            SILENT.store(false, Relaxed);
            let back = Instant::now();
            while !f.recover() {
                assert!(back.elapsed() < Duration::from_secs(5), "{}: its batches never ended", maps[m]);
            }
        }
        // Silent only from just before the end on, it ends on time all the same, and goes on from there.
        for _ in 0..3 {
            f.plant(m, &s, &cfg).unwrap();
            let until = Instant::now() + Duration::from_millis(100);
            let took = std::thread::scope(|t| {
                t.spawn(|| {
                    std::thread::sleep(Duration::from_millis(80));
                    SILENT.store(true, Relaxed);
                });
                f.run(u32::MAX, Some(until), 3, None).expect("a late answer is no lost one");
                until.elapsed()
            });
            // (25 ms on a machine that does nothing else: GPUSEARCH_ALONE, as in `flow.rs`)
            let most = if std::env::var_os("GPUSEARCH_ALONE").is_some() { 25 } else { 100 };
            assert!(took < Duration::from_millis(most), "{}: it ended {took:?} after its time", maps[m]);
            SILENT.store(false, Relaxed);
            assert_eq!(f.run(1000, None, 3, None), Ok(1000));
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
            let at = f.root_at();
            let (nodes, _, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, at).unwrap();
        }
    }
}

/// With `join` the GPU gives each position its name: as in `flow.rs`, a place that only points leads to a position that goes
/// on alike, and none is there twice.
#[test]
fn the_ways_to_a_position_share_it_on_the_gpu() {
    static NEVER: AtomicBool = AtomicBool::new(false);
    for (map, join) in [("arena-21", 1), ("columns-21", 1), ("pillars-21", 1), ("columns-21", 2)] {
        let (e, net) = (Engine::shipped(map), PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened());
        let how = FlowHow { join, most: 512, ..FlowHow::with_room(60_000) };
        let mut chip = match open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 1024, false, &NEVER) {
            Ok(chip) => chip,
            Err(why) => return println!("nothing to check on this machine: {why}"),
        };
        chip.patient(5.0);
        let mut f = Flow::new(chip, &how);
        let cfg = PvConfig { corner: [2, 2], ..PvConfig::default() };
        let (mut s, mut joined, mut moved, mut kept) = (e.new_match(7), 0, 0, 0);
        f.plant(0, &s, &cfg).unwrap();
        for turn in 0..16 {
            assert_eq!(f.run(20_000, None, 2, None), Ok(20_000), "{map} turn {turn}");
            let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
            (joined, moved) = (joined.max(told.joined), moved.max(f.moved.0));
            let at = f.root_at();
            let (nodes, pos, acts, _) = f.chip.tree();
            adds_up_joined(&nodes[..n], acts, at).unwrap_or_else(|why| panic!("{map} turn {turn}: {why}"));
            let mut there = std::collections::HashMap::new();
            for i in (0..n).filter(|&i| i != at && nodes[i].q != 0 && nodes[i].result == 0) {
                if nodes[i].q == 3 {
                    let same = nodes[i].same as usize;
                    assert_eq!(alike(&pos[i]), alike(&pos[same]), "{map} turn {turn}: {i} is not {same}");
                } else {
                    let other = there.insert(alike(&pos[i]), i);
                    assert!(other.is_none(), "{map} turn {turn}: {i} is there as {other:?} already");
                }
            }
            let old = s;
            e.step(&mut s, &best);
            if s.result.is_none() && f.advance_to(&e, &old, &s, &cfg) {
                f.aim(&s, &cfg);
                kept += 1;
            } else {
                if s.result.is_some() {
                    s = e.new_match(turn as i64);
                }
                f.plant(0, &s, &cfg).unwrap();
            }
        }
        println!("{map}, join {join}: up to {joined} positions there before in a tree, its store moved together up to {moved} times, {kept} of 16 trees went on");
        assert!(joined > 2000 && moved > 1 && kept > 8, "{map}: {joined} {moved} {kept}");
    }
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
