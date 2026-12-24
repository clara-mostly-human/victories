//! What the one core of the steady flow costs, the chip left out: a first run works its batches out here and keeps every
//! answer; the runs after it find answers and lists in place, as if the chip had written them. All runs must give the same tree.
//!   flowwalk MAP NET.json LINES REPEATS [WALKERS] [LIMIT]
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, GGot, Kid, Slow, SLOTS};
use victris_gpusearch::waves::{GAct, GNode};
use victris_gpusearch::{GPos, Tables};

#[allow(dead_code)]
fn cpu() -> u64 {
    extern "C" { fn clock_gettime_nsec_np(id: u32) -> u64; }
    unsafe { clock_gettime_nsec_np(16) }
}
#[allow(dead_code)]
fn work() -> [u64; 4] {
    extern "C" { fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32; }
    let mut b = [0u64; 80];
    unsafe { proc_pid_rusage(std::process::id() as i32, 6, b.as_mut_ptr()); }
    [29, 30, 38, 39].map(|i| b[2 + i])
}
extern "C" { fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32; }

/// answers after as long as the M1 Max takes, with 8 walks down between two looks taken as STEP microseconds
struct Timed<'a> { s: Slow<'a>, now: f64, free: f64, ends: [f64; SLOTS], idle: f64, step: f64, sizes: (usize, usize), from: [(usize, f64); SLOTS] }
impl Chip for Timed<'_> {
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.s.tree() }
    fn tables(&mut self) -> &mut Tables { self.s.tables() }
    fn batch(&self) -> usize { self.s.batch() }
    fn clear(&mut self) { self.s.clear() }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.s.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.s.start(slot, n);
        self.free = self.free.max(self.now + 20.0) + 45.0 + 0.45 * n as f64;
        self.ends[slot] = self.free;
        self.sizes = (self.sizes.0 + 1, self.sizes.1 + n);
    }
    fn done(&mut self, slot: usize, wait: bool) -> bool {
        self.now += self.step;
        if wait && self.ends[slot] > self.now { self.idle += self.ends[slot] - self.now; self.now = self.ends[slot]; }
        self.now >= self.ends[slot]
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.s.answers(slot) }
}

fn main() {
    unsafe { pthread_set_qos_class_self_np(0x21, 0); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    let (lines, repeats): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let how = FlowHow { walkers: a.get(4).map_or(6, |k| k.parse().unwrap()), cap: a.get(5).map_or(1.0, |k| k.parse().unwrap()), max_nodes: 2 * lines + 9000, max_acts: (2 * lines + 9000) * 48, ..FlowHow::default() };
    // the positions of kit 4's flowrun
    let mut rng = Rng::new(4000);
    let mut starts: Vec<State> = Vec::new();
    while starts.len() <= repeats {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { starts.push(s); }
    }
    let s = starts[repeats];
    let step = a.get(6).map_or(3.6, |k| k.parse().unwrap());
    let mut f = Flow::new(Timed { s: Slow::new(&net, Tables::new(&e, false).unwrap(), &how, 1024, 31), now: 0.0, free: 0.0, ends: [0.0; SLOTS], idle: 0.0, step, sizes: (0, 0), from: [(0, 0.0); SLOTS] }, &how);
    f.plant(&s).unwrap();
    f.run(lines, 1e9, 2);
    let (told, n, _) = f.told();
    let (l, c) = (told.lines as f64, &f.chip);
    println!("{} start {repeats} limit {}: {} lines, {n} positions, {:.2} walks a line, {:.0}% at once; as on the M1 Max: {:.0} ms, {:.0}k lines in 450 ms, {} batches of {}, the core waits {:.0}%", a[0], how.cap, told.lines, told.walks as f64 / l, 100.0 * told.at_once as f64 / l, c.now / 1e3, l / c.now * 450.0, c.sizes.0, c.sizes.1 / c.sizes.0, 100.0 * c.idle / c.now);
}
