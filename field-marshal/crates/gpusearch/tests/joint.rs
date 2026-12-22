//! The search in two halves (`joint`) beside others: what the waves and the core's batches take of the GPU's time together is the part that
//! the router gave it (`share`). This processor works the positions out, and a made-up GPU says when it would have been done with them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, SLOTS};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::share::{Part, Share};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::wave::{self, Sea, Store, WAsk, WaveHow, Waves};
use victris_gpusearch::{GAims, GPos, Tables};

/// Takes what both halves hand over one after another.
struct Gpu {
    from: Instant,
    free: f64,
}
/// One half's way to it: when each of its hand-overs is done, and how long the GPU works on it; what came back since it was last asked; all.
struct Way {
    gpu: Arc<Mutex<Gpu>>,
    out: VecDeque<(f64, f64)>,
    told: (usize, f64),
    used: f64,
}
impl Way {
    fn new(gpu: &Arc<Mutex<Gpu>>) -> Way { Way { gpu: gpu.clone(), out: VecDeque::new(), told: (0, 0.0), used: 0.0 } }
    fn go(&mut self, takes: f64) {
        let mut g = self.gpu.lock().unwrap();
        g.free = g.free.max(g.from.elapsed().as_secs_f64()) + takes;
        self.out.push_back((g.free, takes));
    }
    fn done(&mut self, wait: f64) -> bool {
        let left = self.out[0].0 - self.gpu.lock().unwrap().from.elapsed().as_secs_f64();
        if left > 0.0 { std::thread::sleep(Duration::from_secs_f64(left.min(wait.max(0.0)))) }
        if left > wait { return false }
        let takes = self.out.pop_front().unwrap().1;
        self.used += takes;
        self.told = (self.told.0 + 1, self.told.1 + takes);
        true
    }
}

struct Timed<'a>(wave::Slow<'a>, Way);
impl Sea for Timed<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.0.store() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        self.0.go(ask, plant);
        self.1.go(0.001 + 0.004 * ask.width as f64 / 64.0);
    }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> { if self.1.done(wait) { self.0.done(1.0) } else { Ok(false) } }
    fn back(&mut self) -> bool { self.0.back() }
    fn spent(&mut self) -> (usize, f64) { std::mem::take(&mut self.1.told) }
}
struct Batches<'a>(flow::Slow<'a>, Way);
impl Chip for Batches<'_> {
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
        self.1.go(0.0005 + 0.00005 * n as f64);
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { if self.1.done(wait) { self.0.done(slot, 1.0) } else { Ok(false) } }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
    fn spent(&mut self) -> f64 { std::mem::take(&mut self.1.told).1 }
}

#[test]
fn both_halves_together_have_the_part_they_are_given() {
    let (map, think) = ("columns-21", Duration::from_millis(400));
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let e = Engine::shipped(map);
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let (cfg, s) = (PvConfig::default(), e.new_match(5));
    let gpu = Arc::new(Mutex::new(Gpu { from: Instant::now(), free: 0.0 }));
    let wide = WaveHow { width: 64, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(60_000) };
    let how = FlowHow { most: 64, kids: 0, ..FlowHow::with_room(60_000) };
    let share: &'static Share = Box::leak(Box::new(Share::whole()));
    let mut waves = Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu)), &wide);
    waves.share = share;
    let mut q = Joint::new(Flow::new(Batches(flow::Slow::new(tables(), &how, 32, 0), Way::new(&gpu)), &how), waves, JointHow::default());
    let mut had = Vec::new();
    for gpu in [1.0, 0.5, 0.2] {
        // (the largest part has full waves and never waits)
        share.set(if gpu == 1.0 { Part::WHOLE } else { Part { gpu, wave: 0.6, out: 1, ..Part::WHOLE } });
        let (mut on, mut used) = (0.0, [0.0; 2]);
        for _ in 0..4 {
            q.plant_by(0, &s, &cfg, None).unwrap();
            let (t, was) = (Instant::now(), [q.waves.sea.1.used, q.flow.chip.1.used]);
            let lead = flow::Lead { e: &e, cfg: &cfg, root: &s };
            q.run(u32::MAX / 2, Some(t + think), 2, &lead).unwrap();
            on += t.elapsed().as_secs_f64();
            used = [used[0] + q.waves.sea.1.used - was[0], used[1] + q.flow.chip.1.used - was[1]];
            q.waves.adds_up().unwrap();
        }
        println!("given {gpu}: the waves had {:.3} of the GPU's time, the core's batches {:.3}", used[0] / on, used[1] / on);
        had.push([used[0] / on, used[1] / on]);
    }
    assert!(had[0][0] + had[0][1] > 0.8, "alone it leaves the GPU waiting: {had:?}");
    for (had, given) in had[1..].iter().zip([0.5, 0.2]) {
        assert!(had[0] > 0.02 && had[1] > 0.02 && (had[0] + had[1] - given).abs() < 0.05, "given {given}: {had:?}");
    }
}
