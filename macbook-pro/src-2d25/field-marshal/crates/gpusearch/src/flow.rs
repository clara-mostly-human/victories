//! The learned search as a steady flow (`flow.h`): one processor core goes down the tree, the GPU
//! works the new positions out in small batches. `Flow` runs on any `Chip` that works batches out:
//! the GPU (`gpu::Metal`), or this processor (`Slow`, for tests and for games on other machines).
//!
//! With one line waiting at a time it is `pvsearch::Search` line for line. With many, a line that
//! waits counts as the average of the turns it took, and few may wait below one position.

use crate::tree::{can_be, root, spoilt, GAct, GNode, NONE};
use crate::rank;
use crate::share::SHARE;
use crate::tops::{self, Tops, Tree};
use crate::turns::Sharing;
use crate::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{aims_of, earned, hold_root, lead_turns, widen, Act, Onward, PvConfig};
use victris_engine::RawTurn;

/// How a search picks its lines, and how much it may hold.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FlowHow {
    pub c: f32,
    pub fpu: f32,
    /// at most 1 + `cap` x its lines so far wait below a position
    pub cap: f32,
    pub depth: u32,
    /// lines waiting at once
    pub most: u32,
    /// pairs of turns worked out ahead for every position that a line waited for
    pub kids: u32,
    /// lines on their way down at once, so that one goes on while another waits for memory
    pub walkers: u32,
    /// 1: a position that several ways lead to is there once, and counts the lines that came by any of them.
    /// 2: and the average of all of them, not the result of the last line alone, goes to the positions before it
    pub join: u32,
    /// positions and turns the store has room for
    pub max_nodes: u32,
    pub max_acts: u32,
    /// the part of a list's shares that all its turns get alike (`PvConfig::even`)
    pub even: f32,
    /// boards whose numbers from the network the GPU keeps, so that one that looks the same again skips the network: a power
    /// of two, 160 bytes of its memory each. 0: none. Only with batches one after another
    pub known: u32,
    /// Up to so many lines go down as one, one for every `heavy` lines that both turns have had: where that many have been, a
    /// few that start together take the same turns anyway, or nearly so. 1: each by itself
    pub together: u32,
    pub heavy: u32,
    /// So many batches (24 at most) wait on the GPU before anybody knows what will be in them, written down by a thread of
    /// their own, and the core only gives the word: 10,000 cycles of its time a batch and not 50,000. 0: it writes each down
    pub armed: u32,
    /// turns there is room for behind `max_acts`, for positions that the other half of a search found (`joint::OWN`)
    pub own: u32,
}

impl FlowHow {
    /// The settings that got the most lines out of the GPU, with room for `nodes` positions. (A
    /// position has about 45 turns for both fighters together.)
    pub fn with_room(nodes: u32) -> FlowHow {
        let d = PvConfig::default();
        FlowHow { c: d.c, fpu: d.fpu, cap: 1.0, depth: 80, most: 1024, kids: 1, walkers: 6, join: 0, max_nodes: nodes, max_acts: (nodes as u64 * 48 + 700_000 * SLOTS as u64).min(8 << 24) as u32 / 8 * 8, even: d.even, known: 0, together: 1, heavy: 128, armed: 0, own: 0 }
    }
}

/// What a search did since its tree was planted: lines, the ones that had their result at once,
/// walks (a line may be sent down more than once), lines stopped at a full position, positions
/// asked for, positions worked out ahead, the longest line, positions that did not fit.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Told {
    pub lines: u32,
    pub at_once: u32,
    pub walks: u32,
    pub stopped: u32,
    pub asked: u32,
    pub ahead: u32,
    pub deep: u32,
    pub bad: u32,
    /// positions that turned out to be there already (`FlowHow::join`)
    pub joined: u32,
}

/// A position to work out: its number, the position before it and the turns between them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAsk {
    pub id: u32,
    pub from: u32,
    pub code: [u32; 2],
}

/// Its answer: the value, how the game stands, where its lists of turns start, how long they are and the shares they begin with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GGot {
    pub v: f32,
    pub result: u32,
    pub acts: [u32; 2],
    pub len: [u32; 2],
    /// the same for positions that go on alike
    pub name: [u32; 2],
    /// the shares of each list's first turns as half floats
    pub first: [[u16; 4]; 2],
}

/// Eight places in the table of children (`FlowKid`): a line of memory.
#[repr(C, align(128))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Kid([[u32; 4]; 8]);

/// `Kid`s for a tree of `n` positions.
pub fn buckets(n: usize) -> usize {
    (2 * n / 8).next_power_of_two().max(16)
}

extern "C" {
    fn gs_flow(how: *const FlowHow, nodes: *mut GNode, pos: *mut GPos, acts: *mut GAct, table: *mut Kid, places: u32) -> *mut c_void;
    fn gs_flow_close(f: *mut c_void);
    fn gs_flow_apart(f: *mut c_void, core: f32, grain: f32, most: u32);
    fn gs_flow_share(f: *mut c_void, k: u32, node: u32);
    fn gs_flow_took(f: *mut c_void, core: f32, little: f32, out: *mut u32, most: u32) -> u32;
    fn gs_flow_kid(f: *mut c_void, node: u32, pair: u32, add: bool) -> u32;
    fn gs_flow_cut(f: *mut c_void, node: u32);
    fn gs_flow_under(f: *const c_void, node: u32, i: *const u32, m: u32, j: *const u32, l: u32, out: *mut [u32; 2], most: u32) -> u32;
    fn gs_flow_soon(f: *const c_void, node: u32);
    fn gs_soon(p: *const c_void);
    fn gs_flow_known(f: *mut c_void, from: u32, pair: u32, v: f32, result: u32) -> bool;
    fn gs_flow_put(f: *mut c_void, from: u32, pair: u32, pos: *const GPos, v: f32, n: u32, w: f32, len: u32, a: *const GAct, b: *const GAct, link: u32) -> u32;
    fn gs_flow_there(f: *mut c_void, nodes: *const crate::wave::WNode, pos: *const GPos, acts: *const GAct, kids: *const crate::wave::WKid, round: u32, mask: u32);
    fn gs_flow_link(f: *const c_void, node: u32) -> u32;
    fn gs_flow_relink(f: *mut c_void, node: u32, link: u32);
    fn gs_flow_passes(f: *const c_void, node: u32) -> bool;
    fn gs_flow_busy(f: *const c_void, out: *mut u32, most: u32) -> u32;
    fn gs_flow_abroad(f: *const c_void, node: *mut u32, pair: *mut u32, many: *mut u32, most: u32) -> u32;
    fn gs_flow_recall(f: *mut c_void, most: u32);
    fn gs_flow_far(f: *const c_void) -> u32;
    fn gs_flow_lent(f: *const c_void) -> u32;
    fn gs_flow_plant(f: *mut c_void);
    fn gs_flow_walk(f: *mut c_void, lines: i32) -> i32;
    fn gs_flow_finish(f: *mut c_void);
    fn gs_flow_goal(f: *mut c_void, lines: u32);
    fn gs_flow_dear(f: *mut c_void, x: u32, dear: *const f32, n: u32);
    fn gs_flow_most(f: *mut c_void, lines: u32);
    fn gs_flow_join(f: *mut c_void, join: u32);
    fn gs_flow_pull(f: *mut c_void, c: f32);
    fn gs_flow_kids(f: *mut c_void, kids: u32);
    fn gs_flow_together(f: *mut c_void, many: u32, heavy: u32);
    fn gs_flow_starts(f: *mut c_void, at: *const [u32; 4], n: u32, ways: *const [u32; 2], many: u32);
    fn gs_flow_to_come(f: *const c_void) -> u32;
    fn gs_flow_coarse(f: *mut c_void, from: f32);
    fn gs_flow_weigh(f: *mut c_void, from: u32);
    fn gs_flow_weigh_every(f: *mut c_void, lines: u32);
    fn gs_flow_weigh_now(f: *mut c_void, node: u32);
    fn gs_flow_left(f: *mut c_void, left: f32, least: f32);
    fn gs_flow_unstop(f: *mut c_void);
    fn gs_flow_at(f: *const c_void) -> u32;
    fn gs_flow_child(f: *const c_void, i: u32, j: u32) -> u32;
    fn gs_flow_root(f: *mut c_void, id: u32);
    fn gs_flow_keep(f: *mut c_void, x: i32, turn: u32, most: u32, seconds: f64, ends: *mut [u32; SLOTS]) -> i32;
    fn gs_flow_first(f: *mut c_void, x: i32, turn: u32);
    fn gs_flow_pairs(f: *mut c_void, pairs: *const u32, n: u32, floor: u32);
    fn gs_flow_room(f: *const c_void, nodes: *mut u32, acts: *mut u32);
    fn gs_flow_batch(f: *mut c_void, out: *mut GAsk, most: u32) -> u32;
    fn gs_flow_full(f: *const c_void) -> bool;
    fn gs_flow_wants(f: *const c_void) -> u32;
    fn gs_flow_settle(f: *mut c_void, asks: *const GAsk, got: *const GGot, n: u32, what: u32);
    fn gs_flow_told(f: *const c_void, out: *mut Told, nodes: *mut u32, waiting: *mut u32);
    fn gs_flow_step(w: *const RawTables, pos: *mut GPos, asks: *const GAsk, got: *mut GGot, n: u32, idx: *mut u16, val: *mut f32, cnt: *mut u16);
    fn gs_flow_learn(w: *const RawTables, pos: *const GPos, aim: *const GAims, asks: *const GAsk, got: *mut GGot, n: u32, out: *const f32, even: f32, acts: *mut GAct, n_acts: *mut u32);
}

/// What of a batch's answers is there: `A_VALUES`, `A_LISTS` in `flow.h`.
const A_VALUES: u32 = 1;
const A_LISTS: u32 = 2;
/// Batches that may be out at once. The store of lists has a part for each (`PARTS` in `flow.h`).
pub const SLOTS: usize = 4;
/// Turns the root's lists have room for, and where the other lists begin (as in `flow.h`).
pub const ROOT_ROOM: usize = 256;
pub(crate) const LIST0: u32 = 8 + 2 * ROOT_ROOM as u32;
const NODE_BITS: u32 = 21;
/// Where the lists of each part begin when there are none.
pub(crate) fn parts(max_acts: u32) -> [u32; SLOTS] {
    std::array::from_fn(|p| if p == 0 { LIST0 } else { p as u32 * part_len(max_acts) })
}
/// `PART_LEN` in `flow.h`.
pub(crate) fn part_len(max_acts: u32) -> u32 {
    max_acts / SLOTS as u32 / 8 * 8
}

/// Where the tree lies, and who works positions out. It may know several maps, one at a time.
pub trait Chip {
    /// The map whose rules, tables and network count from now on. Nothing may be out.
    fn turn_to(&mut self, map: usize);
    /// (positions of the tree, positions as the kernels have them, turns, the table of children)
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]);
    fn tables(&mut self) -> &mut Tables;
    fn aims(&mut self) -> &mut GAims;
    /// most positions of a batch
    fn batch(&self) -> usize;
    /// Positions that a batch had better have, or twice as many and so on: one with fewer costs as much. 0: any number is as good.
    fn good(&self) -> usize {
        0
    }
    /// A new first position has been packed: every list of turns is forgotten, and the tables count
    /// as they are now.
    fn clear(&mut self);
    /// The tree was moved together: the next lists of each part go to `at`.
    fn lists_from(&mut self, at: [u32; SLOTS]);
    /// where the next batch's asks go (one of `SLOTS` places, by turns)
    fn asks(&mut self, slot: usize) -> &mut [GAsk];
    fn start(&mut self, slot: usize, n: usize);
    /// Its batches are made by threads of this process, which any other program may hold up for a second: a silence is no fault of theirs. While
    /// this is None, a wait with an end says no more than that nothing is there yet; with a number of seconds a batch counts as lost after that long.
    fn hasty(&mut self, _patience: Option<f64>) {}
    /// The same as a question.
    fn held_up(&self) -> bool {
        false
    }
    /// Whether the oldest batch is done, after a wait of up to `wait` seconds. Err: it took longer
    /// than a batch ever should, and was waited for as long as that.
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost>;
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]);
    /// Whether a batch's values come before its lists of turns: `valued` tells of the first, `done` of the second. The lists are made with
    /// the next batch, or by themselves at `flush`, for all batches whose values were taken by then.
    fn early(&self) -> bool {
        false
    }
    /// As `done`, for the values (`GGot::v` and `result`) of the oldest batch that hasn't given them.
    fn valued(&mut self, _slot: usize, _wait: f64) -> Result<bool, Lost> {
        Ok(false)
    }
    fn flush(&mut self) {}
    /// After a loss: whether nothing is out any more, so that the store may be used again. The boards kept from before
    /// (`FlowHow::known`) are forgotten then.
    fn back(&mut self) -> bool;
    /// Twice a second while nothing is asked: the memory stays at hand.
    fn stay_ready(&mut self) {}
    /// Whether the answers have the positions' names, which `FlowHow::join` goes by.
    fn names(&self) -> bool {
        true
    }
    /// Whether boards that the network was asked about before skip it, where the chip was opened with room for them
    /// (`FlowHow::known`).
    fn look_up(&mut self, _on: bool) {}
    /// The part of the boards since the last call that did.
    fn spared(&mut self) -> f64 {
        0.0
    }
    /// For measuring: the seconds the GPU worked on the batches that came back since the last call; the first call only begins
    /// to count, and from then on every batch costs the core a little more. (Of one that waited there for the core's word
    /// (`FlowHow::armed`) the wait may be in it.)
    fn worked(&mut self) -> f64 {
        0.0
    }
    /// The same without a wait for those whose times are not known yet (`gm_spent`).
    fn spent(&mut self) -> f64 {
        0.0
    }
    /// For measuring, as if time passed: it is `ms` now. Returns when the oldest batch that is out will be done, if that goes by this time (`Slow::takes`).
    fn at(&mut self, _ms: f64) -> Option<f64> {
        None
    }
    /// For measuring: what the Neural Engine did since the last call, if it runs the network (`open_beside`): runs, boards in them, the
    /// seconds they took, and those that its threads were on a processor.
    fn engine_did(&mut self) -> [f64; 4] {
        [0.0; 4]
    }
}

impl<C: Chip + ?Sized> Chip for Box<C> {
    fn turn_to(&mut self, map: usize) {
        (**self).turn_to(map)
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        (**self).tree()
    }
    fn at(&mut self, ms: f64) -> Option<f64> {
        (**self).at(ms)
    }
    fn tables(&mut self) -> &mut Tables {
        (**self).tables()
    }
    fn aims(&mut self) -> &mut GAims {
        (**self).aims()
    }
    fn batch(&self) -> usize {
        (**self).batch()
    }
    fn good(&self) -> usize {
        (**self).good()
    }
    fn clear(&mut self) {
        (**self).clear()
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        (**self).lists_from(at)
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        (**self).asks(slot)
    }
    fn start(&mut self, slot: usize, n: usize) {
        (**self).start(slot, n)
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        (**self).done(slot, wait)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        (**self).answers(slot)
    }
    fn hasty(&mut self, patience: Option<f64>) {
        (**self).hasty(patience)
    }
    fn held_up(&self) -> bool {
        (**self).held_up()
    }
    fn early(&self) -> bool {
        (**self).early()
    }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        (**self).valued(slot, wait)
    }
    fn flush(&mut self) {
        (**self).flush()
    }
    fn back(&mut self) -> bool {
        (**self).back()
    }
    fn stay_ready(&mut self) {
        (**self).stay_ready()
    }
    fn names(&self) -> bool {
        (**self).names()
    }
    fn look_up(&mut self, on: bool) {
        (**self).look_up(on)
    }
    fn spared(&mut self) -> f64 {
        (**self).spared()
    }
    fn worked(&mut self) -> f64 {
        (**self).worked()
    }
    fn spent(&mut self) -> f64 {
        (**self).spent()
    }
    fn engine_did(&mut self) -> [f64; 4] {
        (**self).engine_did()
    }
}

/// For tests: while it is set the GPU gets batches with nothing to do, and says at once that they are done.
pub static HOLLOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The GPU, for the maps of `maps`, with batches of up to `size` positions, side by side or one after
/// another. Err: this machine or this build cannot, in words. `silent`, for tests: while it is set no
/// batch comes back in time.
pub fn open(maps: Vec<(&PvNet, Tables)>, how: &FlowHow, size: usize, side: bool, silent: &'static std::sync::atomic::AtomicBool) -> Result<Box<dyn Chip + Send>, String> {
    #[cfg(gpusearch)]
    return Ok(Box::new(gpu::Metal::open(maps, how, size, side)?.silent_while(silent)));
    #[cfg(not(gpusearch))]
    {
        let _ = (maps, how, size, side, silent);
        Err("built without Metal 4".into())
    }
}

/// The same with the Neural Engine running the network for the batches (`gpu::Metal::engine`), if its models `MAP.whole.v512.mlmodelc` are in
/// folder `models` and it takes them; else the GPU does it all, as `open` has it.
pub fn open_beside(maps: Vec<(&PvNet, Tables)>, how: &FlowHow, size: usize, models: &std::path::Path, silent: &'static std::sync::atomic::AtomicBool) -> Result<Box<dyn Chip + Send>, String> {
    #[cfg(gpusearch)]
    {
        let paths: Vec<String> = maps.iter().map(|m| models.join(format!("{}.whole.v{}.mlmodelc", m.0.map, crate::wave::PLACE_VIEWS)).to_string_lossy().to_string()).collect();
        if let Some(p) = paths.iter().find(|p| !std::path::Path::new(p).exists()) {
            eprintln!("gpu search: {p} is not there: the GPU runs the network, not the Neural Engine");
            return open(maps, how, size, false, silent);
        }
        let mut m = gpu::Metal::open(maps, &FlowHow { armed: 0, ..*how }, size, true)?;
        match m.engine(&paths) {
            Ok(()) => eprintln!("gpu search: the Neural Engine runs the network"),
            Err(why) => eprintln!("gpu search: {why}: the GPU runs the network"),
        }
        Ok(Box::new(m.silent_while(silent)))
    }
    #[cfg(not(gpusearch))]
    {
        let _ = (maps, how, size, models, silent);
        Err("built without Metal 4".into())
    }
}

/// Most positions that stay when the store is moved together, about 10 ms of work. A larger store has more room for new ones,
/// not for old ones that few lines came to: with 1.4 million positions a move of 450 ms ends before it is full.
const KEEP: f64 = 125_000.0;
/// How long after its time a search still waits for the answers it asked for, which else takes 1 to
/// 3 ms. After that it ends without them: a move that is late is worth less than a few lines.
const GRACE: Duration = Duration::from_millis(15);
/// How long it waits for batches that other programs may hold up (`Chip::held_up`) while the bot would have something else to do.
const SHORTLY: Duration = Duration::from_millis(45);
/// Searches that ended late, of which the first hundred say so.
static LATE: AtomicU32 = AtomicU32::new(0);
/// For `Chip::done`: as long as the chip thinks a batch may take.
pub const PATIENT: f64 = f64::MAX;

/// The GPU gave no answer in time, or an error. What it was to write may still be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lost;

/// What came of moving the store together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    Made,
    /// it is as full as before, and would be the next time
    Full,
    /// given up before anything was moved, because the time was running out
    Late,
}
/// `flow_keep`'s answers (the third is that the lists do not lie as they should).
const KEEP_DONE: i32 = 0;
const KEEP_LATE: i32 = 2;

/// Why no tree could be planted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Not {
    Lost,
    /// no answer within `GRACE` after the time given; it may still come, and the next one planted waits for it
    Late,
    /// the position is not one the kernels cover: what is wrong with it
    Covered(String),
}
impl From<Lost> for Not {
    fn from(_: Lost) -> Not {
        Not::Lost
    }
}

/// Shots ahead of a moving target at the root (`pvsearch::Search::lead`), by `cfg.lead_at`.
pub struct Lead<'a> {
    pub e: &'a Engine,
    pub cfg: &'a PvConfig,
    pub root: &'a State,
    /// for `PvConfig::odds`: the network read on the processor (none: without that setting)
    pub net: Option<&'a PvNet>,
}

/// A search and its tree.
pub struct Flow<C: Chip> {
    // (dropped by hand: see `drop`)
    pub chip: std::mem::ManuallyDrop<C>,
    f: *mut c_void,
    how: FlowHow,
    /// batches out: their places
    out: std::collections::VecDeque<(usize, usize)>,
    next: usize,
    /// how many of them have given their values and not their lists yet (`Chip::early`), and which of the two came last (`done`)
    valued: usize,
    came: u32,
    lost: bool,
    /// lines through the root when it last got shots ahead
    led: u32,
    onward: Onward,
    /// what it and another tree of the same position tell each other (`twin.rs`)
    pub tops: Option<Box<Tops>>,
    /// when the move that begins with the next `advance_to` has to end
    due: Option<Instant>,
    /// positions in the store when it was last moved together for the root as it is, 0 not yet
    tidied: u32,
    /// positions and lines a second and seconds of the last search that went by time
    pace: f64,
    lines: f64,
    think: f64,
    /// seconds it took to move the store together the last times, and the quickest ever
    tidy: [f64; 5],
    quick: f64,
    /// the last search ended with batches out (`GRACE`), and their lines are still under way
    open: bool,
    /// when the last search began to end
    last: Instant,
    /// batches, positions worked out and seconds the core stood waiting since the tree was planted
    pub batches: u64,
    pub worked: u64,
    pub idle: f64,
    /// how often the store was moved together, and the seconds it took
    pub moved: (u32, f64),
    /// how many positions stayed the last time, 0 not since the tree was planted
    pub stayed: usize,
    /// What comes after a new position is worked out ahead only where it can expect so many more
    /// lines before the search ends; 0: always.
    pub least: f32,
    /// A batch waits until so many positions want to go, or no line can go down any more; 0: it goes as soon as there is one and a place for it is free (or as many as
    /// the chip thinks worth a run, `Chip::good`). A GPU gets a few hundred positions done in hardly more time than a few, and every batch costs power.
    pub fewest: u32,
    /// Holds back while others have the GPU's time before it.
    pub sharing: Option<Sharing>,
    /// batches handed over while it did (part of `batches`)
    pub held: u64,
    holding: bool,
    /// lines that may wait at once when it does not (`under_way`)
    most: u32,
    /// for tests: so many times from now on the store is not moved together, as if the time had run out
    pub cut: u32,
}

// The C++ side is owned by the `Flow` alone.
unsafe impl<C: Chip + Send> Send for Flow<C> {}

impl<C: Chip> Drop for Flow<C> {
    fn drop(&mut self) {
        while !self.lost && !self.out.is_empty() {
            if self.done(PATIENT).is_ok() { self.taken(); }
        }
        unsafe { gs_flow_close(self.f) };
        // a GPU that fell silent keeps its memory: it may still write there
        if !self.lost || self.chip.back() {
            unsafe { std::mem::ManuallyDrop::drop(&mut self.chip) };
        }
    }
}

/// `p` is read or written soon, and comes into the processor's memory meanwhile.
pub(crate) fn soon<T>(p: &T) { unsafe { gs_soon((p as *const T).cast()) } }

/// `GNode::q` of a position that has its lists, or waits for no answer.
const N_SEEN: u32 = 2;
impl<C: Chip> Tree for Flow<C> {
    fn top(&self) -> u32 { self.root_at() as u32 }
    fn next(&mut self, node: u32, i: usize, j: usize) -> Option<u32> {
        let id = self.kid(node, (i as u32) << 16 | j as u32, false)?;
        let d = &self.chip.tree().0[id as usize];
        (d.q == N_SEEN && d.len != 0).then_some(id)
    }
    fn numbers(&mut self, node: u32) -> (&mut u32, &mut f32, [&mut [GAct]; 2]) {
        let t = self.chip.tree();
        let d = &mut t.0[node as usize];
        let l = tops::two(t.2, d.acts.map(|a| a as usize), d.len);
        (&mut d.n, &mut d.w, l)
    }
    fn add_turns(&mut self, x: usize, more: &[(u32, f32)]) { self.edit_root(|l| l[x].extend(more.iter().map(|t| Act::of(t.0, t.1, 0, 0.0)))); }
    fn changed(&mut self, node: u32) {
        // (only the turns up to the last one that was tried are looked at, and the next)
        let last = self.numbers(node).2.map(|l| l.iter().rposition(|a| a.n > 0).map_or(0, |i| i as u32 + 1));
        let d = &mut self.chip.tree().0[node as usize];
        for x in 0..2 { d.hi[x] = d.hi[x].max(last[x]); }
    }
}
impl<C: Chip> Flow<C> {
    pub fn new(mut chip: C, how: &FlowHow) -> Flow<C> {
        let sizes = [std::mem::size_of::<GAct>(), std::mem::size_of::<GNode>(), std::mem::size_of::<Kid>() / 8, std::mem::size_of::<FlowHow>()];
        assert!(cpu::sizes_agree() && cpu::sizes(6..10).eq(sizes), "a struct is laid out otherwise in C++");
        assert!(how.max_nodes < 1 << NODE_BITS && how.max_acts + how.own <= 8 << 24, "the table of children has 21 bits for a position and 24 for a list's place");
        // (a position's name is of use only with its lists)
        let how = &FlowHow { join: if chip.early() { 0 } else { how.join }, ..*how };
        let t = chip.tree();
        assert!(t.0.len() >= how.max_nodes as usize && t.1.len() >= how.max_nodes as usize && t.2.len() >= (how.max_acts + how.own) as usize && t.3.len().is_power_of_two() && t.3.len() >= buckets(how.max_nodes as usize));
        let f = unsafe { gs_flow(how, t.0.as_mut_ptr(), t.1.as_mut_ptr(), t.2.as_mut_ptr(), t.3.as_mut_ptr(), 8 * t.3.len() as u32) };
        Flow { chip: std::mem::ManuallyDrop::new(chip), f, how: *how, out: Default::default(), next: 0, valued: 0, came: 0, lost: false, led: 0, onward: Default::default(), tops: None, due: None, tidied: 0, pace: 0.0, lines: 0.0, think: 0.0, tidy: [0.03; 5], quick: 0.03, open: false, last: clock::now(), batches: 0, worked: 0, idle: 0.0, moved: (0, 0.0), stayed: 0, least: 0.0, fewest: 0, sharing: None, held: 0, holding: false, most: how.most, cut: 0 }
    }

    /// How the ways to a position share it (`FlowHow::join`), from the next tree planted on. (0 stays 0 where the chip was
    /// opened without.)
    pub fn joining(&mut self, join: u32) {
        unsafe { gs_flow_join(self.f, if self.chip.names() && !self.chip.early() { join } else { 0 }) };
    }
    /// From so many lines on a position's turns are worth what is known after each of the other fighter's answers, as often as those are given, and not what their
    /// own lines brought: the lines that found no room are missing there (`flow_weigh`). 0, as it begins: none are.
    pub fn weighing(&mut self, from: u32) {
        unsafe { gs_flow_weigh(self.f, from) };
    }
    /// Large sums of results are rounded to the nearest, all the same way, as they were until Dec 23 2026 (`flow_add`): to measure what that did.
    pub fn rounded_to_nearest(&mut self) {
        self.rounded_by_chance_from(f32::INFINITY);
    }
    /// They are rounded by chance from this size on (1,024).
    pub fn rounded_by_chance_from(&mut self, size: f32) {
        unsafe { gs_flow_coarse(self.f, size) };
    }
    /// ... again after so many lines more, 256 as it begins, or after a quarter more where that is less.
    pub fn weighing_every(&mut self, lines: u32) {
        unsafe { gs_flow_weigh_every(self.f, lines) };
    }
    /// Position `node` is weighed now, however many lines it has.
    pub fn weigh_now(&mut self, node: u32) {
        unsafe { gs_flow_weigh_now(self.f, node) };
    }
    /// How hard the shares of the network pull the search from now on (`FlowHow::c`).
    pub fn pulling(&mut self, c: f32) {
        unsafe { gs_flow_pull(self.f, c) };
    }
    /// How many pairs of turns are worked out ahead from now on (`FlowHow::kids`).
    pub fn ahead_of(&mut self, kids: u32) {
        unsafe { gs_flow_kids(self.f, kids) };
    }
    /// `FlowHow::together` and `heavy` from now on.
    pub fn together(&mut self, many: u32, heavy: u32) {
        unsafe { gs_flow_together(self.f, many, heavy.max(1)) };
    }
    /// How many lines may wait at once from now on, up to `FlowHow::most`.
    pub fn under_way(&mut self, most: u32) {
        self.most = most.clamp(1, self.how.most);
        unsafe { gs_flow_most(self.f, self.most) };
    }

    /// Whether the GPU fell silent. Nothing runs then until `recover`; the root can still be read.
    pub fn lost(&self) -> bool {
        self.lost
    }
    /// Whether the search can be used: after a loss, once all that was out has ended. The tree is
    /// gone then: `plant` is next.
    pub fn recover(&mut self) -> bool {
        if self.lost && self.chip.back() {
            self.lost = false;
            self.out.clear();
            self.valued = 0;
        }
        !self.lost
    }
    /// The search ends as after a loss, whatever is out, and the boards that were kept are forgotten:
    /// `recover` until it can be used, then `plant`. (`Chip::back` by itself would take batches from
    /// the GPU's list that this one goes on waiting for.)
    pub fn forget(&mut self) {
        self.lost = true;
    }

    fn hand_over(&mut self) -> bool {
        let (from, slot) = (notes::now(), self.next);
        let (most, good) = (self.chip.batch(), self.chip.good());
        let most = if good == 0 { most } else { most.min((unsafe { gs_flow_wants(self.f) } as usize / good).max(1) * good) };
        let n = unsafe { gs_flow_batch(self.f, self.chip.asks(slot).as_mut_ptr(), most as u32) } as usize;
        if n == 0 {
            return false;
        }
        self.chip.start(slot, n);
        self.out.push_back((slot, n));
        self.next = (slot + 1) % SLOTS;
        self.batches += 1;
        self.held += self.holding as u64;
        self.worked += n as u64;
        if from > 0.0 {
            let t = self.told();
            notes::note(notes::MADE, [n as u32, t.0.lines, t.0.stopped, t.2 as u32], from);
        }
        true
    }
    /// Whether another batch may go when up to `ahead` may be out for their values.
    fn may(&self, ahead: usize) -> bool {
        self.out.len() - self.valued < ahead && self.out.len() < SLOTS
    }
    /// Whether the oldest batch is back, or the values of the oldest that has none yet, after a wait of up to `wait` seconds.
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let (oldest, early) = (self.out[0].0, self.chip.early());
        self.came = if early { A_LISTS } else { A_VALUES | A_LISTS };
        let mut r = Ok(false);
        if !early || self.valued > 0 {
            let all = self.valued == self.out.len();
            if early && all && wait > 0.0 { self.chip.flush(); }
            r = self.chip.done(oldest, if !early || all { wait } else { 0.0 });
        }
        if early && r == Ok(false) && self.valued < self.out.len() {
            self.came = A_VALUES;
            r = self.chip.valued(self.out[self.valued].0, wait);
        }
        self.lost |= r.is_err();
        r
    }
    /// What came by the last `done`: of which batch.
    fn taken(&mut self) -> (usize, usize) {
        match self.came {
            A_VALUES => {
                self.valued += 1;
                self.out[self.valued - 1]
            }
            _ => {
                self.valued = self.valued.saturating_sub(1);
                self.out.pop_front().unwrap()
            }
        }
    }
    /// The same after a wait that is over `GRACE` after `until`.
    fn done_by(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        self.done(until.map_or(PATIENT, |u| (u + GRACE).saturating_duration_since(clock::now()).as_secs_f64()))
    }
    fn settle(&mut self) {
        let from = notes::now();
        let (slot, n) = self.taken();
        let (a, g) = self.chip.answers(slot);
        unsafe { gs_flow_settle(self.f, a.as_ptr(), g.as_ptr(), n as u32, self.came) };
        if from > 0.0 { notes::note(notes::TAKEN, [slot as u32, n as u32, self.came, self.told().2 as u32], from); }
    }
    /// Every line gets its result, and nothing is out any more. false: not before `GRACE` after
    /// `until`; the lines still under way count with their turns' averages, and whoever goes on with
    /// the tree has to do this first.
    fn drain(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        unsafe { gs_flow_finish(self.f) };
        self.open = true;
        loop {
            while !self.out.is_empty() {
                if !self.done_by(until)? {
                    return Ok(false);
                }
                self.settle();
            }
            if self.told().2 == 0 || !self.hand_over() {
                break;
            }
        }
        unsafe { gs_flow_unstop(self.f) };
        self.open = false;
        Ok(true)
    }
    /// Whether nothing is under way any more that a search before this left (`GRACE`).
    pub(crate) fn closed(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        if self.lost {
            return Err(Lost);
        }
        if self.open { self.drain(until) } else { Ok(true) }
    }

    /// Nothing is out, and what it says can be true.
    pub(crate) fn at_rest(&mut self) -> bool { self.closed(None).is_ok() && self.sound() }

    /// Forgets the tree and starts one at `s`, a position of map `map` (as the chip counts them).
    /// Attacks at a fighter out of sight are aimed as `cfg` says.
    pub fn plant(&mut self, map: usize, s: &State, cfg: &PvConfig) -> Result<(), Not> {
        self.plant_by(map, s, cfg, None)
    }
    /// The same, but it gives up `GRACE` after `until`. Then there is no tree until one is planted.
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        // Without a tree there is nothing to answer with, and after a silence the processor's own search needs time for one. But an answer
        // that comes late is worth more than that search: it does ten times the lines in what is left. So half of the time goes to waiting.
        self.chip.hasty(Some(until.map_or(0.0, |u| u.saturating_duration_since(clock::now()).as_secs_f64() / 2.0)));
        let r = self.plant_soon(map, s, cfg, until);
        self.chip.hasty(None);
        r
    }
    fn plant_soon(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        (self.batches, self.worked, self.idle, self.moved, self.stayed, self.led, self.tidied) = (0, 0, 0.0, (0, 0.0), 0, 0, 0);
        if self.lost {
            return Err(Not::Lost);
        }
        // (a search that ended in a panic may have left some out)
        while !self.out.is_empty() {
            if !self.done_by(until)? {
                return Err(Not::Late);
            }
            self.taken();
        }
        self.open = false;
        self.chip.turn_to(map);
        let p = self.chip.tables().pack(s).map_err(Not::Covered)?;
        self.aim(s, cfg);
        self.chip.tree().1[0] = p;
        self.chip.clear();
        unsafe { gs_flow_plant(self.f) };
        self.hand_over();
        while !self.out.is_empty() {
            if !self.done_by(until)? {
                return Err(Not::Late);
            }
            self.settle();
        }
        if !self.sound() { return Err(Not::Lost); }
        self.edit_root(|a| {
            widen(a, cfg.even, cfg.even_root);
            hold_root(a, &cfg.root_gos);
        });
        self.price_root(cfg);
        Ok(())
    }
    /// Where attacks at a fighter out of sight are aimed from now on: before a search from a root
    /// that `advance` led to.
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) {
        let (tiles, corner) = aims_of(cfg, s);
        *self.chip.aims() = GAims::new(&tiles, corner);
    }

    /// Whether the root's numbers can be true (`tree::can_be`). If not the search is lost, as after a silence.
    pub fn sound(&mut self) -> bool {
        let at = self.root_at();
        let (nodes, _, acts, _) = self.chip.tree();
        let ok = nodes.get(at).is_some_and(|d| can_be(d.n, d.w, d.v, [0, 1].map(|x| { let from = d.acts[x] as usize; acts.get(from..from + (d.len >> (16 * x) & 0xffff) as usize) })));
        if !ok && !self.lost { spoilt(); }
        self.lost |= !ok;
        ok
    }

    /// The root's place in the store.
    pub fn root_at(&self) -> usize {
        unsafe { gs_flow_at(self.f) as usize }
    }
    fn lists(&mut self) -> [Vec<Act>; 2] {
        let at = self.root_at();
        let t = self.chip.tree();
        [0, 1].map(|x| crate::tree::list(&t.0[at], t.2, x).iter().map(|a| Act::of(a.code, a.prior, a.n, a.w)).collect())
    }
    /// Changes the root's lists; turns may be added at their ends.
    fn edit_root(&mut self, change: impl FnOnce(&mut [Vec<Act>; 2])) {
        let (at, mut l) = (self.root_at(), self.lists());
        change(&mut l);
        let t = self.chip.tree();
        let d = &mut t.0[at];
        for x in 0..2 {
            // (past the room there is nothing to do but leave the last ones out)
            let (had, n) = ((d.len >> (16 * x) & 0xffff) as usize, l[x].len().min(ROOT_ROOM));
            for (a, b) in t.2[d.acts[x] as usize..][..n].iter_mut().zip(&l[x]) {
                *a = GAct { code: b.code(), prior: b.prior, n: b.n, w: b.w };
            }
            if n > had || l[x].iter().any(|a| a.prior < 0.0) {
                // (added turns do not stand by their share, nor do a root's with some ruled out: all of them are looked at)
                d.len = d.len & !(0xffff << (16 * x)) | (n as u32) << (16 * x);
                d.hi[x] = n as u32;
            }
        }
    }
    /// The prices of the root's turns (`PvConfig::price`), one by one: again whenever its lists change.
    fn price_root(&mut self, cfg: &PvConfig) {
        for x in 0..2 {
            let dear: Vec<f32> = if cfg.priced(x) { self.lists()[x].iter().map(|a| cfg.price(x, &a.turn())).collect() } else { Vec::new() };
            unsafe { gs_flow_dear(self.f, x as u32, dear.as_ptr(), dear.len() as u32) };
        }
    }
    /// What the search did since the tree was planted, positions in the store, lines waiting.
    pub fn told(&self) -> (Told, usize, usize) {
        let (mut t, mut n, mut w) = (Told::default(), 0, 0);
        unsafe { gs_flow_told(self.f, &mut t, &mut n, &mut w) };
        (t, n as usize, w as usize)
    }

    /// Whether the store has room for as many more positions as a search of so many seconds asks
    /// for, going by the last one.
    fn room_for(&self, seconds: f64) -> bool {
        let (mut n, mut acts) = (0, 0);
        unsafe { gs_flow_room(self.f, &mut n, &mut acts) };
        let more = self.pace * seconds * 1.1 + 2.0 * self.chip.batch() as f64;
        let a_node = acts as f64 / n.max(1) as f64;
        n as f64 + more <= self.how.max_nodes as f64 && acts as f64 + more * a_node <= self.how.max_acts as f64
    }
    /// Moves the tree together at the front of the store: what lies under the root stays, or of that
    /// the `KEEP` positions that the most lines went through, at most a quarter of the store. (The
    /// turns above a position that goes keep its lines and results.) With `first`, a fighter and its
    /// turn, only what lies under that turn. Nothing may be out, no line under way. With `until` it is
    /// given up before anything is moved when what then comes would not be over by that time: a program
    /// that takes the core meanwhile may hold it up for a tenth of a second and more.
    fn make_room(&mut self, first: Option<(usize, usize)>, until: Option<Instant>) -> Room {
        let t0 = clock::now();
        // (the lists may run out before the positions do)
        let (mut n, mut acts) = (0, 0);
        unsafe { gs_flow_room(self.f, &mut n, &mut acts) };
        let a_node = (acts as f64 / n.max(1) as f64).max(1.0);
        let most = ((self.how.max_nodes as f64).min(self.how.max_acts as f64 / a_node) / 4.0).min(KEEP);
        let (x, turn) = first.map_or((-1, 0), |(x, i)| (x as i32, i as u32));
        let mut ends = [0; SLOTS];
        // (what stays is counted first; about as long goes into moving it)
        let left = until.map_or(f64::INFINITY, |u| u.saturating_duration_since(t0).as_secs_f64());
        let count = if self.cut > 0 { -1.0 } else { left - (0.6 * self.tidy()).min(0.5 * left) };
        self.cut = self.cut.saturating_sub(1);
        let r = unsafe { gs_flow_keep(self.f, x, turn, most as u32, count, &mut ends) };
        if r == KEEP_LATE {
            return Room::Late;
        }
        let kept = r == KEEP_DONE;
        if kept {
            self.chip.lists_from(ends);
        }
        let took = clock::since(t0);
        self.tidy.rotate_left(1);
        self.tidy[4] = took;
        self.quick = self.quick.min(took);
        self.moved = (self.moved.0 + 1, self.moved.1 + took);
        self.stayed = self.told().1;
        if kept && !self.full() { Room::Made } else { Room::Full }
    }
    /// Seconds that it takes as a rule. (Not the longest of the last ones: whatever held that one up is no part of the next.)
    fn tidy(&self) -> f64 {
        let mut t = self.tidy;
        t.sort_by(f64::total_cmp);
        t[2]
    }
    /// Whether a search of `whole` seconds with `left` of them to go does better to end where the store is full. (Only in its
    /// last quarter, unless it is so short that not even the quickest would be worth it: a store that is full
    /// when a search begins would have to stay so otherwise, and every search after it would end where it begins.)
    fn too_late(&self, left: f64, whole: f64) -> bool {
        left < (2.0 * self.tidy()).min((0.25 * whole).max(2.0 * self.quick))
    }

    /// Lines until `lines` more have their result or `until` is past; `ahead` batches out at once.
    /// Lines still waiting at the end get their results too (one or two batches), if those come
    /// within `GRACE`. Returns how many it was.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        let (t0, was) = (clock::now(), self.worked);
        let r = self.go(lines, until, 0.0, ahead, lead).and_then(|n| if self.sound() { Ok(n) } else { Err(Lost) });
        let took = clock::since(t0);
        if until.is_some() && r.is_ok() && took > 0.02 {
            (self.pace, self.think) = ((self.worked - was) as f64 / took, took);
            self.lines = r.unwrap_or(0) as f64 / took;
        }
        let late = until.map_or(0.0, |u| clock::since(u) * 1e3);
        if late > 8.0 && LATE.fetch_add(1, Relaxed) < 100 {
            rank::say(format!("gpu search: ended {late:.0} ms after its time, {:.0} ms after its last line began; {} batches out, {} lines waiting{}; the store was moved together {} times and takes {:.0} ms", clock::since(self.last) * 1e3, self.out.len(), self.told().2, if r.is_err() { ", no answer in time" } else { "" }, self.moved.0, self.tidy() * 1e3));
        }
        r
    }
    /// (`more`: seconds that the tree is searched on after this)
    fn go(&mut self, lines: u32, until: Option<Instant>, more: f64, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        let r = self.go_on(lines, until, more, ahead, lead);
        if self.holding {
            unsafe { gs_flow_most(self.f, self.most) };
            self.holding = false;
        }
        r
    }
    fn go_on(&mut self, lines: u32, until: Option<Instant>, more: f64, most: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        assert!((1..=SLOTS).contains(&most));
        let (mut ahead, mut batches) = (most, None);
        if !self.closed(until)? {
            return Ok(0);
        }
        let from = self.told().0.lines;
        let to = from.saturating_add(lines);
        // (not one line more than asked for, so that searches can be compared count for count)
        unsafe { gs_flow_goal(self.f, to) };
        let at = self.root_at();
        if self.chip.tree().0[at].result != 0 {
            return Ok(0);
        }
        let whole = until.map(|u| u.saturating_duration_since(clock::now()).as_secs_f64());
        // the oldest batch has been waited for: its word is taken, and it is not asked again
        let mut waited = false;
        loop {
            while !self.out.is_empty() && (waited || self.done(0.0)?) {
                self.settle();
                waited = false;
            }
            if until.is_some_and(|u| clock::now() >= u) || self.told().0.lines >= to {
                break;
            }
            // (once a batch: the others begin and end their moves in the middle of ours)
            if batches != Some(self.batches) {
                batches = Some(self.batches);
                let less = self.sharing.and_then(|s| s.now()).or_else(|| SHARE.now().less(self.most));
                ahead = less.map_or(most, |l| (l.0.max(1) as usize).min(most));
                unsafe { gs_flow_most(self.f, less.map_or(self.most, |l| l.1.clamp(1, self.most))) };
                self.holding = less.is_some();
            }
            if let Some(l) = lead.filter(|l| l.cfg.lead_at > 0) {
                let n = self.visits();
                if n >= l.cfg.lead_at && (self.led == 0 || n >= 2 * self.led) {
                    let mut onward = if self.led == 0 { Onward::default() } else { std::mem::take(&mut self.onward) };
                    self.led = n;
                    self.edit_root(|a| {
                        lead_turns(l.e, l.net, l.cfg, l.root, a, &mut onward);
                        hold_root(a, &l.cfg.root_gos);
                    });
                    self.price_root(l.cfg);
                    self.onward = onward;
                }
            }
            if self.tops.as_ref().is_some_and(|t| t.due(self.told().0.lines)) { self.tell(false); }
            if self.full() {
                // (not so late that it would end after `until`, and only for as long a search after it as it takes)
                let left = until.map(|u| u.saturating_duration_since(clock::now()).as_secs_f64());
                if left.zip(whole).is_some_and(|(left, whole)| self.too_late(left, whole)) {
                    break;
                }
                // (held up while it counted, it is begun anew if enough of the time is left)
                if !self.drain(until)? || self.make_room(None, until) == Room::Full {
                    break;
                }
                continue;
            }
            // (the rest of a small batch comes while others are out, or it goes when no line can go down any more)
            let wants = unsafe { gs_flow_wants(self.f) } as usize;
            let enough = if self.fewest > 0 { wants >= self.fewest as usize } else { self.out.is_empty() || wants >= self.chip.good() };
            if wants > 0 && enough && self.may(ahead) {
                if self.least > 0.0 {
                    let left = until.map_or((to - self.told().0.lines) as f64, |u| self.lines * (u.saturating_duration_since(clock::now()).as_secs_f64() + more));
                    unsafe { gs_flow_left(self.f, left as f32 / self.visits().max(1) as f32, self.least) };
                }
                if self.hand_over() {
                    continue;
                }
            }
            if unsafe { gs_flow_walk(self.f, 8) } == 0 {
                if self.may(ahead) && self.hand_over() {
                    continue;
                }
                if self.out.is_empty() {
                    break;
                }
                let t = clock::now();
                waited = self.done_by(until)?;
                self.idle += clock::since(t);
            }
        }
        self.last = clock::now();
        self.drain(until)?;
        Ok(self.told().0.lines - from)
    }

    /// It hears what the other tree did near the root, and the other way round. (`last`: the search is over)
    pub(crate) fn tell(&mut self, last: bool) {
        let Some(mut t) = self.tops.take() else { return };
        if last { t.end(self) } else { let n = self.told().0.lines; t.come(self, n) }
        self.tops = Some(t);
    }
    /// From now on this is one half of a search (`joint`), and its root is shared with the other half.
    /// While less than `core` of its lines go to pairs of its own it takes more (`took`).
    /// One line for the other half counts as `grain` more of those that went the same way, up to `most` in all: as `recall`.
    pub(crate) fn apart(&mut self, core: f64, grain: f64, most: u32) {
        unsafe { gs_flow_apart(self.f, core as f32, grain as f32, most) };
    }
    /// The next search of the half begins, with the tree of the last one.
    pub(crate) fn again(&mut self) {
        (self.batches, self.worked, self.idle, self.led) = (0, 0, 0.0, 0);
        unsafe { gs_flow_goal(self.f, u32::MAX) };
    }
    /// Whether no more lines go down because the store has no room.
    pub(crate) fn full(&self) -> bool { unsafe { gs_flow_full(self.f) } }
    /// Whether the store may have no room for `lines` more and half as many again.
    pub(crate) fn tight(&self, lines: u32) -> bool {
        let (mut n, mut acts) = (0, 0);
        unsafe { gs_flow_room(self.f, &mut n, &mut acts) };
        let more = 1.5 * lines as f64 + 4.0 * self.chip.batch() as f64;
        n as f64 + more > self.how.max_nodes as f64 || acts as f64 * (1.0 + more / n.max(1) as f64) > self.how.max_acts as f64
    }
    /// With nothing out: the store is moved together. false: there is no room.
    pub(crate) fn gather(&mut self) -> bool { self.make_room(None, None) == Room::Made }
    /// Position `node` is the `k`th shared one, and counts there as it stands now. To be said again after every change to its counts.
    pub(crate) fn share(&mut self, k: usize, node: u32) {
        unsafe { gs_flow_share(self.f, k as u32, node) };
    }
    /// The positions it took since the last call, and the lines they had then. From now on its part is `core`, and it takes only pairs where the other half can't have had more than `little` lines.
    pub(crate) fn took(&mut self, core: f64, little: f64) -> Vec<[u32; 2]> {
        let mut all = Vec::new();
        let mut some = [[0u32; 2]; 256];
        loop {
            let n = unsafe { gs_flow_took(self.f, core as f32, little as f32, some.as_mut_ptr().cast(), 256) } as usize;
            all.extend(&some[..n]);
            if n < 256 { return all; }
        }
    }
    /// What this pair of turns leads to from position `node`; with `add` it is asked for if it is not there yet.
    pub(crate) fn kid(&mut self, node: u32, pair: u32, add: bool) -> Option<u32> {
        let id = unsafe { gs_flow_kid(self.f, node, pair, add) };
        (id != NONE).then_some(id)
    }
    /// What comes after position `node`, by pair, when `tried` are the turns that lines took there.
    pub(crate) fn under(&self, node: u32, tried: &[Vec<u32>; 2], out: &mut Vec<[u32; 2]>) {
        let most = tried[0].len() * tried[1].len() + 8;
        out.resize(most, [0; 2]);
        let n = unsafe { gs_flow_under(self.f, node, tried[0].as_ptr(), tried[0].len() as u32, tried[1].as_ptr(), tried[1].len() as u32, out.as_mut_ptr(), most as u32) };
        out.truncate(n as usize);
    }
    /// Position `node` is looked at soon: its lists come into the processor's memory meanwhile.
    pub(crate) fn soon(&self, node: u32) { unsafe { gs_flow_soon(self.f, node) } }
    /// Position `node` and what comes after it are forgotten.
    pub(crate) fn cut(&mut self, node: u32) { unsafe { gs_flow_cut(self.f, node) }; }
    /// What the other half found after the position `from` by `pair`: lines, results, value, lists. It counts here too, on top of what is there. None: no room,
    /// or the answer is out, or the turns stand in another order here. `link`: its place there, if what comes after it is to follow when a line comes there.
    pub(crate) fn put(&mut self, from: u32, pair: u32, pos: &GPos, v: f32, n: u32, w: f32, lists: [&[GAct]; 2], link: Option<u32>) -> Option<u32> {
        let len = lists[0].len() as u32 | (lists[1].len() as u32) << 16;
        let id = unsafe { gs_flow_put(self.f, from, pair, pos, v, n, w, len, lists[0].as_ptr(), lists[1].as_ptr(), link.map_or(0, |w| w + 1)) };
        (id != NONE).then_some(id)
    }
    /// Where the other half's tree lies, for what is to follow (`put`). To be said again whenever that tree was moved.
    pub(crate) fn there(&mut self, s: &crate::wave::Store<'_>) {
        unsafe { gs_flow_there(self.f, s.nodes.as_ptr(), s.pos.as_ptr(), s.acts.as_ptr(), s.kids.as_ptr(), s.cfg.round, s.cfg.kid_mask) };
    }
    /// The place in the other half's tree that position `node` came over from and still has all that nobody came to here.
    pub(crate) fn link(&self, node: u32) -> Option<u32> { unsafe { gs_flow_link(self.f, node) }.checked_sub(1) }
    pub(crate) fn relink(&mut self, node: u32, to: Option<u32>) { unsafe { gs_flow_relink(self.f, node, to.map_or(0, |w| w + 1)) } }
    /// The same for a position that no line went on from there: worth `v`, or the game ended with `result`. false: no room.
    pub(crate) fn known(&mut self, from: u32, pair: u32, v: f32, result: u32) -> bool { unsafe { gs_flow_known(self.f, from, pair, v, result) } }
    /// The positions that this half is to give away (`D_LEAVES`) and that lines are still under way after.
    pub(crate) fn busy(&self) -> Vec<u32> {
        let mut v = vec![0u32; unsafe { gs_flow_busy(self.f, std::ptr::null_mut(), 0) } as usize];
        unsafe { gs_flow_busy(self.f, v.as_mut_ptr(), v.len() as u32) };
        v.sort_unstable();
        v.dedup();
        v
    }
    /// Whether a line that is under way came by position `node`, or stands there.
    pub(crate) fn passes(&self, node: u32) -> bool { unsafe { gs_flow_passes(self.f, node) } }
    /// The lines since the last `recall` that picked a pair of turns of the other half's: the position, the pair, how many.
    pub(crate) fn abroad(&mut self) -> Vec<(u32, u32, u32)> {
        let n = unsafe { gs_flow_abroad(self.f, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) } as usize;
        let mut v = [vec![0u32; n], vec![0u32; n], vec![0u32; n]];
        let [a, b, c] = &mut v;
        unsafe { gs_flow_abroad(self.f, a.as_mut_ptr(), b.as_mut_ptr(), c.as_mut_ptr(), n as u32) };
        (0..n).map(|i| (v[0][i], v[1][i], v[2][i])).collect()
    }
    /// How many positions such lines came by.
    pub(crate) fn far(&self) -> u32 { unsafe { gs_flow_far(self.f) } }
    /// The lines it counts for the other half since then.
    pub(crate) fn lent(&self) -> u32 { unsafe { gs_flow_lent(self.f) } }
    /// The lines that stopped take their visits back now, not when the next answers come.
    pub(crate) fn unstop(&mut self) { unsafe { gs_flow_unstop(self.f) } }
    /// Lines begin at these positions from now on: (position, how many, the first of the pairs that lead there from the root, how many pairs), and the pairs: (position, pair).
    /// None: at the root.
    pub(crate) fn starts(&mut self, at: Option<(&[[u32; 4]], &[[u32; 2]])>) {
        match at {
            // (an empty slice has a place too)
            Some((at, ways)) => unsafe { gs_flow_starts(self.f, at.as_ptr(), at.len() as u32, ways.as_ptr(), ways.len() as u32) },
            None => unsafe { gs_flow_starts(self.f, std::ptr::null(), 0, std::ptr::null(), 0) },
        }
    }
    /// How many of them are still to begin.
    pub(crate) fn to_come(&self) -> u32 { unsafe { gs_flow_to_come(self.f) } }
    /// They are not counted here any more. Until the next time they count for `most` lines at most, or as many as there are.
    pub(crate) fn recall(&mut self, most: u32) {
        unsafe { gs_flow_recall(self.f, most) };
    }
    /// One turn of `run`'s loop, for who has other things to do beside it: answers that are there are taken in, a batch goes if one may, a few
    /// lines go down. Returns how many did; None: there is nothing to do before the next answers.
    pub(crate) fn turn(&mut self, ahead: usize) -> Result<Option<u32>, Lost> {
        while !self.out.is_empty() && self.done(0.0)? { self.settle(); }
        // (only what waits is still worked out then)
        if self.full() { return Ok(self.last_ones(ahead)); }
        if self.may(ahead) && unsafe { gs_flow_wants(self.f) } > 0 && self.hand_over() { return Ok(Some(0)); }
        match unsafe { gs_flow_walk(self.f, 8) } {
            0 => Ok(self.last_ones(ahead)),
            n => Ok(Some(n as u32)),
        }
    }
    /// With no line to send down: what is left goes to the chip, if it may.
    fn last_ones(&mut self, ahead: usize) -> Option<u32> {
        if self.may(ahead) && self.hand_over() { return Some(0); }
        // (lines may have stopped where only the lists are wanted)
        if self.valued > 0 { self.chip.flush(); }
        None
    }
    /// Waits for the oldest batch, if one is out.
    pub(crate) fn pause(&mut self, until: Option<Instant>) -> Result<(), Lost> {
        if !self.out.is_empty() && self.done_by(until)? { self.settle(); }
        Ok(())
    }
    /// Every line that is under way gets its result.
    pub(crate) fn finish(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        unsafe { gs_flow_goal(self.f, u32::MAX) };
        self.drain(until)
    }

    /// `run`, but every line begins with turn `ours` of fighter `me`, and the other's first turns come
    /// in the shares they have now (`pvsearch::Search::ponder`). None: that turn is not one of the
    /// root's, or nothing was searched yet.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, mut until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        // (a word from the ladder may come while it waits)
        if until.is_none() && self.chip.held_up() { until = Some(clock::now() + SHORTLY); }
        if !self.closed(until)? {
            return Ok(Some(0));
        }
        if self.visits() == 0 {
            return Ok(None);
        }
        let Some(i) = self.lists()[me].iter().position(|a| a.turn() == *ours) else { return Ok(None) };
        let wait = until.map_or(0.0, |u| u.saturating_duration_since(clock::now()).as_secs_f64());
        // (what stayed last time stays again: not before it is the smaller part)
        if self.told().1 as u32 >= 2 * self.tidied && !self.room_for(wait + self.think) {
            // Now is the cheap time to make room for the next search: the turn is sent, so nothing
            // under another of our turns is ever wanted again, and the wait for the next tick is not
            // on our clock.
            if self.make_room(Some((me, i)), None) != Room::Late {
                self.tidied = self.told().1 as u32;
            }
            // (the bot waits in slices shorter than this takes, and one without a line ends its wait)
            until = until.map(|u| u.max(clock::now() + Duration::from_millis(2)));
        }
        unsafe { gs_flow_first(self.f, me as i32, i as u32) };
        let r = self.go(lines, until, self.think, ahead, None);
        unsafe { gs_flow_first(self.f, -1, 0) };
        if self.sound() { r.map(Some) } else { Err(Lost) }
    }

    /// From now on every line begins with this turn of a fighter, as in `ponder`. None: as ever. false: it is not one of the root's. Nothing may be out.
    pub(crate) fn begin_with(&mut self, first: Option<(usize, &RawTurn)>) -> bool {
        unsafe { gs_flow_first(self.f, -1, 0) };
        let Some((me, ours)) = first else { return true };
        let Some(i) = self.lists()[me].iter().position(|a| a.turn() == *ours) else { return false };
        unsafe { gs_flow_first(self.f, me as i32, i as u32) };
        true
    }

    /// More lines that begin with given pairs of the root's turns (`pvsearch::Search::fill_pairs`), until each has `floor`, `lines` are run or `until` has
    /// come. Returns how many it was.
    pub fn fill_pairs(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>, ahead: usize) -> Result<u32, Lost> {
        if pairs.is_empty() || !self.closed(until)? || self.visits() == 0 {
            return Ok(0);
        }
        let pairs: Vec<u32> = pairs.iter().map(|p| (p.0 as u32) << 16 | p.1 as u32).collect();
        unsafe { gs_flow_pairs(self.f, pairs.as_ptr(), pairs.len() as u32, floor) };
        let r = self.go(lines, until, 0.0, ahead, None);
        unsafe { gs_flow_first(self.f, -1, 0) };
        if self.sound() { r } else { Err(Lost) }
    }
    /// What the lines that began with this pair of turns brought (`pvsearch::Search::pair`).
    pub fn pair(&mut self, i: usize, j: usize) -> (f32, u32) {
        match unsafe { gs_flow_child(self.f, i as u32, j as u32) } {
            NONE => (0.0, 0),
            id => {
                let d = &self.chip.tree().0[id as usize];
                // (worked out ahead, and no line has been there)
                if d.q == 1 {
                    return (0.0, 0);
                }
                ((d.w + d.v) / (1 + d.n) as f32, 1 + d.n)
            }
        }
    }

    /// The codes of these two of the root's turns.
    pub(crate) fn codes(&mut self, i: usize, j: usize) -> [u32; 2] {
        let l = self.lists();
        [l[0][i].code(), l[1][j].code()]
    }
    /// The position after this pair of turns: the lines that went on from it, the sum of their results, and what the network says of it. None: no line has been there.
    pub(crate) fn after(&mut self, i: usize, j: usize) -> Option<(u32, f32, f32)> {
        let at = self.child(i, j)? as usize;
        let d = &self.chip.tree().0[at];
        (d.q != 1).then_some((d.n, d.w, d.v))
    }

    /// The position this pair of turns leads to becomes the root, with all that was searched under
    /// it. false, and nothing changed: it is not in the tree, or the game ends there. (`plant` is
    /// next then.)
    pub fn advance(&mut self, turns: &[RawTurn; 2], cfg: &PvConfig) -> bool {
        if self.closed(None).is_err() || !self.sound() {
            return false;
        }
        let l = self.lists();
        let [Some(i), Some(j)] = [0, 1].map(|x| l[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        self.move_to(i, j, cfg)
    }
    /// The same when only the position the game came to is known (`pvsearch::Search::advance_to`): of
    /// the pairs of turns that lead to `now`, the one most lines went through.
    /// With `due` what is still out is waited for until then. If it does not come the root moves on all the same, for a turn to be chosen by what is there: the lines that
    /// are out count with their turns' averages, and the tree is lost after that.
    pub fn advance_to(&mut self, e: &Engine, old_root: &State, now: &State, cfg: &PvConfig) -> bool {
        let due = self.due.take().filter(|_| self.chip.held_up());
        let Ok(closed) = self.closed(due.map(|d| d.min(clock::now() + SHORTLY))) else { return false };
        if !self.sound() { return false; }
        if closed { return self.follow(e, old_root, now, cfg, true); }
        // (where the game went on to a position that is not there, it is for another search to make use of the time)
        let there = self.follow(e, old_root, now, cfg, false);
        if there && self.closed(due) == Ok(true) && self.sound() { return self.follow(e, old_root, now, cfg, true); }
        let there = there && self.sound() && self.follow(e, old_root, now, cfg, true);
        self.lost = true;
        there
    }
    /// The next `advance_to` is for a move that has to end by then.
    pub fn due(&mut self, by: Option<Instant>) { self.due = by; }
    /// Whether the game went on to a position after the root; with `go` that is the root then.
    fn follow(&mut self, e: &Engine, old_root: &State, now: &State, cfg: &PvConfig, go: bool) -> bool {
        let l = self.lists();
        let mut pairs: Vec<(u32, usize, usize)> = Vec::new();
        for i in (0..l[0].len()).filter(|i| l[0][*i].n > 0) {
            for j in (0..l[1].len()).filter(|j| l[1][*j].n > 0) {
                let id = unsafe { gs_flow_child(self.f, i as u32, j as u32) };
                if id != NONE {
                    pairs.push((self.chip.tree().0[id as usize].n, i, j));
                }
            }
        }
        pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
        for (_, i, j) in pairs {
            let mut s = *old_root;
            e.step(&mut s, &[l[0][i].turn(), l[1][j].turn()]);
            if s == *now {
                return !go || self.move_to(i, j, cfg);
            }
        }
        false
    }
    /// The position that a pair of the root's turns leads to, when its answer is there and the game goes on from it.
    pub(crate) fn child(&self, i: usize, j: usize) -> Option<u32> {
        let id = unsafe { gs_flow_child(self.f, i as u32, j as u32) };
        (id != NONE).then_some(id)
    }
    pub(crate) fn move_to(&mut self, i: usize, j: usize, cfg: &PvConfig) -> bool {
        let Some(id) = self.child(i, j) else { return false };
        unsafe { gs_flow_root(self.f, id) };
        (self.led, self.tidied) = (0, 0);
        self.edit_root(|a| {
            widen(a, cfg.even, cfg.even_root);
            hold_root(a, &cfg.root_gos);
        });
        self.price_root(cfg);
        true
    }

    /// Lines that went through the root.
    pub fn visits(&mut self) -> u32 {
        let at = self.root_at();
        self.chip.tree().0[at].n
    }
    /// Each fighter's turns at the root with their lines and mean result (`pvsearch::Search::root`).
    pub fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        let at = self.root_at();
        let t = self.chip.tree();
        root(t.0, t.2, at)
    }
    /// The root's value for fighter 0 (`pvsearch::Search::value`).
    pub fn value(&mut self) -> f32 {
        let at = self.root_at();
        let d = &self.chip.tree().0[at];
        if d.n > 0 { d.w / d.n as f32 } else { d.v }
    }
    /// The lines each turn at the root earned (`pvsearch::Search::root_earned`).
    pub fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] {
        let (n, l) = (self.visits(), self.lists());
        l.map(|a| earned(cfg, n, &a))
    }
}

/// A chip whose answers are held back (`Slow::silent`), asked with `wait` when a batch may take
/// `patience` seconds: the time goes by, and nothing comes.
pub(crate) fn silence(wait: f64, patience: f64) -> Result<bool, Lost> {
    // (awake, as when a real chip is silent: a Mac sleeps up to half as long again as it was asked to)
    let from = clock::now();
    while clock::since(from) < wait.min(patience) {
        std::hint::spin_loop();
    }
    if wait >= patience { Err(Lost) } else { Ok(false) }
}
/// How long that takes with `Slow`: as with the GPU.
const SILENCE: f64 = 0.06;

/// This processor in the GPU's place: the same work, one position after another.
pub struct Slow<'a> {
    maps: Vec<(&'a PvNet, Tables)>,
    now: usize,
    aim: GAims,
    /// a batch counts as done only when it has been asked after this many times
    pub lag: usize,
    /// For measuring: a batch takes so many ms, and so many for each of its positions, by the time that `at` tells; when it is, and those that are out
    pub takes: Option<[f64; 2]>,
    pub ms: f64,
    pub due: std::collections::VecDeque<f64>,
    asked: usize,
    /// the values come before the lists (`Chip::early`); the batches whose lists are to be made: place, positions; how many each place has
    pub early: bool,
    late: Vec<usize>,
    many: [usize; SLOTS],
    /// for tests: the network's numbers are off by up to this much, other ones each time, as those of another GPU or of the Neural Engine are
    pub off: f32,
    /// for tests: `Chip::good`
    pub good: usize,
    /// for tests: while it is set no batch is ever done
    pub silent: Option<&'a std::sync::atomic::AtomicBool>,
    even: f32,
    size: usize,
    nodes: Vec<GNode>,
    pos: Vec<GPos>,
    acts: Vec<GAct>,
    table: Vec<Kid>,
    n_acts: [u32; SLOTS],
    max_acts: u32,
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
    pub fn new(mut maps: Vec<(&'a PvNet, Tables)>, how: &FlowHow, size: usize, lag: usize) -> Slow<'a> {
        maps.iter_mut().for_each(|m| m.1.told = m.0.reads_since());
        let (n, views) = (how.max_nodes as usize, 2 * size);
        assert!(maps.iter().all(|m| m.0.n_in == victris_engine::pvnet::IN), "a network of today's inputs");
        Slow {
            maps, now: 0, aim: GAims::default(), lag, takes: None, ms: 0.0, due: Default::default(), asked: 0, early: false, late: Vec::new(), many: [0; SLOTS], off: 0.0, good: 0, silent: None, even: how.even, size,
            nodes: vec![GNode::default(); n], pos: vec![GPos::default(); n], acts: vec![GAct::default(); (how.max_acts + how.own) as usize], table: vec![Kid::default(); buckets(n)], n_acts: parts(how.max_acts), max_acts: how.max_acts,
            asks: vec![GAsk::default(); size * SLOTS], got: vec![GGot::default(); size * SLOTS],
            idx: vec![0; views * CAPIN], val: vec![0.0; views * CAPIN], cnt: vec![0; views], out: vec![0.0; views * OUT * SLOTS], x: Inputs::default(), p: Pass::default(),
        }
    }
}

impl Chip for Slow<'_> {
    fn turn_to(&mut self, map: usize) {
        self.now = map;
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.table)
    }
    fn tables(&mut self) -> &mut Tables {
        &mut self.maps[self.now].1
    }
    fn aims(&mut self) -> &mut GAims {
        &mut self.aim
    }
    fn batch(&self) -> usize {
        self.size
    }
    fn good(&self) -> usize {
        self.good
    }
    fn clear(&mut self) {
        self.n_acts = parts(self.max_acts);
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        self.n_acts = at;
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.asks[slot * self.size..][..self.size]
    }
    fn at(&mut self, ms: f64) -> Option<f64> {
        self.ms = ms;
        self.due.front().copied()
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.flush();
        self.many[slot] = n;
        if let Some([takes, each]) = self.takes { self.due.push_back(self.ms + takes + each * n as f64); }
        let out = &mut self.out[slot * 2 * self.size * OUT..];
        let (net, tables) = &self.maps[self.now];
        let (w, asks, got) = (tables.raw(), &self.asks[slot * self.size..][..n], &mut self.got[slot * self.size..][..n]);
        assert!(self.n_acts[slot] as usize + n * 2 * LISTS <= (slot + 1) * part_len(self.max_acts) as usize);
        unsafe { gs_flow_step(&w, self.pos.as_mut_ptr(), asks.as_ptr(), got.as_mut_ptr(), n as u32, self.idx.as_mut_ptr(), self.val.as_mut_ptr(), self.cnt.as_mut_ptr()) };
        for v in 0..2 * n {
            let k = self.cnt[v] as usize;
            (self.x.n, self.x.n0, self.x.n1) = (k, k, k);
            self.x.idx[..k].copy_from_slice(&self.idx[v * CAPIN..][..k]);
            self.x.val[..k].copy_from_slice(&self.val[v * CAPIN..][..k]);
            net.forward(&self.x, &mut self.p);
            out[v * OUT] = self.p.g;
            out[v * OUT + 1..][..CLASSES].copy_from_slice(&self.p.logits);
            if self.off > 0.0 {
                let mut r = 0x9e37_79b9u32.wrapping_mul(asks[v / 2].id * 2 + v as u32 % 2 + 1);
                for o in &mut out[v * OUT..][..CLASSES + 1] {
                    r = (r ^ r >> 15).wrapping_mul(0x2c1b_3c6d).wrapping_add(0x9e37_79b9);
                    *o += self.off * (r as f32 / u32::MAX as f32 * 2.0 - 1.0);
                }
            }
        }
        if self.early {
            // (what is not there yet would lead far off)
            for (i, g) in got.iter_mut().enumerate() { (g.v, g.acts, g.len) = (((out[2 * i * OUT] - out[(2 * i + 1) * OUT]) * 0.5).tanh(), [!0; 2], [!0; 2]); }
        } else {
            self.learn(slot);
        }
    }
    fn early(&self) -> bool {
        self.early
    }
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
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        (&self.asks[slot * self.size..][..self.size], &self.got[slot * self.size..][..self.size])
    }
    fn back(&mut self) -> bool {
        self.late.clear();
        self.due.clear();
        !self.silent.is_some_and(|s| s.load(Relaxed))
    }
}
impl Slow<'_> {
    /// The lists of the batch in place `slot`.
    fn learn(&mut self, slot: usize) {
        let (n, w) = (self.many[slot], self.maps[self.now].1.raw());
        let (asks, got) = (&self.asks[slot * self.size..][..n], &mut self.got[slot * self.size..][..n]);
        unsafe { gs_flow_learn(&w, self.pos.as_ptr(), &self.aim, asks.as_ptr(), got.as_mut_ptr(), n as u32, self.out[slot * 2 * self.size * OUT..].as_ptr(), self.even, self.acts.as_mut_ptr(), &mut self.n_acts[slot]) };
    }
    fn ended(&mut self, wait: f64) -> Result<bool, Lost> {
        if self.silent.is_some_and(|s| s.load(Relaxed)) {
            return silence(wait, SILENCE);
        }
        if self.takes.is_some() {
            // (one that is waited for comes at once: that is only at the end)
            let there = wait > 0.0 || self.due.front().is_some_and(|d| *d <= self.ms);
            if there { self.due.pop_front(); }
            return Ok(there);
        }
        self.asked += 1;
        if wait > 0.0 || self.asked > self.lag {
            self.asked = 0;
            return Ok(true);
        }
        Ok(false)
    }
}
