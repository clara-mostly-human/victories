//! Two ways of choosing lines against each other in whole games, trees kept from tick to tick, the same network:
//!   duel MAP NET.json PAIRS THREADS FIRST_PAIR SETTING_A SETTING_B
//! SETTING: LINES,FLIGHT[,LOSS[,HOPE[,SHAKE[,APART[,BY_PAIR[,AGAIN[,CAP]]]]]]]; FLIGHT 0 is the search that runs one line at a time. Every start is
//! played twice, seats swapped. A line a pair as it ends (PAIR first-pair-number A's points of 2), the score at the end.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn};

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
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (pairs, threads, first) = (n(2), n(3), n(4));
    let sets: Vec<[f32; 9]> = a[5..7].iter().map(|s| { let mut o = [0.0; 9]; for (i, v) in s.split(',').enumerate() { o[i] = v.parse().unwrap(); } o }).collect();
    let next = AtomicUsize::new(0);
    let got = std::sync::Mutex::new(Vec::<f64>::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let r = OnCpu::new(&net, 8, 256);
                loop {
                    let k = next.fetch_add(1, SeqCst);
                    if k >= pairs { break; }
                    let mut points = 0.0;
                    for swap in 0..2 {
                        let (mut s, mut rng) = (e.new_match(9000 + (first + k) as i64), Rng::new(177 + (first + k) as u64));
                        let mut by = [0, 1].map(|_| Search::new(&e, &net, PvConfig::default()));
                        while s.result.is_none() {
                            if !(0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                                e.step(&mut s, &[RawTurn::IDLE; 2]);
                                for q in &mut by { q.advance(&RawTurn::IDLE, &RawTurn::IDLE); }
                                continue;
                            }
                            let w = if s.tick < 12 { 1.0 } else { 0.0 };
                            let mut pair = [RawTurn::IDLE; 2];
                            for (p, q) in by.iter_mut().enumerate() {
                                let (seat, set) = (p ^ swap, &sets[p]);
                                let (lines, flight) = (set[0] as u32, set[1] as usize);
                                if flight == 0 { q.iterate(&s, lines); }
                                else { q.iterate_batched(&s, lines, 1, None, &r, Batching { flight, least: (flight / 4).max(1), loss: set[2], hope: set[3], shake: set[4], apart: set[5], by_pair: set[6] > 0.0, again: set[7] > 0.0, above: (set[7] as usize).saturating_sub(1), cap: set[8], ..Batching::default() }); }
                                pair[seat] = pick(&q.root()[seat].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), w, &mut rng);
                            }
                            e.step(&mut s, &pair);
                            for q in &mut by { q.advance(&pair[0], &pair[1]); }
                        }
                        let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as f64;
                        points += (1.0 + if swap == 0 { z } else { -z }) / 2.0;
                    }
                    println!("PAIR {} {points}", first + k);
                    got.lock().unwrap().push(points / 2.0);
                }
            });
        }
    });
    let v = got.lock().unwrap();
    let c = v.len() as f64;
    let m = v.iter().sum::<f64>() / c;
    let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c - 1.0).max(1.0)).sqrt();
    println!("{} v {}: {} games, A scored {:.1}% +- {:.1}", a[5], a[6], 2 * v.len(), 100.0 * m, 196.0 * sd / c.sqrt());
}
