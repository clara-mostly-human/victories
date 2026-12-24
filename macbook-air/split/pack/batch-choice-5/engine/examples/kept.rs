//! What a decision loses with lines chosen in batches, over whole games with trees kept from tick to tick:
//!   kept MAP NET.json GAMES THREADS DEEP FIRST_GAME SETTING...
//! SETTING: LINES,FLIGHT[,LOSS[,HOPE[,SHAKE[,APART[,BY_PAIR[,AGAIN[,CAP[,WAVES]]]]]]]] (HOPE, SHAKE and APART are not in this engine: 0); FLIGHT 0 is the search that runs one line at a time. All settings search every
//! position of the same game; the game is played by each of them in turn (game by game, both fighters), so that none
//! is always the guest. The loss is against a search of DEEP new lines a tick, one at a time, its tree kept too.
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
    let (games, threads, deep, first) = (n(2), n(3), n(4) as u32, n(5));
    let sets: Vec<[f32; 10]> = a[6..].iter().map(|s| { let mut o = [0.0; 10]; for (i, v) in s.split(',').enumerate() { o[i] = v.parse().unwrap(); } o }).collect();
    let next = AtomicUsize::new(0);
    // by game, by setting: per decision [loss of the turn played, loss of a turn drawn by visits, deep's own turn, share of visits on the turn played, mean line length]
    let all = std::sync::Mutex::new(Vec::<Vec<Vec<[f64; 5]>>>::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                #[cfg(target_os = "macos")]
                if std::env::var_os("FRONT").is_some() {
                    // ahead of the machine's background work (user-initiated)
                    extern "C" { fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32; }
                    unsafe { pthread_set_qos_class_self_np(0x19, 0) };
                }
                let r = OnCpu::new(&net, 8, 256);
                loop {
                    let g = next.fetch_add(1, SeqCst);
                    if g >= games { break; }
                    let g = g + first;
                    let (mut s, mut rng) = (e.new_match(5000 + g as i64), Rng::new(77 + g as u64));
                    let mut by: Vec<Search> = sets.iter().map(|_| Search::new(&e, &net, PvConfig::default())).collect();
                    let mut truth = Search::new(&e, &net, PvConfig { max_nodes: 1_500_000, ..PvConfig::default() });
                    let mut rows = vec![Vec::new(); sets.len()];
                    while s.result.is_none() {
                        let can = [0, 1].map(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle);
                        if !can[0] && !can[1] {
                            e.step(&mut s, &[RawTurn::IDLE; 2]);
                            for q in by.iter_mut().chain([&mut truth]) { q.advance(&RawTurn::IDLE, &RawTurn::IDLE); }
                            continue;
                        }
                        let w = if s.tick < 12 { 1.0 } else { 0.0 };
                        for (q, set) in by.iter_mut().zip(&sets) {
                            q.depth_hist = [0; 64];
                            let (lines, flight) = (set[0] as u32, set[1] as usize);
                            if flight == 0 { q.iterate(&s, lines); }
                            else { q.iterate_batched(&s, lines, 1, None, &r, Batching { flight, least: (flight / 4).max(1), loss: set[2], by_pair: set[6] > 0.0, again: set[7] > 0.0, near: set[7] == 2.0, cap: set[8], waves: set[9] as usize, ..Batching::default() }); }
                        }
                        truth.iterate(&s, deep);
                        let real = truth.root();
                        for x in 0..2 {
                            if !can[x] { continue; }
                            let all: f64 = real[x].iter().map(|t| t.1 as f64).sum();
                            // the best turn the deep search has looked at well; one it hardly looked at counts as its worst
                            let well = |t: &&(RawTurn, u32, f32)| t.1 as f64 * 500.0 >= all;
                            let best = real[x].iter().filter(well).map(|t| t.2 as f64).fold(f64::MIN, f64::max);
                            let worst = real[x].iter().filter(well).map(|t| t.2 as f64).fold(f64::MAX, f64::min);
                            let worth = |m: &RawTurn| real[x].iter().find(|t| t.0 == *m).filter(well).map_or(worst, |t| t.2 as f64);
                            let own = real[x].iter().max_by_key(|t| t.1).unwrap().0;
                            for (k, q) in by.iter().enumerate() {
                                let v = &q.root()[x];
                                let total: f64 = v.iter().map(|t| t.1 as f64).sum();
                                let top = v.iter().max_by_key(|t| t.1).unwrap();
                                let drawn: f64 = v.iter().filter(|t| t.1 > 0).map(|t| t.1 as f64 / total * (best - worth(&t.0))).sum();
                                let (sum, cnt) = q.depth_hist.iter().enumerate().fold((0.0, 0.0), |c, (d, n)| (c.0 + d as f64 * *n as f64, c.1 + *n as f64));
                                rows[k].push([best - worth(&top.0), drawn, (top.0 == own) as u32 as f64, top.1 as f64 / total, sum / f64::max(cnt, 1.0)]);
                            }
                        }
                        let home = by[g % sets.len()].root();
                        let pair = [0, 1].map(|x| pick(&home[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), w, &mut rng));
                        e.step(&mut s, &pair);
                        for q in by.iter_mut().chain([&mut truth]) { q.advance(&pair[0], &pair[1]); }
                    }
                    // a line a game as it ends, so that several runs can be read together (kept.py)
                    let sums: Vec<String> = rows.iter().map(|r| (0..5).map(|c| format!("{:.4}", r.iter().map(|v| v[c]).sum::<f64>())).collect::<Vec<_>>().join(",")).collect();
                    println!("GAME {g} {} {}", rows[0].len(), sums.join(" "));
                    all.lock().unwrap().push(rows);
                }
            });
        }
    });
    let al = all.lock().unwrap();
    let total: usize = al.iter().map(|g| g[0].len()).sum();
    println!("{} {} games, {total} decisions, against {deep} lines a tick more", a[0], al.len());
    // margins from game to game: the decisions of one game are not independent
    let mean = |f: &dyn Fn(&Vec<Vec<[f64; 5]>>) -> f64| {
        let v: Vec<(f64, f64)> = al.iter().map(|g| (f(g), g[0].len() as f64)).collect();
        let m = v.iter().map(|x| x.0).sum::<f64>() / total as f64;
        let c = v.len() as f64;
        (m, 1.96 * (v.iter().map(|x| (x.0 - m * x.1).powi(2)).sum::<f64>() * c / (c - 1.0).max(1.0)).sqrt() / total as f64)
    };
    for (k, set) in a[6..].iter().enumerate() {
        let col = |c: usize| mean(&|g| g[k].iter().map(|r| r[c]).sum());
        let d = |c: usize| mean(&|g| g[k].iter().zip(&g[0]).map(|(p, q)| p[c] - q[c]).sum());
        println!("  {set:>16}: turn played loses {:.5} ({:+.5} +- {:.5} against {}), one drawn by visits {:.5} ({:+.5} +- {:.5}); deep's own turn {:.1}%; {:.1}% of visits on the turn played; lines {:.2} long",
            col(0).0, d(0).0, d(0).1, a[6], col(1).0, d(1).0, d(1).1, 100.0 * col(2).0, 100.0 * col(3).0, col(4).0);
    }
}
