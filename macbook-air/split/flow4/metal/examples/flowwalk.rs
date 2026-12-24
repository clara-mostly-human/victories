//! What the one core of the steady flow costs, the chip left out: a first run works its batches out here and keeps every
//! answer; the runs after it find answers and lists in place, as if the chip had written them. All runs must give the same tree.
//!   flowwalk MAP NET.json LINES REPEATS [WALKERS] [LIMIT]
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;
use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, GGot, Kid, Slow, SLOTS};
use victris_gpusearch::waves::{GAct, GNode};
use victris_gpusearch::{GPos, Tables};

fn cpu() -> u64 {
    extern "C" { fn clock_gettime_nsec_np(id: u32) -> u64; }
    unsafe { clock_gettime_nsec_np(16) }
}
fn work() -> [u64; 4] {
    extern "C" { fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32; }
    let mut b = [0u64; 80];
    unsafe { proc_pid_rusage(std::process::id() as i32, 6, b.as_mut_ptr()); }
    [29, 30, 38, 39].map(|i| b[2 + i])
}
extern "C" { fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32; }

struct Tape<'a> { s: Slow<'a>, playing: bool, got: Vec<GGot>, at: usize, base: [(usize, usize); SLOTS], asked: usize }
impl Chip for Tape<'_> {
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.s.tree() }
    fn tables(&mut self) -> &mut Tables { self.s.tables() }
    fn batch(&self) -> usize { self.s.batch() }
    fn clear(&mut self) { if !self.playing { self.s.clear() } }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.s.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.base[slot] = (self.at, n);
        self.at += n;
        if !self.playing { self.s.start(slot, n); self.got.extend_from_slice(&self.s.answers(slot).1[..n]); }
    }
    fn done(&mut self, _: usize, wait: bool) -> bool {
        self.asked += 1;
        if wait || self.asked > 31 { self.asked = 0; return true; }
        false
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { let (at, n) = self.base[slot]; (&self.s.answers(slot).0[..n], &self.got[at..at + n]) }
}

fn main() {
    unsafe { pthread_set_qos_class_self_np(0x21, 0); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let (lines, repeats): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let how = FlowHow { walkers: a.get(4).map_or(6, |k| k.parse().unwrap()), cap: a.get(5).map_or(1.0, |k| k.parse().unwrap()), max_nodes: 3 * lines + 9000, max_acts: (3 * lines + 9000) * 40, ..FlowHow::default() };
    let mut s = e.new_match(3);
    let mut r = victris_engine::pvsearch::Rng::new(1);
    let mut b = Vec::new();
    while s.tick < 60 { let p = [0, 1].map(|x| { victris_engine::pvnet::turns_full(&e, &s, x, &[None; 3], 0, &mut b); b[r.below(b.len())] }); e.step(&mut s, &p); }
    let mut f = Flow::new(Tape { s: Slow::new(&net, Tables::new(&e, false).unwrap(), &how, 512, 31), playing: false, got: Vec::new(), at: 0, base: [(0, 0); SLOTS], asked: 0 }, &how);
    let mut hashes: Vec<u64> = Vec::new();
    for rep in 0..=repeats {
        (f.chip.at, f.chip.asked) = (0, 0);
        if rep > 0 {
            f.chip.playing = true;
            for a in f.chip.tree().2.iter_mut() { (a.n, a.w) = (0, 0.0); }
        }
        f.plant(&s).unwrap();
        let (t, c) = (cpu(), work());
        f.run(lines, 1e9, 1);
        let (t, c1) = (cpu() - t, work());
        let (told, n, _) = f.told();
        let l = told.lines as f64;
        if rep > 0 { println!("{:.0} ns a line, {:.0} cycles, {:.0} instructions, {:.0}% on fast cores, 0.0 ms a move of the root", t as f64 / l, (c1[1] - c[1]) as f64 / l, (c1[0] - c[0]) as f64 / l, 100.0 * (c1[2] - c[2]) as f64 / (c1[0] - c[0]) as f64); }
        let (nodes, _, acts, _) = f.chip.tree();
        let mut h = 0u64;
        let mut add = |v: u64| { h = (h ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15); h ^= h >> 29; };
        for d in &nodes[..n] {
            add((d.parent as u64) << 32 | d.pair as u64);
            add((d.n as u64) << 32 | d.w.to_bits() as u64);
            for x in 0..2 { for a in &acts[d.acts[x] as usize..][..(d.len >> (16 * x) & 0xffff) as usize] { if a.n > 0 { add((a.n as u64) << 32 | a.w.to_bits() as u64); } } }
        }
        hashes.push(h);
        if rep == 0 { println!("{} {} lines, {n} positions, {:.2} walks a line, {:.0}% at once, longest {}", a[0], told.lines, told.walks as f64 / l, 100.0 * told.at_once as f64 / l, told.deep); }
    }
    println!("tree {:016x}{}", hashes[0], if hashes.iter().all(|h| *h == hashes[0]) { "" } else { "  NOT THE SAME EVERY TIME" });
}
