//! Deeper or wider: what a search does with more lines, one at a time or many under way, on the same positions.
//!   wider MAP NET.json FIRST POSITIONS AT_ONCE DEEP LESS MORE FLIGHT
//! Five searches of each position, each from an empty tree: one line at a time with LESS lines, and on to MORE;
//! FLIGHT under way with LESS on one core; with MORE on two cores; with MORE on one core. Judged by a search of DEEP
//! lines, one at a time. A line for each search and fighter as it ends (wider.py puts them together).
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};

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

/// What one fighter's side of a finished search looks like.
fn look(name: &str, p: usize, q: &Search, real: &[Vec<(victris_engine::RawTurn, u32, f32)>; 2]) {
    let (root, pairs) = (q.root(), q.root_pairs());
    let lines: u64 = q.depth_hist.iter().sum();
    let mean = q.depth_hist.iter().enumerate().map(|(d, n)| d as f64 * *n as f64).sum::<f64>() / lines as f64;
    let mut under = 0;
    let p90 = q.depth_hist.iter().position(|n| { under += n; under * 10 >= lines * 9 }).unwrap();
    for x in 0..2 {
        let total: f64 = root[x].iter().map(|t| t.1 as f64).sum();
        let over = |share: f64| root[x].iter().filter(|t| t.1 as f64 >= share * total).count();
        let top = (0..root[x].len()).max_by_key(|&i| root[x][i].1).unwrap();
        // the replies the top move met
        let met: Vec<f64> = pairs.iter().filter(|r| [r.0, r.1][x] == top).map(|r| r.2 as f64).collect();
        let all: f64 = met.iter().sum();
        let many = |share: f64| met.iter().filter(|n| **n >= share * all).count();
        // as many equally tried replies as the shares are worth
        let worth = (-met.iter().map(|n| n / all * (n / all).ln()).sum::<f64>()).exp();
        let whole: f64 = real[x].iter().map(|t| t.1 as f64).sum();
        let own = real[x].iter().max_by_key(|t| t.1).unwrap().0;
        let well = |t: &&(victris_engine::RawTurn, u32, f32)| t.1 as f64 * 500.0 >= whole;
        let best = real[x].iter().filter(well).map(|t| t.2 as f64).fold(f64::MIN, f64::max);
        let worst = real[x].iter().filter(well).map(|t| t.2 as f64).fold(f64::MAX, f64::min);
        let got = real[x].iter().find(|t| t.0 == root[x][top].0).filter(well).map_or(worst, |t| t.2 as f64);
        println!("LOOK {name} {p} {x} {lines} {mean:.4} {p90} {} {} {} {:.5} {} {} {worth:.3} {} {:.5}", root[x].len(), over(0.01), over(0.05), root[x][top].1 as f64 / total, met.len(), many(0.01), (root[x][top].0 == own) as u32, best - got);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (first, count, at_once, deep, less, more, flight) = (n(2), n(3), n(4), n(5) as u32, n(6) as u32, n(7) as u32, n(8));
    let next = AtomicUsize::new(0);
    // a game played with small searches and some chance, to a tick of its own where both can choose
    let start = |p: usize| -> State {
        let mut rng = Rng::new(4000 + p as u64);
        loop {
            let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
            while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
                let mut q = Search::new(&e, &net, PvConfig::default());
                q.iterate(&s, 60);
                let r = q.root();
                let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
                e.step(&mut s, &pair);
            }
            if s.result.is_none() { return s; }
        }
    };
    std::thread::scope(|sc| {
        for _ in 0..at_once {
            sc.spawn(|| {
                let r = OnCpu::new(&net, 10, 256);
                loop {
                    let p = next.fetch_add(1, SeqCst);
                    if p >= count { break; }
                    let p = p + first;
                    let s = start(p);
                    let fresh = |lines: u32| Search::new(&e, &net, PvConfig { max_nodes: 2 * lines as usize, ..PvConfig::default() });
                    let mut q = fresh(deep);
                    q.iterate(&s, deep);
                    let real = q.root();
                    drop(q);
                    let mut q = fresh(more);
                    q.iterate(&s, less);
                    look("one-less", p, &q, &real);
                    q.iterate(&s, more - less);
                    look("one-more", p, &q, &real);
                    drop(q);
                    for (name, lines, cores) in [("many-less", less, 1), ("many-more-two", more, 2), ("many-more", more, 1)] {
                        let mut q = fresh(more);
                        q.iterate_batched(&s, lines, cores, None, &r, Batching { flight, least: flight / 4, loss: 0.0, ..Batching::default() });
                        look(name, p, &q, &real);
                    }
                }
            });
        }
    });
}
