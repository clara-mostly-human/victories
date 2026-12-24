//! batchplay: self-play as `azgen` plays it (plain settings), with the network read three ways:
//!   cpu   one position at a time on the thread that searches (as azgen does)
//!   gpu   every thread plays many games at once; each game stops at its line's one reading,
//!         and the readings of half a thread's games go to the GPU together while the thread
//!         works on the other half. Every tree is searched one line at a time, as before.
//!   batchplay MODE MAP NET.json SECONDS THREADS HALF [ITERS] [wide]
//!   batchplay check MAP NET.json      GPU readings against the CPU's
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::pvnet::{encode, Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, PvConfig, Reader, Rng, Search};
use victris_engine::{Engine, FState, RawTurn, State};

const PAD: usize = 192;
extern "C" {
    fn net_open(h1: i32, h2: i32, out: i32, pad: i32, wide: i32, w: *const *const f32, n: *const usize) -> *mut c_void;
    fn slot_open(net: *mut c_void, cap: i32, ptrs: *mut *mut c_void) -> *mut c_void;
    fn slot_go(net: *mut c_void, slot: *mut c_void, n: i32);
    fn slot_wait(slot: *mut c_void) -> f64;
    fn slot_done(slot: *mut c_void) -> i32;
    fn ane_open(dir: *const std::ffi::c_char, sizes: *const i32, k: i32, n_in: i32, out: i32, units: i32) -> *mut c_void;
    fn ane_slot(a: *mut c_void) -> *mut c_void;
    fn ane_go(a: *mut c_void, s: *mut c_void, views: i32, idx: *const u16, val: *const f32, cnt: *const u16, pad: i32);
    fn ane_done(s: *mut c_void) -> i32;
    fn ane_pick(a: *mut c_void, s: *mut c_void, total: i32) -> i32;
    fn ane_lay(a: *mut c_void, s: *mut c_void, at: i32, views: i32, idx: *const u16, val: *const f32, cnt: *const u16, pad: i32);
    fn ane_fire(a: *mut c_void, s: *mut c_void);
    fn ane_out(s: *mut c_void, v: i32, n: i32, to: *mut f32);
}
/// Blocks of up to 2 KB kept by size and thread, and used again as soon as they are free. macOS's own
/// allocator let freed tree positions pile up here: 5 GB in use for 0.6 GB of live blocks. What a thread
/// frees stays its own, which suits games that never change threads.
struct Kept;
const KEPT: usize = 128;
thread_local! {
    static FREE: [std::cell::Cell<*mut u8>; KEPT] = const { [const { std::cell::Cell::new(std::ptr::null_mut()) }; KEPT] };
    static CHUNK: std::cell::Cell<(*mut u8, usize)> = const { std::cell::Cell::new((std::ptr::null_mut(), 0)) };
}
unsafe impl std::alloc::GlobalAlloc for Kept {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        if l.size() > 16 * KEPT || l.align() > 16 || l.size() == 0 { return std::alloc::System.alloc(l); }
        let c = (l.size() - 1) / 16;
        let got = FREE.try_with(|f| { let p = f[c].get(); if !p.is_null() { f[c].set(*(p as *mut *mut u8)); } p }).unwrap_or(std::ptr::null_mut());
        if !got.is_null() { return got; }
        let size = (c + 1) * 16;
        CHUNK.try_with(|k| {
            let (mut at, mut left) = k.get();
            if left < size {
                at = std::alloc::System.alloc(std::alloc::Layout::from_size_align_unchecked(1 << 20, 16));
                if at.is_null() { return at; }
                left = 1 << 20;
            }
            k.set((at.add(size), left - size));
            at
        }).unwrap_or(std::ptr::null_mut())
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        if l.size() > 16 * KEPT || l.align() > 16 || l.size() == 0 { return std::alloc::System.dealloc(p, l); }
        let c = (l.size() - 1) / 16;
        let _ = FREE.try_with(|f| { *(p as *mut *mut u8) = f[c].get(); f[c].set(p); });
    }
}
#[global_allocator]
static KEEP: Kept = Kept;

extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    fn proc_pid_rusage(pid: i32, flavor: i32, out: *mut u64) -> i32;
}
/// GB of memory this program uses, what is swapped or compressed included (what `footprint` shows)
fn footprint() -> f64 {
    let mut v = [0u64; 64];
    unsafe { proc_pid_rusage(std::process::id() as i32, 0, v.as_mut_ptr()); }
    v[9] as f64 / (1u64 << 30) as f64
}
#[derive(Clone, Copy)]
struct Gpu { p: *mut c_void, out: usize }
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}
struct Slot { p: *mut c_void, b: [*mut c_void; 4], n: usize }

impl Gpu {
    fn open(net: &PvNet, wide: bool) -> Gpu {
        let l = net.layout();
        // the score and the 68 numbers as one output layer, padded to a multiple of 24
        let out = if wide { 72 } else { 1 + CLASSES };
        let (mut w3, mut b3) = (vec![0.0f32; net.h2 * out], vec![0.0f32; out]);
        b3[0] = net.w[l.vb];
        b3[1..=CLASSES].copy_from_slice(&net.w[l.pb..l.pb + CLASSES]);
        for i in 0..net.h2 {
            w3[i * out] = net.w[l.vw + i];
            w3[i * out + 1..i * out + 1 + CLASSES].copy_from_slice(&net.w[l.tp + i * CLASSES..l.tp + (i + 1) * CLASSES]);
        }
        let parts: [&[f32]; 6] = [&net.w[l.t1..l.b1], &net.w[l.b1..l.t2], &net.w[l.t2..l.b2], &net.w[l.b2..l.vw], &w3, &b3];
        let (ps, ns): (Vec<*const f32>, Vec<usize>) = parts.iter().map(|p| (p.as_ptr(), p.len())).unzip();
        let p = unsafe { net_open(net.h1 as i32, net.h2 as i32, out as i32, PAD as i32, wide as i32, ps.as_ptr(), ns.as_ptr()) };
        assert!(!p.is_null());
        Gpu { p, out }
    }
    fn slot(&self, views: usize) -> Slot {
        let mut b = [std::ptr::null_mut(); 4];
        let p = unsafe { slot_open(self.p, views.div_ceil(32) as i32 * 32, b.as_mut_ptr()) };
        Slot { p, b, n: 0 }
    }
}
impl Slot {
    fn put(&mut self, x: &Inputs, seen: usize) {
        let n = (0..x.n).take_while(|k| (x.idx[*k] as usize) < seen).count();
        // (an older network's inputs come first; later ones are left out)
        assert!(n <= PAD);
        unsafe {
            std::ptr::copy_nonoverlapping(x.idx.as_ptr(), (self.b[0] as *mut u16).add(self.n * PAD), n);
            std::ptr::copy_nonoverlapping(x.val.as_ptr(), (self.b[1] as *mut f32).add(self.n * PAD), n);
            *(self.b[2] as *mut u16).add(self.n) = n as u16;
        }
        self.n += 1;
    }
    fn out(&self, v: usize, out: usize) -> &[f32] {
        unsafe { std::slice::from_raw_parts((self.b[3] as *const f32).add(v * out), 1 + CLASSES) }
    }
}

/// The two ways to read a batch for `Search::iterate_batched`.
struct OnGpu { g: Gpu, slots: Vec<Slot>, room: usize, seen: usize }
unsafe impl Sync for OnGpu {}
impl OnGpu {
    fn new(net: &PvNet, wide: bool, slots: usize, room: usize) -> OnGpu {
        let g = Gpu::open(net, wide);
        OnGpu { g, slots: (0..slots).map(|_| g.slot(2 * room)).collect(), room, seen: net.n_in }
    }
}
/// a view's inputs into row `v` of the lists at `b`
fn lay(b: &[*mut c_void], v: usize, x: &Inputs, seen: usize) {
    let n = (0..x.n).take_while(|k| (x.idx[*k] as usize) < seen).count();
    assert!(n <= PAD);
    unsafe {
        std::ptr::copy_nonoverlapping(x.idx.as_ptr(), (b[0] as *mut u16).add(v * PAD), n);
        std::ptr::copy_nonoverlapping(x.val.as_ptr(), (b[1] as *mut f32).add(v * PAD), n);
        *(b[2] as *mut u16).add(v) = n as u16;
    }
}
impl Reader for OnGpu {
    fn slots(&self) -> usize { self.slots.len() }
    fn room(&self) -> usize { self.room }
    fn put(&self, k: usize, v: usize, x: &Inputs) { lay(&self.slots[k].b, v, x, self.seen) }
    fn go(&self, k: usize, views: usize) { unsafe { slot_go(self.g.p, self.slots[k].p, views as i32) } }
    fn done(&self, k: usize) -> bool { unsafe { slot_done(self.slots[k].p) != 0 } }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { to.copy_from_slice(self.slots[k].out(v, self.g.out)) }
}
struct OnAne { a: *mut c_void, slots: Vec<*mut c_void>, lists: Vec<[*mut c_void; 3]>, room: usize, seen: usize }
unsafe impl Sync for OnAne {}
impl OnAne {
    fn new(net: &PvNet, path: &str, slots: usize, sizes: &[i32], units: i32) -> OnAne {
        let p = std::ffi::CString::new(path).unwrap();
        let a = unsafe { ane_open(p.as_ptr(), sizes.as_ptr(), sizes.len() as i32, net.n_in as i32, 1 + CLASSES as i32, units) };
        assert!(!a.is_null());
        let room = *sizes.last().unwrap() as usize / 2;
        let keep = |n: usize| Box::leak(vec![0u64; n].into_boxed_slice()).as_mut_ptr() as *mut c_void;
        OnAne { a, slots: (0..slots).map(|_| unsafe { ane_slot(a) }).collect(), lists: (0..slots).map(|_| [keep(room * PAD), keep(room * PAD), keep(room)]).collect(), room, seen: net.n_in }
    }
}
impl Reader for OnAne {
    fn slots(&self) -> usize { self.slots.len() }
    fn room(&self) -> usize { self.room }
    fn put(&self, k: usize, v: usize, x: &Inputs) { lay(&self.lists[k], v, x, self.seen) }
    fn go(&self, k: usize, views: usize) { let l = &self.lists[k]; unsafe { ane_go(self.a, self.slots[k], views as i32, l[0] as *const u16, l[1] as *const f32, l[2] as *const u16, PAD as i32) } }
    fn done(&self, k: usize) -> bool { unsafe { ane_done(self.slots[k]) != 0 } }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { unsafe { ane_out(self.slots[k], v as i32, 1 + CLASSES as i32, to.as_mut_ptr()) } }
}

/// One reader for several searches: what they ask for goes into common batches, on the Neural
/// Engine, the GPU or both, whichever has room. No thread of its own: whoever asks or looks for
/// its answers moves the queue on.
struct Pool { ane: Option<OnAne>, gpu: Option<OnGpu>, q: std::sync::Mutex<Queue>, asks: Vec<Asked>, trips: AtomicU64, views: AtomicU64 }
struct Queue { waiting: Vec<(usize, usize)>, free: Vec<(bool, usize)>, out: Vec<(bool, usize, Vec<(usize, usize, usize)>)> }
/// a batch of one search: its inputs, its answers, and whether they are there
struct Asked { x: [*mut c_void; 3], o: std::cell::UnsafeCell<Vec<[f32; 1 + CLASSES]>>, done: std::sync::atomic::AtomicBool }
unsafe impl Sync for Pool {}
const MOST: usize = 512;
impl Pool {
    fn new(net: &PvNet, models: &str, ane: usize, gpu: usize, asks: usize, room: usize) -> Pool {
        let keep = |n: usize| Box::leak(vec![0u64; n].into_boxed_slice()).as_mut_ptr() as *mut c_void;
        Pool {
            ane: (ane > 0).then(|| OnAne::new(net, models, ane, &[64, 128, 256, 512], 0)),
            gpu: (gpu > 0).then(|| OnGpu::new(net, true, gpu, MOST / 2)),
            q: std::sync::Mutex::new(Queue { waiting: Vec::new(), free: (0..ane).map(|k| (true, k)).chain((0..gpu).map(|k| (false, k))).collect(), out: Vec::new() }),
            asks: (0..asks).map(|_| Asked { x: [keep(2 * room * PAD), keep(2 * room * PAD), keep(2 * room)], o: std::cell::UnsafeCell::new(vec![[0.0; 1 + CLASSES]; 2 * room]), done: false.into() }).collect(),
            trips: 0.into(), views: 0.into(),
        }
    }
    /// Batches back are handed to their searches; what waits goes off to a reader with room.
    fn turn(&self, q: &mut Queue) {
        let mut i = 0;
        while i < q.out.len() {
            let (on_ane, k, _) = q.out[i];
            if !(if on_ane { self.ane.as_ref().unwrap().done(k) } else { self.gpu.as_ref().unwrap().done(k) }) { i += 1; continue; }
            let (_, _, parts) = q.out.swap_remove(i);
            for (ask, at, n) in parts {
                let o = unsafe { &mut *self.asks[ask].o.get() };
                for v in 0..n { if on_ane { self.ane.as_ref().unwrap().out(k, at + v, &mut o[v]) } else { self.gpu.as_ref().unwrap().out(k, at + v, &mut o[v]) } }
                self.asks[ask].done.store(true, std::sync::atomic::Ordering::Release);
            }
            q.free.push((on_ane, k));
        }
        while !q.waiting.is_empty() && !q.free.is_empty() {
            // the Neural Engine first when both have room
            let j = q.free.iter().position(|f| f.0).unwrap_or(0);
            let (on_ane, k) = q.free.swap_remove(j);
            let (mut take, mut total) = (0, 0);
            while take < q.waiting.len() && total + q.waiting[take].1 <= MOST { total += q.waiting[take].1; take += 1; }
            let mut parts = Vec::with_capacity(take);
            let mut at = 0;
            if on_ane { let r = self.ane.as_ref().unwrap(); unsafe { ane_pick(r.a, r.slots[k], total as i32) }; }
            for (ask, n) in q.waiting.drain(..take) {
                let x = &self.asks[ask].x;
                if on_ane {
                    let r = self.ane.as_ref().unwrap();
                    unsafe { ane_lay(r.a, r.slots[k], at as i32, n as i32, x[0] as *const u16, x[1] as *const f32, x[2] as *const u16, PAD as i32) };
                } else {
                    let b = &self.gpu.as_ref().unwrap().slots[k].b;
                    for v in 0..n { unsafe {
                        let c = *(x[2] as *const u16).add(v) as usize;
                        std::ptr::copy_nonoverlapping((x[0] as *const u16).add(v * PAD), (b[0] as *mut u16).add((at + v) * PAD), c);
                        std::ptr::copy_nonoverlapping((x[1] as *const f32).add(v * PAD), (b[1] as *mut f32).add((at + v) * PAD), c);
                        *(b[2] as *mut u16).add(at + v) = c as u16;
                    } }
                }
                parts.push((ask, at, n));
                at += n;
            }
            self.trips.fetch_add(1, Relaxed);
            self.views.fetch_add(total as u64, Relaxed);
            if on_ane { let r = self.ane.as_ref().unwrap(); unsafe { ane_fire(r.a, r.slots[k]) } } else { self.gpu.as_ref().unwrap().go(k, total) }
            q.out.push((on_ane, k, parts));
        }
    }
}
/// One search's share of a pool: `n` of its places from `from` on.
struct Seat<'p> { pool: &'p Pool, from: usize, n: usize, room: usize, seen: usize }
impl Reader for Seat<'_> {
    fn slots(&self) -> usize { self.n }
    fn room(&self) -> usize { self.room }
    fn put(&self, k: usize, v: usize, x: &Inputs) { lay(&self.pool.asks[self.from + k].x, v, x, self.seen) }
    fn go(&self, k: usize, views: usize) {
        self.pool.asks[self.from + k].done.store(false, Relaxed);
        let mut q = self.pool.q.lock().unwrap();
        q.waiting.push((self.from + k, views));
        self.pool.turn(&mut q);
    }
    fn done(&self, k: usize) -> bool {
        let d = &self.pool.asks[self.from + k].done;
        if d.load(std::sync::atomic::Ordering::Acquire) { return true; }
        if let Ok(mut q) = self.pool.q.try_lock() { self.pool.turn(&mut q); }
        d.load(std::sync::atomic::Ordering::Acquire)
    }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.pool.asks[self.from + k].o.get())[v] } }
}

struct Game<'a> { s: State, rng: Rng, search: Search<'a>, done: u32, ready: bool, seed: u64 }
fn fresh<'a>(e: &'a Engine, net: &'a PvNet, seed: u64) -> Game<'a> {
    Game { s: e.new_match(seed as i64), rng: Rng::new(seed.wrapping_mul(1_000_003)), search: Search::new(e, net, PvConfig { even_root: 0.25, ..Default::default() }), done: 0, ready: false, seed }
}
/// A new game already played on to a drawn tick by tiny searches, so that games started
/// together stand all over a game's length.
fn midway<'a>(e: &'a Engine, net: &'a PvNet, easy: &'a PvNet, seed: u64) -> Game<'a> {
    let mut g = fresh(e, net, seed);
    let to = g.rng.below(240) as i32;
    while g.s.tick < to && g.s.result.is_none() {
        let mut q = Search::new(e, easy, PvConfig { even_root: 0.25, ..Default::default() });
        q.iterate(&g.s, 6);
        let r = q.root();
        let v = [0, 1].map(|x| r[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>());
        let pair = [pick(&v[0], 0.25, &mut g.rng), pick(&v[1], 0.25, &mut g.rng)];
        e.step(&mut g.s, &pair);
    }
    if g.s.result.is_some() { fresh(e, net, seed) } else { g }
}
struct Count { lines: AtomicU64, positions: AtomicU64, games: AtomicU64, sum: AtomicU64, trips: AtomicU64, gpu_ns: AtomicU64 }

impl<'a> Game<'a> {
    /// Plays on until a line asks for the network; the position it asks about.
    fn to_reading(&mut self, e: &'a Engine, net: &'a PvNet, iters: u32, c: &Count, next: &AtomicU64) -> State {
        loop {
            if self.s.result.is_some() {
                c.games.fetch_add(1, Relaxed);
                *self = fresh(e, net, next.fetch_add(1, Relaxed));
            }
            let free = |x: usize| self.s.fighters[x].alive && self.s.fighters[x].state == FState::Idle;
            if !self.ready && !free(0) && !free(1) {
                e.step(&mut self.s, &[RawTurn::IDLE; 2]);
                self.search.advance(&RawTurn::IDLE, &RawTurn::IDLE);
                continue;
            }
            if !self.ready {
                self.search.begin(&self.s);
                self.ready = true;
                self.done = 0;
            }
            while self.done < iters {
                self.done += 1;
                if let Some(s) = self.search.down(&self.s) {
                    return s;
                }
            }
            let r = self.search.root();
            let v = [0, 1].map(|x| r[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>());
            let w = if self.s.tick < 12 { 1.0 } else { 0.25 };
            let pair = [pick(&v[0], w, &mut self.rng), pick(&v[1], w, &mut self.rng)];
            if self.seed < 64 {
                // what the first games play, to compare two ways of reading
                c.sum.fetch_add((pair[0].pack().unwrap() as u64).wrapping_mul(31).wrapping_add(pair[1].pack().unwrap() as u64).wrapping_mul((self.s.tick as u64 + 1) * 2654435761 + self.seed), Relaxed);
            }
            c.positions.fetch_add(1, Relaxed);
            c.lines.fetch_add(iters as u64, Relaxed);
            e.step(&mut self.s, &pair);
            self.search.advance(&pair[0], &pair[1]);
            self.ready = false;
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let net = PvNet::load(std::path::Path::new(&a[2])).expect("net");
    if a[0] == "check" {
        for wide in [false, true] {
            let g = Gpu::open(&net, wide);
            let mut slot = g.slot(1024);
            let (mut x, mut p, mut want) = (Inputs::default(), Pass::default(), Vec::new());
            let mut rng = Rng::new(5);
            let mut s = e.new_match(1);
            for _ in 0..512 {
                for f in 0..2 {
                    encode(&e, &s, f, &mut x);
                    slot.put(&x, net.n_in);
                    net.forward(&x, &mut p);
                    want.push((p.g, p.logits));
                }
                let mut t = Vec::new();
                let pair = [0, 1].map(|f| { victris_engine::pvnet::turns(&e, &s, f, &mut t); t[rng.below(t.len())] });
                e.step(&mut s, &pair);
                if s.result.is_some() { s = e.new_match(rng.below(1000) as i64); }
            }
            unsafe { slot_go(g.p, slot.p, 1024) };
            let mut best = unsafe { slot_wait(slot.p) };
            let mut worst = (0.0f32, 0.0f32);
            for (v, w) in want.iter().enumerate() {
                let o = slot.out(v, g.out);
                worst.0 = worst.0.max((o[0] - w.0).abs());
                for c in 0..CLASSES { worst.1 = worst.1.max((o[1 + c] - w.1[c]).abs()); }
            }
            let t = Instant::now();
            for _ in 0..200 { unsafe { slot_go(g.p, slot.p, 1024); best = best.min(slot_wait(slot.p)); } }
            println!("{}x{} {}: worst miss of the score {:.1e}, of a turn's number {:.1e}; 1024 views in {:.0} us on the GPU, {:.0} us with the trip", net.h1, net.h2, if wide { "on the accelerators, 16-bit" } else { "on the shader cores, 32-bit" }, worst.0, worst.1, best * 1e6, t.elapsed().as_secs_f64() / 200.0 * 1e6);
        }
        return;
    }
    if a[0] == "read" {
        // read MAP NET.json MODELS UNITS: Core ML's answers against the CPU's, and one trip's time
        for units in a[4].split(',').map(|v| v.parse::<i32>().unwrap()) {
            for size in [64, 128, 256, 512] {
                let r = OnAne::new(&net, &a[3], 2, &[size], units);
                let (mut x, mut p, mut want, mut rng) = (Inputs::default(), Pass::default(), Vec::new(), Rng::new(5));
                let mut s = e.new_match(1);
                for i in 0..size as usize / 2 {
                    for f in 0..2 {
                        encode(&e, &s, f, &mut x);
                        for k in 0..2 { r.put(k, 2 * i + f, &x); }
                        net.forward(&x, &mut p);
                        want.push((p.g, p.logits));
                    }
                    let mut t = Vec::new();
                    let pair = [0, 1].map(|f| { victris_engine::pvnet::turns(&e, &s, f, &mut t); t[rng.below(t.len())] });
                    e.step(&mut s, &pair);
                    if s.result.is_some() { s = e.new_match(rng.below(1000) as i64); }
                }
                let wait = |k: usize| while !r.done(k) { std::hint::spin_loop() };
                r.go(0, size as usize); wait(0);
                let (mut o, mut worst) = ([0.0f32; 1 + CLASSES], (0.0f32, 0.0f32));
                for (v, w) in want.iter().enumerate() {
                    r.out(0, v, &mut o);
                    worst.0 = worst.0.max((o[0] - w.0).abs());
                    for c in 0..CLASSES { worst.1 = worst.1.max((o[1 + c] - w.1[c]).abs()); }
                }
                let mut best = f64::MAX;
                let t = Instant::now();
                for _ in 0..400 { let t = Instant::now(); r.go(0, size as usize); wait(0); best = best.min(t.elapsed().as_secs_f64()); }
                let one = t.elapsed().as_secs_f64() / 400.0;
                let t = Instant::now();
                r.go(0, size as usize);
                for i in 0..800 { r.go(1 - i % 2, size as usize); wait(i % 2); }
                wait(0); wait(1);
                println!("{}x{} on {}: {size} views, a trip {:.0} us (best {:.0}), two under way {:.2} M views/s; worst miss of the score {:.1e}, of a turn's number {:.1e}", net.h1, net.h2, ["the Neural Engine", "the GPU", "the CPU"][units as usize], one * 1e6, best * 1e6, 801.0 * size as f64 / t.elapsed().as_secs_f64() / 1e6, worst.0, worst.1);
            }
        }
        return;
    }
    if a[0] == "live" {
        // live MAP NET.json HOW THREADS MS POSITIONS [FLIGHT LEAST DEEP [MODELS]]: lines one search does in MS
        let (threads, ms, positions): (usize, u64, usize) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
        let get = |i: usize, d: usize| a.get(i).map_or(d, |v| v.parse().unwrap());
        let (flight, least, deep) = (get(7, 256), get(8, 32), get(9, 2));
        let room = 256;
        let reader: Option<Box<dyn Reader>> = match a[3].as_str() {
            "today" => None,
            "gpu" => Some(Box::new(OnGpu::new(&net, true, 6, room))),
            "ane" => Some(Box::new(OnAne::new(&net, &a[10], 6, &[64, 128, 256, 512], 0))),
            _ => panic!("how"),
        };
        let easy = PvNet::load(std::path::Path::new("../victories/field-marshal/models/pv/arena-21.json")).or_else(|| PvNet::load(std::path::Path::new("arena-21.json"))).expect("set-up net");
        let (mut lines, mut trips, mut each) = (0u64, 0usize, Vec::new());
        for k in 0..positions {
            let mut g = midway(&e, &net, &easy, 300 + k as u64);
            while g.s.result.is_none() && !(0..2).any(|x| g.s.fighters[x].alive && g.s.fighters[x].state == FState::Idle) { e.step(&mut g.s, &[RawTurn::IDLE; 2]); }
            if g.s.result.is_some() { continue; }
            let mut q = Search::new(&e, &net, PvConfig::default());
            let t = Instant::now();
            let until = Some(t + std::time::Duration::from_millis(ms));
            let n = match &reader {
                None => q.iterate_threads(&g.s, u32::MAX, threads, until),
                Some(r) => { let (n, b) = q.iterate_batched(&g.s, u32::MAX, threads, until, r.as_ref(), flight, least, deep); trips += b; n }
            };
            lines += n as u64;
            each.push(n as f64 / t.elapsed().as_secs_f64() / 1e3);
        }
        each.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("{} {}x{} {} threads, {} ms, flight {}, least {}, deep {}: {:.0}k lines a second (middle; {:.0}k to {:.0}k), {} lines a batch", a[3], net.h1, net.h2, threads, ms, flight, least, deep, each[each.len() / 2], each[0], each[each.len() - 1], if trips > 0 { lines / trips as u64 } else { 0 });
        return;
    }
    if a[0] == "share" {
        // share MAP SMALL.json BIG.json BIGMODELS MS POSITIONS COPIES SPEC...: COPIES one-thread searches at
        // once, the ways of SPEC taken in turn. SPEC: today | big | own,ANE,FLIGHT (the first ANE of them on the
        // Neural Engine, the rest on the GPU, each with its own batches) | pool,ANE,GPU,FLIGHT (common batches,
        // that many out at once on each)
        let big = PvNet::load(std::path::Path::new(&a[3])).expect("big");
        let (ms, positions, copies): (u64, u64, usize) = (a[5].parse().unwrap(), a[6].parse().unwrap(), a[7].parse().unwrap());
        let easy = PvNet::load(std::path::Path::new("../victories/field-marshal/models/pv/arena-21.json")).or_else(|| PvNet::load(std::path::Path::new("arena-21.json"))).expect("set-up net");
        let specs: Vec<Vec<String>> = a[8..].iter().map(|v| v.split(',').map(String::from).collect()).collect();
        let num = |v: &Vec<String>, i: usize| v[i].parse::<usize>().unwrap();
        enum Way<'n> { Plain(&'n PvNet), Own(Vec<Box<dyn Reader>>, usize), Pool(Pool, usize) }
        let ways: Vec<Way> = specs.iter().map(|v| match v[0].as_str() {
            "today" => Way::Plain(&net),
            "big" => Way::Plain(&big),
            "own" => Way::Own((0..copies).map(|c| -> Box<dyn Reader> { if c < num(v, 1) { Box::new(OnAne::new(&big, &a[4], 5, &[64, 128, 256, 512], 0)) } else { Box::new(OnGpu::new(&big, true, 5, 256)) } }).collect(), num(v, 2)),
            _ => Way::Pool(Pool::new(&big, &a[4], num(v, 1), num(v, 2), 5 * copies, 256), num(v, 3)),
        }).collect();
        let starts: Vec<State> = (0..positions * copies as u64).map(|k| {
            let mut seed = 300 + k;
            loop {
                let mut g = midway(&e, &net, &easy, seed);
                while g.s.result.is_none() && !(0..2).any(|x| g.s.fighters[x].alive && g.s.fighters[x].state == FState::Idle) { e.step(&mut g.s, &[RawTurn::IDLE; 2]); }
                if g.s.result.is_none() { break g.s; }
                seed += 1000;
            }
        }).collect();
        let mut got: Vec<Vec<(f64, f64)>> = vec![Vec::new(); specs.len()];
        for k in 0..positions as usize {
            for j in 0..specs.len() {
                let i = (j + k) % specs.len();
                let gate = std::sync::Barrier::new(copies);
                let r: Vec<(f64, f64)> = std::thread::scope(|sc| {
                    let hs: Vec<_> = (0..copies).map(|c| { let (gate, way, s) = (&gate, &ways[i], &starts[k * copies + c]); let (e, big) = (&e, &big); sc.spawn(move || {
                        let mut q = Search::new(e, match way { Way::Plain(n) => n, _ => big }, PvConfig::default());
                        gate.wait();
                        let t = Instant::now();
                        let until = Some(t + std::time::Duration::from_millis(ms));
                        let n = match way {
                            Way::Plain(_) => q.iterate_threads(s, u32::MAX, 1, until),
                            Way::Own(r, f) => q.iterate_batched(s, u32::MAX, 1, until, r[c].as_ref(), *f, f / 4, 2).0,
                            Way::Pool(p, f) => q.iterate_batched(s, u32::MAX, 1, until, &Seat { pool: p, from: 5 * c, n: 5, room: 256, seen: big.n_in }, *f, f / 4, 3).0,
                        };
                        let t = t.elapsed().as_secs_f64();
                        (n as f64 / t / 1e3, t * 1e3)
                    }) }).collect();
                    hs.into_iter().map(|h| h.join().unwrap()).collect()
                });
                got[i].extend(r);
            }
        }
        for ((v, g), w) in specs.iter().zip(got.iter_mut()).zip(&ways) {
            g.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let slow = g.iter().map(|x| x.1).fold(0.0, f64::max);
            let trip = if let Way::Pool(p, _) = w { format!(", {} views a trip", p.views.load(Relaxed) / p.trips.load(Relaxed).max(1)) } else { String::new() };
            println!("{:18} {:4.0}k lines a second (middle), mean {:4.0}k, slowest {:4.0}k; longest move {:.1} ms of {ms}{trip}", v.join(","), g[g.len() / 2].0, g.iter().map(|x| x.0).sum::<f64>() / g.len() as f64, g[0].0, slow);
        }
        return;
    }
    if a[0] == "clock" {
        // clock MAP BIG.json SMALL.json MS FLIGHT PAIRS GAMES_AT_ONCE FIRST_PAIR: BIG with batches on the GPU
        // against SMALL with today's search, one thread each, MS a move, trees kept from tick to tick. Every
        // start twice, seats swapped. GAMES_AT_ONCE games share the machine, as several live bots do.
        let small = PvNet::load(std::path::Path::new(&a[3])).expect("small");
        let nets = [&net, &small];
        let n = |i: usize| a[i].parse::<u64>().unwrap();
        let (ms, flight, pairs, threads, first) = (n(4), n(5) as usize, n(6), n(7) as usize, n(8));
        let (next, t0) = (AtomicU64::new(0), Instant::now());
        let lines = [AtomicU64::new(0), AtomicU64::new(0)];
        let longest = [AtomicU64::new(0), AtomicU64::new(0)];
        let moves = AtomicU64::new(0);
        let res = std::sync::Mutex::new(Vec::<(u64, i8)>::new());
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    let r = OnGpu::new(&net, true, 5, 256);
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
                                let t = Instant::now();
                                let until = Some(t + std::time::Duration::from_millis(ms));
                                let k = if p == 0 { by[p].iterate_batched(&s, u32::MAX, 1, until, &r, flight, flight / 4, 2).0 } else { by[p].iterate_threads(&s, u32::MAX, 1, until) };
                                lines[p].fetch_add(k as u64, Relaxed);
                                longest[p].fetch_max(t.elapsed().as_micros() as u64, Relaxed);
                                let v: Vec<(RawTurn, u32)> = by[p].root()[seat].iter().map(|a| (a.0, a.1)).collect();
                                pair[seat] = pick(&v, w, &mut rng);
                            }
                            moves.fetch_add(1, Relaxed);
                            e.step(&mut s, &pair);
                            for q in by.iter_mut() { q.advance(&pair[0], &pair[1]); }
                        }
                        let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as i8;
                        let z = if id % 2 == 0 { z } else { -z };
                        let mut done = res.lock().unwrap();
                        done.push((id, z));
                        // only pairs with both games in count, so that short games do not lead
                        let mut by = std::collections::HashMap::<u64, (u32, f64)>::new();
                        for (id, z) in done.iter() { let e = by.entry(id / 2).or_insert((0, 0.0)); e.0 += 1; e.1 += (1.0 + *z as f64) / 4.0; }
                        let v: Vec<f64> = by.values().filter(|v| v.0 == 2).map(|v| v.1).collect();
                        let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
                        let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() as f64 - 1.0).max(1.0)).sqrt();
                        let mv = moves.load(Relaxed).max(1);
                        println!("{} games ({} pairs): big {:.1}% +- {:.1}; won {} drew {} lost {}; lines a move big {}k small {}k; longest move {:.0} and {:.0} ms ({:.0} s)", done.len(), v.len(), 100.0 * m, 196.0 * sd / (v.len().max(1) as f64).sqrt(), done.iter().filter(|r| r.1 > 0).count(), done.iter().filter(|r| r.1 == 0).count(), done.iter().filter(|r| r.1 < 0).count(), lines[0].load(Relaxed) / mv / 1000, lines[1].load(Relaxed) / mv / 1000, longest[0].load(Relaxed) as f64 / 1e3, longest[1].load(Relaxed) as f64 / 1e3, t0.elapsed().as_secs_f64());
                    }
                });
            }
        });
        println!("finished");
        return;
    }
    if a[0] == "large" {
        // large MAP A.json B.json LINES FLIGHT PAIRS GAMES_AT_ONCE FIRST_PAIR: two networks at the live bots' size, both with batches
        // on the GPU, LINES a move with FLIGHT under way at once, the live shots, a thread a game. The starts are `match`'s.
        // RATE=SECONDS: only how many lines a second it runs in that time
        let other = PvNet::load(std::path::Path::new(&a[3])).expect("B");
        let nets = [&net, &other];
        let n = |i: usize| a[i].parse::<u64>().unwrap();
        let (count, flight, pairs, threads, first) = (n(4), n(5) as usize, n(6), n(7) as usize, n(8));
        let (next, t0) = (AtomicU64::new(0), Instant::now());
        let lines = [AtomicU64::new(0), AtomicU64::new(0)];
        let longest = [AtomicU64::new(0), AtomicU64::new(0)];
        let moves = AtomicU64::new(0);
        let res = std::sync::Mutex::new(Vec::<(u64, i8)>::new());
        let live = a[1] != "arena-21";
        std::thread::scope(|sc| {
            if let Some(secs) = std::env::var("RATE").ok().and_then(|v| v.parse::<f64>().ok()) {
                let lines = &lines;
                sc.spawn(move || {
                    let all = || lines[0].load(Relaxed) + lines[1].load(Relaxed);
                    std::thread::sleep(std::time::Duration::from_secs_f64(secs / 3.0));
                    let (n, t) = (all(), Instant::now());
                    std::thread::sleep(std::time::Duration::from_secs_f64(secs * 2.0 / 3.0));
                    println!("{threads} games at once, {flight} lines under way in each, {count} a move: {:.0}k lines a second, {:.1} GB", (all() - n) as f64 / t.elapsed().as_secs_f64() / 1e3, footprint());
                    std::process::exit(0);
                });
            }
            for _ in 0..threads {
                sc.spawn(|| {
                    let r = [OnGpu::new(nets[0], true, 5, 256), OnGpu::new(nets[1], true, 5, 256)];
                    loop {
                        let id = next.fetch_add(1, Relaxed);
                        if id >= 2 * pairs { break; }
                        let id = id + 2 * first;
                        let mut s = e.new_match(5000 + (id / 2) as i64);
                        let mut rng = Rng::new(77 + id / 2);
                        let mut by = [0, 1].map(|p| Search::new(&e, nets[p], PvConfig { max_nodes: 5 * count as usize / 2, corner: [live as u8 * 2; 2], lead_at: live as u32 * 256, ..PvConfig::default() }));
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
                                let t = Instant::now();
                                let k = by[p].iterate_batched(&s, count as u32, 1, None, &r[p], flight, flight / 4, 2).0;
                                lines[p].fetch_add(k as u64, Relaxed);
                                longest[p].fetch_max(t.elapsed().as_micros() as u64, Relaxed);
                                let v: Vec<(RawTurn, u32)> = by[p].root()[seat].iter().map(|a| (a.0, a.1)).collect();
                                pair[seat] = pick(&v, w, &mut rng);
                            }
                            moves.fetch_add(1, Relaxed);
                            e.step(&mut s, &pair);
                            for q in by.iter_mut() { q.advance(&pair[0], &pair[1]); }
                        }
                        let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as i8;
                        let z = if id % 2 == 0 { z } else { -z };
                        let mut done = res.lock().unwrap();
                        done.push((id, z));
                        // only pairs with both games in count, so that short games do not lead
                        let mut by = std::collections::HashMap::<u64, (u32, f64)>::new();
                        for (id, z) in done.iter() { let e = by.entry(id / 2).or_insert((0, 0.0)); e.0 += 1; e.1 += (1.0 + *z as f64) / 4.0; }
                        let v: Vec<f64> = by.values().filter(|v| v.0 == 2).map(|v| v.1).collect();
                        let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
                        let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() as f64 - 1.0).max(1.0)).sqrt();
                        let mv = moves.load(Relaxed).max(1);
                        println!("{} games ({} pairs): big {:.1}% +- {:.1}; won {} drew {} lost {}; lines a move big {}k small {}k; longest move {:.0} and {:.0} ms ({:.0} s)", done.len(), v.len(), 100.0 * m, 196.0 * sd / (v.len().max(1) as f64).sqrt(), done.iter().filter(|r| r.1 > 0).count(), done.iter().filter(|r| r.1 == 0).count(), done.iter().filter(|r| r.1 < 0).count(), lines[0].load(Relaxed) / mv / 1000, lines[1].load(Relaxed) / mv / 1000, longest[0].load(Relaxed) as f64 / 1e3, longest[1].load(Relaxed) as f64 / 1e3, t0.elapsed().as_secs_f64());
                    }
                });
            }
        });
        println!("finished");
        return;
    }
    if a[0] == "livecmp" {
        // livecmp MAP SMALL.json BIG.json SMALLMODELS BIGMODELS MS POSITIONS SPEC...: the searches of
        // SPEC taken in turn on the same positions. SPEC: s|b,today|ane|gpu,THREADS,fast|plain[,FLIGHT,LEAST,DEEP]
        let big = PvNet::load(std::path::Path::new(&a[3])).expect("big");
        let nets = [&net, &big];
        let (ms, positions): (u64, u64) = (a[6].parse().unwrap(), a[7].parse().unwrap());
        let specs: Vec<Vec<String>> = a[8..].iter().map(|v| v.split(',').map(String::from).collect()).collect();
        let easy = PvNet::load(std::path::Path::new("../victories/field-marshal/models/pv/arena-21.json")).or_else(|| PvNet::load(std::path::Path::new("arena-21.json"))).expect("set-up net");
        let mut readers: std::collections::HashMap<String, Box<dyn Reader>> = std::collections::HashMap::new();
        for v in &specs {
            let w = (v[0] == "b") as usize;
            let key = format!("{},{}", v[0], v[1]);
            if v[1] == "today" || readers.contains_key(&key) { continue; }
            let r: Box<dyn Reader> = if v[1] == "ane" { Box::new(OnAne::new(nets[w], &a[4 + w], 8, &[64, 128, 256, 512], 0)) } else { Box::new(OnGpu::new(nets[w], true, 8, 256)) };
            readers.insert(key, r);
        }
        let mut got: Vec<Vec<f64>> = vec![Vec::new(); specs.len()];
        for k in 0..positions {
            let mut g = midway(&e, &net, &easy, 300 + k);
            while g.s.result.is_none() && !(0..2).any(|x| g.s.fighters[x].alive && g.s.fighters[x].state == FState::Idle) { e.step(&mut g.s, &[RawTurn::IDLE; 2]); }
            if g.s.result.is_some() { continue; }
            for j in 0..specs.len() {
                // another one first each time
                let i = (j + k as usize) % specs.len();
                let v = &specs[i];
                victris_engine::pvsearch::FAST.store(v[3] == "fast", Relaxed);
                victris_engine::pvsearch::fast_core();
                let n_of = |i: usize, d: usize| v.get(i).map_or(d, |x| x.parse().unwrap());
                let mut q = Search::new(&e, nets[(v[0] == "b") as usize], PvConfig::default());
                let t = Instant::now();
                let until = Some(t + std::time::Duration::from_millis(ms));
                let threads = n_of(2, 4);
                let n = match readers.get(&format!("{},{}", v[0], v[1])) {
                    None => q.iterate_threads(&g.s, u32::MAX, threads, until),
                    Some(r) => q.iterate_batched(&g.s, u32::MAX, threads, until, r.as_ref(), n_of(4, 256), n_of(5, 48), n_of(6, 2)).0,
                };
                got[i].push(n as f64 / t.elapsed().as_secs_f64() / 1e3);
            }
        }
        for (v, g) in specs.iter().zip(got.iter_mut()) {
            g.sort_by(|a, b| a.partial_cmp(b).unwrap());
            println!("{:34} {:5.0}k lines a second (middle), mean {:5.0}k, {:.0}k to {:.0}k", v.join(","), g[g.len() / 2], g.iter().sum::<f64>() / g.len() as f64, g[0], g[g.len() - 1]);
        }
        return;
    }
    if a[0] == "lessons" {
        // lessons MAP NET.json OUTDIR THREADS GAMES_AT_ONCE LINES FIRST_ID HOURS: azgen's self-play (both sides see everything,
        // one search for both, --open 12 --wander 0.25 --wide 0.25), every position read on the GPU. Each game is written as
        // it ends, so stopping loses only those being played. Ends by itself after HOURS, or when OUTDIR/stop exists.
        use victris_engine::azdata::{shares_earned, GameLog, TickLog};
        let dir = std::path::PathBuf::from(&a[3]);
        std::fs::create_dir_all(&dir).unwrap();
        let (threads, at_once, lines, first): (usize, usize, u32, u64) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap(), a[7].parse().unwrap());
        let hours: f64 = a[8].parse().unwrap();
        // LIVE=1: with the live bots' shots round corners, off one wall and led (columns, pillars); LEAD=1: the led ones alone (open map)
        let (live, led) = (std::env::var("LIVE").is_ok_and(|v| v == "1"), std::env::var("LEAD").is_ok_and(|v| v == "1"));
        assert!(!live || a[1] != "arena-21", "LIVE is for columns and pillars, LEAD for the open map");
        let g = Gpu::open(&net, true);
        let (next, t0) = (AtomicU64::new(first), Instant::now());
        let (ended, positions, ran, results) = (AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)]);
        let over = std::sync::atomic::AtomicBool::new(false);
        let (drain, left) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicUsize::new(threads));
        // CAP: positions a tree may hold (else 5/2 of LINES). MEM: GB this run may use: above it memory that was freed is given
        // back, and if that is not enough no new game starts until enough have ended (a tenth fewer at once from then on).
        let env = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<f64>().ok());
        let (cap, mem) = (env("CAP").map_or(5 * lines as usize / 2, |v| v as usize), env("MEM").unwrap_or(6.0));
        // QUICK=N: only DEEP of the positions (0.25) get the LINES lines and teach the moves; the others are searched with N lines, to
        // play on and for the score alone (their shares are saved as nothing)
        let (quick, deep_of) = (env("QUICK").map_or(0, |v| v as u32), (env("DEEP").unwrap_or(0.25) * 1000.0) as usize);
        let most = std::sync::atomic::AtomicUsize::new(at_once.div_ceil(threads));
        let file = |k: u64| std::fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("g{:04}.az", k))).unwrap();
        let out = std::sync::Mutex::new((file(first / 500), first / 500));
        std::thread::scope(|sc| {
            for _ in 0..threads { sc.spawn(|| {
                struct One<'a> { s: State, rng: Rng, by: Search<'a>, log: GameLog, done: u32, on: bool, want: u32 }
                let room = most.load(Relaxed);
                let mut games: Vec<One> = Vec::new();
                let mut slot = g.slot(2 * room);
                let (mut x, mut lo) = (Inputs::default(), [0.0f32; 2 * CLASSES]);
                let mut asked: Vec<usize> = Vec::new();
                while !over.load(Relaxed) {
                    // OUTDIR/drain: no new games, ends when those being played have ended
                    if drain.load(Relaxed) && games.is_empty() { break; }
                    while games.len() < most.load(Relaxed) && !drain.load(Relaxed) {
                        let id = next.fetch_add(1, Relaxed);
                        let seed = 7_000_000_000 + id as i64;
                        games.push(One { s: e.new_match(seed), rng: Rng::new(id.wrapping_mul(1_000_003).wrapping_add(17)), by: Search::new(&e, &net, PvConfig { even_root: 0.25, max_nodes: cap, corner: [live as u8 * 2; 2], lead_at: (live || led) as u32 * 256, ..PvConfig::default() }), log: GameLog { seed, z: 0, ticks: Vec::new() }, done: 0, on: false, want: lines });
                    }
                    asked.clear();
                    let mut mine = 0u64;
                    for (i, o) in games.iter_mut().enumerate() {
                        while o.s.result.is_none() && !(0..2).any(|f| o.s.fighters[f].alive && o.s.fighters[f].state == FState::Idle) {
                            e.step(&mut o.s, &[RawTurn::IDLE; 2]);
                            o.log.ticks.push(TickLog { turns: [RawTurn::IDLE; 2], q: None, pol: None, guess: [None; 2] });
                            o.by.advance(&RawTurn::IDLE, &RawTurn::IDLE);
                        }
                        if o.s.result.is_some() { continue; }
                        if !o.on { o.by.begin(&o.s); (o.on, o.done) = (true, 0); if quick > 0 { o.want = if o.rng.below(1000) < deep_of { lines } else { quick }; } }
                        while o.done < o.want {
                            o.done += 1;
                            mine += 1;
                            if let Some(s) = o.by.down(&o.s) {
                                for f in 0..2 { encode(&e, &s, f, &mut x); slot.put(&x, net.n_in); }
                                asked.push(i);
                                break;
                            }
                        }
                    }
                    ran.fetch_add(mine, Relaxed);
                    if slot.n > 0 {
                        unsafe { slot_go(g.p, slot.p, slot.n as i32); slot_wait(slot.p); }
                        for (k, i) in asked.iter().enumerate() {
                            let (u, v) = (slot.out(2 * k, g.out), slot.out(2 * k + 1, g.out));
                            lo[..CLASSES].copy_from_slice(&u[1..]);
                            lo[CLASSES..].copy_from_slice(&v[1..]);
                            games[*i].by.up([u[0], v[0]], &lo);
                        }
                        slot.n = 0;
                    }
                    for o in games.iter_mut() {
                        if o.s.result.is_none() && o.on && o.done == o.want {
                            let v = [0, 1].map(|f| o.by.root()[f].iter().map(|a| (a.0, a.1)).collect::<Vec<(RawTurn, u32)>>());
                            let w = if o.s.tick < 12 { 1.0 } else { 0.25 };
                            let pair = [pick(&v[0], w, &mut o.rng), pick(&v[1], w, &mut o.rng)];
                            // the visits each turn earned, without those it only got because the root looks wider here (even_root)
                            let k = o.by.root_earned();
                            o.log.ticks.push(TickLog { turns: pair, q: Some(o.by.value()), pol: Some(if o.want == lines { [shares_earned(&k[0]), shares_earned(&k[1])] } else { [[0; CLASSES]; 2] }), guess: [None; 2] });
                            e.step(&mut o.s, &pair);
                            o.by.advance(&pair[0], &pair[1]);
                            o.on = false;
                        }
                    }
                    games.retain_mut(|o| {
                        if o.s.result.is_none() { return true; }
                        o.log.z = victris_engine::pvsearch::outcome(&o.s).unwrap_or(0.0) as i8;
                        let mut b = Vec::new();
                        o.log.write(&mut b);
                        let n = ended.fetch_add(1, Relaxed) + 1;
                        positions.fetch_add(o.log.ticks.iter().filter(|t| t.pol.is_some()).count() as u64, Relaxed);
                        results[(o.log.z + 1) as usize].fetch_add(1, Relaxed);
                        let mut f = out.lock().unwrap();
                        // a file for every 500 games
                        let k = (first + n - 1) / 500;
                        if k != f.1 { *f = (file(k), k); }
                        std::io::Write::write_all(&mut f.0, &b).unwrap();
                        false
                    });
                }
                left.fetch_sub(1, Relaxed);
            }); }
            let (mut was, mut at) = (0u64, Instant::now());
            while !over.load(Relaxed) {
                for k in 0..60 {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if k % 5 == 4 && footprint() > mem {
                        let had = footprint();
                        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0); }
                        if footprint() > mem {
                            let m = most.load(Relaxed);
                            most.store((m * 9 / 10).max(4), Relaxed);
                        }
                        println!("  memory {had:.1} GB, {:.1} after giving back what was free; {} games a thread from now on", footprint(), most.load(Relaxed));
                    }
                    if dir.join("drain").exists() { drain.store(true, Relaxed); }
                    if left.load(Relaxed) == 0 { over.store(true, Relaxed); break; }
                    if dir.join("stop").exists() || t0.elapsed().as_secs_f64() > hours * 3600.0 { over.store(true, Relaxed); break; }
                }
                let (r, n, p) = (ran.load(Relaxed), ended.load(Relaxed), positions.load(Relaxed));
                println!("{:.1} GB, {:.0} s: {n} games, {p} positions, {:.0}k lines a second; seat 0 won {}, drew {}, lost {}", footprint(), t0.elapsed().as_secs_f64(), (r - was) as f64 / at.elapsed().as_secs_f64() / 1e3, results[2].load(Relaxed), results[1].load(Relaxed), results[0].load(Relaxed));
                (was, at) = (r, Instant::now());
            }
        });
        return;
    }
    if a[0] == "match" {
        // match MAP A.json B.json PAIRS THREADS LINES [LINES_B]: every start played twice, seats swapped
        let other = PvNet::load(std::path::Path::new(&a[3])).expect("net B");
        let (pairs, threads, lines): (u64, usize, u32) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
        let most_lines = [lines, a.get(7).map_or(lines, |v| v.parse().unwrap())];
        let nets = [&net, &other];
        let gpus = [Gpu::open(&net, true), Gpu::open(&other, true)];
        // FIRST=PAIR: starts from that pair on, for more games that are not the same ones again
        let from: u64 = std::env::var("FIRST").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        // LIVE=1: with the shots the live bots have on columns and pillars (round corners, off one wall, led)
        let live = std::env::var("LIVE").is_ok_and(|v| v == "1");
        let led = live || std::env::var("LEAD").is_ok_and(|v| v == "1"); // LEAD=1: the led shots alone (open map)
        let (next, t0) = (AtomicU64::new(2 * from), Instant::now());
        // RATE=SECONDS: only how many lines a second it runs, between a third of that time and its end
        let ran = AtomicU64::new(0);
        let res: Vec<(u64, i8)> = std::thread::scope(|sc| {
            if let Some(secs) = std::env::var("RATE").ok().and_then(|v| v.parse::<f64>().ok()) {
                let ran = &ran;
                sc.spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs_f64(secs / 3.0));
                    let (n, t) = (ran.load(Relaxed), Instant::now());
                    std::thread::sleep(std::time::Duration::from_secs_f64(secs * 2.0 / 3.0));
                    println!("{threads} threads of {most_at} games, {lines} lines a move: {:.0}k lines a second", (ran.load(Relaxed) - n) as f64 / t.elapsed().as_secs_f64() / 1e3, most_at = std::env::var("AT_ONCE").unwrap_or_default());
                    std::process::exit(0);
                });
            }
            let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
                struct Duel<'a> { id: u64, s: State, rng: Rng, by: [Search<'a>; 2], done: [u32; 2], on: bool }
                let open = |id: u64| {
                    // (a won game's tree keeps growing: 500 games at once took 21 GB without the bound)
                    let cfg = || PvConfig { max_nodes: 6000.max(6 * lines as usize), corner: [live as u8 * 2; 2], lead_at: led as u32 * 256, ..PvConfig::default() };
                    Duel { id, s: e.new_match(5000 + (id / 2) as i64), rng: Rng::new(77 + id / 2), by: [Search::new(&e, nets[0], cfg()), Search::new(&e, nets[1], cfg())], done: [0; 2], on: false }
                };
                let most = (2 * pairs as usize).div_ceil(threads).min(std::env::var("AT_ONCE").ok().and_then(|v| v.parse().ok()).unwrap_or(160));
                let mut games: Vec<Duel> = Vec::new();
                let mut slots = [gpus[0].slot(2 * most), gpus[1].slot(2 * most)];
                let mut out = Vec::new();
                let (mut x, mut lo) = (Inputs::default(), [0.0f32; 2 * CLASSES]);
                let mut mine = 0u64;
                loop {
                    while games.len() < most {
                        let id = next.fetch_add(1, Relaxed);
                        if id >= 2 * (from + pairs) { break; }
                        games.push(open(id));
                    }
                    if games.is_empty() { break; }
                    let mut asked: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
                    ran.fetch_add(std::mem::take(&mut mine), Relaxed);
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
                                mine += 1;
                                if let Some(s) = g.by[p].down(&g.s) {
                                    for f in 0..2 { encode(&e, &s, f, &mut x); slots[p].put(&x, nets[p].n_in); }
                                    asked[p].push(i);
                                    break;
                                }
                            }
                        }
                    }
                    for p in 0..2 { if slots[p].n > 0 { unsafe { slot_go(gpus[p].p, slots[p].p, slots[p].n as i32) }; } }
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
    let (secs, threads, half): (f64, usize, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let iters: u32 = a.get(6).map_or(400, |v| v.parse().unwrap());
    let wide = a.get(7).is_some_and(|v| v == "wide");
    let c = Count { lines: 0.into(), positions: 0.into(), games: 0.into(), sum: 0.into(), trips: 0.into(), gpu_ns: 0.into() };
    let next = AtomicU64::new(1);
    let gpu = (a[0] == "gpu").then(|| Gpu::open(&net, wide));
    let easy = PvNet::load(std::path::Path::new("../victories/field-marshal/models/pv/arena-21.json")).expect("set-up net");
    // the clock starts when every thread has its games; the first quarter is not counted (trees fill up)
    let ready = std::sync::Barrier::new(threads + 1);
    let clock = std::sync::OnceLock::new();
    let warm = secs * 0.25;
    let t_open = Instant::now();
    let mark = std::sync::Mutex::new(None);
    let snap = || (clock.get().unwrap_or(&t_open).elapsed().as_secs_f64(), c.lines.load(Relaxed), c.positions.load(Relaxed), c.trips.load(Relaxed), c.gpu_ns.load(Relaxed));
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let mut x = Inputs::default();
                let mut p = Pass::default();
                match gpu {
                    None => {
                        let mut g = midway(&e, &net, &easy, next.fetch_add(1, Relaxed));
                        let mut lo = [0.0f32; 2 * CLASSES];
                        ready.wait();
                        let start = *clock.get_or_init(Instant::now);
                        while start.elapsed().as_secs_f64() < secs {
                            for _ in 0..200 {
                                let s = g.to_reading(&e, &net, iters, &c, &next);
                                let mut v = [0.0; 2];
                                for f in 0..2 {
                                    encode(&e, &s, f, &mut x);
                                    net.forward(&x, &mut p);
                                    v[f] = p.g;
                                    lo[f * CLASSES..(f + 1) * CLASSES].copy_from_slice(&p.logits);
                                }
                                g.search.up(v, &lo);
                            }
                        }
                    }
                    Some(gpu) => {
                        let mut halves: Vec<(Vec<Game>, Slot)> = (0..2).map(|_| ((0..half).map(|_| midway(&e, &net, &easy, next.fetch_add(1, Relaxed))).collect(), gpu.slot(2 * half))).collect();
                        let mut lo = [0.0f32; 2 * CLASSES];
                        ready.wait();
                        let start = *clock.get_or_init(Instant::now);
                        while start.elapsed().as_secs_f64() < secs {
                            for (games, slot) in halves.iter_mut() {
                                if slot.n > 0 {
                                    let t = unsafe { slot_wait(slot.p) };
                                    c.trips.fetch_add(1, Relaxed);
                                    c.gpu_ns.fetch_add((t * 1e9) as u64, Relaxed);
                                    for (i, g) in games.iter_mut().enumerate() {
                                        let (u, v) = (slot.out(2 * i, gpu.out), slot.out(2 * i + 1, gpu.out));
                                        lo[..CLASSES].copy_from_slice(&u[1..]);
                                        lo[CLASSES..].copy_from_slice(&v[1..]);
                                        g.search.up([u[0], v[0]], &lo);
                                    }
                                    slot.n = 0;
                                }
                                for g in games.iter_mut() {
                                    let s = g.to_reading(&e, &net, iters, &c, &next);
                                    for f in 0..2 {
                                        encode(&e, &s, f, &mut x);
                                        slot.put(&x, net.n_in);
                                    }
                                }
                                unsafe { slot_go(gpu.p, slot.p, slot.n as i32) };
                            }
                        }
                        for (_, slot) in &halves { unsafe { slot_wait(slot.p) }; }
                    }
                }
            });
        }
        ready.wait();
        clock.get_or_init(Instant::now);
        std::thread::sleep(std::time::Duration::from_secs_f64(warm));
        *mark.lock().unwrap() = Some(snap());
        std::thread::sleep(std::time::Duration::from_secs_f64((secs - warm).max(0.0) * 0.98));
        let (a0, b0) = (mark.lock().unwrap().unwrap(), snap());
        let t = b0.0 - a0.0;
        println!("{} {}x{} {} threads, {} games at once, {} lines a tick: {:.0}k lines a second, {:.0} positions a second, GPU busy {:.0}% ({} trips), games ended {}", a[0], net.h1, net.h2, threads, if gpu.is_some() { 2 * half * threads } else { threads }, iters, (b0.1 - a0.1) as f64 / t / 1e3, (b0.2 - a0.2) as f64 / t, 100.0 * (b0.4 - a0.4) as f64 / 1e9 / t, b0.3 - a0.3, c.games.load(Relaxed));
    });
}
