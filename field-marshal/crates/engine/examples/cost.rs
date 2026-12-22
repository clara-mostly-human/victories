//! Processor time a line takes the thread that owns the tree, the network's own time taken off, by way of counting lines
//! under way (macOS):  cost MAP NET.json POSITIONS LINES FLIGHT
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::Engine;

/// this thread's processor time in nanoseconds
fn cpu() -> u64 {
    extern "C" { fn clock_gettime_nsec_np(id: u32) -> u64; }
    unsafe { clock_gettime_nsec_np(16) }
}
extern "C" { fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32; }

type Cell<T> = std::cell::UnsafeCell<T>;
struct OnCpu<'a> { spent: std::sync::atomic::AtomicU64, net: &'a PvNet, room: usize, x: Vec<Cell<Vec<Inputs>>>, o: Vec<Cell<Vec<[f32; 1 + CLASSES]>>> }
unsafe impl Sync for OnCpu<'_> {}
impl<'a> OnCpu<'a> {
    fn new(net: &'a PvNet, slots: usize, room: usize) -> OnCpu<'a> {
        OnCpu { spent: Default::default(), net, room, x: (0..slots).map(|_| Cell::new((0..2 * room).map(|_| Inputs::default()).collect())).collect(), o: (0..slots).map(|_| Cell::new(vec![[0.0; 1 + CLASSES]; 2 * room])).collect() }
    }
}
impl Reader for OnCpu<'_> {
    fn slots(&self) -> usize { self.x.len() }
    fn room(&self) -> usize { self.room }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        let to = unsafe { &mut (&mut *self.x[k].get())[v] };
        (to.n, to.n0, to.n1) = (x.n, x.n0, x.n1);
        to.idx[..x.n].copy_from_slice(&x.idx[..x.n]);
        to.val[..x.n].copy_from_slice(&x.val[..x.n]);
    }
    fn go(&self, k: usize, views: usize) {
        let t = cpu();
        let mut p = Pass::default();
        let (x, o) = unsafe { (&*self.x[k].get(), &mut *self.o[k].get()) };
        for v in 0..views {
            self.net.forward(&x[v], &mut p);
            o[v][0] = p.g;
            o[v][1..].copy_from_slice(&p.logits);
        }
        self.spent.fetch_add(cpu() - t, std::sync::atomic::Ordering::Relaxed);
    }
    fn done(&self, _: usize) -> bool { true }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}

fn main() {
    // (the fast cores first, as for the bot's own thread)
    unsafe { pthread_set_qos_class_self_np(0x21, 0); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let r = OnCpu::new(&net, 8, 256);
    let mut starts = Vec::new();
    for p in 0..a[2].parse::<u64>().unwrap() {
        let mut rng = Rng::new(500 + p);
        let mut s = e.new_match(p as i64 + 1);
        for _ in 0..8 + rng.below(80) {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 60);
            let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut m = s;
            e.step(&mut m, &pair);
            if m.result.is_some() { break; }
            s = m;
        }
        starts.push(s);
    }
    let (lines, flight) = (a[3].parse::<u32>().unwrap(), a[4].parse::<usize>().unwrap());
    // by_pair, again, cap
    let ways = [("turn by turn", false, false, 0.0), ("by pair", true, false, 0.0), ("by pair, again", true, true, 0.0), ("and limit 1", true, true, 1.0), ("and limit 0.25", true, true, 0.25)];
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for (k, s) in starts.iter().enumerate() {
        // the least of five: a slow core or a cold cache only ever adds time
        let mut row = vec![f64::MAX; ways.len()];
        for i in 0..5 * ways.len() {
            let w = (i + k) % ways.len();
            let mut q = Search::new(&e, &net, PvConfig { max_nodes: 2 * lines as usize, ..PvConfig::default() });
            r.spent.store(0, std::sync::atomic::Ordering::Relaxed);
            let t = cpu();
            q.iterate_batched(s, lines, 1, None, &r, Batching { flight, least: flight / 4, loss: 0.0, by_pair: ways[w].1, again: ways[w].2, cap: ways[w].3, ..Batching::default() });
            row[w] = row[w].min((cpu() - t - r.spent.load(std::sync::atomic::Ordering::Relaxed)) as f64 / lines as f64);
        }
        rows.push(row);
    }
    let n = rows.len() as f64;
    let m = |v: Vec<f64>| { let m = v.iter().sum::<f64>() / n; (m, 1.96 * (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n / n).sqrt()) };
    for (w, way) in ways.iter().enumerate() {
        let (t, d) = (m(rows.iter().map(|r| r[w]).collect()), m(rows.iter().map(|r| r[w] / r[0] - 1.0).collect()));
        println!("{} {n} positions, {lines} lines, {flight} under way, {:>14}: {:.0} ns a line, {:+.1}% +- {:.1}", a[0], way.0, t.0, 100.0 * d.0, 100.0 * d.1);
    }
}
