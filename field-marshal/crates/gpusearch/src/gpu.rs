//! The kernels on the GPU of a Mac: compiled from source at run time, and the buffers they work on.

use crate::flow::{buckets, parts, silence, Chip, FlowHow, GAsk, GGot, Kid, Lost, SLOTS};
use crate::tree::{GAct, GCfg, GNode};
use crate::*;
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::pvnet::{PvNet, CLASSES};

extern "C" {
    fn gm_open(src: *const c_char, names: *const *const c_char, n: i32, side: i32) -> *mut c_void;
    fn gm_buffer(g: *mut c_void, len: usize, hidden: i32) -> i32;
    fn gm_stride(g: *mut c_void, slot: i32, bytes: usize);
    fn gm_ptr(g: *mut c_void, b: i32) -> *mut c_void;
    fn gm_bind(g: *mut c_void, slot: i32, b: i32);
    fn gm_lend(from: *mut c_void, b: i32, to: *mut c_void, slot: i32);
    fn gm_ready(g: *mut c_void);
    fn gm_go(g: *mut c_void, c: *const Cmd, n: i32, place: i32);
    fn gm_beat(g: *mut c_void, kernel: i32) -> f64;
    fn gm_trip(g: *mut c_void, c: *const Cmd, n: i32, armed: i32, t: *mut f64) -> i32;
    fn gm_poll(g: *mut c_void, wait: f64, cold: f64) -> i32;
    fn gm_out(g: *mut c_void) -> i32;
    fn gm_worked(g: *mut c_void) -> f64;
    fn gm_close(g: *mut c_void);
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

const HEAD: &str = include_str!("head.metal");
const KERNELS: &str = concat!("#if SUM_IS_HALF\n#define SUM half\n#else\n#define SUM float\n#endif\n", include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("flow.h"), "\n", include_str!("flow.metal"));
/// The kernels in the order a batch goes through them, the one of `gm_beat`, and the release's first layer.
const KERNEL: [&str; STEPS + 4] = ["f_step", "f_read", "first", "second", "third", "f_learn", "f_beat", "first_alone", "second_few", "third_few"];
const STEPS: usize = 6;
/// Views a tile of the second and third layer (`net.metal`).
const TILE: u32 = 16;
/// How the network's work is cut up, for measuring: as in GPUSEARCH_CUT=HOT=64,SIMDS=8 (see `net.metal`).
#[derive(Clone, Copy)]
struct Cut([usize; 13]);
impl Cut {
    const NAMES: [&str; 13] = ["HOT", "SIMDS", "TWO_R", "TWO_C", "THREE_R", "FIXED", "SUM_IS_HALF", "AT_ONCE", "TWO_K", "THREE_K", "FEW1", "FEW2", "FEW3"];
    fn new() -> Cut {
        let mut c = [64, 8, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0];
        for part in std::env::var("GPUSEARCH_CUT").unwrap_or_default().split(',').filter(|p| !p.is_empty()) {
            let (name, v) = part.split_once('=').expect("NAME=NUMBER");
            c[Cut::NAMES.iter().position(|n| *n == name).expect("a name in `Cut::NAMES`")] = v.parse().expect("a number");
        }
        Cut(c)
    }
}

/// How many views of a batch are new to the network and how many it knows, with the batch's number
/// (0: every view goes through the network and nothing is kept). `GFresh` in `net.metal`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GFresh {
    now: u32,
    new: u32,
    had: u32,
    spare: u32,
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
const COLD: f64 = 0.25;
/// And for the very first ones, before any match, when all the memory is made ready for the GPU.
const FIRST: f64 = 20.0;
/// The GPU counts as ready when an empty batch comes back within so many seconds, on every map, so
/// many rounds in a row.
const READY: (f64, u32) = (0.005, 5);

/// A buffer the processor sees too. It goes with the `Gpu` that made it.
struct Buf<T> {
    p: *mut T,
    len: usize,
    id: i32,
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
struct Gpu(*mut c_void);
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { gm_close(self.0) }
    }
}
impl Gpu {
    /// Err: there is no GPU, or the kernels do not compile (the compiler's words are on stderr).
    fn open(defs: &[(&str, usize)], side: bool) -> Result<Gpu, String> {
        let defs: String = defs.iter().map(|(k, v)| format!("#define {k} {v}\n")).collect();
        let src = CString::new(format!("{HEAD}\n{defs}{KERNELS}")).unwrap();
        let names = KERNEL.map(|n| CString::new(n).unwrap());
        let names = names.each_ref().map(|n| n.as_ptr());
        let g = unsafe { gm_open(src.as_ptr(), names.as_ptr(), names.len() as i32, side as i32) };
        if g.is_null() { Err("no GPU, or its kernels do not compile".into()) } else { Ok(Gpu(g)) }
    }
    fn buffer(&self, slot: i32, bytes: usize, hidden: bool) -> Result<i32, String> {
        let id = unsafe { gm_buffer(self.0, bytes, hidden as i32) };
        if id < 0 {
            return Err(format!("no room for a buffer of {bytes} bytes"));
        }
        unsafe { gm_bind(self.0, slot, id) };
        Ok(id)
    }
    /// A buffer both sides see, all zero, bound to `slot`.
    fn shared<T: Copy>(&self, slot: i32, len: usize) -> Result<Buf<T>, String> {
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
    fn hold<T: Copy>(&self, slot: i32, from: &[T]) -> Result<Buf<T>, String> {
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
    cut: Cut,
    /// the network's weights as the GPU has them
    w: Buf<u16>,
    /// for each batch out: the weights of the inputs that most views have, and every input's place among them
    hot: Buf<u16>,
    /// those inputs as they were last picked, the how manieth pick that was, and the one each batch's place has
    picked: Vec<u16>,
    pick: u32,
    has: [u32; SLOTS],
    /// batches since then
    since: u32,
}

impl Map {
    fn open(net: &PvNet, t: Tables, how: &FlowHow, size: usize, side: bool, number: usize) -> Result<Map, String> {
        let views = 2 * size;
        let net = net.widened();
        if net.n_in != victris_engine::pvnet::IN || net.h1 % 128 != 0 || net.h2 % 32 != 0 {
            return Err(format!("a network of another shape ({} inputs, {}x{})", net.n_in, net.h1, net.h2));
        }
        let (cut, hot_n) = (Cut::new(), Cut::new().0[0]);
        let g = Gpu::open(&[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", t.n_rows()), ("KNOWN", how.known.max(1) as usize), ("SALT", number), ("NAMES", (how.join != 0) as usize), ("SIDE", side as usize), ("HOT", cut.0[0]), ("SIMDS", cut.0[1]), ("TWO_R", cut.0[2]), ("TWO_C", cut.0[3]), ("THREE_R", cut.0[4]), ("FIXED", cut.0[5]), ("SUM_IS_HALF", cut.0[6]), ("AT_ONCE", cut.0[7]), ("TWO_K", cut.0[8]), ("THREE_K", cut.0[9])], side)?;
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
        let (asks, got) = (g.shared(18, size * SLOTS)?, g.shared(19, size * SLOTS)?);
        // the network's inputs, their values and how many, the layers between, the numbers that come out
        g.hidden(22, views * CAPIN * 2)?;
        g.hidden(23, views * CAPIN * 4)?;
        g.hidden(24, views * 2)?;
        g.hidden(27, views * net.h1 * 2)?;
        g.hidden(28, views * net.h2 * 2)?;
        // (and a tile's rows more: the known views' stand at the end)
        g.hidden(29, (views + TILE as usize) * OUT * 4)?;
        // all weights in one buffer, the biases in another; the score and the kinds of turn side by side
        let (l, h1, h2) = (net.layout(), net.h1, net.h2);
        let mut last = vec![0.0f32; h2 * OUT];
        for (i, row) in last.chunks_exact_mut(OUT).enumerate() {
            row[0] = net.w[l.vw + i];
            row[1..1 + CLASSES].copy_from_slice(&net.w[l.tp + i * CLASSES..][..CLASSES]);
        }
        let mut bias = net.w[l.b1..l.b1 + h1].to_vec();
        bias.extend(&net.w[l.b2..l.b2 + h2]);
        bias.push(net.w[l.vb]);
        bias.extend(&net.w[l.pb..l.pb + CLASSES]);
        bias.resize(h1 + h2 + OUT, 0.0);
        let halves: Vec<u16> = net.w[l.t1..l.b1].iter().chain(&t.rows(&net)).chain(&net.w[l.t2..l.b2]).chain(&last).map(|v| half(*v)).collect();
        let w = g.hold(25, &halves)?;
        let each = (hot_n * h1 + t.n_rows()).next_multiple_of(128);
        let mut hot = g.shared(20, each * SLOTS)?;
        unsafe { gm_stride(g.0, 20, each * 2) };
        hot.fill(hot_n as u16);
        for of in hot.chunks_exact_mut(each) {
            of[..hot_n * h1].fill(0);
        }
        g.hold(26, &bias)?;
        Ok(Map { cut, w, hot, picked: Vec::new(), pick: 0, has: [0; SLOTS], since: u32::MAX, h: [h1 as u32, h2 as u32], aim, n_acts, asks, got, dirs, sweeps, fresh, t, g })
    }
}

/// f32 to the nearest half float.
fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let (sign, a) = ((b >> 16) as u16 & 0x8000, v.abs());
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round_ties_even() as u16;
    }
    let e = ((b >> 23) & 255) as i32 - 127;
    let m = (a / (2.0f32).powi(e) * 1024.0).round_ties_even() as i32;
    sign | (((e + 15) << 10) + m - 1024) as u16
}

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
    /// what the network said before, None: that is not kept
    known: Option<Buf<GKnown>>,
    look_up: bool,
    /// the answers have the positions' names
    names: bool,
    /// batches handed over
    handed: u32,
    /// positions of the last batch in each place
    sizes: [usize; SLOTS],
    /// the first layer's work is shared among the views (`first`); for measuring it can be done without (`first_alone`)
    pub shared: bool,
    /// views the network was spared, and all of them, since `spared` was last asked
    spared: (u64, u64),
    /// how much of a batch the network did not know lately, 0 to 1
    share: f32,
    /// when the last batch came back
    last: Instant,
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
        let (pos, acts) = (first.g.shared(14, n)?, first.g.shared(15, how.max_acts as usize)?);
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
        let mut m = Metal { now: 0, size, nodes: vec![GNode::default(); n], table: vec![Kid::default(); buckets(n)], pos, acts, known, look_up: true, names: how.join != 0, handed: 0, sizes: [0; SLOTS], shared: std::env::var_os("GPUSEARCH_ALONE_FIRST").is_none(), spared: (0, 0), share: 1.0, maps, last: Instant::now(), silent: None };
        // No search is to wait for memory or for a kernel's first run: all of the store is made ready
        // here, and every kernel runs, on batches of one position, which is all zeros.
        let (from, mut good, mut slow) = (Instant::now(), 0, Vec::new());
        while good < READY.1 {
            let mut worst = 0f64;
            for map in 0..m.maps.len() {
                m.now = map;
                unsafe { gm_ready(m.maps[map].g.0) };
                let t = Instant::now();
                m.hand_over(0, 1);
                if unsafe { gm_poll(m.maps[map].g.0, FIRST, FIRST) } != 1 {
                    return Err(format!("the GPU gave no first answer in {FIRST} s"));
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
        (m.now, m.last) = (0, Instant::now());
        Ok(m)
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
    /// `new`: so many of them the network probably doesn't know yet, which only says how its work is cut up.
    fn steps(&self, slot: usize, n: usize, new: usize) -> [Cmd; STEPS] {
        let m = &self.maps[self.now];
        let value = (slot * self.size) as u32 | (n as u32) << 16;
        // (the kernels leave alone what is past the batch's end; a step over nothing at all is not allowed)
        let (n, views, simd) = (n.max(1) as u32, 2 * n.max(1) as u32, [32, 1, 1]);
        let [_, simds, two_r, two_c, three_r, _, _, _, two_k, three_k, few1, few2, few3] = m.cut.0.map(|v| v as u32);
        let few = |most: u32| new as u32 <= most;
        let step = |kernel: i32, groups: [u32; 3], threads: [u32; 3]| Cmd { kernel, groups, threads, value };
        [
            step(0, [n.div_ceil(32), 1, 1], simd),
            step(1, [views.div_ceil(32), 1, 1], simd),
            if self.shared && !few(few1) { step(2, [views.div_ceil(TILE), 1, 1], [32 * simds, 1, 1]) } else { step(STEPS as i32 + 1, [1, views.div_ceil(4), 1], [32, 4, 1]) },
            if few(few2) { step(STEPS as i32 + 2, [m.h[1] / 32, views.div_ceil(TILE), 1], [32 * (m.h[0] / 16).min(8), 1, 1]) } else { step(3, [m.h[1] / 32 / two_c, views.div_ceil(TILE * two_r), 1], [32 * two_r * two_c * two_k, 1, 1]) },
            if few(few3) { step(STEPS as i32 + 3, [OUT as u32 / 24, views.div_ceil(TILE), 1], [32 * (m.h[1] / 16).min(8), 1, 1]) } else { step(4, [views.div_ceil(TILE * three_r), 1, 1], [32 * three_r * 3 * three_k, 1, 1]) },
            step(5, [views, 1, 1], simd),
        ]
    }
    /// The inputs that most views of a batch that came back have are the ones that go through one matrix product from now on.
    /// (Which ones those are makes no difference to the answers, only to the time.)
    fn pick(&mut self, slot: usize, n: usize) {
        let m = &mut self.maps[self.now];
        let some: Vec<GPos> = m.asks[slot * self.size..][..n].iter().step_by(n.div_ceil(48)).map(|a| self.pos[a.id as usize]).collect();
        let (idx, _, cnt) = cpu::encode(&m.t, &some);
        let mut times = vec![0u16; m.t.n_rows()];
        for (row, c) in idx.chunks_exact(CAPIN).zip(&cnt) {
            for i in &row[..*c as usize] {
                times[*i as usize] += 1;
            }
        }
        let mut there: Vec<u16> = (0..times.len() as u16).filter(|i| times[*i as usize] > 0).collect();
        let hot = m.cut.0[0];
        if there.len() > hot {
            there.select_nth_unstable_by_key(hot, |i| (std::cmp::Reverse(times[*i as usize]), *i));
            there.truncate(hot);
        }
        there.sort_unstable();
        m.since = 0;
        if there != m.picked {
            (m.picked, m.pick) = (there, m.pick + 1);
        }
    }
    /// The batch in this place has the inputs as they were last picked. (Nothing is out there.)
    fn lay_out(&mut self, slot: usize) {
        let m = &mut self.maps[self.now];
        if m.has[slot] == m.pick {
            return;
        }
        let (h1, each, hot) = (m.h[0] as usize, m.hot.len / SLOTS, m.cut.0[0]);
        let (rows, places) = m.hot[slot * each..][..each].split_at_mut(hot * h1);
        places.fill(hot as u16);
        for (k, i) in m.picked.iter().enumerate() {
            rows[k * h1..][..h1].copy_from_slice(&m.w[*i as usize * h1..][..h1]);
            places[*i as usize] = k as u16;
        }
        m.has[slot] = m.pick;
    }
    /// A batch of `n` positions goes to the GPU.
    fn hand_over(&mut self, slot: usize, n: usize) {
        self.lay_out(slot);
        self.sizes[slot] = n;
        self.handed = self.handed.wrapping_add(1).max(1);
        self.maps[self.now].fresh[slot] = GFresh { now: if self.known.is_some() && self.look_up { self.handed } else { 0 }, ..GFresh::default() };
        let c = self.steps(slot, n, (n as f32 * self.share).ceil() as usize);
        unsafe { gm_go(self.maps[self.now].g.0, c.as_ptr(), c.len() as i32, slot as i32) }
    }
    /// For measuring: the steps `which` for the `n` positions in place 0, `times` times over in one
    /// hand-over, with nothing else out. The seconds the GPU worked. (Lists pile up: `clear` first.)
    pub fn time(&mut self, which: std::ops::Range<usize>, n: usize, times: usize) -> Result<f64, Lost> {
        let c: Vec<Cmd> = (0..times).flat_map(|_| self.steps(0, n, n)[which.clone()].to_vec()).collect();
        let g = self.maps[self.now].g.0;
        self.lay_out(0);
        self.maps[self.now].fresh[0] = GFresh::default();
        unsafe {
            gm_worked(g);
            gm_go(g, c.as_ptr(), c.len() as i32, 0);
            if gm_poll(g, FIRST, FIRST) == 1 { Ok(gm_worked(g)) } else { Err(Lost) }
        }
    }
    /// For measuring, with nothing out: a batch of `n` positions handed over and waited for (see
    /// `gm_trip` for what the six numbers of seconds are).
    pub fn trip(&mut self, n: usize, armed: bool) -> Result<[f64; 6], Lost> {
        let (c, mut t) = (self.steps(0, n, n), [0.0; 6]);
        self.maps[self.now].fresh[0] = GFresh::default();
        let r = unsafe { gm_trip(self.maps[self.now].g.0, c.as_ptr(), c.len() as i32, armed as i32, t.as_mut_ptr()) };
        if r == 1 { Ok(t) } else { Err(Lost) }
    }
    /// Seconds the GPU worked on the batches that came back since the last call.
    pub fn worked(&self) -> f64 {
        unsafe { gm_worked(self.maps[self.now].g.0) }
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
    fn clear(&mut self) {
        let max_acts = self.acts.len as u32;
        let m = &mut self.maps[self.now];
        let k = m.t.rules.kmax as usize;
        m.dirs[DIR_EXTRA..].copy_from_slice(&m.t.dirs[DIR_EXTRA..]);
        m.sweeps[DIR_EXTRA * k..].copy_from_slice(&m.t.sweeps[DIR_EXTRA * k..]);
        m.n_acts.copy_from_slice(&parts(max_acts));
        m.since = u32::MAX;
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        self.maps[self.now].since = u32::MAX;
        self.maps[self.now].n_acts.copy_from_slice(&at);
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.maps[self.now].asks[slot * self.size..][..self.size]
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.hand_over(slot, n);
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let patience = if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        if self.is_silent() {
            return silence(wait, patience);
        }
        let g = self.maps[self.now].g.0;
        let r = if wait >= patience {
            unsafe { gm_poll(g, patience, COLD) }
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
            r if r < 0 => Err(Lost),
            0 => Ok(false),
            _ => {
                self.last = Instant::now();
                let (m, n) = (&mut self.maps[self.now], self.sizes[slot]);
                m.since = m.since.saturating_add(1);
                if self.shared && n >= 32 && m.since >= 256 {
                    self.pick(slot, n);
                }
                let f = self.maps[self.now].fresh[slot];
                self.share += 0.1 * (if f.now == 0 { 1.0 } else { f.new as f32 / (f.new + f.had).max(1) as f32 } - self.share);
                self.spared.0 += f.had as u64;
                self.spared.1 += (f.new + f.had) as u64;
                Ok(true)
            }
        }
    }
    fn stay_ready(&mut self) {
        for m in &self.maps {
            let late = unsafe {
                gm_ready(m.g.0);
                gm_beat(m.g.0, STEPS as i32)
            };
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
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        let m = &self.maps[self.now];
        (&m.asks[slot * self.size..][..self.size], &m.got[slot * self.size..][..self.size])
    }
    fn back(&mut self) -> bool {
        let all = !self.is_silent() && unsafe { gm_out(self.maps[self.now].g.0) == 0 };
        if let Some(k) = self.known.as_mut().filter(|_| all) {
            // (a batch that broke may have left a board half written)
            k.fill(GKnown::default());
        }
        all
    }
}
