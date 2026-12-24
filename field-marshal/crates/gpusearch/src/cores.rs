//! The search's batches without the graphics chip: threads on the processor's slow cores play the turns, write the network's inputs
//! down and make the lists of turns, and the Neural Engine runs the network between (`Judge`). The graphics chip and the fast cores
//! have nothing to do with it, so they are there for others: for the other bots.
//!
//! A batch goes through three steps, the first and the last in pieces of `PIECE` positions that any thread takes: the boards, the network,
//! the lists. Its values are there after the second (`Chip::early`). The thread that has done a batch's last board sees to the network
//! itself, and only waits meanwhile, so there are a few more threads than cores that are meant to work.

use crate::corenet::{half, whole};
use crate::flow::{buckets, part_len, parts, silence, Chip, FlowHow, GAsk, GGot, Kid, Lost, PATIENT, SLOTS};
use crate::tree::{GAct, GNode};
use crate::{rank, GAims, GPos, RawTables, Tables, OUT};
use std::cell::UnsafeCell;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;
use victris_engine::pvnet::{Inputs, Pass, PvNet, IN};

/// Boards that a model of the Neural Engine takes at a time.
pub const PLACE_VIEWS: usize = 512;

/// Runs the network for the boards of a place, half floats in and out.
pub trait Judge: Send + Sync {
    /// Where place `place` (one of `SLOTS`) has its boards, `IN` numbers each, and how many numbers it is from one to the next.
    fn boards(&self, place: usize) -> (*mut u16, usize);
    /// Where what is said of them will be, `OUT` numbers each.
    fn said(&self, place: usize) -> (*const u16, usize);
    /// The network of map `map` reads the first `n` boards of the place. The thread waits for it. False: it could not.
    fn run(&self, map: usize, place: usize, n: usize) -> bool;
    /// How many boards it reads at a time, whether they are there or not. 0: only those that are.
    fn at_once(&self) -> usize {
        0
    }
}

/// The networks on the threads' own cores, for machines without a Neural Engine: tests, and measuring in the cloud.
pub struct Nets {
    nets: Vec<PvNet>,
    views: usize,
    x: Mem<u16>,
    y: Mem<u16>,
    /// for tests: `Judge::at_once`
    pub at_once: usize,
    /// for tests: while it is set every run fails
    pub fails: Option<&'static AtomicBool>,
    /// for tests: how many milliseconds later than it could the next run answers
    pub late: Option<&'static AtomicU32>,
}
unsafe impl Send for Nets {}
unsafe impl Sync for Nets {}
impl Nets {
    /// For batches of up to `size` positions.
    pub fn new<'a>(nets: impl IntoIterator<Item = &'a PvNet>, size: usize) -> Nets {
        let views = 2 * size;
        Nets { nets: nets.into_iter().cloned().collect(), views, x: Mem::new(views * SLOTS * IN), y: Mem::new(views * SLOTS * OUT), at_once: 0, fails: None, late: None }
    }
}
impl Judge for Nets {
    fn boards(&self, place: usize) -> (*mut u16, usize) {
        (self.x.at(place * self.views * IN), IN)
    }
    fn said(&self, place: usize) -> (*const u16, usize) {
        (self.y.at(place * self.views * OUT), OUT)
    }
    fn run(&self, map: usize, place: usize, n: usize) -> bool {
        if let Some(ms) = self.late.map(|l| l.swap(0, Relaxed)).filter(|ms| *ms > 0) { std::thread::sleep(std::time::Duration::from_millis(ms as u64)); }
        // SAFETY: from here until it returns the place is this thread's.
        let (x, y) = unsafe { (std::slice::from_raw_parts(self.boards(place).0, n * IN), std::slice::from_raw_parts_mut(self.said(place).0 as *mut u16, n * OUT)) };
        let (mut inputs, mut p) = (Inputs::default(), Pass::default());
        for (x, y) in x.chunks_exact(IN).zip(y.chunks_exact_mut(OUT)) {
            inputs.n = 0;
            for (i, v) in x.iter().enumerate().filter(|(_, v)| **v & 0x7fff != 0) {
                (inputs.idx[inputs.n], inputs.val[inputs.n]) = (i as u16, whole(*v));
                inputs.n += 1;
            }
            (inputs.n0, inputs.n1) = (inputs.n, inputs.n);
            self.nets[map].forward(&inputs, &mut p);
            y[0] = half(p.g);
            for (y, l) in y[1..].iter_mut().zip(&p.logits) { *y = half(*l); }
        }
        !self.fails.is_some_and(|f| f.load(Relaxed))
    }
    fn at_once(&self) -> usize {
        self.at_once
    }
}

/// The Neural Engine of a Mac, with the networks as compiled Core ML models (`nine.m`).
#[cfg(gpusearch)]
struct Engine(*mut std::ffi::c_void);
#[cfg(gpusearch)]
extern "C" {
    fn gm_rows(paths: *const *const std::ffi::c_char, maps: i32, n_in: i32, out: i32, views: i32, places: i32) -> *mut std::ffi::c_void;
    fn gm_rows_close(q: *mut std::ffi::c_void);
    fn gm_rows_ptr(q: *mut std::ffi::c_void, place: i32, side: i32) -> *mut u16;
    fn gm_rows_row(q: *mut std::ffi::c_void, side: i32) -> i32;
    fn gm_rows_run(q: *mut std::ffi::c_void, map: i32, place: i32) -> i32;
}
// SAFETY: Core ML runs a model for several threads at once, and each has a place of its own.
#[cfg(gpusearch)]
unsafe impl Send for Engine {}
#[cfg(gpusearch)]
unsafe impl Sync for Engine {}
#[cfg(gpusearch)]
impl Engine {
    fn open(models: &[String]) -> Result<Engine, String> {
        let paths: Vec<_> = models.iter().map(|p| std::ffi::CString::new(p.as_str()).unwrap()).collect();
        let paths: Vec<_> = paths.iter().map(|p| p.as_ptr()).collect();
        let q = unsafe { gm_rows(paths.as_ptr(), paths.len() as i32, IN as i32, OUT as i32, PLACE_VIEWS as i32, SLOTS as i32) };
        if q.is_null() { Err("the Neural Engine does not take the networks".into()) } else { Ok(Engine(q)) }
    }
}
#[cfg(gpusearch)]
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { gm_rows_close(self.0) }
    }
}
#[cfg(gpusearch)]
impl Judge for Engine {
    fn boards(&self, place: usize) -> (*mut u16, usize) {
        unsafe { (gm_rows_ptr(self.0, place as i32, 0), gm_rows_row(self.0, 0) as usize) }
    }
    fn said(&self, place: usize) -> (*const u16, usize) {
        unsafe { (gm_rows_ptr(self.0, place as i32, 1), gm_rows_row(self.0, 1) as usize) }
    }
    fn run(&self, map: usize, place: usize, _: usize) -> bool {
        unsafe { gm_rows_run(self.0, map as i32, place as i32) == 1 }
    }
    fn at_once(&self) -> usize {
        PLACE_VIEWS
    }
}

/// Such a chip with the Neural Engine of this machine: its models are `MAP.whole.v512.mlmodelc` in folder `models`. Err, in words: it cannot be had here.
pub fn open(maps: Vec<(&PvNet, Tables)>, how: &FlowHow, models: &std::path::Path, threads: usize, leaves: rank::Leaves, silent: &'static AtomicBool) -> Result<Cores, String> {
    #[cfg(gpusearch)]
    {
        let paths: Vec<String> = maps.iter().map(|m| models.join(format!("{}.whole.v{PLACE_VIEWS}.mlmodelc", m.0.map)).to_string_lossy().to_string()).collect();
        if let Some(p) = paths.iter().find(|p| !std::path::Path::new(p).exists()) { return Err(format!("{p} is not there")); }
        let mut c = Cores::new(maps, how, PLACE_VIEWS / 2, Box::new(Engine::open(&paths)?), threads, leaves)?.silent_while(silent);
        c.touch();
        Ok(c)
    }
    #[cfg(not(gpusearch))]
    {
        let _ = (maps, how, models, threads, leaves, silent);
        Err("built without the Neural Engine".into())
    }
}

/// Positions a piece (`CORES_PIECE` in `cores.cpp`).
const PIECE: usize = 32;
/// How full a run of the network is meant to be, as in `gpu`.
const FULL: f64 = 0.92;
/// Seconds after which a batch counts as lost, as in `gpu`, and the same for the first one after a rest.
const PATIENCE: f64 = 0.06;
const COLD: f64 = 0.25;
/// Looks a thread takes for something to do before it goes to sleep: some 20 microseconds, about what waking it would take.
const LOOKS: u32 = 1500;

/// `CoresKept` in `cores.cpp`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Kept {
    head: [u32; 4],
    out: [u16; OUT],
}
/// `CoresJob` in `cores.cpp`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Job {
    w: *const RawTables,
    aim: *const GAims,
    asks: *const GAsk,
    got: *mut GGot,
    pos: *mut GPos,
    acts: *mut GAct,
    n_acts: *const AtomicU32,
    rows: *const AtomicU32,
    row: *mut i32,
    name: *mut [u32; 2],
    said: *mut u16,
    x: *mut u16,
    y: *const u16,
    x_row: usize,
    y_row: usize,
    kept: *mut Kept,
    mask: u32,
    salt: u32,
    n_in: u32,
    acts_end: u32,
    even: f32,
}
extern "C" {
    fn gs_cores_make(j: *const Job, from: u32, to: u32);
    fn gs_cores_values(j: *const Job, n: u32);
    fn gs_cores_lists(j: *const Job, from: u32, to: u32);
}

/// Memory that the threads and the search share, all zero at first. Who may write where: a batch's own part is its threads' from `start`
/// until the state says that they are done with it, and the search's otherwise.
struct Mem<T> {
    p: *mut T,
    len: usize,
}
impl<T> Mem<T> {
    fn layout(len: usize) -> std::alloc::Layout {
        std::alloc::Layout::array::<T>(len.max(1)).and_then(|l| l.align_to(128)).expect("the memory of a search")
    }
}
impl<T: Copy> Mem<T> {
    fn new(len: usize) -> Mem<T> {
        let l = Mem::<T>::layout(len);
        // SAFETY: all of these are plain numbers, and as good at zero.
        let p = unsafe { std::alloc::alloc_zeroed(l) } as *mut T;
        if p.is_null() { std::alloc::handle_alloc_error(l); }
        Mem { p, len }
    }
    /// # Safety
    /// Nobody writes there meanwhile that the caller doesn't know of.
    #[allow(clippy::mut_from_ref)]
    unsafe fn all(&self) -> &mut [T] {
        std::slice::from_raw_parts_mut(self.p, self.len)
    }
    fn at(&self, i: usize) -> *mut T {
        assert!(i < self.len);
        unsafe { self.p.add(i) }
    }
}
impl<T> Drop for Mem<T> {
    fn drop(&mut self) {
        // SAFETY: `new` made it so.
        unsafe { std::alloc::dealloc(self.p as *mut u8, Mem::<T>::layout(self.len)) };
    }
}

/// Pieces to hand out, a word: which batch's (so that a thread that looked long ago takes none of a later one's), the next, and how many.
#[derive(Default)]
struct Pieces(AtomicU64);
impl Pieces {
    fn word(batch: u32, next: usize, of: usize) -> u64 {
        (batch as u64) << 32 | (next as u64) << 16 | of as u64
    }
    fn open(&self, batch: u32, of: usize) {
        self.0.store(Pieces::word(batch, 0, of), SeqCst);
    }
    /// None of `batch` any more, and none left of those before.
    fn close(&self, batch: u32) {
        self.0.store(Pieces::word(batch, 0, 0), SeqCst);
    }
    /// The same for a thread at work on `batch`, unless the search has given it up.
    fn open_if(&self, batch: u32, of: usize) -> bool {
        self.0.compare_exchange(Pieces::word(batch, 0, 0), Pieces::word(batch, 0, of), SeqCst, SeqCst).is_ok()
    }
    /// One of them, and which batch's.
    fn take(&self) -> Option<(u32, usize)> {
        let mut w = self.0.load(Acquire);
        loop {
            let (next, of) = (w >> 16 & 0xffff, w & 0xffff);
            if next >= of { return None; }
            match self.0.compare_exchange_weak(w, w + (1 << 16), SeqCst, Acquire) {
                Ok(_) => return Some(((w >> 32) as u32, next as usize)),
                Err(now) => w = now,
            }
        }
    }
}

const ASKED: u32 = 0;
const VALUED: u32 = 1;
const DONE: u32 = 2;
const FAILED: u32 = 3;
/// A batch's place.
#[repr(align(128))]
struct Place {
    // what is to be done
    make: Pieces,
    judge: Pieces,
    lists: Pieces,
    made: AtomicU32,
    listed: AtomicU32,
    state: AtomicU32,
    /// boards the network has to read; where the next list goes
    rows: AtomicU32,
    n_acts: AtomicU32,
    batch: AtomicU32,
    // written by the search while nothing is to be done
    job: UnsafeCell<Job>,
    w: UnsafeCell<RawTables>,
    n: AtomicU32,
    map: AtomicU32,
}

struct Work {
    judge: Box<dyn Judge>,
    size: usize,
    place: [Place; SLOTS],
    /// the place of the batch that has been out the longest
    first: AtomicU32,
    pos: Mem<GPos>,
    acts: Mem<GAct>,
    asks: Mem<GAsk>,
    got: Mem<GGot>,
    aim: Mem<GAims>,
    row: Mem<i32>,
    name: Mem<[u32; 2]>,
    said: Mem<u16>,
    kept: Mem<Kept>,
    /// threads that may be at work on something
    busy: AtomicU32,
    /// goes up whenever there is something new to do
    news: AtomicU32,
    asleep: AtomicU32,
    bed: (Mutex<()>, Condvar),
    quit: AtomicBool,
    // for measuring: runs of the network, boards in them, nanoseconds in them and in the pieces
    did: [AtomicU64; 4],
}
// SAFETY: see `Mem`; the words of `Place` say whose it is.
unsafe impl Send for Work {}
unsafe impl Sync for Work {}

impl Work {
    /// There is something new to do.
    fn ring(&self) {
        self.news.fetch_add(1, SeqCst);
        if self.asleep.load(SeqCst) > 0 {
            drop(self.bed.0.lock());
            self.bed.1.notify_all();
        }
    }
    /// Until there is something newer than `seen`.
    fn rest(&self, seen: u32) {
        for _ in 0..LOOKS {
            if self.news.load(Relaxed) != seen { return; }
            std::hint::spin_loop();
        }
        let mut bed = self.bed.0.lock().unwrap_or_else(|e| e.into_inner());
        self.asleep.fetch_add(1, SeqCst);
        while self.news.load(SeqCst) == seen { bed = self.bed.1.wait(bed).unwrap_or_else(|e| e.into_inner()); }
        self.asleep.fetch_sub(1, SeqCst);
    }
    /// One piece of work, the oldest batch's first; `network`: a run of the network may be it, which takes longer than any other.
    /// False: there is none.
    fn one(&self, network: bool) -> bool {
        self.busy.fetch_add(1, SeqCst);
        let first = self.first.load(Relaxed) as usize;
        let did = (0..SLOTS).any(|k| self.of((first + k) % SLOTS, network));
        self.busy.fetch_sub(1, SeqCst);
        did
    }
    fn of(&self, slot: usize, network: bool) -> bool {
        let p = &self.place[slot];
        // How many positions it has does not change while a piece of it is out. It may as soon as the piece is counted as done: a thread that is held up right there
        // must not look again, or it takes the next batch, only begun, for a finished one. And what comes after a piece is opened under the number that the piece
        // had: by now the search may have given that batch up.
        let (job, all) = (p.job.get(), || p.n.load(Relaxed));
        let span = |k: usize, n: u32| ((k * PIECE) as u32, (((k + 1) * PIECE) as u32).min(n));
        let last = |n: u32, done: &AtomicU32| {
            let k = done.fetch_add(1, AcqRel) + 1;
            #[cfg(test)]
            tests::held();
            k == n.div_ceil(PIECE as u32)
        };
        if let Some((_, k)) = p.lists.take() {
            let (from, n) = (Instant::now(), all());
            let (a, b) = span(k, n);
            unsafe { gs_cores_lists(job, a, b) };
            self.did[3].fetch_add(from.elapsed().as_nanos() as u64, Relaxed);
            if last(n, &p.listed) { p.state.store(DONE, Release); }
            return true;
        }
        if let Some((batch, _)) = network.then(|| p.judge.take()).flatten() {
            self.read(slot, batch);
            return true;
        }
        if let Some((batch, k)) = p.make.take() {
            let (from, n) = (Instant::now(), all());
            let (a, b) = span(k, n);
            unsafe { gs_cores_make(job, a, b) };
            self.did[3].fetch_add(from.elapsed().as_nanos() as u64, Relaxed);
            if last(n, &p.made) {
                p.judge.open_if(batch, 1);
                match network.then(|| p.judge.take()).flatten() {
                    Some((batch, _)) => self.read(slot, batch),
                    None => self.ring(),
                }
            }
            return true;
        }
        false
    }
    /// The network reads the boards of `batch`, and its values are known.
    fn read(&self, slot: usize, batch: u32) {
        let p = &self.place[slot];
        let (n, rows) = (p.n.load(Relaxed), p.rows.load(Acquire) as usize);
        if rows > 0 {
            let from = Instant::now();
            let ok = self.judge.run(p.map.load(Relaxed) as usize, slot, rows);
            for (d, v) in self.did.iter().zip([1, rows as u64, from.elapsed().as_nanos() as u64]) { d.fetch_add(v, Relaxed); }
            if !ok { return p.state.store(FAILED, Release); }
        }
        unsafe { gs_cores_values(p.job.get(), n) };
        // (before the lists can be: `DONE` comes after this)
        p.state.store(VALUED, Release);
        if p.lists.open_if(batch, (n as usize).div_ceil(PIECE)) { self.ring(); }
    }
}

pub struct Cores {
    work: Arc<Work>,
    threads: Vec<std::thread::JoinHandle<()>>,
    maps: Vec<Tables>,
    now: usize,
    nodes: Vec<GNode>,
    table: Vec<Kid>,
    max_acts: u32,
    even: f32,
    look_up: bool,
    /// boards of a position that the network read lately; those it was spared and all of them since `spared` was last asked
    each: f64,
    spared: (u64, u64),
    last: Instant,
    /// for tests: while it is set no batch is ever done
    silent: Option<&'static AtomicBool>,
    /// (`Chip::hasty`)
    hasty: Option<f64>,
}

impl Cores {
    /// `size`: most positions of a batch. `threads` of them, which leave as much to others as `leaves` says.
    pub fn new(mut maps: Vec<(&PvNet, Tables)>, how: &FlowHow, size: usize, judge: Box<dyn Judge>, threads: usize, leaves: rank::Leaves) -> Result<Cores, String> {
        if maps.is_empty() { return Err("no map".into()); }
        if let Some((net, _)) = maps.iter().find(|m| m.0.n_in != IN) { return Err(format!("a network of {} inputs", net.n_in)); }
        for (net, t) in &mut maps { t.told = net.reads_since(); }
        let (n, boards, views) = (how.max_nodes as usize, how.known as usize, 2 * size);
        assert!(size.div_ceil(PIECE) < 1 << 16 && (boards == 0 || boards.is_power_of_two()), "the number of boards that are kept must be a power of two");
        let none = || Job { w: std::ptr::null(), aim: std::ptr::null(), asks: std::ptr::null(), got: std::ptr::null_mut(), pos: std::ptr::null_mut(), acts: std::ptr::null_mut(), n_acts: std::ptr::null(), rows: std::ptr::null(), row: std::ptr::null_mut(), name: std::ptr::null_mut(), said: std::ptr::null_mut(), x: std::ptr::null_mut(), y: std::ptr::null(), x_row: 0, y_row: 0, kept: std::ptr::null_mut(), mask: 0, salt: 0, n_in: IN as u32, acts_end: 0, even: how.even };
        let place = std::array::from_fn(|_| Place { make: Pieces::default(), judge: Pieces::default(), lists: Pieces::default(), made: AtomicU32::new(0), listed: AtomicU32::new(0), state: AtomicU32::new(ASKED), rows: AtomicU32::new(0), n_acts: AtomicU32::new(0), batch: AtomicU32::new(0), job: UnsafeCell::new(none()), w: UnsafeCell::new(maps[0].1.raw()), n: AtomicU32::new(0), map: AtomicU32::new(0) });
        let work = Arc::new(Work {
            judge, size, place, first: AtomicU32::new(0),
            pos: Mem::new(n), acts: Mem::new((how.max_acts + how.own) as usize), asks: Mem::new(size * SLOTS), got: Mem::new(size * SLOTS), aim: Mem::new(1),
            row: Mem::new(views * SLOTS), name: Mem::new(views * SLOTS), said: Mem::new(views * SLOTS * OUT), kept: Mem::new(boards),
            busy: AtomicU32::new(0), news: AtomicU32::new(0), asleep: AtomicU32::new(0), bed: Default::default(), quit: AtomicBool::new(false), did: Default::default(),
        });
        let threads = (0..threads.max(1)).map(|_| {
            let work = work.clone();
            std::thread::Builder::new().name("search cores".into()).spawn(move || {
                let _spare = rank::spare(leaves);
                while !work.quit.load(Acquire) {
                    let seen = work.news.load(SeqCst);
                    if !work.one(true) { work.rest(seen); }
                }
            }).map_err(|e| e.to_string())
        }).collect::<Result<Vec<_>, _>>()?;
        let mut c = Cores { work, threads, maps: maps.into_iter().map(|m| m.1).collect(), now: 0, nodes: vec![GNode::default(); n], table: vec![Kid::default(); buckets(n)], max_acts: how.max_acts, even: how.even, look_up: true, each: 1.0, spared: (0, 0), last: Instant::now(), silent: None, hasty: None };
        c.clear();
        Ok(c)
    }
    /// All of the memory is there before the first search asks for it.
    #[cfg(gpusearch)]
    fn touch(&mut self) {
        fn all<T: Copy + Default>(m: &mut [T]) { m.iter_mut().for_each(|v| unsafe { std::ptr::write_volatile(v, T::default()) }); }
        let w = self.work.clone();
        // SAFETY: no batch is out.
        unsafe {
            all(w.pos.all());
            all(w.acts.all());
            for k in w.kept.all() { std::ptr::write_volatile(k, Kept { head: [0; 4], out: [0; OUT] }); }
        }
        all(&mut self.nodes);
        all(&mut self.table);
    }
    /// For tests: no batch comes back in time while `flag` is set.
    pub fn silent_while(mut self, flag: &'static AtomicBool) -> Cores {
        self.silent = Some(flag);
        self
    }
    fn is_silent(&self) -> bool {
        self.silent.is_some_and(|s| s.load(Relaxed))
    }
    /// Whether the batch in place `slot` is as far as `far`, after a wait of up to `wait` seconds, in which this thread lends a hand.
    fn wait(&mut self, slot: usize, far: u32, wait: f64) -> Result<bool, Lost> {
        // (a program that takes all cores for a second holds the threads up, and nothing is wrong with them: who has a time to end by waits until then)
        let ends = wait < PATIENT && self.hasty.is_none();
        let least = || if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        let patience = || if ends { f64::INFINITY } else { self.hasty.unwrap_or(0.0).max(least()) };
        if self.is_silent() { return silence(wait, patience()); }
        let state = || {
            let far = self.work.place[slot].state.load(Acquire);
            #[cfg(test)]
            tests::looked();
            far
        };
        let mut now = state();
        // (the core looks after every few lines, and the clock would cost it more than the look)
        if now < far && wait > 0.0 {
            let (from, patience) = (Instant::now(), patience());
            loop {
                // The clock first, then the look: another program may hold this thread up at any point, and what came meanwhile is not lost.
                let t = from.elapsed().as_secs_f64();
                now = state();
                if now >= far || t >= wait.min(patience) { break; }
                if !self.work.one(false) { std::hint::spin_loop(); }
            }
            if now < far && wait >= patience {
                rank::say(format!("gpu search: no answer of the slow cores and the Neural Engine in {:.0} ms", from.elapsed().as_secs_f64() * 1e3));
                return Err(Lost);
            }
        }
        if now == FAILED {
            rank::say("gpu search: the Neural Engine failed".into());
            return Err(Lost);
        }
        if now >= far { self.last = Instant::now(); }
        Ok(now >= far)
    }
}
impl Drop for Cores {
    fn drop(&mut self) {
        self.work.quit.store(true, Release);
        self.work.ring();
        for t in self.threads.drain(..) { let _ = t.join(); }
    }
}

impl Chip for Cores {
    fn turn_to(&mut self, map: usize) {
        self.now = map;
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        // (as with the graphics chip: the threads write only where a batch that is out has its positions and lists)
        let (pos, acts) = unsafe { (self.work.pos.all(), self.work.acts.all()) };
        (&mut self.nodes, pos, acts, &mut self.table)
    }
    fn tables(&mut self) -> &mut Tables {
        &mut self.maps[self.now]
    }
    fn aims(&mut self) -> &mut GAims {
        unsafe { &mut self.work.aim.all()[0] }
    }
    fn batch(&self) -> usize {
        self.work.size
    }
    fn good(&self) -> usize {
        (FULL * self.work.judge.at_once() as f64 / self.each.max(0.1)) as usize
    }
    fn clear(&mut self) {
        self.lists_from(parts(self.max_acts));
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        for (p, at) in self.work.place.iter().zip(at) { p.n_acts.store(at, Relaxed); }
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        let size = self.work.size;
        unsafe { &mut self.work.asks.all()[slot * size..][..size] }
    }
    fn start(&mut self, slot: usize, n: usize) {
        let (w, size) = (&*self.work, self.work.size);
        let (p, views) = (&w.place[slot], 2 * size);
        assert!(n > 0 && n <= size);
        let ((x, x_row), (y, y_row)) = (w.judge.boards(slot), w.judge.said(slot));
        // SAFETY: nothing of this place is out, so nobody else looks at it before the pieces are there to take.
        unsafe {
            *p.w.get() = self.maps[self.now].raw();
            *p.job.get() = Job {
                w: p.w.get(), aim: w.aim.at(0), asks: w.asks.at(slot * size), got: w.got.at(slot * size), pos: w.pos.p, acts: w.acts.p, n_acts: &p.n_acts, rows: &p.rows,
                row: w.row.at(slot * views), name: w.name.at(slot * views), said: w.said.at(slot * views * OUT), x, y, x_row, y_row,
                kept: if self.look_up && w.kept.len > 0 { w.kept.p } else { std::ptr::null_mut() }, mask: (w.kept.len as u32).wrapping_sub(1),
                salt: self.now as u32, n_in: IN as u32, acts_end: (slot as u32 + 1) * part_len(self.max_acts), even: self.even,
            };
        }
        let batch = p.batch.load(Relaxed).wrapping_add(1);
        for (a, v) in [(&p.batch, batch), (&p.n, n as u32), (&p.map, self.now as u32), (&p.made, 0), (&p.listed, 0), (&p.rows, 0), (&p.state, ASKED)] { a.store(v, Relaxed); }
        p.judge.close(batch);
        p.lists.close(batch);
        p.make.open(batch, n.div_ceil(PIECE));
        w.ring();
    }
    fn hasty(&mut self, patience: Option<f64>) {
        self.hasty = patience;
    }
    fn held_up(&self) -> bool {
        true
    }
    fn early(&self) -> bool {
        true
    }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let r = self.wait(slot, VALUED, wait);
        if r == Ok(true) {
            let p = &self.work.place[slot];
            let (new, n) = (p.rows.load(Relaxed) as u64, p.n.load(Relaxed) as u64);
            self.spared = (self.spared.0 + 2 * n - new, self.spared.1 + 2 * n);
            self.each += 0.1 * (new as f64 / n as f64 - self.each);
        }
        r
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let r = self.wait(slot, DONE, wait);
        if r == Ok(true) { self.work.first.store(((slot + 1) % SLOTS) as u32, Relaxed); }
        r
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        let size = self.work.size;
        unsafe { (&self.work.asks.all()[slot * size..][..size], &self.work.got.all()[slot * size..][..size]) }
    }
    fn back(&mut self) -> bool {
        let w = &*self.work;
        for p in &w.place {
            let batch = p.batch.load(Relaxed).wrapping_add(1);
            p.batch.store(batch, Relaxed);
            [&p.make, &p.judge, &p.lists].iter().for_each(|k| k.close(batch));
        }
        // (whoever took a piece before that is counted here)
        let from = Instant::now();
        while w.busy.load(SeqCst) > 0 {
            if from.elapsed().as_secs_f64() > 0.05 { return false; }
            std::hint::spin_loop();
        }
        w.first.store(0, Relaxed);
        !self.is_silent()
    }
    fn names(&self) -> bool {
        false
    }
    fn look_up(&mut self, on: bool) {
        self.look_up = on;
    }
    fn spared(&mut self) -> f64 {
        let (had, all) = std::mem::take(&mut self.spared);
        had as f64 / all.max(1) as f64
    }
    fn engine_did(&mut self) -> [f64; 4] {
        let did = &self.work.did;
        let of = |k: usize| did[k].swap(0, Relaxed) as f64;
        [of(0), of(1), of(2) * 1e-9, of(3) * 1e-9]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use victris_engine::Engine;

    /// Milliseconds that the next run of the network takes longer.
    static LATE: AtomicU32 = AtomicU32::new(0);
    /// The thread that counts this one of the next pieces as done stands still for 100 ms right after that, as when another program takes its core. 0: none does.
    static HELD: AtomicU32 = AtomicU32::new(0);
    pub(super) fn held() {
        if HELD.fetch_update(Relaxed, Relaxed, |k| k.checked_sub(1)) == Ok(1) { std::thread::sleep(Duration::from_millis(100)); }
    }
    /// The search's thread stands still for 100 ms after so many more looks at how far a batch is. 0: it does not.
    static LOOKS: AtomicU32 = AtomicU32::new(0);
    pub(super) fn looked() {
        if LOOKS.fetch_update(Relaxed, Relaxed, |k| k.checked_sub(1)) == Ok(1) { std::thread::sleep(Duration::from_millis(100)); }
    }
    /// One test at a time.
    static TURN: Mutex<()> = Mutex::new(());

    /// With a new match as position 0, and position 1 after it asked for in place 1 and there.
    fn cores(threads: usize) -> Cores {
        let (net, e) = (PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/columns-21.json")).unwrap().widened(), Engine::shipped("columns-21"));
        let mut read = Nets::new([&net], 64);
        read.late = Some(&LATE);
        let mut c = Cores::new(vec![(&net, Tables::new(&e, true).unwrap())], &FlowHow::with_room(20_000), 64, Box::new(read), threads, 0).unwrap();
        c.tree().1[0] = c.tables().pack(&e.new_match(3)).unwrap();
        ask(&mut c, 1, 1, 1);
        ended(&mut c, 1);
        c
    }
    /// `n` positions after the first one, the first of them position `id`.
    fn ask(c: &mut Cores, place: usize, id: u32, n: u32) {
        for k in 0..n { c.asks(place)[k as usize] = GAsk { id: id + k, from: 0, code: [0; 2] }; }
        c.start(place, n as usize);
    }

    /// Until that place's batch is done, without lending a hand.
    fn ended(c: &mut Cores, place: usize) {
        while !c.done(place, 0.0).unwrap() { std::thread::sleep(Duration::from_millis(1)); }
    }

    /// A thread is held up right after its piece, while the others finish the batch and the search puts the next one in its place.
    #[test]
    fn a_thread_that_is_held_up_does_not_end_the_next_batch() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = cores(3);
        // (two pieces to make, then two of lists: whoever is done with the first of those)
        HELD.store(3, Relaxed);
        ask(&mut c, 0, 2, 2 * PIECE as u32);
        ended(&mut c, 0);
        LATE.store(300, Relaxed);
        let begun = Instant::now();
        ask(&mut c, 0, 100, 1);
        ended(&mut c, 0);
        assert!(begun.elapsed() >= Duration::from_millis(300), "done after {:?}, before the network had read it", begun.elapsed());
    }

    /// A thread is held up in a batch that the search gives up on meanwhile. Nothing of that batch comes back to life when it goes on: its later pieces would be
    /// done while the place is another batch's, and counted there.
    #[test]
    fn a_batch_that_was_given_up_stays_so() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = cores(1);
        LATE.store(200, Relaxed);
        ask(&mut c, 0, 2, 1);
        while LATE.load(Relaxed) > 0 { std::thread::sleep(Duration::from_millis(1)); }
        assert!(!c.back(), "the thread is still at it");
        std::thread::sleep(Duration::from_millis(400));
        assert!(c.back());
        assert_eq!(c.work.place[0].state.load(Relaxed), VALUED, "its lists were made after all");
    }

    /// The search's own thread is held up right after a look, for longer than a batch may take, and the batch is there when it goes on.
    #[test]
    fn a_batch_that_came_while_the_search_was_held_up_is_not_lost() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = cores(1);
        for look in [1, 2] {
            LATE.store(20, Relaxed);
            ask(&mut c, 0, 1 + look, 1);
            LOOKS.store(look, Relaxed);
            assert_eq!(c.done(0, PATIENT), Ok(true), "held up after look {look}");
        }
    }
}
