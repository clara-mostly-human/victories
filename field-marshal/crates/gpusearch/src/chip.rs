//! What a search needs of the machine that works its positions out: a store for them, and batches that go out and come back. A `Chip` is the GPU (`gpu::Metal`), the
//! Neural Engine with threads on slow cores or threads alone (`cores::Cores`), or this processor one position after another (`Slow`, for tests).

use crate::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::offers::EVEN;
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};

/// A turn of a position's list: its share by the network, and in a tree the lines that took it and their results. `GAct` in `batch.h`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAct {
    pub code: u32,
    pub prior: f32,
    pub n: u32,
    pub w: f32,
}

/// How much a search may hold.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub positions: u32,
    /// turns on their lists
    pub turns: u32,
    /// boards whose numbers from the network are kept, so that one that looks the same again skips the network: a power of two, 160 bytes each. 0: none
    pub known: u32,
}
impl Room {
    /// (A position has about 45 turns for both fighters together.)
    pub fn new(positions: u32) -> Room {
        Room { positions, turns: (positions as u64 * 48 + 700_000 * SLOTS as u64).min(8 << 24) as u32 / 8 * 8, known: 0 }
    }
}

/// A position to work out: its number, the position before it and the turns between them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAsk {
    pub id: u32,
    pub from: u32,
    pub code: [u32; 2],
}
/// `GAsk::from` when there is none: the position is in place, only its answer is wanted.
pub const NONE: u32 = u32::MAX;

/// Its answer: the value, how the game stands, where its lists of turns start, how long they are and the shares they begin with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GGot {
    pub v: f32,
    pub result: u32,
    pub acts: [u32; 2],
    pub len: [u32; 2],
    /// the shares of each list's first turns as half floats
    pub first: [[u16; 4]; 2],
}

/// What `GGot::first` is to be, by the lists themselves.
pub fn first_shares(g: &GGot, turns: &[GAct]) -> [[u16; 4]; 2] {
    [0, 1].map(|x| std::array::from_fn(|k| corenet::half(if k < g.len[x] as usize { turns[g.acts[x] as usize + k].prior } else { -65504.0 })))
}

/// Batches that may be out at once. The store of lists has a part for each (`PARTS` in `batch.h`).
pub const SLOTS: usize = 4;
/// Where the first list begins: the root's own come before it (`LIST0` in `batch.h`).
const LIST0: u32 = 8 + 2 * 256;
/// Where the lists of each part begin when there are none.
pub(crate) fn parts(turns: u32) -> [u32; SLOTS] { std::array::from_fn(|p| if p == 0 { LIST0 } else { p as u32 * part_len(turns) }) }
/// `PART_LEN` in `batch.h`.
pub(crate) fn part_len(turns: u32) -> u32 { turns / SLOTS as u32 / 8 * 8 }

/// It may know several maps, one at a time.
pub trait Chip {
    /// The map whose rules, tables and network count from now on. Nothing may be out.
    fn turn_to(&mut self, map: usize);
    /// The positions as the kernels have them, and the turns on their lists.
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]);
    fn tables(&mut self) -> &mut Tables;
    fn aims(&mut self) -> &mut GAims;
    /// most positions of a batch
    fn batch(&self) -> usize;
    /// Positions that a batch had better have: one with fewer costs as much. 0: any number is as good.
    fn good(&self) -> usize { 0 }
    /// A new first position has been packed: every list of turns is forgotten, and the tables count as they are now.
    fn clear(&mut self);
    /// The tree was moved together: the next lists of each part go to `at`.
    fn lists_from(&mut self, at: [u32; SLOTS]);
    /// where the next batch's asks go (one of `SLOTS` places, by turns)
    fn asks(&mut self, slot: usize) -> &mut [GAsk];
    fn start(&mut self, slot: usize, n: usize);
    /// Batches that threads of this process make may be held up for a second by any other program, and a silence is no fault of theirs. While this is None, a wait
    /// with an end says no more than that nothing is there yet; with a number of seconds a batch counts as lost after that long.
    fn hasty(&mut self, _patience: Option<f64>) {}
    /// Whether the oldest batch is done, after a wait of up to `wait` seconds. Err: it took longer than a batch ever should, and was waited for as long as that.
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost>;
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]);
    /// Whether a batch's values come before its lists of turns: `valued` tells of the first, `done` of the second. The lists are made with the next batch, or by
    /// themselves at `flush`, for all batches whose values were taken by then.
    fn early(&self) -> bool { false }
    /// As `done`, for the values (`GGot::v` and `result`) of the oldest batch that hasn't given them.
    fn valued(&mut self, _slot: usize, _wait: f64) -> Result<bool, Lost> { Ok(false) }
    fn flush(&mut self) {}
    /// After a loss: whether nothing is out any more, so that the store may be used again. The boards kept from before (`Room::known`) are forgotten then.
    fn back(&mut self) -> bool;
    /// Twice a second while nothing is asked: the memory stays at hand.
    fn stay_ready(&mut self) {}
}

impl<C: Chip + ?Sized> Chip for Box<C> {
    fn turn_to(&mut self, map: usize) { (**self).turn_to(map) }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) { (**self).store() }
    fn tables(&mut self) -> &mut Tables { (**self).tables() }
    fn aims(&mut self) -> &mut GAims { (**self).aims() }
    fn batch(&self) -> usize { (**self).batch() }
    fn good(&self) -> usize { (**self).good() }
    fn clear(&mut self) { (**self).clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { (**self).lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { (**self).asks(slot) }
    fn start(&mut self, slot: usize, n: usize) { (**self).start(slot, n) }
    fn hasty(&mut self, patience: Option<f64>) { (**self).hasty(patience) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { (**self).done(slot, wait) }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { (**self).answers(slot) }
    fn early(&self) -> bool { (**self).early() }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { (**self).valued(slot, wait) }
    fn flush(&mut self) { (**self).flush() }
    fn back(&mut self) -> bool { (**self).back() }
    fn stay_ready(&mut self) { (**self).stay_ready() }
}

/// For `Chip::done`: as long as the chip thinks a batch may take.
pub const PATIENT: f64 = f64::MAX;

/// The chip gave no answer in time, or an error. What it was to write may still be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lost;

/// The GPU, for the maps of `maps`, with batches of up to `size` positions one after another. Err: this machine or this build cannot, in words. `silent`, for tests:
/// while it is set no batch comes back in time.
pub fn open(maps: Vec<(&PvNet, Tables)>, room: &Room, size: usize, silent: &'static AtomicBool) -> Result<Box<dyn Chip + Send>, String> {
    #[cfg(gpusearch)]
    return Ok(Box::new(gpu::Metal::open(maps, room, size)?.silent_while(silent)));
    #[cfg(not(gpusearch))]
    {
        let _ = (maps, room, size, silent);
        Err("built without Metal 4".into())
    }
}

/// A chip whose answers are held back, asked with `wait` when a batch may take `patience` seconds: the time goes by, and nothing comes.
pub(crate) fn silence(wait: f64, patience: f64) -> Result<bool, Lost> {
    // (awake, as when a real chip is silent: a Mac sleeps up to half as long again as it was asked to)
    let from = Instant::now();
    while from.elapsed().as_secs_f64() < wait.min(patience) { std::hint::spin_loop(); }
    if wait >= patience { Err(Lost) } else { Ok(false) }
}
/// How long that takes with `Slow`: as with the GPU.
const SILENCE: f64 = 0.06;

extern "C" {
    fn gs_batch_step(w: *const RawTables, pos: *mut GPos, asks: *const GAsk, got: *mut GGot, n: u32, idx: *mut u16, val: *mut f32, cnt: *mut u16);
    fn gs_batch_lists(w: *const RawTables, pos: *const GPos, aim: *const GAims, asks: *const GAsk, got: *mut GGot, n: u32, out: *const f32, even: f32, acts: *mut GAct, n_acts: *mut u32);
}

/// This processor in the chip's place: the same work, one position after another.
pub struct Slow<'a> {
    maps: Vec<(&'a PvNet, Tables)>,
    now: usize,
    aim: GAims,
    /// a batch counts as done only when it has been asked after this many times
    lag: usize,
    asked: usize,
    /// the values come before the lists (`Chip::early`); the batches whose lists are to be made; how many positions each place has
    pub early: bool,
    late: Vec<usize>,
    many: [usize; SLOTS],
    /// while it is set no batch is ever done
    pub silent: Option<&'a AtomicBool>,
    size: usize,
    pos: Vec<GPos>,
    acts: Vec<GAct>,
    n_acts: [u32; SLOTS],
    asks: Vec<GAsk>,
    got: Vec<GGot>,
    idx: Vec<u16>,
    val: Vec<f32>,
    cnt: Vec<u16>,
    out: Vec<f32>,
    x: Inputs,
    p: Pass,
}

impl<'a> Slow<'a> {
    pub fn new(mut maps: Vec<(&'a PvNet, Tables)>, room: &Room, size: usize, lag: usize) -> Slow<'a> {
        maps.iter_mut().for_each(|m| m.1.told = m.0.reads_since());
        let views = 2 * size;
        assert!(maps.iter().all(|m| m.0.n_in == victris_engine::pvnet::IN), "a network of today's inputs");
        Slow {
            maps, now: 0, aim: GAims::default(), lag, asked: 0, early: false, late: Vec::new(), many: [0; SLOTS], silent: None, size,
            pos: vec![GPos::default(); room.positions as usize], acts: vec![GAct::default(); room.turns as usize], n_acts: parts(room.turns),
            asks: vec![GAsk::default(); size * SLOTS], got: vec![GGot::default(); size * SLOTS],
            idx: vec![0; views * CAPIN], val: vec![0.0; views * CAPIN], cnt: vec![0; views], out: vec![0.0; views * OUT * SLOTS], x: Inputs::default(), p: Pass::default(),
        }
    }
    /// The lists of the batch in place `slot`.
    fn learn(&mut self, slot: usize) {
        let (n, w) = (self.many[slot], self.maps[self.now].1.raw());
        let (asks, got) = (&self.asks[slot * self.size..][..n], &mut self.got[slot * self.size..][..n]);
        // SAFETY: each place has room for its batch, and `start` has seen to it that the store has for its lists.
        unsafe { gs_batch_lists(&w, self.pos.as_ptr(), &self.aim, asks.as_ptr(), got.as_mut_ptr(), n as u32, self.out[slot * 2 * self.size * OUT..].as_ptr(), EVEN, self.acts.as_mut_ptr(), &mut self.n_acts[slot]) };
    }
    fn ended(&mut self, wait: f64) -> Result<bool, Lost> {
        if self.silent.is_some_and(|s| s.load(Relaxed)) { return silence(wait, SILENCE); }
        self.asked += 1;
        let there = wait > 0.0 || self.asked > self.lag;
        if there { self.asked = 0; }
        Ok(there)
    }
}

impl Chip for Slow<'_> {
    fn turn_to(&mut self, map: usize) { self.now = map; }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) { (&mut self.pos, &mut self.acts) }
    fn tables(&mut self) -> &mut Tables { &mut self.maps[self.now].1 }
    fn aims(&mut self) -> &mut GAims { &mut self.aim }
    fn batch(&self) -> usize { self.size }
    fn clear(&mut self) { self.n_acts = parts(self.acts.len() as u32); }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.n_acts = at; }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { &mut self.asks[slot * self.size..][..self.size] }
    fn start(&mut self, slot: usize, n: usize) {
        self.flush();
        self.many[slot] = n;
        assert!(self.n_acts[slot] as usize + n * 2 * LISTS <= (slot + 1) * part_len(self.acts.len() as u32) as usize);
        let out = &mut self.out[slot * 2 * self.size * OUT..];
        let (net, tables) = &self.maps[self.now];
        let (w, asks, got) = (tables.raw(), &self.asks[slot * self.size..][..n], &mut self.got[slot * self.size..][..n]);
        // SAFETY: each place has room for its batch.
        unsafe { gs_batch_step(&w, self.pos.as_mut_ptr(), asks.as_ptr(), got.as_mut_ptr(), n as u32, self.idx.as_mut_ptr(), self.val.as_mut_ptr(), self.cnt.as_mut_ptr()) };
        for v in 0..2 * n {
            let k = self.cnt[v] as usize;
            self.x.n = k;
            self.x.idx[..k].copy_from_slice(&self.idx[v * CAPIN..][..k]);
            self.x.val[..k].copy_from_slice(&self.val[v * CAPIN..][..k]);
            self.x.sort();
            net.forward(&self.x, &mut self.p);
            out[v * OUT] = self.p.g;
            out[v * OUT + 1..][..CLASSES].copy_from_slice(&self.p.logits);
        }
        if self.early {
            // (what is not there yet would lead far off)
            for (i, g) in got.iter_mut().enumerate() { (g.v, g.acts, g.len) = (((out[2 * i * OUT] - out[(2 * i + 1) * OUT]) * 0.5).tanh(), [!0; 2], [!0; 2]); }
        } else {
            self.learn(slot);
        }
    }
    fn early(&self) -> bool { self.early }
    fn flush(&mut self) {
        for slot in std::mem::take(&mut self.late) { self.learn(slot); }
    }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let r = self.ended(wait);
        if r == Ok(true) { self.late.push(slot); }
        r
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        if self.late.contains(&slot) { return Ok(false); }
        self.ended(wait)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { (&self.asks[slot * self.size..][..self.size], &self.got[slot * self.size..][..self.size]) }
    fn back(&mut self) -> bool {
        self.late.clear();
        !self.silent.is_some_and(|s| s.load(Relaxed))
    }
}
