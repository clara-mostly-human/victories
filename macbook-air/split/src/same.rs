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
    for s in &starts {
        for cap in [0.0, 1.0] {
            let mut q = Search::new(&e, &net, PvConfig::default());
            let n = q.iterate_batched(s, 6000, 1, None, &r, Batching { flight: 96, least: 24, loss: 0.0, by_pair: true, again: true, cap, ..Batching::default() });
            println!("{cap} {} {:.5} {:?}", n.waits, q.value(), q.root()[0].iter().map(|a| a.1).collect::<Vec<_>>());
        }
    }
}
