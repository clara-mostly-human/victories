//! The search in waves on the GPU of a Mac (`ocean`): its trees hold together, and they are the processor's (`wave::Slow`, which
//! `wave.rs` tests). Says so and passes where there is no such GPU.
#![cfg(target_os = "macos")]
use std::collections::HashMap;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::Engine;
use victris_gpusearch::flow::Lost;
use victris_gpusearch::ocean::Ocean;
use victris_gpusearch::wave::{Sea, Slow, Store, WAsk, WaveHow, Waves};
use victris_gpusearch::{GAims, Tables};

const MAPS: [&str; 3] = ["arena-21", "columns-21", "pillars-21"];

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
/// GPUSEARCH_NETS: another folder of networks, the big ones say
fn net(map: &str) -> PvNet {
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    PvNet::load(std::path::Path::new(&format!("{dir}/{map}.json"))).unwrap().widened()
}
fn open(nets: &[PvNet], engines: &[Engine], how: &WaveHow, exact: bool) -> Option<Ocean> {
    match Ocean::open_as(nets.iter().zip(engines).map(|(n, e)| (n, Tables::new(e, true).unwrap())).collect(), how, exact) {
        Ok(o) => Some(o),
        Err(why) => { assert!(!victris_gpusearch::gpu::there(), "{why}"); println!("nothing to check on this machine: {why}"); None }
    }
}

#[test]
fn the_tree_holds_together_through_a_game() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { width: 2048, several: 3, nodes: 300_000, grown: 150_000, acts: 1_500_000, ring: 1 << 18, known: 1 << 16, ..WaveHow::with_room(1) };
    let Some(sea) = open(&nets, &engines, &how, false) else { return };
    let mut w = Waves::new(sea, &how);
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        let mut rng = Rng::new(5);
        let cfg = PvConfig::default();
        let mut s = start(e, n, 11);
        w.plant(m, &s, &cfg).unwrap();
        w.adds_up().unwrap();
        let mut bad = 0;
        for t in 0..20 {
            let l = w.run(60_000, None, 2, None).unwrap();
            assert!(l == 60_000, "{map} {t}: {l} lines");
            assert!(w.quiet());
            w.adds_up().unwrap();
            let r = w.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let was = w.visits();
            assert_eq!(w.ponder(0, &pair[0], 20_000, None, 2).unwrap(), Some(20_000));
            assert!(w.quiet());
            w.adds_up().unwrap();
            assert_eq!(w.visits(), was + 20_000);
            bad += w.told().bad;
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            if !w.advance_to(e, &old, &s, &cfg) { w.plant(m, &s, &cfg).unwrap(); }
            w.adds_up().unwrap();
        }
        let t = w.told();
        println!("{map}: moved {} times, {} waves, {} positions, {} with lists, deepest {}, met {}, capped {}, stopped {}", w.moved.0, t.waves, t.nodes, t.grown, t.deep, t.met, t.capped, t.stopped);
        assert!(bad == 0);
    }
}

/// The GPU, and all that its network ever said.
struct Heard(Ocean, HashMap<[u32; 2], Vec<f32>>);
impl Sea for Heard {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.0.store() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn repack(&mut self) { self.0.repack() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) { self.0.go(ask, plant) }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let r = self.0.done(wait)?;
        if r { self.1.extend(self.0.said()); }
        Ok(r)
    }
    fn back(&mut self) -> bool { self.0.back() }
}

#[test]
fn it_is_the_processors_tree() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { both: false, width: 1024, ring: 1 << 18, ..WaveHow::with_room(200_000) };
    let Some(sea) = open(&nets, &engines, &how, true) else { return };
    let mut w = Waves::new(Heard(sea, HashMap::new()), &how);
    let lines = [30, 100, 200, 700, 4000];
    let mut parted = 0;
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        for seed in 0..4 {
            let s = start(e, n, seed);
            let now = w.told().now;
            w.plant(m, &s, &PvConfig::default()).unwrap();
            let gpu = lines.map(|l| { w.run(l, None, 1, None).unwrap(); w.adds_up().unwrap(); w.by_path() });
            // (all maps, because the boards' names go by the map's number too; and its inputs as the GPU lists them)
            let mut slow = Slow::new((0..3).map(|k| { let mut t = Tables::new(&engines[k], true).unwrap(); t.sums = true; (&nets[k], t) }).collect(), &how);
            slow.told = Some(w.sea.1.clone());
            let mut p = Waves::new(slow, &how);
            // (how two fighters' lines are put together goes by the number of the wave)
            p.sea.store().count.now = now;
            p.plant(m, &s, &PvConfig::default()).unwrap();
            let mut worst = 0f32;
            for (k, l) in lines.iter().enumerate() {
                // (after some thousand lines the last bits of the sums may lead one of them elsewhere, to boards the GPU never saw)
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.run(*l, None, 1, None).unwrap())).is_err() {
                    assert!(k > 3);
                    println!("{map}, start {seed}: the two part in the last {l} lines");
                    parted += 1;
                    break;
                }
                let (a, b) = (&gpu[k], p.by_path());
                let other = a.iter().filter(|(k, v)| b.get(k).is_none_or(|o| o.0 != v.0)).count();
                worst = a.iter().filter_map(|(k, v)| b.get(k).map(|o| (o.2 - v.2).abs())).fold(worst, f32::max);
                println!("{map}, start {seed}, {l} lines more: {} positions on the GPU and {} here, {other} of them not there or with other lines; values off by up to {worst:.1e}", a.len(), b.len());
                assert!(k > 3 || (a.len() == b.len() && other == 0 && worst < 1e-5));
            }
        }
    }
    assert!(parted < 6, "{parted} of 12 parted");
}

/// The GPU moves the store together as the core does.
#[test]
fn it_moves_the_store_as_the_core_does() {
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let how = WaveHow { width: 4096, nodes: 400_000, grown: 200_000, acts: 1_600_000, ring: 1 << 18, known: 1 << 16, ..WaveHow::with_room(1) };
    let Some(sea) = open(&nets, &engines, &how, false) else { return };
    let mut w = Waves::new(sea, &how);
    let cfg = PvConfig::default();
    for (m, map) in MAPS.iter().enumerate() {
        let (e, n) = (&engines[m], &nets[m]);
        let mut rng = Rng::new(9);
        let mut s = start(e, n, 21);
        w.plant(m, &s, &cfg).unwrap();
        for t in 0..6 {
            w.run(90_000, None, 2, None).unwrap();
            let r = w.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let old = s;
            e.step(&mut s, &pair);
            if s.result.is_some() || !w.advance_to(e, &old, &s, &cfg) { break; }
            // both from the same memory
            let root = w.at_root();
            let k = w.sea.store();
            let was = (*k.cfg, *k.count, k.nodes.to_vec(), k.pos.to_vec(), k.acts.to_vec(), k.kids.to_vec());
            w.sea.by_core = true;
            let there = w.gather_now();
            w.adds_up().unwrap();
            let core = (w.by_path(), all_of(&mut w), there);
            let k = w.sea.store();
            (*k.cfg, *k.count) = (was.0, was.1);
            k.nodes.copy_from_slice(&was.2);
            k.pos.copy_from_slice(&was.3);
            k.acts.copy_from_slice(&was.4);
            k.kids.copy_from_slice(&was.5);
            w.sea.by_core = false;
            w.set_root(root);
            let there = w.gather_now();
            w.adds_up().unwrap();
            let gpu = (w.by_path(), all_of(&mut w), there);
            println!("{map}, move {t}: {} of {} positions stay, root {root}", core.0.len(), was.1.nodes);
            assert!(core.0 == gpu.0 && core.1 == gpu.1 && core.2 == gpu.2, "{map}, move {t}: {} positions by the core, {} by the GPU", core.0.len(), gpu.0.len());
        }
    }
}
/// Every position's own numbers, its turns and what it is, whatever its place in the store.
fn all_of(w: &mut Waves<Ocean>) -> Vec<(u64, u64, u64, u64)> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let root = w.at_root() as usize;
    let k = w.sea.store();
    let hash = |f: &dyn Fn(&mut DefaultHasher)| { let mut h = DefaultHasher::new(); f(&mut h); h.finish() };
    let mut path = vec![0u64; k.count.nodes as usize];
    let mut all: Vec<_> = (0..k.count.nodes as usize).map(|i| {
        let d = k.nodes[i];
        if i != root { path[i] = hash(&|h| (path[d.parent as usize], d.pair).hash(h)); }
        let turns = hash(&|h| for x in 0..2 { for a in &k.acts[d.at[x] as usize * 8..][..(d.len >> (16 * x) & 0xffff) as usize] { (a.code, a.prior.to_bits(), a.n, a.w.to_bits()).hash(h); } });
        let p = &k.pos[d.grown as usize - 1];
        let bytes = unsafe { std::slice::from_raw_parts(p as *const _ as *const u8, std::mem::size_of_val(p)) };
        (path[i], hash(&|h| (d.n, d.w.to_bits(), d.v.to_bits(), d.len, d.pair, d.state, d.spare).hash(h)), turns, hash(&|h| bytes.hash(h)))
    }).collect();
    all.sort_unstable();
    all
}
