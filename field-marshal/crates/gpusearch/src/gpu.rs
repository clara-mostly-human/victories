//! The kernels on the GPU of a Mac: compiled from source at run time, and the buffers they work on.

use crate::chip::{parts, silence, Chip, GAct, GAsk, GGot, Lost, Room, SLOTS};
use crate::corenet::layers;
use crate::*;
use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;
use victris_engine::offers::EVEN;
use victris_engine::pvnet::PvNet;

extern "C" {
    fn gm_open(src: *const c_char, names: *const *const c_char, n: i32) -> *mut c_void;
    fn gm_buffer(g: *mut c_void, len: usize, hidden: i32) -> i32;
    fn gm_stride(g: *mut c_void, slot: i32, bytes: usize);
    fn gm_ptr(g: *mut c_void, b: i32) -> *mut c_void;
    fn gm_bind(g: *mut c_void, slot: i32, b: i32);
    fn gm_lend(from: *mut c_void, b: i32, to: *mut c_void, slot: i32);
    fn gm_ready(g: *mut c_void);
    fn gm_go(g: *mut c_void, c: *const Cmd, n: i32, place: i32);
    fn gm_there() -> i32;
    fn gm_beat(g: *mut c_void, kernel: i32) -> f64;
    fn gm_poll(g: *mut c_void, wait: f64, cold: f64) -> i32;
    #[cfg(test)]
    fn gm_mute(g: *mut c_void, place: i32);
    fn gm_why(g: *mut c_void, did: u32, of: u32);
    fn gm_anew(g: *mut c_void) -> i32;
    fn gm_out(g: *mut c_void) -> i32;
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
const KERNELS: &str = concat!(include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("batch.h"), "\n", include_str!("lists.metal"), "\n", include_str!("batch.metal"));
/// The kernels in the order a batch goes through them, and the one of `gm_beat`.
const KERNEL: [&str; STEPS + 1] = ["f_step", "f_read", "first", "second", "third", "f_learn", "f_beat"];
const STEPS: usize = 6;
/// Views a tile of the second and third layer (`net.metal`).
const TILE: u32 = 16;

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
/// What the lists of turns are made with. `GCfg` in `batch.h`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GCfg {
    even: f32,
    max_acts: u32,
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
    fn open(defs: &[(&str, usize)]) -> Result<Gpu, String> {
        let defs: String = defs.iter().map(|(k, v)| format!("#define {k} {v}\n")).collect();
        let src = CString::new(format!("{HEAD}\n{defs}{KERNELS}")).unwrap();
        let names = KERNEL.map(|n| CString::new(n).unwrap());
        let names: Vec<_> = names.iter().map(|n| n.as_ptr()).collect();
        let g = unsafe { gm_open(src.as_ptr(), names.as_ptr(), names.len() as i32) };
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
}

impl Map {
    fn open(net: &PvNet, mut t: Tables, room: &Room, size: usize, number: usize) -> Result<Map, String> {
        let views = 2 * size;
        let net = net.widened();
        t.told = net.reads_since();
        if net.n_in != victris_engine::pvnet::IN || net.h1 % 128 != 0 || net.h2 % 32 != 0 {
            return Err(format!("a network of another shape ({} inputs, {}x{})", net.n_in, net.h1, net.h2));
        }
        let g = Gpu::open(&[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", t.n_rows()), ("KNOWN", room.known.max(1) as usize), ("SALT", number)])?;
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
        g.hold(10, &[GCfg { even: EVEN, max_acts: room.turns }])?;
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
        let (halves, bias) = layers(&net, &t);
        g.hold(25, &halves)?;
        g.hold(26, &bias)?;
        Ok(Map { h: [net.h1 as u32, net.h2 as u32], aim, n_acts, asks, got, dirs, sweeps, fresh, t, g })
    }
}

/// Whether this machine has a GPU: a test that cannot open a search is no pass then.
pub fn there() -> bool { unsafe { gm_there() != 0 } }

/// The GPU as a `Chip`: one store for the tree, and each map's kernels, tables and network.
pub struct Metal {
    maps: Vec<Map>,
    now: usize,
    size: usize,
    // (the first map's buffers, lent to the others)
    pos: Buf<GPos>,
    acts: Buf<GAct>,
    /// what the network said before, None: that is not kept
    known: Option<Buf<GKnown>>,
    /// batches handed over
    handed: u32,
    /// positions of the batch that each place had last
    asked: [u32; SLOTS],
    /// a batch broke, or came back undone: new queues are made before the next search
    broke: bool,
    /// when the last batch came back
    last: Instant,
    /// for tests: while it is set no batch comes back in time, though the GPU does the work
    silent: Option<&'static AtomicBool>,
}
// The buffers are shared memory; between a batch's `start` and its `done` the GPU alone writes what
// the batch asks for.
unsafe impl Send for Metal {}

impl Metal {
    /// `size`: most positions of a batch.
    pub fn open(maps: Vec<(&PvNet, Tables)>, room: &Room, size: usize) -> Result<Metal, String> {
        let size = size.next_multiple_of(TILE as usize);
        assert!(size * SLOTS < 1 << 16, "a batch's place has 16 bits");
        let maps = maps.into_iter().enumerate().map(|(i, (net, t))| Map::open(net, t, room, size, i)).collect::<Result<Vec<_>, _>>()?;
        let first = maps.first().ok_or("no map")?;
        let (pos, acts) = (first.g.shared(14, room.positions as usize)?, first.g.shared(15, room.turns as usize)?);
        let boards = room.known as usize;
        assert!(boards == 0 || boards.is_power_of_two(), "the number of boards that are kept must be a power of two");
        let known: Buf<GKnown> = first.g.shared(16, boards.max(1))?;
        let kept = first.g.buffer(17, boards.max(1) * OUT * 2, true)?;
        for m in &maps[1..] {
            for (slot, id) in [(14, pos.id), (15, acts.id), (16, known.id), (17, kept)] {
                unsafe { gm_lend(first.g.0, id, m.g.0, slot) };
            }
        }
        let known = (boards > 0).then_some(known);
        let mut m = Metal { now: 0, size, pos, acts, known, handed: 0, asked: [0; SLOTS], broke: false, maps, last: Instant::now(), silent: None };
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
    /// A batch of `n` positions goes to the GPU.
    fn hand_over(&mut self, slot: usize, n: usize) {
        self.handed = self.handed.wrapping_add(1).max(1);
        self.maps[self.now].fresh[slot] = GFresh { now: if self.known.is_some() { self.handed } else { 0 }, ..GFresh::default() };
        self.asked[slot] = n as u32;
        let c = self.steps(slot, n);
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
}

impl Chip for Metal {
    fn turn_to(&mut self, map: usize) {
        self.now = map;
    }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) {
        (&mut self.pos, &mut self.acts)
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
        let turns = self.acts.len() as u32;
        let m = &mut self.maps[self.now];
        let k = m.t.rules.kmax as usize;
        m.dirs[DIR_EXTRA..].copy_from_slice(&m.t.dirs[DIR_EXTRA..]);
        m.sweeps[DIR_EXTRA * k..].copy_from_slice(&m.t.sweeps[DIR_EXTRA * k..]);
        m.n_acts.copy_from_slice(&parts(turns));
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
            _ => {
                self.last = Instant::now();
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
            if late < 0.0 {
                unsafe { gm_anew(m.g.0) };
            }
            if late > 0.02 {
                eprintln!("gpu search: the GPU's memory was not at hand and took {:.0} ms while nothing was searched", late * 1e3);
            }
        }
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        let m = &self.maps[self.now];
        (&m.asks[slot * self.size..][..self.size], &m.got[slot * self.size..][..self.size])
    }
    fn back(&mut self) -> bool {
        let all = !self.is_silent() && unsafe { gm_out(self.maps[self.now].g.0) == 0 };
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
    use crate::chip::PATIENT;
    use victris_engine::Engine;

    /// `run` with a chip for columns that has a first position in place; not at all where there is no such GPU.
    fn with_chip(run: impl FnOnce(&mut Metal)) {
        let (net, e) = (PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/columns-21.json")).unwrap().widened(), Engine::shipped("columns-21"));
        let mut m = match Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &Room::new(20_000), 64) {
            Ok(m) => m,
            Err(why) => return println!("nothing to check on this machine: {why}"),
        };
        m.store().0[0] = m.tables().pack(&e.new_match(3)).unwrap();
        run(&mut m);
    }
    /// The position one tick after the first.
    fn next(m: &mut Metal, id: u32) {
        m.asks(0)[0] = GAsk { id, from: 0, code: [0; 2] };
        m.start(0, 1);
    }

    /// Metal says of a batch that it is done, but its event never does: the search takes its answers, and the next batch goes as always.
    #[test]
    fn a_batch_that_is_done_is_not_lost_when_nobody_says_so() {
        with_chip(|m| for (id, mute) in [(1, false), (2, true), (3, false), (4, true)] {
            next(m, id);
            if mute { unsafe { gm_mute(m.maps[0].g.0, 0) }; }
            assert_eq!(m.done(0, PATIENT), Ok(true), "batch {id}");
        });
    }
    /// Metal calls a batch done that the GPU has not worked on: it counts as lost, and once the chip is back the next one goes as always.
    #[test]
    fn a_batch_that_was_not_worked_on_is_lost() {
        with_chip(|m| for id in 1..5 {
            next(m, id);
            assert_eq!(m.done(0, PATIENT), Ok(true));
            (m.maps[0].fresh[0].lists, m.asked[0]) = (0, 1);
            unsafe { gm_go(m.maps[0].g.0, std::ptr::null(), 0, 0) };
            assert_eq!(m.done(0, PATIENT), Err(Lost));
            assert!(m.back());
        });
    }
}
