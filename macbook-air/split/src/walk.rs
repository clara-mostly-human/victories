//! What a line costs the thread that owns the tree, the network left out: its answers are recorded in a first run and
//! given back in the same order, a batch after so many more positions were handed over as on the mini's GPU. Every run
//! makes the same choices, so its trees must be the same too (the hash at the end).
//!   walk MAP NET.json LINES TICKS REPEATS FLIGHT CAP TAPE     (TAPE: a file for the answers, made when it isn't there)
use std::cell::{Cell, RefCell, UnsafeCell};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::Engine;

fn cpu() -> u64 {
    extern "C" { fn clock_gettime_nsec_np(id: u32) -> u64; }
    unsafe { clock_gettime_nsec_np(16) }
}
/// this process's instructions and cycles, and those of them on the fast cores
fn work() -> [u64; 4] {
    extern "C" { fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32; }
    let mut b = [0u64; 80];
    unsafe { proc_pid_rusage(std::process::id() as i32, 6, b.as_mut_ptr()); }
    [29, 30, 38, 39].map(|i| b[2 + i])
}
extern "C" { fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32; }

const SLOTS: usize = 8;
const ROOM: usize = 512;
/// positions handed over between a batch's going and its coming back (LAG=, 150 by default)
fn lag() -> u64 { static L: std::sync::OnceLock<u64> = std::sync::OnceLock::new(); *L.get_or_init(|| std::env::var("LAG").ok().and_then(|v| v.parse().ok()).unwrap_or(150)) }
struct Tape<'a> {
    net: &'a PvNet, recording: Cell<bool>, tape: RefCell<Vec<[f32; 1 + CLASSES]>>, at: Cell<usize>,
    x: Vec<UnsafeCell<Vec<Inputs>>>, base: Vec<Cell<usize>>, went: Vec<Cell<u64>>, puts: Cell<u64>, asked: Cell<u64>,
}
// (one thread only: `iterate_batched` with 1)
unsafe impl Sync for Tape<'_> {}
impl Reader for Tape<'_> {
    fn slots(&self) -> usize { SLOTS }
    fn room(&self) -> usize { ROOM }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        let to = unsafe { &mut (&mut *self.x[k].get())[v] };
        (to.n, to.n0, to.n1) = (x.n, x.n0, x.n1);
        to.idx[..x.n].copy_from_slice(&x.idx[..x.n]);
        to.val[..x.n].copy_from_slice(&x.val[..x.n]);
        self.puts.set(self.puts.get() + 1);
        self.asked.set(0);
    }
    fn go(&self, k: usize, views: usize) {
        self.base[k].set(self.at.get());
        self.at.set(self.at.get() + views);
        self.went[k].set(self.puts.get());
        if self.recording.get() {
            let (mut p, x) = (Pass::default(), unsafe { &*self.x[k].get() });
            let mut tape = self.tape.borrow_mut();
            for v in 0..views {
                self.net.forward(&x[v], &mut p);
                let mut o = [0.0; 1 + CLASSES];
                o[0] = p.g;
                o[1..].copy_from_slice(&p.logits);
                tape.push(o);
            }
        }
    }
    fn done(&self, k: usize) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.puts.get() >= self.went[k].get() + 2 * lag() || self.asked.get() > 6
    }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = self.tape.borrow()[self.base[k].get() + v] }
}

fn main() {
    unsafe { pthread_set_qos_class_self_np(0x21, 0); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let (lines, ticks, repeats, flight, cap) = (n(2) as u32, n(3), n(4), n(5), a[6].parse::<f32>().unwrap());
    let r = Tape { net: &net, recording: Cell::new(true), tape: Default::default(), at: Cell::new(0), x: (0..SLOTS).map(|_| UnsafeCell::new((0..2 * ROOM).map(|_| Inputs::default()).collect())).collect(), base: vec![Cell::new(0); SLOTS], went: vec![Cell::new(0); SLOTS], puts: Cell::new(0), asked: Cell::new(0) };
    // SEED=: another start; MOVES=: a file with the turns to play after each search, written when it isn't there
    let seed = std::env::var("SEED").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(5);
    let moves = std::env::var("MOVES").ok();
    let given: Option<Vec<u32>> = moves.as_ref().and_then(|m| std::fs::read_to_string(m).ok()).map(|t| t.split_whitespace().map(|x| x.parse().unwrap()).collect());
    let mut played: Vec<u32> = Vec::new();
    let mut rng = Rng::new(72 + seed);
    let mut start = e.new_match(seed as i64);
    for _ in 0..if seed == 5 { 30 } else { 15 + 9 * (seed as usize % 7) } {
        let mut q = Search::new(&e, &net, PvConfig::default());
        q.iterate(&start, 60);
        let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
        let mut m = start;
        e.step(&mut m, &pair);
        if m.result.is_some() { break; }
        start = m;
    }
    // ONLY=pair or again: that change without the other; near: all, but a line that waited chooses again from its last position
    let only = std::env::var("ONLY").unwrap_or_default();
    let how = Batching { flight, least: flight / 4, loss: 0.0, by_pair: cap > 0.0 && only != "again", again: cap > 0.0 && only != "pair", near: only == "near", waves: std::env::var("WAVES").map_or(0, |w| w.parse().unwrap()), cap, patience: std::time::Duration::from_secs(60), ..Batching::default() };
    let mut hashes = Vec::new();
    let made = std::fs::read(&a[7]).ok();
    if let Some(b) = &made { r.tape.borrow_mut().extend(b.chunks_exact(4 * (1 + CLASSES)).map(|c| std::array::from_fn(|i| f32::from_le_bytes(c[4 * i..4 * i + 4].try_into().unwrap())))); }
    for rep in made.is_some() as usize..=repeats {
        r.recording.set(rep == 0);
        (r.at.set(0), r.puts.set(0), r.asked.set(0));
        let mut q = Search::new(&e, &net, PvConfig { max_nodes: 400_000, ..PvConfig::default() });
        let (mut s, mut spent, mut done, mut moved, mut h) = (start, 0, 0u64, 0, 0u64);
        let mut cost = [0u64; 4];
        let mut by = String::new();
        for tick in 0..ticks {
            let kept = q.visits();
            let puts = r.puts.get();
            let (t, c) = (cpu(), work());
            let b = q.iterate_batched(&s, lines, 1, None, &r, how);
            spent += cpu() - t;
            let c1 = work();
            for i in 0..4 { cost[i] += c1[i] - c[i]; }
            done += b.lines as u64;
            assert!(!b.gave_up);
            { let c1 = work(); by += &format!("  | {}k kept: {:.0} cycles, {:.2} waits, {:.2} read", kept / 1000, (c1[1] - c[1]) as f64 / b.lines as f64, b.waits as f64 / b.lines as f64, (r.puts.get() - puts) as f64 / 2.0 / b.lines as f64); }
            for x in 0..2 { for (_, n, w) in &q.root()[x] { h = (h ^ (*n as u64) << 32 ^ w.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); h ^= h >> 29; } }
            h = (h ^ q.nodes() as u64 ^ q.in_step(50).to_bits()).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let pair = match &given { Some(g) if g.len() >= 2 * tick + 2 => [0, 1].map(|x| victris_engine::RawTurn::unpack(g[2 * tick + x])), Some(_) => break, None => [q.best(0), q.best(1)] };
            if rep == made.is_some() as usize { for p in &pair { played.push(p.pack().unwrap()); } }
            let was = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            let t = cpu();
            if !q.advance_to(&was, &s) { println!("the turns played are not in the tree"); }
            moved += cpu() - t;
        }
        if rep > 0 { println!("{:.0} ns a line, {:.0} cycles, {:.0} instructions, {:.0}% on fast cores, {:.1} ms a move of the root", spent as f64 / done as f64, cost[1] as f64 / done as f64, cost[0] as f64 / done as f64, 100.0 * cost[2] as f64 / cost[0] as f64, moved as f64 / 1e6 / ticks as f64); println!("by move{by}"); }
        hashes.push(h);
    }
    if made.is_none() { std::fs::write(&a[7], r.tape.borrow().iter().flat_map(|o| o.iter().flat_map(|v| v.to_le_bytes())).collect::<Vec<u8>>()).unwrap(); }
    if let (Some(m), None) = (&moves, &given) { std::fs::write(m, played.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ")).unwrap(); }
    println!("tree {:016x}{}", hashes[0], if hashes.iter().all(|h| *h == hashes[0]) { "" } else { "  NOT THE SAME EVERY TIME" });
}
