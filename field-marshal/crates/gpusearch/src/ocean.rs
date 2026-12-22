//! The search in waves on the GPU of a Mac: `wave::Sea` with the kernels of `wave.metal`. A wave is one hand-over of
//! some twenty steps, each over as many items as the steps before it found, so nobody but the GPU has to know how many there are.

use crate::corenet::{whole, CoreNet};
use crate::flow::Lost;
use crate::gather::{Gather, Gathering};
use crate::gpu::*;
use crate::tree::GAct;
use crate::wave::*;
use crate::*;
use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CString};
use std::mem::{offset_of, size_of};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;

const KERNELS: &str = concat!(include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("sea.metal"), "\n", include_str!("lanes.h"), "\n", include_str!("wave.h"), "\n", include_str!("wave.metal"));
/// What `gather.metal` builds on: all but the steps of a wave.
const STORE: &str = concat!(include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("sea.metal"), "\n", include_str!("lanes.h"), "\n", include_str!("wave.h"));
const NAMES: [&str; 17] = ["w_split", "w_walk", "w_lists", "w_leaf", "first", "second", "third", "w_back", "w_plant", "w_read", "w_beat", "w_send", "w_late", "w_mend", "w_open", "w_grow", "w_up"];
const PLANT: i32 = 8;
const READ: i32 = 9;
const BEAT: i32 = 10;
const OPEN: i32 = 14;
const GROW: i32 = 15;
const UP: i32 = 16;

/// Waves in one hand-over, at most.
const SEVERAL: u32 = 8;
/// A step of a wave, for `gm_wave` in `shim.m`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub(crate) kernel: i32,
    /// where in `WCount` its number of thread groups is, below 0: `groups` has it
    pub(crate) args: i32,
    pub(crate) level: u32,
    /// of which wave of the hand-over it is
    pub(crate) wave: u32,
    pub(crate) groups: [u32; 3],
    pub(crate) threads: [u32; 3],
}
/// Kernel `kernel` over as many thread groups as `WCount::args[at]` says (`A_WALK` and so on in `wave.h`).
fn step(kernel: i32, at: usize) -> Step {
    let threads = if NAMES[kernel as usize] == "first" { [32, 4, 1] } else { [32, 1, 1] };
    Step { kernel, args: (offset_of!(WCount, args) + 12 * at) as i32, level: 0, wave: 0, groups: [0; 3], threads }
}
/// The steps of a wave with a name for each.
fn wave_steps() -> Vec<(String, Step)> {
    let one = Step { kernel: OPEN, args: -1, level: 0, wave: 0, groups: [1; 3], threads: [1; 3] };
    // (the levels stand behind the nine others in `WCount::args`)
    let mut s: Vec<Step> = std::iter::once(one).chain((0..LEVELS).map(|l| Step { level: l as u32, ..step(0, STEPS - LEVELS + l) })).collect();
    // (walk, lists, leaf, the network's three, back: as they come in `NAMES` and in `WCount::args`)
    s.extend((0..7).map(|k| step(1 + k as i32, k)));
    s.insert(2 + LEVELS, step(GROW, 7));
    s.push(step(UP, 8));
    s.into_iter().map(|s| (NAMES[s.kernel as usize].trim_start_matches("w_").to_string() + &if s.kernel == 0 { format!(" {}", s.level) } else { String::new() }, s)).collect()
}
/// The first `n` places of the Neural Engine that a hand-over names, a thread a board.
fn places(kernel: &str, n: u32) -> Step {
    Step { kernel: NAMES.iter().position(|k| *k == kernel).unwrap() as i32, args: -1, level: 0, wave: 0, groups: [n * PLACE_VIEWS as u32 / 32, 1, 1], threads: [32, 1, 1] }
}
fn plant_steps() -> Vec<Step> {
    let one = Step { kernel: PLANT, args: -1, level: 0, wave: 0, groups: [1; 3], threads: [1; 3] };
    vec![one, step(READ, 2), step(4, 3), step(5, 4), step(6, 5), step(7, 6), step(2, 1)]
}

/// One map's part: its kernels, tables and network.
struct Map {
    g: Gpu,
    net: PvNet,
    t: Tables,
    aim: Buf<GAims>,
    // the directions past the table's own, which change with `Tables::pack`
    dirs: Buf<GDir>,
    sweeps: Buf<GSweep>,
}

extern "C" {
    fn gm_nine(gs: *const *mut c_void, paths: *const *const c_char, maps: i32, n_in: i32, out: i32, views: i32, places: i32, threads: i32, filled: *const u32) -> *mut c_void;
    fn gm_nine_at(q: *mut c_void, place: i32, side: i32) -> u64;
    fn gm_nine_row(q: *mut c_void, side: i32) -> i32;
    fn gm_nine_put(q: *mut c_void, g: *mut c_void, map: i32, at: i32, place: i32);
    fn gm_nine_state(q: *mut c_void, place: i32) -> i32;
    fn gm_nine_free(q: *mut c_void, place: i32);
    fn gm_nine_drop(q: *mut c_void) -> i32;
    fn gm_nine_did(q: *mut c_void, t: *mut f64);
    fn gm_nine_take(q: *mut c_void, map: *mut i32, n: *mut i32) -> i32;
    fn gm_nine_done(q: *mut c_void, place: i32);
    fn gm_nine_ptr(q: *mut c_void, place: i32, side: i32) -> *mut u16;
}
/// How a search uses the Neural Engine and its own core beside the GPU (`Ocean::engine`).
#[derive(Clone, Copy, Debug)]
pub struct EngineHow {
    /// threads that keep the Neural Engine busy: with two its next batch is there when one ends
    pub threads: usize,
    /// places a wave may fill, and places that may wait at once. A wave fills as many as were emptied in the time of one.
    pub most: u32,
    pub waiting: u32,
    /// lines the root has before any board goes there: a small tree waits too much for its answers
    pub from: u32,
    /// boards the core works out at a time while it would only wait for the GPU, 0: none. A wave is handed over late by as long as
    /// that takes at most.
    pub core: usize,
}
impl Default for EngineHow {
    fn default() -> EngineHow { EngineHow { threads: 2, most: 8, waiting: 16, from: 16_384, core: 64 } }
}
/// The Neural Engine and the core beside the GPU (`nine.m`): the places, and what each wave that is out took answers from.
struct Nine {
    q: *mut c_void,
    how: EngineHow,
    of_8: u8,
    at: Vec<[u64; 2]>,
    row: [u32; 2],
    /// a place whose answers a wave that is out takes in
    read: [bool; PLACES],
    out: VecDeque<Vec<u32>>,
    /// places a wave fills now; waves handed over, back, and back when `fill` was last looked at; of each place the wave that filled it
    fill: u32,
    waves: [u32; 3],
    by: [u32; PLACES],
    /// the core's: each map's network, the place it is at (place, map, boards done, boards), and what it did (`engine_did`)
    nets: Vec<CoreNet>,
    hand: Option<(i32, usize, usize, usize)>,
    did: [f64; 2],
}
impl Nine {
    /// The core works out some boards that wait. False: none do.
    fn work(&mut self) -> bool {
        if self.how.core == 0 { return false; }
        let (place, map, at, n) = match self.hand.take() {
            Some(h) => h,
            None => {
                let (mut map, mut n) = (0, 0);
                let p = unsafe { gm_nine_take(self.q, &mut map, &mut n) };
                if p < 0 { return false; }
                (p, map as usize, 0, n as usize)
            }
        };
        let some = self.how.core.min(n - at);
        if some > 0 {
            let (t, row) = (Instant::now(), self.row.map(|r| r as usize));
            unsafe {
                let [x, y] = [0, 1].map(|side| gm_nine_ptr(self.q, place, side).add(at * row[side as usize]));
                self.nets[map].read(x, row[0], some, y, row[1]);
            }
            self.did = [self.did[0] + some as f64, self.did[1] + t.elapsed().as_secs_f64()];
        }
        if at + some < n { self.hand = Some((place, map, at + some, n)) } else { unsafe { gm_nine_done(self.q, place) } }
        true
    }
    /// How many places the next wave fills: one more when all that were filled before the last wave are done, so that nobody runs out of
    /// boards; one less when more of them wait than are being worked on.
    fn pace(&mut self, s: &[i32]) {
        if self.waves[1] == self.waves[2] { return; }
        self.waves[2] = self.waves[1];
        let old = (0..PLACES).filter(|p| s[*p] == 1 && self.waves[1].wrapping_sub(self.by[*p]) as i32 >= 2).count();
        if old == 0 { self.fill += 1 } else if old > self.how.threads + (self.how.core > 0) as usize { self.fill -= 1 }
        self.fill = self.fill.clamp(1, (self.how.most * self.of_8.min(8) as u32).div_ceil(8).clamp(1, PLACES_MOST as u32));
    }
    fn state(&self, p: usize) -> i32 { unsafe { gm_nine_state(self.q, p as i32) } }
    /// The places that the wave empties and fills. False: the Neural Engine failed.
    fn share(&mut self, ask: &mut WAsk, lines: u32) -> bool {
        // (a wave without lines takes in all that is still out)
        let from = Instant::now();
        while ask.width == 0 && (0..PLACES).any(|p| self.state(p) == 1) && from.elapsed().as_secs_f64() < PATIENCE {
            if !self.work() { std::thread::sleep(Duration::from_micros(20)); }
        }
        let s: Vec<i32> = (0..PLACES).map(|p| self.state(p)).collect();
        if s[0] < 0 { return false; }
        let sent = s.iter().filter(|s| **s == 1).count() as u32;
        let on = ask.width > 0 && lines >= self.how.from && self.of_8 > 0;
        if on { self.pace(&s); }
        let may = if on { self.fill.min(self.how.waiting.saturating_sub(sent)) } else { 0 };
        for p in 0..PLACES {
            if s[p] == 2 && !self.read[p] && (ask.late as usize) < PLACES_MOST {
                (ask.from[ask.late as usize], ask.y_at[ask.late as usize]) = (p as u32, self.at[p][1]);
                self.read[p] = true;
                ask.late += 1;
            } else if s[p] == 0 && ask.away < may {
                (ask.into[ask.away as usize], ask.x_at[ask.away as usize]) = (p as u32, self.at[p][0]);
                ask.away += 1;
                self.by[p] = self.waves[0];
            }
        }
        (ask.x_row, ask.y_row) = (self.row[0], self.row[1]);
        true
    }
    /// The oldest wave is back: the places it emptied are free.
    fn came(&mut self) {
        self.waves[1] = self.waves[1].wrapping_add(1);
        for p in self.out.pop_front().unwrap_or_default() {
            self.read[p as usize] = false;
            unsafe { gm_nine_free(self.q, p as i32) };
        }
    }
}

/// The GPU as a `Sea`: one store for the tree, and each map's kernels, tables and network.
pub struct Ocean {
    maps: Vec<Map>,
    now: usize,
    cfg: Buf<WCfg>,
    count: Buf<WCount>,
    fresh: Buf<GFresh>,
    seen: Buf<[u32; 4]>,
    nodes: Buf<WNode>,
    pos: Buf<GPos>,
    acts: Buf<GAct>,
    kids: Buf<WKid>,
    boards: Buf<WBoard>,
    rows: Buf<u16>,
    /// boards in each of the Neural Engine's places, and behind them which (`WAway`)
    filled: Buf<u32>,
    nine: Option<Nine>,
    wave: Vec<(String, Step)>,
    plant: Vec<Step>,
    /// waves handed over so far, and the ones that came back; `WCount::now` and `begun` when none had
    handed: u32,
    came: u32,
    /// the waves of each hand-over that is out; and hand-overs so far
    each: VecDeque<u32>,
    turn: i32,
    began: u32,
    begun: u32,
    broke: bool,
    last: Instant,
    /// moves the store together; none: the core does
    gather: Option<Gather>,
    /// for tests and for measuring: the core moves the store together
    pub by_core: bool,
    /// seconds the GPU worked, as far as `spent` was told, since `worked` was last asked
    spent: f64,
}
// The buffers are shared memory; while a wave is out the core only looks at the counts and the root.
unsafe impl Send for Ocean {}

impl Ocean {
    pub fn open(maps: Vec<(&PvNet, Tables)>, how: &WaveHow) -> Result<Ocean, String> { Ocean::open_as(maps, how, false) }
    /// `exact`: the kernels do their sums step by step as C++ does, for holding the tree against the processor's. That costs time.
    pub fn open_as(maps: Vec<(&PvNet, Tables)>, how: &WaveHow, exact: bool) -> Result<Ocean, String> {
        let kernels = if exact { format!("#pragma METAL fp math_mode(safe)\n#pragma METAL fp contract(off)\n{KERNELS}") } else { KERNELS.to_string() };
        assert!(sizes_agree(), "a struct is laid out otherwise in C++");
        let views = 2 * WMAX;
        let own = own_bytes();
        let maps = maps.into_iter().enumerate().map(|(i, (net, t))| {
            let net = net.widened();
            if net.n_in != victris_engine::pvnet::IN || net.h1 % 128 != 0 || net.h2 % 32 != 0 {
                return Err(format!("a network of another shape ({} inputs, {}x{})", net.n_in, net.h1, net.h2));
            }
            let g = Gpu::open(&[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", t.n_rows()), ("KNOWN", 1), ("SALT", i), ("NAMES", 0), ("SIDE", 0), ("WAVE_BITS", WAVE_BITS)], &kernels, &NAMES, false)?;
            g.hold(0, &[t.rules])?;
            for (slot, bytes) in [(1, &t.walls), (3, &t.los)] { g.hold(slot, bytes)?; }
            g.hold(2, &t.free)?;
            g.hold(4, &t.near)?;
            let (sweeps, dirs) = (g.hold(5, &t.sweeps)?, g.hold(6, &t.dirs)?);
            g.hold(7, &t.reach)?;
            g.hold(8, &t.bounce)?;
            let aim = g.shared(9, 1)?;
            let (halves, bias) = layers(&net, &t);
            g.hold(25, &halves)?;
            g.hold(26, &bias)?;
            // the wave's own memory, the network's inputs, their values and how many, the layers between, the numbers that come out
            for (slot, bytes) in [(18, own), (22, views * CAPIN * 2), (23, views * CAPIN * 4), (24, views * 2), (27, views * net.h1 * 2), (28, views * net.h2 * 2), (29, views * OUT * 4)] {
                g.buffer(slot, bytes, true)?;
            }
            Ok(Map { g, net, t, aim, dirs, sweeps })
        }).collect::<Result<Vec<_>, String>>()?;
        let g = &maps.first().ok_or("no map")?.g;
        let mut o = Ocean {
            now: 0, cfg: g.shared(10, 1)?, count: g.shared(11, 1)?, fresh: g.shared(12, 1)?, seen: g.shared(13, views)?,
            nodes: g.shared(14, how.nodes as usize)?, pos: g.shared(15, how.grown as usize)?, acts: g.shared(16, how.acts as usize * 8)?, kids: g.shared(17, how.buckets() * 4)?,
            boards: g.shared(20, how.known as usize)?, rows: g.shared(19, how.ring as usize * OUT)?, filled: g.shared(21, PLACES + PLACES * PLACE_VIEWS * size_of::<WAway>() / 4)?, nine: None,
            wave: wave_steps(), plant: plant_steps(), handed: 0, came: 0, began: 0, begun: 0, each: VecDeque::new(), turn: 0, broke: false, last: Instant::now(), spent: 0.0, maps, gather: None, by_core: false,
        };
        for m in &o.maps[1..] {
            for (slot, id) in [(10, o.cfg.id), (11, o.count.id), (12, o.fresh.id), (13, o.seen.id), (14, o.nodes.id), (15, o.pos.id), (16, o.acts.id), (17, o.kids.id), (19, o.rows.id), (20, o.boards.id), (21, o.filled.id)] {
                unsafe { gm_lend(o.maps[0].g.0, id, m.g.0, slot) };
            }
        }
        let lent = [(10, o.cfg.id), (11, o.count.id), (14, o.nodes.id), (15, o.pos.id), (16, o.acts.id), (17, o.kids.id)];
        let defs = [("H1", 128), ("H2", 64), ("OUT", OUT), ("NV", views), ("ROWS", 1), ("KNOWN", 1), ("SALT", 0), ("NAMES", 0), ("SIDE", 0), ("WAVE_BITS", WAVE_BITS)];
        let mut gather = Gather::open(&o.maps[0].g, &defs, STORE, &lent, how)?;
        // No search is to wait for memory or for a kernel's first run: waves of no lines until they come back at once on every map.
        o.cfg[0] = how.cfg();
        let (from, mut good) = (Instant::now(), 0);
        while good < READY.1 {
            let mut worst = 0f64;
            for map in 0..o.maps.len() {
                o.now = map;
                unsafe { gm_ready(o.maps[map].g.0) };
                let t = Instant::now();
                o.go(&WAsk::new(0, 0), false);
                if unsafe { gm_poll(o.maps[map].g.0, FIRST, FIRST) } != 1 || !o.whole() {
                    return Err(format!("the GPU gave no first answer in {FIRST} s"));
                }
                worst = worst.max(t.elapsed().as_secs_f64());
            }
            gather.stay_ready();
            let t = Instant::now();
            gather.go(Gathering { n: 1, ..Gathering::default() }, FIRST).map_err(|_| "the GPU does not move the store")?;
            worst = worst.max(t.elapsed().as_secs_f64());
            good = if worst < READY.0 { good + 1 } else { 0 };
            if from.elapsed().as_secs_f64() > 2.0 * FIRST { return Err("the GPU's memory does not stay ready".into()); }
        }
        // (for measuring with any program: GPUSEARCH_NINE=MODEL[,MODEL..], one a map, or `core`: the core alone beside the GPU;
        // GPUSEARCH_NINE_HOW=THREADS:MOST:WAITING:FROM:CORE)
        if let Ok(models) = std::env::var("GPUSEARCH_NINE") {
            let mut how = EngineHow::default();
            if let Ok(v) = std::env::var("GPUSEARCH_NINE_HOW") {
                let v: Vec<u32> = v.split(':').map(|v| v.parse().unwrap()).collect();
                how = EngineHow { threads: v[0] as usize, most: v[1], waiting: v[2], from: v[3], core: v.get(4).map_or(how.core, |v| *v as usize) };
            }
            let models: Vec<String> = if models == "core" { Vec::new() } else { models.split(',').map(str::to_string).collect() };
            o.engine(&models, &how)?;
        }
        eprintln!("gpu waves: ready after {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
        (o.now, o.last, o.gather) = (0, Instant::now(), Some(gather));
        // (from here on every hand-over's time is kept until `spent` asks)
        o.worked();
        Ok(o)
    }
    /// Has the Neural Engine and the core take a part of the boards from now on. `models`: for each map its whole network as a
    /// compiled Core ML model, `PLACE_VIEWS` boards at a time, `x` in and `out` out in half floats; none: the core alone.
    pub fn engine(&mut self, models: &[String], how: &EngineHow) -> Result<(), String> {
        assert!((models.is_empty() || models.len() == self.maps.len()) && self.handed == self.came && self.nine.is_none());
        let how = &EngineHow { threads: if models.is_empty() { 0 } else { how.threads }, ..*how };
        let paths: Vec<CString> = models.iter().map(|p| CString::new(p.as_str()).unwrap()).collect();
        let (paths, gs): (Vec<_>, Vec<_>) = (paths.iter().map(|p| p.as_ptr()).collect(), self.maps.iter().map(|m| m.g.0).collect());
        let q = unsafe { gm_nine(gs.as_ptr(), paths.as_ptr(), gs.len() as i32, victris_engine::pvnet::IN as i32, OUT as i32, PLACE_VIEWS as i32, PLACES as i32, how.threads as i32, self.filled.p) };
        if q.is_null() { return Err("the Neural Engine does not take the networks".into()); }
        let at = (0..PLACES as i32).map(|p| [0, 1].map(|side| unsafe { gm_nine_at(q, p, side) })).collect();
        self.nine = Some(Nine { q, how: *how, of_8: 8, at, row: [0, 1].map(|side| unsafe { gm_nine_row(q, side) } as u32), read: [false; PLACES], out: VecDeque::new(), fill: 1, waves: [0; 3], by: [0; PLACES], nets: self.maps.iter().map(|m| CoreNet::new(&m.net)).collect(), hand: None, did: [0.0; 2] });
        Ok(())
    }
    /// What was done beside the GPU since the last call. The Neural Engine: batches, boards in them, and the seconds in Core ML for
    /// them all; the core: boards, and its seconds.
    pub fn engine_did(&mut self) -> [f64; 5] {
        let mut t = [0.0; 5];
        if let Some(n) = &mut self.nine {
            unsafe { gm_nine_did(n.q, t.as_mut_ptr()) };
            (t[3], t[4]) = std::mem::take(&mut n.did).into();
        }
        t
    }
    fn counts(&self) -> i32 { self.count.id }
    /// What the next hand-over says, with the wave's number in it.
    fn numbered(&mut self, ask: &WAsk) -> WAsk {
        if self.handed == self.came { (self.began, self.begun, self.handed, self.came) = (self.count[0].now, self.count[0].begun, 0, 0); }
        WAsk { now: self.began.wrapping_add(self.handed).wrapping_add(1), ..*ask }
    }
    /// Whether the waves that just came back were begun by the GPU at all.
    fn whole(&mut self) -> bool {
        self.came = self.came.wrapping_add(self.each.pop_front().unwrap_or(1));
        // (the GPU may be at work on the next one, which counts on)
        let now = unsafe { std::ptr::read_volatile(&(*self.count.p).begun) };
        let ok = now.wrapping_sub(self.begun.wrapping_add(self.came)) as i32 >= 0;
        self.broke |= !ok;
        ok
    }
    /// For measuring, with nothing out: the store moved together with each step in a hand-over of its own.
    pub fn time_gather(&mut self, ask: Gathering) -> Result<Vec<(String, f64)>, Lost> { self.gather.as_mut().ok_or(Lost)?.time(ask) }
    /// For measuring, with nothing out: a wave with each step in a hand-over of its own. The seconds the GPU worked on each.
    pub fn time(&mut self, ask: &WAsk) -> Result<Vec<(String, f64)>, Lost> {
        let ask = &self.numbered(ask);
        let (steps, mut t): (Vec<Step>, _) = (self.wave.iter().map(|s| s.1).collect(), vec![0.0; self.wave.len()]);
        let ok = unsafe { gm_wave_time(self.maps[self.now].g.0, ask as *const WAsk as *const c_void, size_of::<WAsk>(), offset_of!(WAsk, level), steps.as_ptr(), steps.len() as i32, self.counts(), t.as_mut_ptr()) };
        (self.handed, self.came) = (self.handed.wrapping_add(1), self.came.wrapping_add(1));
        if ok == 1 { Ok(self.wave.iter().map(|s| s.0.clone()).zip(t).collect()) } else { Err(Lost) }
    }
    /// For tests, after a wave and with nothing out: what the network said of each board that was new in it, by the board's name.
    pub fn said(&self) -> Vec<([u32; 2], Vec<f32>)> {
        let ring = self.rows.len() / OUT;
        (0..self.fresh[0].n as usize).map(|r| {
            let s = self.seen[self.seen[r][3] as usize];
            let row = &self.rows[(self.count[0].rows as usize + r) % ring * OUT..][..OUT];
            let mut v: Vec<f32> = row.iter().map(|h| whole(*h)).collect();
            (v[0], v[OUT - 2], v[OUT - 1]) = (f32::from_bits(row[OUT - 2] as u32 | (row[OUT - 1] as u32) << 16), 0.0, 0.0);
            ([s[0], s[1]], v)
        }).collect()
    }
}
impl Sea for Ocean {
    fn turn_to(&mut self, map: usize) { self.now = map; }
    fn store(&mut self) -> Store<'_> { Store { cfg: &mut self.cfg[0], count: &mut self.count[0], nodes: &mut self.nodes, pos: &mut self.pos, acts: &mut self.acts, kids: &mut self.kids, boards: &mut self.boards, fresh: &mut self.fresh[0] } }
    fn tables(&mut self) -> &mut Tables { &mut self.maps[self.now].t }
    fn repack(&mut self) {
        let m = &mut self.maps[self.now];
        let k = m.t.rules.kmax as usize;
        m.dirs[DIR_EXTRA..].copy_from_slice(&m.t.dirs[DIR_EXTRA..]);
        m.sweeps[DIR_EXTRA * k..].copy_from_slice(&m.t.sweeps[DIR_EXTRA * k..]);
    }
    fn aims(&mut self) -> &mut GAims { &mut self.maps[self.now].aim[0] }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        let mut ask = self.numbered(ask);
        let mut steps: Vec<Step> = if plant { self.plant.clone() } else { self.wave.iter().map(|s| s.1).filter(|s| s.level < ask.levels).collect() };
        if let Some(n) = &mut self.nine {
            if !plant {
                let lines = self.nodes[ask.root as usize].n;
                self.broke |= !n.share(&mut ask, lines);
                // (its boards are written before the network's first layer, whose numbers go to the same memory for the rest of them)
                let first = steps.iter().position(|s| NAMES[s.kernel as usize] == "first").unwrap();
                if ask.away > 0 { steps.insert(first, places("w_send", ask.away)); }
                if ask.late > 0 { steps.splice(0..0, [places("w_late", ask.late), places("w_mend", ask.late)]); }
            }
            n.waves[0] = n.waves[0].wrapping_add(1);
            n.out.push_back(ask.from[..ask.late as usize].to_vec());
        }
        // (several waves one after another: what the Neural Engine has done goes in with the first, and the last one fills its places)
        let waves = if plant { 1 } else { ask.waves.clamp(1, SEVERAL) };
        let mut asks = vec![ask; waves as usize];
        let n = steps.len();
        for k in 1..waves {
            asks[k as usize].now = ask.now.wrapping_add(k);
            asks[k as usize].late = 0;
            asks[k as usize - 1].away = 0;
            steps.extend_from_within(..n);
        }
        for (k, s) in steps.iter_mut().enumerate() { s.wave = (k / n) as u32; }
        if waves > 1 {
            let name = |s: &Step| NAMES[s.kernel as usize];
            steps.retain(|s| match name(s) { "w_late" | "w_mend" => s.wave == 0, "w_send" => s.wave + 1 == waves, _ => true });
        }
        self.each.push_back(waves);
        // (each of those out has an event of its own)
        let place = self.turn & 7;
        self.turn = self.turn.wrapping_add(1);
        unsafe { gm_wave(self.maps[self.now].g.0, asks.as_ptr() as *const c_void, size_of::<WAsk>(), offset_of!(WAsk, level), steps.as_ptr(), steps.len() as i32, self.counts(), place) };
        if let Some(n) = &self.nine {
            for p in &ask.into[..ask.away as usize] { unsafe { gm_nine_put(n.q, self.maps[self.now].g.0, self.now as i32, place, *p as i32) }; }
        }
        self.handed = self.handed.wrapping_add(waves);
    }
    fn several(&self) -> u32 { SEVERAL }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let g = self.maps[self.now].g.0;
        let patience = if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        let r = if wait <= 0.0 {
            unsafe { gm_poll(g, 0.0, 0.0) }
        } else {
            let from = Instant::now();
            // (after half of its patience the shim says what is wrong)
            let own = if wait < patience { wait } else if self.nine.is_some() { patience / 2.0 } else { 0.0 };
            loop {
                match unsafe { gm_poll(g, 0.0, 0.0) } {
                    0 if from.elapsed().as_secs_f64() < own => if !self.idle() { std::hint::spin_loop() },
                    0 if wait >= patience => break unsafe { gm_poll(g, patience, COLD) },
                    r => break r,
                }
            }
        };
        match r {
            0 => Ok(false),
            1 if self.whole() => {
                self.last = Instant::now();
                if let Some(n) = &mut self.nine {
                    n.came();
                    // (what it did not answer is missing in the tree)
                    if n.state(0) < 0 { self.broke = true; }
                }
                if self.broke { Err(Lost) } else { Ok(true) }
            }
            r => {
                self.broke |= r == -1;
                Err(Lost)
            }
        }
    }
    fn back(&mut self) -> bool {
        let mut all = unsafe { gm_out(self.maps[self.now].g.0) == 0 };
        if let (true, Some(n)) = (all, &mut self.nine) {
            if let Some(h) = n.hand.take() { unsafe { gm_nine_done(n.q, h.0) }; }
            all = unsafe { gm_nine_drop(n.q) == 1 };
            if all {
                n.out.clear();
                n.read = [false; PLACES];
                n.waves = [0; 3];
            }
        }
        if all {
            self.came = self.handed;
            self.each.clear();
            if std::mem::take(&mut self.broke) {
                let new = self.maps.iter().filter(|m| unsafe { gm_anew(m.g.0) == 1 }).count();
                eprintln!("gpu waves: a wave broke; {new} of {} maps have new queues", self.maps.len());
            }
        }
        all
    }
    fn gather(&mut self, ask: Gathering) -> Option<Result<(u32, u32), Lost>> {
        if self.by_core { return None; }
        let r = self.gather.as_mut()?.go(ask, COLD);
        self.last = Instant::now();
        Some(r)
    }
    fn away(&self) -> bool { self.nine.as_ref().is_some_and(|n| (0..PLACES).any(|p| n.state(p) != 0)) }
    fn engine(&mut self, of_8: u8) { if let Some(n) = &mut self.nine { n.of_8 = of_8; } }
    fn idle(&mut self) -> bool { self.nine.as_mut().is_some_and(|n| n.work()) }
    fn stay_ready(&mut self) {
        if let Some(g) = &self.gather { g.stay_ready(); }
        for m in &self.maps {
            let late = unsafe {
                gm_ready(m.g.0);
                gm_beat(m.g.0, BEAT)
            };
            if late < 0.0 { unsafe { gm_anew(m.g.0) }; }
        }
    }
    fn spent(&mut self) -> (usize, f64) {
        let mut all = (0, 0.0);
        for m in &self.maps {
            let mut n = 0;
            all.1 += unsafe { gm_spent(m.g.0, &mut n) };
            all.0 += n as usize;
        }
        self.spent += all.1;
        all
    }
    fn worked(&mut self) -> f64 { std::mem::take(&mut self.spent) + self.maps.iter().map(|m| unsafe { gm_worked(m.g.0) }).sum::<f64>() }
}
