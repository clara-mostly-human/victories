//! How far the two fighters' choices go in step, by way of choosing lines:
//!   step MAP NET.json POSITIONS SETTING...      (settings as in kept.rs)
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::Engine;

type Cell<T> = std::cell::UnsafeCell<T>;
struct OnCpu<'a> { net: &'a PvNet, room: usize, x: Vec<Cell<Vec<Inputs>>>, o: Vec<Cell<Vec<[f32; 1 + CLASSES]>>> }
unsafe impl Sync for OnCpu<'_> {}
impl<'a> OnCpu<'a> {
    fn new(net: &'a PvNet, slots: usize, room: usize) -> OnCpu<'a> {
        OnCpu { net, room, x: (0..slots).map(|_| Cell::new((0..2 * room).map(|_| Inputs::default()).collect())).collect(), o: (0..slots).map(|_| Cell::new(vec![[0.0; 1 + CLASSES]; 2 * room])).collect() }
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
        let mut p = Pass::default();
        let (x, o) = unsafe { (&*self.x[k].get(), &mut *self.o[k].get()) };
        for v in 0..views {
            self.net.forward(&x[v], &mut p);
            o[v][0] = p.g;
            o[v][1..].copy_from_slice(&p.logits);
        }
    }
    fn done(&self, _: usize) -> bool { true }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}

fn main() {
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
    for t in &a[3..] {
        let mut o = [0.0f32; 9];
        for (i, v) in t.split(',').enumerate() { o[i] = v.parse().unwrap(); }
        let (mut root, mut deep, mut new, mut long, mut waits) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for s in &starts {
            let mut q = Search::new(&e, &net, PvConfig::default());
            if o[1] == 0.0 { q.iterate(s, o[0] as u32); }
            else { let f = o[1] as usize; waits += q.iterate_batched(s, o[0] as u32, 1, None, &r, Batching { flight: f, least: (f / 4).max(1), loss: o[2], hope: o[3], shake: o[4], apart: o[5], by_pair: o[6] > 0.0, again: o[7] > 0.0, above: (o[7] as usize).saturating_sub(1), cap: o[8], ..Batching::default() }).waits as f64 / o[0] as f64; }
            root += q.in_step(o[0] as u32 * 9 / 10);
            deep += q.in_step(100);
            new += q.nodes() as f64 / o[0] as f64;
            long += q.depth_hist.iter().enumerate().map(|(d, n)| d as f64 * *n as f64).sum::<f64>() / q.depth_hist.iter().sum::<u64>() as f64;
        }
        let n = starts.len() as f64;
        println!("{t:>18}: in step {:.4} nats at the root, {:.4} over all positions of 100 lines and more; {:.4} positions a line, lines {:.3} long, {:.4} waits a line", root / n, deep / n, new / n, long / n, waits / n);
    }
}
