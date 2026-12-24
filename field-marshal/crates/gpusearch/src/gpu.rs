//! The kernels on the GPU of a Mac: compiled from source at run time, and the buffers they work on.

use crate::corenet::{half, last_layer, whole};
use crate::flow::{buckets, parts, silence, Chip, FlowHow, GAsk, GGot, Kid, Lost, HOLLOW, SLOTS};
use crate::tree::{GAct, GCfg, GNode};
use crate::*;
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::pvnet::PvNet;

extern "C" {
    fn gm_open(src: *const c_char, names: *const *const c_char, n: i32, side: i32) -> *mut c_void;
    fn gm_buffer(g: *mut c_void, len: usize, hidden: i32) -> i32;
    fn gm_stride(g: *mut c_void, slot: i32, bytes: usize);
    fn gm_ptr(g: *mut c_void, b: i32) -> *mut c_void;
    fn gm_bind(g: *mut c_void, slot: i32, b: i32);
    pub(crate) fn gm_lend(from: *mut c_void, b: i32, to: *mut c_void, slot: i32);
    pub(crate) fn gm_ready(g: *mut c_void);
    fn gm_arm(g: *mut c_void, c: *const Cmd, n: i32, ahead: i32);
    fn gm_go(g: *mut c_void, c: *const Cmd, n: i32, place: i32);
    fn gm_split(g: *mut c_void, c: *const Cmd, n: i32, half: i32, place: i32, q: *mut c_void, map: i32, from: i32, boards: *const u32);
    fn gm_early(g: *mut c_void, last: *const Cmd, each: i32, of: *const i32, many: i32, c: *const Cmd, n: i32, place: i32, q: *mut c_void, map: i32, from: i32, boards: *const u32);
    fn gm_there() -> i32;
    fn gm_time(g: *mut c_void, c: *const Cmd, n: i32) -> f64;
    pub(crate) fn gm_beat(g: *mut c_void, kernel: i32) -> f64;
    fn gm_trip(g: *mut c_void, c: *const Cmd, n: i32, armed: i32, t: *mut f64) -> i32;
    pub(crate) fn gm_poll(g: *mut c_void, wait: f64, cold: f64) -> i32;
    #[cfg(test)]
    fn gm_mute(g: *mut c_void, place: i32);
    fn gm_why(g: *mut c_void, did: u32, of: u32);
    pub(crate) fn gm_anew(g: *mut c_void) -> i32;
    pub(crate) fn gm_out(g: *mut c_void) -> i32;
    pub(crate) fn gm_worked(g: *mut c_void) -> f64;
    pub(crate) fn gm_spent(g: *mut c_void, n: *mut i32) -> f64;
    fn gm_close(g: *mut c_void);
    // (`nine.m`)
    fn gm_nine(gs: *const *mut c_void, paths: *const *const c_char, maps: i32, n_in: i32, out: i32, views: i32, places: i32, threads: i32) -> *mut c_void;
    fn gm_nine_at(q: *mut c_void, place: i32, side: i32) -> u64;
    fn gm_nine_did(q: *mut c_void, t: *mut f64);
    fn gm_nine_drop(q: *mut c_void) -> i32;
    fn gm_nine_ptr(q: *mut c_void, place: i32, side: i32) -> *mut u16;
    fn gm_nine_row(q: *mut c_void, side: i32) -> i32;
    fn gm_nine_state(q: *mut c_void, place: i32) -> i32;
}

/// A kernel over `groups` groups of `threads` threads; it sees `value` in slot 30.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Cmd {
    kernel: i32,
    groups: [u32; 3],
    threads: [u32; 3],
    value: u32,
}

pub(crate) const HEAD: &str = include_str!("head.metal");
const KERNELS: &str = concat!(include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("flow.h"), "\n", include_str!("flow.metal"));
/// The kernels in the order a batch goes through them, and the one of `gm_beat`.
const KERNEL: [&str; STEPS + 3] = ["f_step", "f_read", "first", "second", "third", "f_learn", "f_beat", "f_look", "f_late"];
const STEPS: usize = 6;
/// The same where the Neural Engine runs the network, after the first `HALF` of them.
const SPLIT: usize = 4;
const HALF: usize = 2;
/// Boards that a model of the Neural Engine takes at a time, and how many of its places a batch may fill.
const VIEWS: usize = crate::cores::PLACE_VIEWS;
/// How full a run is meant to be: how many boards of a batch the network has to read is only known once the GPU has looked them up.
const FULL: f64 = 0.92;
const EACH: usize = 4;
/// Views a tile of the second and third layer (`net.metal`).
pub(crate) const TILE: u32 = 16;

/// How many views of a batch are new to the network and how many it knows, with the batch's number
/// (0: every view goes through the network and nothing is kept), and how many are done. `GFresh` in
/// `net.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GFresh {
    now: u32,
    new: u32,
    had: u32,
    /// views whose list of turns the GPU has written, its last step
    lists: u32,
}
/// Where the Neural Engine finds a batch's boards and leaves what it says of them. `GNine` in `flow.metal`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default)]
struct GNine {
    x: [u64; EACH],
    y: [u64; EACH],
    row: [u32; 2],
    pad: [u32; 2],
}
/// A board the network was asked about. `GKnown` in `net.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GKnown {
    name: [u32; 2],
    now: u32,
    v: f32,
}

/// Seconds after which a batch counts as lost; one takes 0.3 ms, more when others use the GPU too.
pub const PATIENCE: f64 = 0.06;
/// The same for a batch that is not with the GPU yet, because its memory is still being made ready,
/// and for one that comes a second or more after the one before it: the GPU may be asleep.
pub(crate) const COLD: f64 = 0.25;
/// And for the very first ones, before any match, when all the memory is made ready for the GPU.
pub(crate) const FIRST: f64 = 20.0;
/// The GPU counts as ready when an empty batch comes back within so many seconds, on every map, so
/// many rounds in a row.
pub(crate) const READY: (f64, u32) = (0.005, 5);

/// A buffer the processor sees too. It goes with the `Gpu` that made it.
pub(crate) struct Buf<T> {
    pub(crate) p: *mut T,
    len: usize,
    pub(crate) id: i32,
}
impl<T: Copy> std::ops::Deref for Buf<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        unsafe { std::slice::from_raw_parts(self.p, self.len) }
    }
}
impl<T: Copy> std::ops::DerefMut for Buf<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        unsafe { std::slice::from_raw_parts_mut(self.p, self.len) }
    }
}

/// Compiled kernels and the buffers bound to their slots.
pub(crate) struct Gpu(pub(crate) *mut c_void);
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { gm_close(self.0) }
    }
}
impl Gpu {
    /// Err: there is no GPU, or the kernels do not compile (the compiler's words are on stderr).
    pub(crate) fn open(defs: &[(&str, usize)], kernels: &str, names: &[&str], side: bool) -> Result<Gpu, String> {
        let defs: String = defs.iter().map(|(k, v)| format!("#define {k} {v}\n")).collect();
        let src = CString::new(format!("{HEAD}\n{defs}{kernels}")).unwrap();
        let names: Vec<_> = names.iter().map(|n| CString::new(*n).unwrap()).collect();
        let names: Vec<_> = names.iter().map(|n| n.as_ptr()).collect();
        let g = unsafe { gm_open(src.as_ptr(), names.as_ptr(), names.len() as i32, side as i32) };
        if g.is_null() { Err("no GPU, or its kernels do not compile".into()) } else { Ok(Gpu(g)) }
    }
    pub(crate) fn buffer(&self, slot: i32, bytes: usize, hidden: bool) -> Result<i32, String> {
        let id = unsafe { gm_buffer(self.0, bytes, hidden as i32) };
        if id < 0 {
            return Err(format!("no room for a buffer of {bytes} bytes"));
        }
        unsafe { gm_bind(self.0, slot, id) };
        Ok(id)
    }
    /// A buffer both sides see, all zero, bound to `slot`.
    pub(crate) fn shared<T: Copy>(&self, slot: i32, len: usize) -> Result<Buf<T>, String> {
        let id = self.buffer(slot, len * std::mem::size_of::<T>(), false)?;
        Ok(Buf { p: unsafe { gm_ptr(self.0, id) } as *mut T, len, id })
    }
    /// A buffer that only the GPU sees, of `bytes` bytes for each batch out.
    fn hidden(&self, slot: i32, bytes: usize) -> Result<(), String> {
        let bytes = bytes.next_multiple_of(256);
        self.buffer(slot, bytes * SLOTS, true)?;
        unsafe { gm_stride(self.0, slot, bytes) };
        Ok(())
    }
    pub(crate) fn hold<T: Copy>(&self, slot: i32, from: &[T]) -> Result<Buf<T>, String> {
        let mut b = self.shared(slot, from.len())?;
        b.copy_from_slice(from);
        Ok(b)
    }
}

/// One map's part: its kernels, tables and network, and the batches out.
struct Map {
    g: Gpu,
    t: Tables,
    /// the network's layers
    h: [u32; 2],
    aim: Buf<GAims>,
    n_acts: Buf<u32>,
    asks: Buf<GAsk>,
    got: Buf<GGot>,
    // the directions past the table's own, which change with `Tables::pack`
    dirs: Buf<GDir>,
    sweeps: Buf<GSweep>,
    fresh: Buf<GFresh>,
    nine: Buf<GNine>,
}

impl Map {
    fn open(net: &PvNet, mut t: Tables, how: &FlowHow, size: usize, side: bool, number: usize) -> Result<Map, String> {
        let views = 2 * size;
        let net = net.widened();
        t.told = net.reads_since();
        if net.n_in != victris_engine::pvnet::IN || net.h1 % 128 != 0 || net.h2 % 32 != 0 {
            return Err(format!("a network of another shape ({} inputs, {}x{})", net.n_in, net.h1, net.h2));
        }
        let g = Gpu::open(&[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", t.n_rows()), ("KNOWN", how.known.max(1) as usize), ("SALT", number), ("NAMES", (how.join != 0) as usize), ("SIDE", side as usize), ("VIEWS", VIEWS), ("NINE_EACH", EACH)], KERNELS, &KERNEL, side)?;
        g.hold(0, &[t.rules])?;
        for (slot, bytes) in [(1, &t.walls), (3, &t.los)] {
            g.hold(slot, bytes)?;
        }
        g.hold(2, &t.free)?;
        g.hold(4, &t.near)?;
        let (sweeps, dirs) = (g.hold(5, &t.sweeps)?, g.hold(6, &t.dirs)?);
        g.hold(7, &t.reach)?;
        g.hold(8, &t.bounce)?;
        let aim = g.shared(9, 1)?;
        g.hold(10, &[GCfg { even: how.even, max_acts: how.max_acts }])?;
        let n_acts = g.shared(11, SLOTS)?;
        let fresh = g.shared(12, SLOTS)?;
        g.hidden(13, views * 16)?;
        let nine = g.shared(20, SLOTS)?;
        let (asks, got) = (g.shared(18, size * SLOTS)?, g.shared(19, size * SLOTS)?);
        // the network's inputs, their values and how many, the layers between, the numbers that come out
        g.hidden(22, views * CAPIN * 2)?;
        g.hidden(23, views * CAPIN * 4)?;
        g.hidden(24, views * 2)?;
        g.hidden(27, views * net.h1 * 2)?;
        g.hidden(28, views * net.h2 * 2)?;
        // (and a tile's rows more: the known views' stand at the end)
        g.hidden(29, (views + TILE as usize) * OUT * 4)?;
        let (halves, bias) = layers(&net, &t);
        g.hold(25, &halves)?;
        g.hold(26, &bias)?;
        Ok(Map { h: [net.h1 as u32, net.h2 as u32], aim, n_acts, asks, got, dirs, sweeps, fresh, nine, t, g })
    }
}

/// A network's weights as the kernels read them: all of them in one buffer, the biases in another; the score and the kinds of turn
/// side by side.
pub(crate) fn layers(net: &PvNet, t: &Tables) -> (Vec<u16>, Vec<f32>) {
    let (l, h1, h2) = (net.layout(), net.h1, net.h2);
    let (last, out) = last_layer(net);
    let bias = [&net.w[l.b1..l.b1 + h1], &net.w[l.b2..l.b2 + h2], &out].concat();
    let halves: Vec<u16> = net.w[l.t1..l.b1].iter().chain(&t.rows(net)).chain(&net.w[l.t2..l.b2]).chain(&last).map(|v| half(*v)).collect();
    (halves, bias)
}

/// Whether this machine has a GPU: a test that cannot open a search is no pass then.
pub fn there() -> bool { unsafe { gm_there() != 0 } }

/// The GPU as a `Chip`: one store for the tree, and each map's kernels, tables and network.
pub struct Metal {
    maps: Vec<Map>,
    now: usize,
    size: usize,
    nodes: Vec<GNode>,
    table: Vec<Kid>,
    // (the first map's buffers, lent to the others)
    pos: Buf<GPos>,
    acts: Buf<GAct>,
    max_acts: u32,
    /// what the network said before, None: that is not kept
    known: Option<Buf<GKnown>>,
    look_up: bool,
    /// the answers have the positions' names
    names: bool,
    /// batches handed over
    handed: u32,
    /// positions of the batch that each place had last
    asked: [u32; SLOTS],
    /// a batch broke, or came back undone: new queues are made before the next search
    broke: bool,
    /// views the network was spared, and all of them, since `spared` was last asked
    spared: (u64, u64),
    /// boards of a position that the network read lately
    each: f64,
    /// when the last batch came back
    last: Instant,
    /// whether batches are free of each other, and handed over only when they are wanted: else the Neural Engine can have no part in them
    apart: bool,
    /// the Neural Engine's queue (`nine.m`), once it runs the network for the batches (`engine`), and whether it still does
    nine: *mut c_void,
    split: bool,
    /// the core reads the values from there itself (`Chip::early`), and the lists of the batches in `late` are made with the next one
    early: bool,
    late: Vec<i32>,
    /// for tests: while it is set no batch comes back in time, though the GPU does the work
    silent: Option<&'static AtomicBool>,
}
// The buffers are shared memory; between a batch's `start` and its `done` the GPU alone writes what
// the batch asks for.
unsafe impl Send for Metal {}

impl Metal {
    /// `size`: most positions of a batch; `side`: whether the GPU may work on two batches side by side
    /// (which way is faster depends on the machine: `shim.m`).
    pub fn open(maps: Vec<(&PvNet, Tables)>, how: &FlowHow, size: usize, side: bool) -> Result<Metal, String> {
        let (size, n) = (size.next_multiple_of(TILE as usize), how.max_nodes as usize);
        assert!(size * SLOTS < 1 << 16, "a batch's place has 16 bits");
        let maps = maps.into_iter().enumerate().map(|(i, (net, t))| Map::open(net, t, how, size, side, i)).collect::<Result<Vec<_>, _>>()?;
        let first = maps.first().ok_or("no map")?;
        let (pos, acts) = (first.g.shared(14, n)?, first.g.shared(15, (how.max_acts + how.own) as usize)?);
        let boards = how.known as usize;
        assert!(boards == 0 || boards.is_power_of_two(), "the number of boards that are kept must be a power of two");
        let known: Buf<GKnown> = first.g.shared(16, boards.max(1))?;
        let kept = first.g.buffer(17, boards.max(1) * OUT * 2, true)?;
        for m in &maps[1..] {
            for (slot, id) in [(14, pos.id), (15, acts.id), (16, known.id), (17, kept)] {
                unsafe { gm_lend(first.g.0, id, m.g.0, slot) };
            }
        }
        let known = (boards > 0).then_some(known);
        let mut m = Metal { now: 0, size, nodes: vec![GNode::default(); n], table: vec![Kid::default(); buckets(n)], pos, acts, max_acts: how.max_acts, known, look_up: true, names: how.join != 0, handed: 0, asked: [0; SLOTS], broke: false, spared: (0, 0), each: 1.0, maps, last: Instant::now(), apart: false, nine: std::ptr::null_mut(), split: false, early: false, late: Vec::new(), silent: None };
        // (`GPUSEARCH_AHEAD`: for `speed` and other measuring)
        let ahead = std::env::var("GPUSEARCH_AHEAD").map_or(how.armed as i32, |v| v.parse().expect("GPUSEARCH_AHEAD is a number"));
        m.apart = side && ahead <= 0;
        for map in 0..m.maps.len() {
            m.now = map;
            let c = m.steps(0, 1);
            unsafe { gm_arm(m.maps[map].g.0, c.as_ptr(), c.len() as i32, ahead) };
        }
        m.ready()?;
        Ok(m)
    }
    /// No search is to wait for memory or for a kernel's first run: all of the store is made ready
    /// here, and every kernel runs, on batches of one position, which is all zeros.
    fn ready(&mut self) -> Result<(), String> {
        let (from, mut good, mut slow) = (Instant::now(), 0, Vec::new());
        while good < READY.1 {
            let mut worst = 0f64;
            for map in 0..self.maps.len() {
                self.now = map;
                unsafe { gm_ready(self.maps[map].g.0) };
                let t = Instant::now();
                self.hand_over(0, 1);
                if unsafe { gm_poll(self.maps[map].g.0, FIRST, FIRST) } != 1 {
                    return Err(format!("the GPU gave no first answer in {FIRST} s"));
                }
                if !self.whole(0) {
                    return Err("the GPU did not do its first batch".into());
                }
                worst = worst.max(t.elapsed().as_secs_f64());
            }
            good = if worst < READY.0 { good + 1 } else { 0 };
            if good == 0 {
                slow.push(format!("{:.0}", worst * 1e3));
            }
            if from.elapsed().as_secs_f64() > 2.0 * FIRST {
                return Err(format!("the GPU's memory does not stay ready: empty batches took {} ms", slow.join(", ")));
            }
        }
        eprintln!("gpu search: ready after {:.0} ms; rounds of empty batches before that took {} ms", from.elapsed().as_secs_f64() * 1e3, slow.join(", "));
        (self.now, self.last) = (0, Instant::now());
        Ok(())
    }
    /// From now on the Neural Engine runs the network for the batches, and the GPU only plays the turns, writes the inputs down before it
    /// and the lists of turns after it. `models`: for each map its network as a compiled Core ML model, `VIEWS` boards at a time, `x` in
    /// and `out` out in half floats. Opened with `side`, and without hand-overs ahead of time. Nothing may be out.
    pub fn engine(&mut self, models: &[String]) -> Result<(), String> {
        assert!(models.len() == self.maps.len() && self.nine.is_null());
        if !self.apart { return Err("the Neural Engine reads batches only side by side, none written down ahead of time".into()); }
        if 2 * self.size > EACH * VIEWS { return Err(format!("batches of {} positions are too large for the Neural Engine's places", self.size)); }
        let paths: Vec<CString> = models.iter().map(|p| CString::new(p.as_str()).unwrap()).collect();
        let (paths, gs): (Vec<_>, Vec<_>) = (paths.iter().map(|p| p.as_ptr()).collect(), self.maps.iter().map(|m| m.g.0).collect());
        let q = unsafe { gm_nine(gs.as_ptr(), paths.as_ptr(), gs.len() as i32, victris_engine::pvnet::IN as i32, OUT as i32, VIEWS as i32, (EACH * SLOTS) as i32, 2) };
        if q.is_null() { return Err("the Neural Engine does not take the networks".into()); }
        for m in &mut self.maps {
            for (slot, n) in m.nine.iter_mut().enumerate() {
                let at = |side| std::array::from_fn(|i| unsafe { gm_nine_at(q, (slot * EACH + i) as i32, side) });
                *n = GNine { x: at(0), y: at(1), row: [0, 1].map(|side| unsafe { gm_nine_row(q, side) } as u32), pad: [0; 2] };
            }
        }
        (self.nine, self.split) = (q, true);
        self.ready()?;
        // (`GPUSEARCH_LATE`: for measuring, a batch's values come with its lists)
        self.early = std::env::var_os("GPUSEARCH_LATE").is_none();
        Ok(())
    }
    /// For tests: no batch comes back in time while `flag` is set.
    pub fn silent_while(mut self, flag: &'static AtomicBool) -> Metal {
        self.silent = Some(flag);
        self
    }
    fn is_silent(&self) -> bool {
        self.silent.is_some_and(|s| s.load(Relaxed))
    }
    /// The steps of a batch of `n` positions, in their order.
    fn steps(&self, slot: usize, n: usize) -> [Cmd; STEPS] {
        let m = &self.maps[self.now];
        let value = (slot * self.size) as u32 | (n as u32) << 16;
        // (the kernels leave alone what is past the batch's end; a step over nothing at all is not allowed)
        let (n, views, simd) = (n.max(1) as u32, 2 * n.max(1) as u32, [32, 1, 1]);
        let step = |kernel: i32, groups: [u32; 3], threads: [u32; 3]| Cmd { kernel, groups, threads, value };
        [
            step(0, [n.div_ceil(32), 1, 1], simd),
            step(1, [views.div_ceil(32), 1, 1], simd),
            step(2, [1, views.div_ceil(4), 1], [32, 4, 1]),
            step(3, [m.h[1] / 32, views.div_ceil(TILE), 1], simd),
            step(4, [OUT as u32 / 24, views.div_ceil(TILE), 1], simd),
            step(5, [views, 1, 1], simd),
        ]
    }
    /// The same where the Neural Engine runs the network, after the first `HALF`.
    fn split_steps(&self, slot: usize, n: usize) -> [Cmd; SPLIT] {
        let [play, read, .., learn] = self.steps(slot, n);
        [play, Cmd { kernel: STEPS as i32 + 1, ..read }, Cmd { kernel: STEPS as i32 + 2, ..read }, learn]
    }
    /// The steps after the network of the batches in `late`, one batch after another.
    fn last_steps(&self) -> Vec<Cmd> {
        self.late.iter().flat_map(|slot| {
            let slot = *slot as usize;
            self.split_steps(slot, if HOLLOW.load(Relaxed) { 0 } else { self.asked[slot] as usize })[HALF..].to_vec()
        }).collect()
    }
    /// A batch of `n` positions goes to the GPU.
    fn hand_over(&mut self, slot: usize, n: usize) {
        self.handed = self.handed.wrapping_add(1).max(1);
        let now = if self.known.is_some() && self.look_up { self.handed } else { 0 };
        // (the Neural Engine goes by the number of new ones, which the GPU counts only where some may be known)
        self.maps[self.now].fresh[slot] = GFresh { now, new: if self.split && now == 0 { 2 * n as u32 } else { 0 }, ..GFresh::default() };
        self.asked[slot] = n as u32;
        let work = if HOLLOW.load(Relaxed) { 0 } else { n };
        if self.early {
            let (last, late) = (self.last_steps(), std::mem::take(&mut self.late));
            let (c, m) = (self.split_steps(slot, work), &self.maps[self.now]);
            return unsafe { gm_early(m.g.0, last.as_ptr(), (SPLIT - HALF) as i32, late.as_ptr(), late.len() as i32, c.as_ptr(), HALF as i32, slot as i32, self.nine, self.now as i32, (slot * EACH) as i32, &(*m.fresh.p.add(slot)).new) };
        }
        if self.split {
            let (c, m) = (self.split_steps(slot, work), &self.maps[self.now]);
            return unsafe { gm_split(m.g.0, c.as_ptr(), c.len() as i32, HALF as i32, slot as i32, self.nine, self.now as i32, (slot * EACH) as i32, &(*m.fresh.p.add(slot)).new) };
        }
        let c = self.steps(slot, work);
        unsafe { gm_go(self.maps[self.now].g.0, c.as_ptr(), c.len() as i32, slot as i32) }
    }
    /// Whether the GPU has done the batch of place `slot`, which is back. Metal's word that it is done
    /// is not all there is to it: an answer that was never written looks like one, the place's last.
    fn whole(&mut self, slot: usize) -> bool {
        let m = &self.maps[self.now];
        let (did, of) = (m.fresh[slot].lists, 2 * self.asked[slot]);
        if did != of {
            self.broke = true;
            unsafe { gm_why(m.g.0, did, of) };
        }
        did == of
    }
    /// For measuring: the steps `which` for the `n` positions in place 0, `times` times over in one
    /// hand-over, with nothing else out. The seconds the GPU worked. (Lists pile up: `clear` first.)
    pub fn time(&mut self, which: std::ops::Range<usize>, n: usize, times: usize) -> Result<f64, Lost> {
        let c: Vec<Cmd> = (0..times).flat_map(|_| self.steps(0, n)[which.clone()].to_vec()).collect();
        let g = self.maps[self.now].g.0;
        self.maps[self.now].fresh[0] = GFresh::default();
        let t = unsafe { gm_time(g, c.as_ptr(), c.len() as i32) };
        if t >= 0.0 { Ok(t) } else { Err(Lost) }
    }
    /// For measuring, with nothing out: a batch of `n` positions handed over and waited for (see
    /// `gm_trip` for what the six numbers of seconds are).
    pub fn trip(&mut self, n: usize, armed: bool) -> Result<[f64; 6], Lost> {
        let (c, mut t) = (self.steps(0, n), [0.0; 6]);
        self.maps[self.now].fresh[0] = GFresh::default();
        let r = unsafe { gm_trip(self.maps[self.now].g.0, c.as_ptr(), c.len() as i32, armed as i32, t.as_mut_ptr()) };
        if r == 1 { Ok(t) } else { Err(Lost) }
    }
}

impl Chip for Metal {
    fn turn_to(&mut self, map: usize) {
        self.now = map;
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.table)
    }
    fn tables(&mut self) -> &mut Tables {
        &mut self.maps[self.now].t
    }
    fn aims(&mut self) -> &mut GAims {
        &mut self.maps[self.now].aim[0]
    }
    fn batch(&self) -> usize {
        self.size
    }
    fn good(&self) -> usize {
        // (the Neural Engine reads `VIEWS` boards or none: a run with a few takes as long, and as much of a core)
        if self.split { (FULL * VIEWS as f64 / self.each.max(0.1)) as usize } else { 0 }
    }
    fn clear(&mut self) {
        let max_acts = self.max_acts;
        let m = &mut self.maps[self.now];
        let k = m.t.rules.kmax as usize;
        m.dirs[DIR_EXTRA..].copy_from_slice(&m.t.dirs[DIR_EXTRA..]);
        m.sweeps[DIR_EXTRA * k..].copy_from_slice(&m.t.sweeps[DIR_EXTRA * k..]);
        m.n_acts.copy_from_slice(&parts(max_acts));
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        self.maps[self.now].n_acts.copy_from_slice(&at);
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.maps[self.now].asks[slot * self.size..][..self.size]
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.hand_over(slot, n);
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let patience = || if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        if self.is_silent() {
            return silence(wait, patience());
        }
        let g = self.maps[self.now].g.0;
        // (the core looks after every few lines, and the clock would cost it more than the look)
        let r = if wait <= 0.0 {
            unsafe { gm_poll(g, 0.0, 0.0) }
        } else if wait >= patience() {
            unsafe { gm_poll(g, patience(), COLD) }
        } else {
            let from = Instant::now();
            loop {
                match unsafe { gm_poll(g, 0.0, 0.0) } {
                    0 if from.elapsed().as_secs_f64() < wait => std::hint::spin_loop(),
                    r => break r,
                }
            }
        };
        match r {
            r if r < 0 => {
                self.broke |= r == -1;
                Err(Lost)
            }
            0 => Ok(false),
            _ if !self.whole(slot) => Err(Lost),
            _ if self.split && unsafe { gm_nine_state(self.nine, (slot * EACH) as i32) } < 0 => {
                eprintln!("gpu search: the Neural Engine failed; from now on the GPU runs the network");
                self.split = false;
                Err(Lost)
            }
            _ => {
                self.last = Instant::now();
                let f = self.maps[self.now].fresh[slot];
                self.spared.0 += f.had as u64;
                self.spared.1 += (f.new + f.had) as u64;
                if self.asked[slot] > 0 { self.each += 0.1 * (f.new as f64 / self.asked[slot] as f64 - self.each); }
                Ok(true)
            }
        }
    }
    fn early(&self) -> bool {
        self.early
    }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let patience = || if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        if self.is_silent() {
            return silence(wait, patience());
        }
        let place = (slot * EACH) as i32;
        let mut state = unsafe { gm_nine_state(self.nine, place) };
        // (the core looks after every few lines, and the clock would cost it more than the look)
        if state == 1 && wait <= 0.0 { return Ok(false); }
        let (from, patience) = (Instant::now(), patience());
        while state == 1 {
            // (the clock first, then the look: another program may hold this thread up at any point, and what came meanwhile is not lost)
            let t = from.elapsed().as_secs_f64();
            state = unsafe { gm_nine_state(self.nine, place) };
            if state != 1 { break; }
            if t >= patience {
                eprintln!("gpu search: no values in {:.0} ms", t * 1e3);
                return Err(Lost);
            }
            if t >= wait { break; }
            std::hint::spin_loop();
        }
        if state < 0 {
            eprintln!("gpu search: the Neural Engine failed; from now on the GPU runs the network");
            (self.split, self.early) = (false, false);
            return Err(Lost);
        }
        if state == 1 { return Ok(false); }
        // SAFETY: the Neural Engine is done with the places, and the GPU reads them only once it is asked for the lists.
        let (row, y) = unsafe { (gm_nine_row(self.nine, 1) as usize, std::array::from_fn::<_, EACH, _>(|i| gm_nine_ptr(self.nine, place + i as i32, 1) as *const u16)) };
        let n = self.asked[slot] as usize;
        let got = &mut self.maps[self.now].got[slot * self.size..][..n];
        if got.iter().any(|g| (0..2).any(|x| g.len[x] == 0 && g.acts[x] as usize >= 2 * n)) {
            eprintln!("gpu search: a batch without the places of its scores");
            return Err(Lost);
        }
        for g in got {
            let [a, b] = [0, 1].map(|x| {
                let at = g.acts[x] as usize;
                if g.len[x] != 0 { f32::from_bits(g.acts[x]) } else { unsafe { whole(*y[at / VIEWS].add(at % VIEWS * row)) } }
            });
            g.v = ((a - b) * 0.5).tanh();
        }
        self.late.push(slot as i32);
        self.last = Instant::now();
        Ok(true)
    }
    fn flush(&mut self) {
        let (last, late) = (self.last_steps(), std::mem::take(&mut self.late));
        if late.is_empty() { return; }
        unsafe { gm_early(self.maps[self.now].g.0, last.as_ptr(), (SPLIT - HALF) as i32, late.as_ptr(), late.len() as i32, std::ptr::null(), 0, 0, self.nine, 0, 0, std::ptr::null()) };
    }
    fn stay_ready(&mut self) {
        for m in &self.maps {
            let late = unsafe {
                gm_ready(m.g.0);
                gm_beat(m.g.0, STEPS as i32)
            };
            if late < 0.0 {
                unsafe { gm_anew(m.g.0) };
            }
            if late > 0.02 {
                eprintln!("gpu search: the GPU's memory was not at hand and took {:.0} ms while nothing was searched", late * 1e3);
            }
        }
    }
    fn names(&self) -> bool {
        self.names
    }
    fn look_up(&mut self, on: bool) {
        self.look_up = on;
    }
    fn spared(&mut self) -> f64 {
        let (had, all) = std::mem::take(&mut self.spared);
        had as f64 / all.max(1) as f64
    }
    fn worked(&mut self) -> f64 {
        unsafe { gm_worked(self.maps[self.now].g.0) }
    }
    fn spent(&mut self) -> f64 {
        unsafe { gm_spent(self.maps[self.now].g.0, &mut 0) }
    }
    fn engine_did(&mut self) -> [f64; 4] {
        let mut t = [0.0; 4];
        if !self.nine.is_null() { unsafe { gm_nine_did(self.nine, t.as_mut_ptr()) }; }
        t
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        let m = &self.maps[self.now];
        (&m.asks[slot * self.size..][..self.size], &m.got[slot * self.size..][..self.size])
    }
    fn back(&mut self) -> bool {
        // (what waits for the Neural Engine has its word first, or it would stay out)
        self.late.clear();
        let free = self.nine.is_null() || unsafe { gm_nine_drop(self.nine) == 1 };
        let all = !self.is_silent() && free && unsafe { gm_out(self.maps[self.now].g.0) == 0 };
        if all && std::mem::take(&mut self.broke) {
            let new = self.maps.iter().filter(|m| unsafe { gm_anew(m.g.0) == 1 }).count();
            eprintln!("gpu search: a batch broke; {new} of {} maps have new queues", self.maps.len());
        }
        if let Some(k) = self.known.as_mut().filter(|_| all) {
            // (a batch that broke may have left a board half written)
            k.fill(GKnown::default());
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::PATIENT;
    use victris_engine::Engine;

    /// Metal says of a batch that it is done, but its event never does: the search takes its answers, and the next batch goes as always.
    #[test]
    fn a_batch_that_is_done_is_not_lost_when_nobody_says_so() {
        let (net, e) = (PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/columns-21.json")).unwrap().widened(), Engine::shipped("columns-21"));
        let mut m = match Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &FlowHow { armed: 0, ..FlowHow::with_room(20_000) }, 64, false) {
            Ok(m) => m,
            Err(why) => return println!("nothing to check on this machine: {why}"),
        };
        m.tree().1[0] = m.tables().pack(&e.new_match(3)).unwrap();
        for (id, mute) in [(1, false), (2, true), (3, false), (4, true)] {
            m.asks(0)[0] = GAsk { id, from: 0, code: [0; 2] };
            m.start(0, 1);
            if mute { unsafe { gm_mute(m.maps[0].g.0, 0) }; }
            assert_eq!(m.done(0, PATIENT), Ok(true), "batch {id}");
        }
    }
}
