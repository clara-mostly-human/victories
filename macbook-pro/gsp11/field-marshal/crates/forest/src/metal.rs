//! A forest on a Mac's GPU: its memory, its kernels, and the waves as command buffers (`shim.m`).

use crate::forest::*;
use std::ffi::{c_char, c_void, CString};
use std::sync::Arc;
use crate::{GPos, Tables, CAPIN, OUT};
use victris_engine::pvnet::{PvNet, CLASSES, IN};

#[repr(C)]
#[derive(Clone, Copy)]
struct Step { kernel: i32, args: i32, wave: u32, groups: [u32; 3], threads: [u32; 3], from: [u32; 7] }
extern "C" {
    fn fm_open(src: *const c_char, names: *const *const c_char, n: i32) -> *mut c_void;
    fn fm_buffer(g: *mut c_void, len: usize, hidden: i32, one: i32) -> i32;
    fn fm_ptr(g: *mut c_void, b: i32) -> *mut c_void;
    fn fm_ready(g: *mut c_void);
    fn fm_room(g: *mut c_void) -> u64;
    fn fm_line(g: *mut c_void) -> *mut c_void;
    fn fm_bind(q: *mut c_void, slot: i32, b: i32, from: usize);
    fn fm_hand(q: *mut c_void, asks: *const c_void, len: usize, s: *const Step, n: i32, counts: i32);
    fn fm_wait(q: *mut c_void) -> i32;
    fn fm_worked(q: *mut c_void) -> f64;
    fn fm_time(q: *mut c_void, asks: *const c_void, len: usize, s: *const Step, n: i32, counts: i32, t: *mut f64) -> i32;
}

const KERNELS: &str = concat!(include_str!("head.metal"), "\n#define H1 512\n#define H2 256\n#define OUT 72\n", "FOREST_DEFINES\n", include_str!("gs.h"), "\n", include_str!("net.metal"),
    "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("lanes.h"), "\n", include_str!("forest.h"), "\n", include_str!("forest.metal"));
const H1: usize = 512;
const H2: usize = 256;
/// The steps of a wave, in their order, and where in `FCount::args` their numbers of thread groups are (-1: `Line::steps` says). The network's three layers
/// (`net.metal`, as the live search has them) are run once for each network of the wave.
pub const STEPS: [(&str, i32); 10] = [("w_walk", -1), ("w_next", -1), ("w_grow", 0), ("w_lists", 1), ("w_leaf", 2), ("first", LAYERS as i32), ("second", LAYERS as i32 + 1), ("third", LAYERS as i32 + 2), ("w_back", -1), ("w_answer", -1)];
const N: usize = STEPS.len();
/// where `FCount::args` begins
const ARGS: i32 = 32;
const VIEWS: usize = 2 * LINES_MOST;

/// f32 to the nearest half float.
pub fn half(v: f32) -> u16 {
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
/// A network's weights as the kernels read them: all in one buffer, the biases in another; the score and the kinds of turn side by side.
fn layers(net: &PvNet, t: &Tables) -> (Vec<u16>, Vec<f32>) {
    let (l, h1, h2, w) = (net.layout(), net.h1, net.h2, &net.w);
    let mut last = vec![0.0f32; h2 * OUT];
    for (i, row) in last.chunks_exact_mut(OUT).enumerate() {
        row[0] = w[l.vw + i];
        row[1..1 + CLASSES].copy_from_slice(&w[l.tp + i * CLASSES..][..CLASSES]);
    }
    let mut bias = [&w[l.b1..l.b1 + h1], &w[l.b2..l.b2 + h2], &w[l.vb..l.vb + 1], &w[l.pb..l.pb + CLASSES]].concat();
    bias.resize(h1 + h2 + OUT, 0.0);
    (w[l.t1..l.b1].iter().chain(&t.rows(net)).chain(&w[l.t2..l.b2]).chain(&last).map(|v| half(*v)).collect(), bias)
}

/// The chip: what all streams share. It lives as long as the program.
struct Gpu(*mut c_void);
impl Gpu {
    fn buffer(&self, bytes: usize, hidden: bool, one: bool) -> Result<i32, String> {
        let b = unsafe { fm_buffer(self.0, bytes, hidden as i32, one as i32) };
        if b < 0 { Err(format!("no room for a buffer of {bytes} bytes")) } else { Ok(b) }
    }
    fn hold<T: Copy>(&self, from: &[T]) -> Result<i32, String> {
        let b = self.buffer(size_of_val(from), false, false)?;
        unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), fm_ptr(self.0, b) as *mut T, from.len()) };
        Ok(b)
    }
}
/// What the processor writes for a hand-over and reads after it, one for each that may be out: buffers and where they are.
struct Place { table: (i32, *mut FPlace), asked: (i32, *mut GPos), views: (i32, *mut u32), answers: (i32, *const u8) }
/// A stream's part of it.
/// (`net`: the bytes of a network's weights and of its biases)
struct Line { q: *mut c_void, counts: i32, count: *mut FCount, places: Vec<Place>, net: [usize; 2] }
unsafe impl Send for Line {}
impl Line {
    /// `nets`: the networks of these waves, a bit each.
    fn steps(&self, asks: &[FAsk], nets: u32) -> Vec<Step> {
        let mut s = Vec::with_capacity(asks.len() * (N + 3 * NETS));
        for (wave, a) in asks.iter().enumerate() {
            for (kernel, (_, args)) in STEPS.iter().enumerate() {
                if kernel == 5 {
                    for q in (0..NETS).filter(|q| nets >> q & 1 != 0) {
                        // (each network has rows and thread groups of its own, and sees the buffers from there on: `of_net` in shim.m)
                        let row = a.from[q] as usize;
                        let from = [q * size_of::<GFresh>(), row * size_of::<GSeen>(), q * self.net[0], q * self.net[1], row * H1 * 2, row * H2 * 2, row * OUT * 4].map(|b| b as u32);
                        for k in 0..3 { s.push(Step { kernel: 5 + k, args: ARGS + 12 * (args + 3 * q as i32 + k), wave: wave as u32, groups: [0; 3], threads: [32, if k == 0 { 4 } else { 1 }, 1], from }); }
                    }
                }
                if (5..8).contains(&kernel) { continue; }
                let (groups, threads) = match kernel {
                    0 => (a.trees, 32),
                    1 => (1, 1),
                    8 => ((a.trees * a.k).div_ceil(32), 32),
                    9 => (a.reads.div_ceil(32), 32),
                    _ => (0, 32),
                };
                if *args < 0 && groups == 0 { continue; }
                s.push(Step { kernel: kernel as i32, args: if *args < 0 { -1 } else { ARGS + 12 * args }, wave: wave as u32, groups: [groups, 1, 1], threads: [threads, 1, 1], from: [0; 7] });
            }
        }
        s
    }
    fn load(&self, place: usize, l: &Load) {
        let p = &self.places[place];
        unsafe {
            std::ptr::copy_nonoverlapping(l.table.as_ptr(), p.table.1, l.table.len());
            std::ptr::copy_nonoverlapping(l.asked.as_ptr(), p.asked.1, l.asked.len());
            std::ptr::copy_nonoverlapping(l.views.as_ptr(), p.views.1, l.views.len());
            for (slot, b) in [(10, p.table.0), (17, p.asked.0), (18, p.views.0), (21, p.answers.0)] {
                fm_bind(self.q, slot, b, 0);
            }
        }
    }
}
impl Chip for Line {
    fn hand(&mut self, place: usize, asks: &[FAsk], load: &Load) {
        self.load(place, load);
        let s = self.steps(asks, load.nets);
        unsafe { fm_hand(self.q, asks.as_ptr() as *const c_void, size_of::<FAsk>(), s.as_ptr(), s.len() as i32, self.counts) };
    }
    fn wait(&mut self) -> bool {
        (unsafe { fm_wait(self.q) }) != 0
    }
    fn busy(&self) -> f64 { unsafe { fm_worked(self.q) } }
    fn count(&self) -> FCount { unsafe { std::ptr::read_volatile(self.count) } }
    fn told(&self, place: usize, n: usize) -> Vec<u8> { unsafe { std::slice::from_raw_parts(self.places[place].answers.1, n * ROW) }.to_vec() }
    fn time(&mut self, asks: &[FAsk], load: &Load) -> Vec<f64> {
        self.load(0, load);
        let s = self.steps(asks, load.nets);
        let mut t = vec![0.0; s.len()];
        let ok = unsafe { fm_time(self.q, asks.as_ptr() as *const c_void, size_of::<FAsk>(), s.as_ptr(), s.len() as i32, self.counts, t.as_mut_ptr()) };
        if ok == 0 { Vec::new() } else { (0..N).map(|k| s.iter().zip(&t).filter(|s| s.0.kernel == k as i32).map(|s| s.1).sum()).collect() }
    }
}

/// Where the networks' weights and biases are: one after another, so many bytes each.
struct Weights { tables: Tables, at: [(*mut u8, usize); 2] }
unsafe impl Send for Weights {}
unsafe impl Sync for Weights {}
impl Nets for Weights {
    fn put(&self, place: usize, net: &PvNet) -> Result<(), String> {
        let mut n = net.widened();
        n.one_ages();
        if n.n_in != IN || n.h1 != H1 || n.h2 != H2 {
            return Err(format!("a network of another shape ({} inputs, {}x{})", n.n_in, n.h1, n.h2));
        }
        let (w, b) = layers(&n, &self.tables);
        let [to_w, to_b] = self.at;
        assert!(place < NETS && size_of_val(&w[..]) == to_w.1 && size_of_val(&b[..]) == to_b.1);
        unsafe {
            std::ptr::copy_nonoverlapping(w.as_ptr() as *const u8, to_w.0.add(place * to_w.1), to_w.1);
            std::ptr::copy_nonoverlapping(b.as_ptr() as *const u8, to_b.0.add(place * to_b.1), to_b.1);
        }
        Ok(())
    }
}

/// A forest on the GPU. The numbers are the search's own (`PvConfig::c`, `fpu`, `even`).
pub fn open(how: How, mut tables: Tables, c: f32, fpu: f32, even: f32) -> Result<Arc<Forest>, String> {
    tables.told = true;
    let src = CString::new(KERNELS.replace("FOREST_DEFINES", &format!("#define NETS {NETS}\n#define NV {VIEWS}\n#define ROWS {}", tables.n_rows()))).unwrap();
    let names: Vec<CString> = STEPS.iter().map(|s| CString::new(s.0).unwrap()).collect();
    let names: Vec<*const c_char> = names.iter().map(|n| n.as_ptr()).collect();
    let g = Gpu(unsafe { fm_open(src.as_ptr(), names.as_ptr(), names.len() as i32) });
    if g.0.is_null() {
        return Err("no GPU, or its kernels do not compile".into());
    }
    let ptr = |b: i32| unsafe { fm_ptr(g.0, b) };
    let mut all = vec![(0, g.hold(&[tables.rules])?), (1, g.hold(&tables.walls)?), (2, g.hold(&tables.free)?), (3, g.hold(&tables.los)?), (4, g.hold(&tables.near)?), (5, g.hold(&tables.sweeps)?), (6, g.hold(&tables.dirs)?), (7, g.hold(&tables.reach)?), (8, g.hold(&tables.bounce)?)];
    let (store, trees) = (g.buffer(how.store, false, false)?, g.buffer(how.trees * size_of::<FTree>(), false, false)?);
    all.extend([(9, trees), (14, store), (15, trees)]);
    // (as many as `layers` gives)
    let sizes = [(tables.n_rows() * H1 + H1 * H2 + H2 * OUT) * 2, (H1 + H2 + OUT) * 4];
    let (weights, biases) = (g.buffer(sizes[0] * NETS, false, false)?, g.buffer(sizes[1] * NETS, false, false)?);
    all.extend([(25, weights), (26, biases)]);
    let at = [(ptr(weights) as *mut u8, sizes[0]), (ptr(biases) as *mut u8, sizes[1])];
    let mut chips: Vec<Box<dyn Chip>> = Vec::new();
    for _ in 0..how.streams {
        let q = unsafe { fm_line(g.0) };
        let own = |bytes: usize, hidden: bool| g.buffer(bytes, hidden, true);
        let counts = own(size_of::<FCount>(), false)?;
        let mine = [(11, counts), (12, own(NETS * size_of::<GFresh>(), false)?), (13, own(VIEWS * size_of::<GSeen>(), true)?), (16, own(own_bytes(), true)?), (19, own(how.ring * ROW, true)?), (20, own(how.ring * size_of::<FBoard>(), false)?),
            (22, own(VIEWS * CAPIN * 2, true)?), (23, own(VIEWS * CAPIN * 4, true)?), (24, own(VIEWS * 2, true)?), (27, own(VIEWS * H1 * 2, true)?), (28, own(VIEWS * H2 * 2, true)?), (29, own(VIEWS * OUT * 4, true)?)];
        for (slot, b) in all.iter().chain(&mine) {
            unsafe { fm_bind(q, *slot, *b, 0) };
        }
        let mut places = Vec::new();
        for _ in 0..how.out {
            let b = [LINES_MOST * size_of::<FPlace>(), READS_MOST * size_of::<GPos>(), READS_MOST * 4, READS_MOST * ROW].map(|n| g.buffer(n, false, false));
            let [t, a, v, w] = b;
            let (t, a, v, w) = (t?, a?, v?, w?);
            places.push(Place { table: (t, ptr(t) as *mut FPlace), asked: (a, ptr(a) as *mut GPos), views: (v, ptr(v) as *mut u32), answers: (w, ptr(w) as *const u8) });
        }
        chips.push(Box::new(Line { q, counts, count: ptr(counts) as *mut FCount, places, net: sizes }));
    }
    unsafe { fm_ready(g.0) };
    let room = unsafe { fm_room(g.0) } as usize;
    if how.store > room {
        eprintln!("forest: a store of {} MB where the GPU is fit to hold {} MB", how.store >> 20, room >> 20);
    }
    let shared = Shared { store: ptr(store) as *mut u8, trees: ptr(trees) as *mut FTree };
    let nets = Weights { tables: tables.clone(), at };
    Ok(Forest::open(how, tables, shared, chips, Box::new(nets), c, fpu, even))
}
/// Whether this machine has a GPU that this runs on.
pub fn there() -> bool { cfg!(target_os = "macos") }
