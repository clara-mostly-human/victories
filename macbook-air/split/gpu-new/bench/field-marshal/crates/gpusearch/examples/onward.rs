//! What stopped lines cost in the steady flow, and what it is to let them go on when answers have come: walks, turns picked
//! and batches, with answers timed roughly as on the M1 Max.   onward MAP NET LINES START AGAIN[,AGAIN..] [LIMIT]
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, Slow, Told, SLOTS};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::{GAims, GPos, Tables};

extern "C" { fn gs_flow_told(f: *const std::ffi::c_void, out: *mut Told, nodes: *mut u32, waiting: *mut u32); }
struct Timed<'a> { s: Slow<'a>, f: *const std::ffi::c_void, was: Told, now: f64, free: f64, ends: [f64; SLOTS], idle: f64, busy: f64, sizes: (usize, usize) }
impl Timed<'_> {
    /// the core's work since the last look: 55 ns a turn picked, 120 a walk begun or gone on with, 150 an answer
    fn work(&mut self) {
        let (mut t, mut a, mut b) = (Told::default(), 0, 0);
        unsafe { gs_flow_told(self.f, &mut t, &mut a, &mut b) };
        self.now += 0.03 + 0.055 * (t.levels - self.was.levels) as f64 + 0.12 * (t.walks + t.again - self.was.walks - self.was.again) as f64 + 0.15 * (t.lines - self.was.lines) as f64;
        self.was = t;
    }
}
impl Chip for Timed<'_> {
    fn turn_to(&mut self, map: usize) { self.s.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.s.tree() }
    fn tables(&mut self) -> &mut Tables { self.s.tables() }
    fn aims(&mut self) -> &mut GAims { self.s.aims() }
    fn batch(&self) -> usize { self.s.batch() }
    fn clear(&mut self) { self.s.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.s.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.s.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.s.start(slot, n);
        self.work();
        let from = self.free.max(self.now + 20.0);
        self.free = from + 45.0 + 0.45 * n as f64;
        self.busy += self.free - from;
        self.ends[slot] = self.free;
        self.sizes = (self.sizes.0 + 1, self.sizes.1 + n);
    }
    fn done(&mut self, slot: usize, wait: bool) -> Result<bool, Lost> {
        self.work();
        if wait && self.ends[slot] > self.now { self.idle += self.ends[slot] - self.now; self.now = self.ends[slot]; }
        Ok(self.now >= self.ends[slot])
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.s.answers(slot) }
    fn back(&mut self) -> bool { self.s.back() }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    let (lines, start): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut rng = Rng::new(4000 + start as u64);
    let s: State = loop {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { break s; }
    };
    for again in a[4].split(',').map(|k| k.parse::<u32>().unwrap()) {
        let how = FlowHow { again, cap: a.get(5).map_or(1.0, |k| k.parse().unwrap()), ..FlowHow::with_room(2 * lines + 9000) };
        let slow = Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 1024, 31);
        let mut f = Flow::new(Timed { s: slow, f: std::ptr::null(), was: Told::default(), now: 0.0, free: 0.0, ends: [0.0; SLOTS], idle: 0.0, busy: 0.0, sizes: (0, 0) }, &how);
        f.chip.f = f.raw();
        f.plant(0, &s, &PvConfig::default()).unwrap();
        let of = lines - f.told().0.lines;
        f.run(of, None, 2, None).unwrap();
        let (t, n, _) = f.told();
        let (l, c) = (t.lines as f64, &f.chip);
        println!("ON {} {start} {} {again} lines {} positions {n} walks {:.3} onward {:.3} levels {:.3} atonce {:.3} batch {} ms {:.2} idle {:.3} busy {:.3} bad {}", a[0], how.cap, t.lines, t.walks as f64 / l, t.again as f64 / l, t.levels as f64 / l, t.at_once as f64 / l, c.sizes.1 / c.sizes.0, c.now / 1e3, c.idle / c.now, c.busy / c.now, t.bad);
        // how the lines are shared at the root, to be held against one another
        { let r = f.root(); for x in 0..2 { let mut v: Vec<_> = r[x].iter().map(|a| (a.1, a.0.pack().unwrap())).collect(); v.sort(); v.reverse(); println!("ROOT {} {start} {again} {x} {}", a[0], v.iter().take(12).map(|t| format!("{}:{}", t.1, t.0)).collect::<Vec<_>>().join(" ")); } }
        // adds up
        let at = f.root_at();
        if let Err(w) = { let c = &mut f.chip; let (nodes, _, acts, _) = c.s.tree(); victris_gpusearch::tree::adds_up(&nodes[..n], acts, at) } { println!("DOES NOT ADD UP {w}"); }
    }
}
