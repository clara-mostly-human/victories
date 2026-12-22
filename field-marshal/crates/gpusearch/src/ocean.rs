//! The search in waves on the GPU of a Mac: `wave::Sea` with the kernels of `wave.metal`. A wave is one hand-over of eight
//! steps, each over as many items as the steps before it found, so nobody but the GPU has to know how many there are.

use crate::flow::Lost;
use crate::gpu::*;
use crate::tree::GAct;
use crate::wave::*;
use crate::*;
use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::time::Instant;
use victris_engine::pvnet::PvNet;

const KERNELS: &str = concat!(include_str!("gs.h"), "\n", include_str!("net.metal"), "\n", include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("sea.metal"), "\n", include_str!("lanes.h"), "\n", include_str!("wave.h"), "\n", include_str!("wave.metal"));
const NAMES: [&str; 14] = ["w_split", "w_walk", "w_lists", "w_leaf", "first", "second", "third", "w_back", "w_plant", "w_read", "w_beat", "w_send", "w_late", "w_mend"];
const PLANT: i32 = 8;
const READ: i32 = 9;
const BEAT: i32 = 10;
/// SIMD groups that share the positions with several lines among them. More than the GPU runs at once are of no use.
const SPLITS: u32 = 96;

/// A step of a wave, for `gm_wave` in `shim.m`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    kernel: i32,
    /// where in `WCount` its number of thread groups is, below 0: `groups` has it
    args: i32,
    level: u32,
    groups: [u32; 3],
    threads: [u32; 3],
}
/// Kernel `kernel` over as many thread groups as `WCount::args[at]` says (`A_WALK` and so on in `wave.h`).
fn step(kernel: i32, at: usize) -> Step {
    let threads = if NAMES[kernel as usize] == "first" { [32, 4, 1] } else { [32, 1, 1] };
    Step { kernel, args: (offset_of!(WCount, args) + 12 * at) as i32, level: 0, groups: [0; 3], threads }
}
/// The steps of a wave with a name for each.
fn wave_steps() -> Vec<(String, Step)> {
    let splits = std::env::var("GPUSEARCH_SPLITS").ok().and_then(|v| v.parse().ok()).unwrap_or(SPLITS);
    let mut s = vec![Step { kernel: 0, args: -1, level: 0, groups: [splits, 1, 1], threads: [32, 1, 1] }];
    // (walk, lists, leaf, the network's three, back: as they come in `NAMES` and in `WCount::args`)
    s.extend((0..7).map(|k| step(1 + k as i32, k)));
    s.into_iter().map(|s| (NAMES[s.kernel as usize].trim_start_matches("w_").to_string(), s)).collect()
}
fn plant_steps() -> Vec<Step> {
    let one = Step { kernel: PLANT, args: -1, level: 0, groups: [1; 3], threads: [1; 3] };
    vec![one, step(READ, 2), step(4, 3), step(5, 4), step(6, 5), step(7, 6), step(2, 1)]
}

/// One map's part: its kernels, tables and network.
struct Map {
    g: Gpu,
    t: Tables,
    aim: Buf<GAims>,
    // the directions past the table's own, which change with `Tables::pack`
    dirs: Buf<GDir>,
    sweeps: Buf<GSweep>,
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
    wave: Vec<(String, Step)>,
    plant: Vec<Step>,
    /// hand-overs so far, and the ones that came back; `WCount::now` and `begun` when none had
    handed: u32,
    came: u32,
    began: u32,
    begun: u32,
    broke: bool,
    last: Instant,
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
            for (slot, bytes) in [(18, own), (21, PLACES * 4 + PLACES * PLACE_VIEWS * size_of::<WAway>()), (22, views * CAPIN * 2), (23, views * CAPIN * 4), (24, views * 2), (27, views * net.h1 * 2), (28, views * net.h2 * 2), (29, views * OUT * 4)] {
                g.buffer(slot, bytes, true)?;
            }
            Ok(Map { g, t, aim, dirs, sweeps })
        }).collect::<Result<Vec<_>, String>>()?;
        let g = &maps.first().ok_or("no map")?.g;
        let mut o = Ocean {
            now: 0, cfg: g.shared(10, 1)?, count: g.shared(11, 1)?, fresh: g.shared(12, 1)?, seen: g.shared(13, views)?,
            nodes: g.shared(14, how.nodes as usize)?, pos: g.shared(15, how.grown as usize)?, acts: g.shared(16, how.acts as usize * 8)?, kids: g.shared(17, how.buckets() * 4)?,
            boards: g.shared(20, how.known as usize)?, rows: g.shared(19, how.ring as usize * OUT)?,
            wave: wave_steps(), plant: plant_steps(), handed: 0, came: 0, began: 0, begun: 0, broke: false, last: Instant::now(), spent: 0.0, maps,
        };
        for m in &o.maps[1..] {
            for (slot, id) in [(10, o.cfg.id), (11, o.count.id), (12, o.fresh.id), (13, o.seen.id), (14, o.nodes.id), (15, o.pos.id), (16, o.acts.id), (17, o.kids.id), (19, o.rows.id), (20, o.boards.id)] {
                unsafe { gm_lend(o.maps[0].g.0, id, m.g.0, slot) };
            }
        }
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
            good = if worst < READY.0 { good + 1 } else { 0 };
            if from.elapsed().as_secs_f64() > 2.0 * FIRST { return Err("the GPU's memory does not stay ready".into()); }
        }
        eprintln!("gpu waves: ready after {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
        (o.now, o.last) = (0, Instant::now());
        // (from here on every hand-over's time is kept until `spent` asks)
        o.worked();
        Ok(o)
    }
    fn counts(&self) -> i32 { self.count.id }
    /// What the next hand-over says, with the wave's number in it.
    fn numbered(&mut self, ask: &WAsk) -> WAsk {
        if self.handed == self.came { (self.began, self.begun, self.handed, self.came) = (self.count[0].now, self.count[0].begun, 0, 0); }
        WAsk { now: self.began.wrapping_add(self.handed).wrapping_add(1), ..*ask }
    }
    /// Whether the wave that just came back was begun by the GPU at all.
    fn whole(&mut self) -> bool {
        self.came = self.came.wrapping_add(1);
        // (the GPU may be at work on the next one, which counts on)
        let now = unsafe { std::ptr::read_volatile(&(*self.count.p).begun) };
        let ok = now.wrapping_sub(self.begun.wrapping_add(self.came)) as i32 >= 0;
        self.broke |= !ok;
        ok
    }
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
/// A half float as a float.
fn whole(h: u16) -> f32 {
    let (sign, e, m) = (if h >> 15 != 0 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32);
    sign * match e { 0 => m * 2f32.powi(-24), 31 => f32::INFINITY, _ => (1024.0 + m) * 2f32.powi(e - 25) }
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
        let ask = &self.numbered(ask);
        let steps: Vec<Step> = if plant { self.plant.clone() } else { self.wave.iter().map(|s| s.1).collect() };
        // (each of those out has an event of its own)
        let place = self.handed as i32 & 7;
        unsafe { gm_wave(self.maps[self.now].g.0, ask as *const WAsk as *const c_void, size_of::<WAsk>(), offset_of!(WAsk, level), steps.as_ptr(), steps.len() as i32, self.counts(), place) };
        self.handed = self.handed.wrapping_add(1);
    }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let g = self.maps[self.now].g.0;
        let patience = if self.last.elapsed().as_secs_f64() > 1.0 { COLD } else { PATIENCE };
        let r = if wait <= 0.0 {
            unsafe { gm_poll(g, 0.0, 0.0) }
        } else if wait >= patience {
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
            0 => Ok(false),
            1 if self.whole() => {
                self.last = Instant::now();
                Ok(true)
            }
            r => {
                self.broke |= r == -1;
                Err(Lost)
            }
        }
    }
    fn back(&mut self) -> bool {
        let all = unsafe { gm_out(self.maps[self.now].g.0) == 0 };
        if all {
            self.came = self.handed;
            if std::mem::take(&mut self.broke) {
                let new = self.maps.iter().filter(|m| unsafe { gm_anew(m.g.0) == 1 }).count();
                eprintln!("gpu waves: a wave broke; {new} of {} maps have new queues", self.maps.len());
            }
        }
        all
    }
    fn stay_ready(&mut self) {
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
