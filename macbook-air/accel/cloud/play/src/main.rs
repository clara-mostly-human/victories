//! batchplay: self-play as `azgen` plays it (plain settings), with the network read three ways:
//!   cpu   one position at a time on the thread that searches (as azgen does)
//!   gpu   every thread plays many games at once; each game stops at its line's one reading,
//!         and the readings of half a thread's games go to the GPU together while the thread
//!         works on the other half. Every tree is searched one line at a time, as before.
//!   batchplay MODE MAP NET.json SECONDS THREADS HALF [ITERS] [wide]
//!   batchplay check MAP NET.json      GPU readings against the CPU's
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::pvnet::{encode, Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, PvConfig, Reader, Rng, Search};
use victris_engine::{Engine, FState, RawTurn, State};

/// No GPU here: a slot keeps the inputs and its thread reads them itself.
#[derive(Clone, Copy)]
struct Gpu { net: *const PvNet, out: usize }
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}
struct Slot { x: Vec<Inputs>, o: Vec<f32>, p: *mut Slot, n: usize, pass: Pass, seen: usize }
unsafe fn slot_go(_: (), _: *mut Slot, _: i32) {}
unsafe fn slot_wait(_: *mut Slot) -> f64 { 0.0 }
impl Gpu {
    fn open(net: &PvNet, _: bool) -> Gpu { Gpu { net, out: 1 + CLASSES } }
    fn slot(&self, views: usize) -> Slot { Slot { x: Vec::new(), o: vec![0.0; views * (1 + CLASSES)], p: std::ptr::null_mut(), n: 0, pass: Pass::default(), seen: self.net as usize } }
}
impl Slot {
    fn put(&mut self, x: &Inputs, _: usize) {
        let net = unsafe { &*(self.seen as *const PvNet) };
        net.forward(x, &mut self.pass);
        let at = self.n * (1 + CLASSES);
        self.o[at] = self.pass.g;
        self.o[at + 1..at + 1 + CLASSES].copy_from_slice(&self.pass.logits);
        self.n += 1;
    }
    fn out(&self, v: usize, out: usize) -> &[f32] { &self.o[v * out..(v + 1) * out] }
}

/// The batched live search on a machine with no Neural Engine: a batch is read on this thread when
/// it is sent, so the lines chosen are the ones a live search would choose with as many under way.
struct OnCpu<'a> { net: &'a PvNet, room: usize, x: Vec<std::cell::UnsafeCell<Vec<Inputs>>>, o: Vec<std::cell::UnsafeCell<Vec<[f32; 1 + CLASSES]>>> }
unsafe impl Sync for OnCpu<'_> {}
impl<'a> OnCpu<'a> {
    fn new(net: &'a PvNet, slots: usize, room: usize) -> OnCpu<'a> {
        OnCpu { net, room, x: (0..slots).map(|_| std::cell::UnsafeCell::new((0..2 * room).map(|_| Inputs::default()).collect())).collect(), o: (0..slots).map(|_| std::cell::UnsafeCell::new(vec![[0.0; 1 + CLASSES]; 2 * room])).collect() }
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
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let net = PvNet::load(std::path::Path::new(&a[2])).expect("net");
    if a[0] == "duel" {
        // duel MAP A.json LINES_A FLIGHT_A B.json LINES_B FLIGHT_B PAIRS THREADS FIRST_PAIR: live-style
        // searches (trees kept from tick to tick); FLIGHT 0 is today's search, else the batched one with
        // that many lines under way, a quarter of them a batch, two batches out. Every start twice, seats swapped.
        let other = PvNet::load(std::path::Path::new(&a[5])).expect("net B");
        let n = |i: usize| a[i].parse::<u64>().unwrap();
        let nets = [&net, &other];
        let (lines, flight) = ([n(3) as u32, n(6) as u32], [n(4) as usize, n(7) as usize]);
        let (pairs, threads, first) = (n(8), n(9) as usize, n(10));
        let (next, t0) = (AtomicU64::new(0), Instant::now());
        let res: Vec<(u64, i8)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
                let mut out = Vec::new();
                let readers = [0, 1].map(|p| OnCpu::new(nets[p], 8, 256));
                loop {
                    let id = next.fetch_add(1, Relaxed);
                    if id >= 2 * pairs { break; }
                    let id = id + 2 * first;
                    let mut s = e.new_match(9000 + (id / 2) as i64);
                    let mut rng = Rng::new(177 + id / 2);
                    let mut by = [0, 1].map(|p| Search::new(&e, nets[p], PvConfig::default()));
                    while s.result.is_none() {
                        if !(0..2).any(|x| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                            e.step(&mut s, &[RawTurn::IDLE; 2]);
                            for q in by.iter_mut() { q.advance(&RawTurn::IDLE, &RawTurn::IDLE); }
                            continue;
                        }
                        let w = if s.tick < 12 { 1.0 } else { 0.0 };
                        let mut pair = [RawTurn::IDLE; 2];
                        for p in 0..2 {
                            let seat = if id % 2 == 0 { p } else { 1 - p };
                            if flight[p] == 0 { by[p].iterate(&s, lines[p]); }
                            else { by[p].iterate_batched(&s, lines[p], 1, None, &readers[p], flight[p], (flight[p] / 4).max(1), 2); }
                            let v: Vec<(RawTurn, u32)> = by[p].root()[seat].iter().map(|a| (a.0, a.1)).collect();
                            pair[seat] = pick(&v, w, &mut rng);
                        }
                        e.step(&mut s, &pair);
                        for q in by.iter_mut() { q.advance(&pair[0], &pair[1]); }
                    }
                    let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as i8;
                    let z = if id % 2 == 0 { z } else { -z };
                    eprintln!("game {id} {z}");
                    out.push((id, z));
                }
                out
            })).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let mut by = std::collections::HashMap::new();
        for (id, z) in &res { *by.entry(id / 2).or_insert(0.0) += (1.0 + *z as f64) / 4.0; }
        let m = by.values().sum::<f64>() / by.len() as f64;
        let sd = (by.values().map(|v| (v - m) * (v - m)).sum::<f64>() / (by.len() as f64 - 1.0)).sqrt();
        println!("duel {} {} lines, {} under way v {} {} lines, {} under way: {} games, A won {} drew {} lost {}: {:.1}% +- {:.1} ({:.0} s)", a[2], lines[0], flight[0], a[5], lines[1], flight[1], res.len(), res.iter().filter(|r| r.1 > 0).count(), res.iter().filter(|r| r.1 == 0).count(), res.iter().filter(|r| r.1 < 0).count(), 100.0 * m, 196.0 * sd / (by.len() as f64).sqrt(), t0.elapsed().as_secs_f64());
        return;
    }
    if a[0] == "match" {
        // match MAP A.json B.json PAIRS THREADS LINES [LINES_B]: every start played twice, seats swapped
        let other = PvNet::load(std::path::Path::new(&a[3])).expect("net B");
        let (pairs, threads, lines): (u64, usize, u32) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
        let most_lines = [lines, a.get(7).map_or(lines, |v| v.parse().unwrap())];
        let first: u64 = a.get(8).map_or(0, |v| v.parse().unwrap());
        let nets = [&net, &other];
        let gpus = [Gpu::open(&net, true), Gpu::open(&other, true)];
        let (next, t0) = (AtomicU64::new(0), Instant::now());
        let res: Vec<(u64, i8)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
                struct Duel<'a> { id: u64, s: State, rng: Rng, by: [Search<'a>; 2], done: [u32; 2], on: bool }
                let open = |id: u64| {
                    let cfg = || PvConfig::default();
                    Duel { id, s: e.new_match(5000 + (id / 2) as i64), rng: Rng::new(77 + id / 2), by: [Search::new(&e, nets[0], cfg()), Search::new(&e, nets[1], cfg())], done: [0; 2], on: false }
                };
                let most = (2 * pairs as usize).div_ceil(threads).min(std::env::var("AT_ONCE").ok().and_then(|v| v.parse().ok()).unwrap_or(160));
                let mut games: Vec<Duel> = Vec::new();
                let mut slots = [gpus[0].slot(2 * most), gpus[1].slot(2 * most)];
                let mut out = Vec::new();
                let (mut x, mut lo) = (Inputs::default(), [0.0f32; 2 * CLASSES]);
                loop {
                    while games.len() < most {
                        let id = next.fetch_add(1, Relaxed);
                        if id >= 2 * pairs { break; }
                        games.push(open(id + 2 * first));
                    }
                    if games.is_empty() { break; }
                    let mut asked: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
                    for (i, g) in games.iter_mut().enumerate() {
                        // on to the next tick where a fighter can choose
                        while g.s.result.is_none() && !(0..2).any(|x| g.s.fighters[x].alive && g.s.fighters[x].state == FState::Idle) {
                            e.step(&mut g.s, &[RawTurn::IDLE; 2]);
                            for q in g.by.iter_mut() { q.advance(&RawTurn::IDLE, &RawTurn::IDLE); }
                        }
                        if g.s.result.is_some() { continue; }
                        if !g.on {
                            for q in g.by.iter_mut() { q.begin(&g.s); }
                            g.on = true;
                            g.done = [0; 2];
                        }
                        for p in 0..2 {
                            while g.done[p] < most_lines[p] {
                                g.done[p] += 1;
                                if let Some(s) = g.by[p].down(&g.s) {
                                    for f in 0..2 { encode(&e, &s, f, &mut x); slots[p].put(&x, nets[p].n_in); }
                                    asked[p].push(i);
                                    break;
                                }
                            }
                        }
                    }
                    for p in 0..2 { if slots[p].n > 0 { unsafe { slot_go((), slots[p].p, slots[p].n as i32) }; } }
                    for p in 0..2 {
                        if slots[p].n == 0 { continue; }
                        unsafe { slot_wait(slots[p].p) };
                        for (k, i) in asked[p].iter().enumerate() {
                            let (u, v) = (slots[p].out(2 * k, gpus[p].out), slots[p].out(2 * k + 1, gpus[p].out));
                            lo[..CLASSES].copy_from_slice(&u[1..]);
                            lo[CLASSES..].copy_from_slice(&v[1..]);
                            games[*i].by[p].up([u[0], v[0]], &lo);
                        }
                        slots[p].n = 0;
                    }
                    for g in games.iter_mut() {
                        if g.s.result.is_none() && g.on && g.done == most_lines {
                            // net A holds seat 0 in even games; the opening ticks are drawn, the same draws in both games of a pair
                            let w = if g.s.tick < 12 { 1.0 } else { 0.0 };
                            let mut pair = [RawTurn::IDLE; 2];
                            for p in 0..2 {
                                let seat = if g.id % 2 == 0 { p } else { 1 - p };
                                let v: Vec<(RawTurn, u32)> = g.by[p].root()[seat].iter().map(|a| (a.0, a.1)).collect();
                                pair[seat] = pick(&v, w, &mut g.rng);
                            }
                            e.step(&mut g.s, &pair);
                            for q in g.by.iter_mut() { q.advance(&pair[0], &pair[1]); }
                            g.on = false;
                        }
                    }
                    games.retain(|g| match g.s.result {
                        None => true,
                        Some(_) => {
                            let z = victris_engine::pvsearch::outcome(&g.s).unwrap_or(0.0) as i8;
                            eprintln!("game {} {}", g.id, if g.id % 2 == 0 { z } else { -z });
                            out.push((g.id, if g.id % 2 == 0 { z } else { -z }));
                            false
                        }
                    });
                }
                out
            })).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let n = res.len() as f64;
        // a pair's score for A, 0 to 1; the spread over pairs gives the margin
        let mut by = std::collections::HashMap::new();
        for (id, z) in &res { *by.entry(id / 2).or_insert(0.0) += (1.0 + *z as f64) / 4.0; }
        let m = by.values().sum::<f64>() / by.len() as f64;
        let sd = (by.values().map(|v| (v - m) * (v - m)).sum::<f64>() / (by.len() as f64 - 1.0)).sqrt();
        println!("{} v {}: {} games at {} and {} lines, A won {} drew {} lost {}: {:.1}% +- {:.1} ({:.0} s)", a[2], a[3], n, lines, most_lines[1], res.iter().filter(|r| r.1 > 0).count(), res.iter().filter(|r| r.1 == 0).count(), res.iter().filter(|r| r.1 < 0).count(), 100.0 * m, 196.0 * sd / (by.len() as f64).sqrt(), t0.elapsed().as_secs_f64());
        return;
    }
    panic!("match MAP A.json B.json PAIRS THREADS LINES [LINES_B] [FIRST_PAIR]");
}
