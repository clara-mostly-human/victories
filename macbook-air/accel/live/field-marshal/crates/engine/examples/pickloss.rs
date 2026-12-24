//! What a decision loses, by how the lines are chosen: pickloss MAP NET POSITIONS THREADS DEEP LINES SETTING...
//! SETTING: seq:LINES or FLIGHT:LOSS. The loss is against a search of DEEP lines, one at a time, of the same position.
use std::cell::{Cell, UnsafeCell};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{Batching, PvConfig, Reader, Rng, Search};
use victris_engine::{Engine, State};
const ROOM: usize = 256;
/// answers only when the search has nothing else to do: `flight` lines are always under way
struct Slow<'a> { net: &'a PvNet, x: Vec<UnsafeCell<Vec<Inputs>>>, o: Vec<UnsafeCell<Vec<[f32; 1 + CLASSES]>>>, out: Vec<Cell<usize>>, polls: Cell<u32>, sent: Cell<usize> }
unsafe impl Sync for Slow<'_> {}
impl<'a> Slow<'a> { fn new(net: &'a PvNet) -> Slow<'a> { Slow { net, x: (0..8).map(|_| UnsafeCell::new((0..2 * ROOM).map(|_| Inputs::default()).collect())).collect(), o: (0..8).map(|_| UnsafeCell::new(vec![[0.0; 1 + CLASSES]; 2 * ROOM])).collect(), out: vec![Cell::new(0); 8], polls: Cell::new(0), sent: Cell::new(0) } } }
impl Reader for Slow<'_> {
    fn slots(&self) -> usize { 8 }
    fn room(&self) -> usize { ROOM }
    fn put(&self, k: usize, v: usize, x: &Inputs) { self.polls.set(0); let to = unsafe { &mut (&mut *self.x[k].get())[v] }; (to.n, to.n0, to.n1, to.idx, to.val) = (x.n, x.n0, x.n1, x.idx, x.val); }
    fn go(&self, k: usize, views: usize) {
        self.polls.set(0); self.sent.set(self.sent.get() + 1); self.out[k].set(self.sent.get());
        let mut p = Pass::default();
        for v in 0..views { unsafe { self.net.forward(&(&*self.x[k].get())[v], &mut p); let o = &mut (&mut *self.o[k].get())[v]; o[0] = p.g; o[1..].copy_from_slice(&p.logits); } }
    }
    fn done(&self, k: usize) -> bool { self.polls.set(self.polls.get() + 1); let first = self.out.iter().map(|o| o.get()).filter(|o| *o > 0).min(); if self.polls.get() > 40 && first == Some(self.out[k].get()) { self.out[k].set(0); true } else { false } }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let (count, threads, deep, lines): (usize, usize, u32, u32) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let sets = &a[7..];
    let next = AtomicUsize::new(0);
    let all = std::sync::Mutex::new(vec![Vec::<f64>::new(); sets.len()]);
    let kept = std::sync::Mutex::new(vec![0usize; sets.len()]);
    std::thread::scope(|sc| { for _ in 0..threads { sc.spawn(|| loop {
        let g = next.fetch_add(1, SeqCst);
        if g >= count { break; }
        // a game played with 150 lines a move and some chance, to a tick of its own
        let mut rng = Rng::new(1000 + g as u64);
        let mut s: State = e.new_match(g as i64 + 1);
        let stop = 6 + rng.below(110) as u32;
        let mut ok = true;
        while (s.tick as u32) < stop {
            let mut se = Search::new(&e, &net, PvConfig::default());
            se.iterate(&s, 150);
            let pair = [0, 1].map(|x| victris_engine::pvsearch::pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut n = s; e.step(&mut n, &pair);
            if n.result.is_some() { ok = false; break; }
            s = n;
        }
        if !ok { continue; }
        let mut se = Search::new(&e, &net, PvConfig { max_nodes: 160_000, ..Default::default() });
        se.iterate(&s, deep);
        let truth = se.root().clone(); drop(se);
        let n: u32 = truth[0].iter().map(|a| a.1).sum();
        let mut row = Vec::new();
        for set in sets {
            let mut q = Search::new(&e, &net, PvConfig { max_nodes: 40_000, ..Default::default() });
            match set.strip_prefix("seq:") {
                Some(l) => { q.iterate(&s, l.parse().unwrap()); }
                None => { let (f, l) = set.split_once(':').unwrap(); let f: usize = f.parse().unwrap(); let r = Slow::new(&net);
                    q.iterate_batched(&s, lines, 1, None, &r, Batching { flight: f, least: (f / 4).max(1), loss: l.parse().unwrap(), patience: std::time::Duration::from_secs(60), ..Default::default() }); }
            }
            let mut lost = 0.0;
            for x in 0..2 {
                let good = truth[x].iter().filter(|t| t.1 * 200 >= n).map(|t| t.2 as f64).fold(f64::MIN, f64::max);
                let t = q.best(x);
                let had = truth[x].iter().find(|r| r.0 == t).unwrap();
                lost += (good - if had.1 > 0 { had.2 as f64 } else { -1.0 }).max(0.0) / 2.0;
            }
            row.push(lost);
        }
        let mut al = all.lock().unwrap();
        for (k, l) in row.iter().enumerate() { al[k].push(*l); }
        drop(al); let _ = &kept;
    }); } });
    let al = all.lock().unwrap();
    println!("{} {} positions, {lines} lines, against {deep}", a[1], al[0].len());
    for (k, set) in sets.iter().enumerate() {
        let m = |v: &[f64]| { let n = v.len() as f64; let m = v.iter().sum::<f64>() / n; (m, (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / n / n).sqrt()) };
        let d: Vec<f64> = al[k].iter().zip(&al[0]).map(|(a, b)| a - b).collect();
        let (l, le) = m(&al[k]); let (d, de) = m(&d);
        println!("  {set:>10}: loses {:.5} +- {:.5} a decision; against {}: {:+.5} +- {:.5}", l, 1.96 * le, sets[0], d, 1.96 * de);
    }
}
