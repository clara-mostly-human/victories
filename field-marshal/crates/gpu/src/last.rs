//! Whole last ticks on the GPU: for thousands of positions a trip, what each side can guarantee
//! itself over one tick when the other answers knowing its turn (`last.metal`). It is what
//! `marshal::onetick` works out for one position on the CPU, to the point.
//!
//! The caller gives the turns; there may be any number of them, on up to 64 bodies a side (a
//! body: a move or dash, with the repulsor or nothing). They are asked for once for all the
//! positions where they are the same (`side_key`) and stay with the GPU. A position the port
//! cannot hold comes back as None and is the caller's to work out.

use crate::*;
use std::collections::HashMap;

const SHADER2: &str = concat!(include_str!("step.metal"), include_str!("last.metal"), include_str!("cells.metal"), include_str!("chain.metal"), include_str!("stand.metal"), include_str!("sides.metal"), include_str!("ones.metal"), include_str!("stands.metal"), include_str!("mixed.metal"), include_str!("holds.metal"), include_str!("duo.metal"), include_str!("trio.metal"), include_str!("twos.metal"), include_str!("wave.metal"), include_str!("field.metal"), include_str!("wave2.metal"), include_str!("lists.metal"), include_str!("ends.metal"), include_str!("rows.metal"));

#[cfg(target_os = "macos")]
extern "C" {
    fn vlast_open(src: *const c_char, entries: *const c_char, err: *mut c_char, errlen: usize) -> *mut c_void;
    fn vlast_close(g: *mut c_void);
    fn vlast_prof(ms: *mut f64, runs: *mut u64);
    fn vlast_buf(g: *mut c_void, slot: i32, which: i32, bytes: usize) -> *mut c_void;
    fn vlast_wrap(g: *mut c_void, which: i32, at: *const c_void, bytes: usize) -> i32;
    fn vlast_bytes(g: *mut c_void, out: *mut u64);
    fn vlast_commit(g: *mut c_void, slot: i32, what: *const u32, runs: i32) -> i32;
    fn vlast_ready(g: *mut c_void, slot: i32) -> i32;
    fn vlast_wait(g: *mut c_void, slot: i32, gpu_ms: *mut f64) -> i32;
}
#[cfg(not(target_os = "macos"))]
mod none {
    use std::ffi::{c_char, c_void};
    pub unsafe fn vlast_open(_src: *const c_char, _entries: *const c_char, _err: *mut c_char, _errlen: usize) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn vlast_close(_g: *mut c_void) {}
    pub unsafe fn vlast_prof(_ms: *mut f64, _runs: *mut u64) {}
    pub unsafe fn vlast_buf(_g: *mut c_void, _slot: i32, _which: i32, _bytes: usize) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn vlast_bytes(_g: *mut c_void, _out: *mut u64) {}
    pub unsafe fn vlast_wrap(_g: *mut c_void, _which: i32, _at: *const c_void, _bytes: usize) -> i32 {
        -1
    }
    pub unsafe fn vlast_commit(_g: *mut c_void, _slot: i32, _what: *const u32, _runs: i32) -> i32 {
        -1
    }
    pub unsafe fn vlast_ready(_g: *mut c_void, _slot: i32) -> i32 {
        1
    }
    pub unsafe fn vlast_wait(_g: *mut c_void, _slot: i32, _gpu_ms: *mut f64) -> i32 {
        -1
    }
}
#[cfg(not(target_os = "macos"))]
use none::*;

/// buffers of a queue (`NBUF2` in shim.m)
const NBUF: usize = 184;
const L_STATES: i32 = 4;
const L_SWEEPS: i32 = 5;
const L_FLIGHTS: i32 = 6;
const L_GAMES: i32 = 7;
const L_BODIES: i32 = 8;
const L_TURNS: i32 = 9;
const L_PAIRS: i32 = 10;
const L_ENDS: i32 = 11;
const L_HITS: i32 = 12;
const L_ANY: i32 = 13;
const L_BOUNDS: i32 = 14;
const L_TURN_GAME: i32 = 15;
/// the lists again, for the GPU to find by itself: 1 << SIDE_BITS slots
const L_SIDES: i32 = 31;
const SIDE_BITS: u32 = 18;
/// what the last ticks of a trip work in when they follow `play_lines`: the pairs and bodies to play for the stands
/// that are new, and what became of them
const C_PAIRS: i32 = 33;
const C_WIDE: i32 = 34;
const C_KEYS: i32 = 35;
const C_MADE: i32 = 36;
const C_MIXED: i32 = 37;
const C_SAME: i32 = 39;
const C_GAME_MISS: i32 = 40;
/// room in them: pairs of bodies, bodies
const CAP_ENDS: usize = 1 << 21;
const CAP_ANY: usize = 1 << 17;
const C_ASKED: i32 = 41;
const C_NEED_OF: i32 = 42;
const C_NEEDS: i32 = 43;
const C_FOUND: i32 = 44;
const C_SHOTS: i32 = 45;
const C_BODY_STAND: i32 = 48;
const C_ALONE: i32 = 49;
const C_HARD: i32 = 50;
/// how much of the lists' and the stands' room is taken; and the aims there are
const L_HEADS: i32 = 46;
const L_AIMS: i32 = 47;
/// the stands (`stand.metal`): 1 << STAND_BITS slots, and what every pair of bodies comes to on each
const L_STANDS: i32 = 93;
const L_STAND_ENDS: i32 = 94;
const STAND_BITS: u32 = 18;
const CAP_STAND_ENDS: usize = 1 << 25;
/// stands and lists made in a trip, and the room for all of them: bodies, turns
const CAP_STANDS: usize = 1024;
const CAP_NEED: usize = 2 * CAP_STANDS;
const CAP_BODIES: usize = 1 << 21;
const CAP_TURNS: usize = 1 << 24;
/// bodies that can shoot, and shots kept for one (`SB` and `SK` in sides.metal)
const SHOOTERS: usize = 17;
const SHOTS: usize = 64;

/// The kernels, in the order `commit` numbers them.
#[rustfmt::skip]
/// (`@`: with room for only the two shots of a tick beside those in the air, as every kernel is
/// that plays no groups of shots; the less a play holds, the more of them the GPU does at once)
const KERNELS: [&str; 123] = [
    "last_bodies", "last_shots", "last_bounds",
    "play_lines", "line_bodies", "line_shots", "line_clear", "line_same", "line_groups",
    "miss_groups", "ones_same", "ones_groups",
    "ones_need", "need_groups", "sides_bodies", "stands_make", "ends_groups", "sides_shots", "sides_put",
    "stand_alone", "stand_pairs", "hard_groups", "stand_bodies", "stands_put", "ones_play", "mixed_groups", "ones_mixed", "cells_fill",
    "duo_in", "duo_ways", "duo_round", "duo_lay", "duo_laid", "duo_cells", "duo_help", "duo_count", "duo_ready", "duo_solve", "big_groups", "duo_solve_big", "part_groups", "duo_best", "duo_go", "duo_end", "duo_why",
    "play_lines@", "line_bodies@", "line_shots@",
    "trio_in", "trio_round", "trio_lay", "trio_misses", "trio_cells", "trio_count", "trio_ready", "trio_pass", "trio_wanted", "trio_free", "trio_asks", "trio_born", "trio_birth",
    "twos_want", "twos_need", "twos_groups", "twos_shots@", "twos_put@", "twos_begin",
    "play_lines#1", "play_lines#2", "play_lines#3", "play_lines#4", "play_lines#5", "play_lines#6",
    "wide_groups", "ones_mixed_wide",
    "wave_reset%", "wave_clear%", "wave_part%", "wave_begin%", "wave_play%", "wave_same%", "wave_born%", "wave_link%", "wave_ask%", "wave_worth%", "wave_hits%", "wave_zero%", "wave_row%", "wave_shots%", "wave_tell%", "wave_plan%", "wave_base%", "wave_kin%", "wave_kin2%", "wave_veil%", "wave_lift%", "wave_look%", "wave_open%",
    "wave_lists%", "wave_first%", "wave_hint%", "wave_late%", "wave_want%", "wave_keep%", "wave_keep_last%", "wave_sum%",
    "ends_count%", "ends_load%", "ends_give%",
    "rows_begin@", "rows_want@", "rows_round@", "rows_dress@", "rows_plain@", "rows_look@", "rows_late@", "rows_later@", "rows_groups@", "rows_sure@", "rows_tiny@", "rows_mix@", "rows_wide@", "rows_rest@",
];
pub(crate) const fn kernel(name: &str) -> u32 {
    let (mut k, a) = (0, name.as_bytes());
    loop {
        let b = KERNELS[k].as_bytes();
        let mut i = 0;
        while i < a.len() && i < b.len() && a[i] == b[i] {
            i += 1;
        }
        if i == a.len() && i == b.len() {
            return k as u32;
        }
        k += 1;
    }
}
/// How long the GPU worked on each kernel, in ms, and in how many runs (with VLAST_PROF set in
/// the environment, which makes every run a batch of its own).
pub fn by_kernel() -> Vec<(&'static str, f64, u64)> {
    let (mut ms, mut runs) = ([0.0; 128], [0; 128]);
    unsafe { vlast_prof(ms.as_mut_ptr(), runs.as_mut_ptr()) };
    let mut all: Vec<_> = KERNELS.iter().zip(ms).zip(runs).map(|((k, ms), n)| (*k, ms, n)).filter(|k| k.2 > 0).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}
/// a run of `commit`: as many groups as a kernel before it wrote down at that byte of buffer 26
pub(crate) const fn as_told(byte: u32) -> u32 {
    0xFF << 24 | byte
}
/// (the same, at that byte of buffer `of`)
pub(crate) const fn told_in(of: i32, byte: u32) -> u32 {
    0xFE << 24 | (of as u32) << 16 | byte
}
/// and one that puts another buffer in a place
pub(crate) const fn at_place(place: i32) -> u32 {
    1 << 31 | place as u32
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GGame {
    world_x: u32,
    ends: u32,
    any: u32,
    nb: [u32; 2],
    bodies: [u32; 2],
    turns: [u32; 2],
    first: [u32; 2],
    state: u32,
    nt1: u32,
    pad: [u32; 3],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GBody {
    code: u32,
    bare: u16,
    dash: u16,
    /// (the GPU's own lists only)
    any: u32,
    shots: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GTurn {
    body: u16,
    shot: i16,
    aim: [i16; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GBounds {
    floor: i32,
    ceiling: i32,
    flags: u32,
    pad: u32,
}
/// A side's turns, kept with the GPU: where its bodies and turns are, and how many.
#[derive(Clone, Copy)]
struct Side {
    bodies: u32,
    nb: u32,
    turns: u32,
    nt: u32,
}

/// All that the list of a seat's turns one tick from the end may depend on, but for the map and
/// the rules: where the two stand, and what each can do this tick.
pub fn side_key(s: &State, seat: usize) -> u64 {
    let mut k = 0u64;
    for i in [seat, 1 - seat] {
        let f = &s.fighters[i];
        let can = |v: i32| (v <= 0) as u64;
        k = k << 8 | f.pos[0] as u8 as u64;
        k = k << 8 | f.pos[1] as u8 as u64;
        for b in [f.alive as u64, (f.state == FState::Idle) as u64, can(f.cd_move), can(f.cd_dash), can(f.cd_attack[0]), can(f.cd_attack[1]), can(f.cd_attack[2]), can(f.cd_attack[3])] {
            k = k << 1 | b;
        }
    }
    k
}

/// A hasher for keys that need only a stir.
#[derive(Default)]
pub struct Stir(u64);
impl std::hash::Hasher for Stir {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u64(&mut self, v: u64) {
        let v = v.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = v ^ (v >> 32);
    }
}

/// What a shot can be aimed at to tell the lines of its first tick apart, as offsets from the
/// tile its move ends on. Ten pairs (where a list starts, how long it is), then the lists: the
/// plainest aim of each line; all the tiles; and for a move in each direction, one aim for all
/// that give the same lines from every tile the move can be stopped on.
fn aims(sweeps: &[GSweep], dash: i32) -> Vec<[i16; 2]> {
    const WIDE: i32 = 36;
    const REACH: i32 = 32;
    let mut all: Vec<[i32; 2]> = (-WIDE..=WIDE).flat_map(|y| (-WIDE..=WIDE).map(move |x| [x, y])).filter(|d| *d != [0, 0]).collect();
    all.sort_by_key(|d| (d[0].abs().max(d[1].abs()), d[0].abs() + d[1].abs(), *d));
    let line = |d: [i32; 2]| -> Vec<[i8; 2]> {
        if d == [0, 0] {
            return Vec::new();
        }
        let w = &sweeps[((d[1] + SWD) * SWS + d[0] + SWD) as usize];
        assert!(w.n > 0, "a shot of more tiles than the table holds");
        (0..w.n as usize).map(|k| [w.tx[k], w.ty[k]]).collect()
    };
    let mut seen = std::collections::HashSet::new();
    let mut lists: Vec<Vec<[i32; 2]>> = vec![all.iter().copied().filter(|d| seen.insert(line(*d))).collect()];
    all.retain(|d| d[0].abs().max(d[1].abs()) <= REACH);
    // (aimed at the very tile it is stopped on, it is no shot: the tile itself is one to try)
    let near: Vec<[i32; 2]> = all.iter().copied().chain([[0, 0]]).collect();
    lists.push(near.clone());
    for d in DIR_VEC {
        let mut seen = std::collections::HashSet::new();
        lists.push(near.iter().copied().filter(|a| seen.insert((0..=dash).map(|k| line([a[0] + k * d[0], a[1] + k * d[1]])).collect::<Vec<_>>())).collect());
    }
    let mut at = lists.len();
    let mut out: Vec<[i16; 2]> = Vec::new();
    for l in &lists {
        out.push([at as i16, l.len() as i16]);
        at += l.len();
    }
    out.extend(lists.iter().flatten().map(|d| [d[0] as i16, d[1] as i16]));
    out
}

/// bytes of a `GEnd`
const END: usize = 12;

/// One position to work out, seen from seat `x`.
#[derive(Clone, Copy)]
pub struct Game<'a> {
    pub e: &'a Engine,
    pub s: &'a State,
    pub x: usize,
}

/// What the trips so far came to.
#[derive(Clone, Copy, Default, Debug)]
pub struct Trips {
    pub trips: u64,
    pub games: u64,
    pub pairs: u64,
    pub turns: u64,
    /// lists of turns made, and time spent on them (within `pack_ms`)
    pub sides: u64,
    pub sides_ms: f64,
    /// positions sent back to the CPU
    pub back: u64,
    pub gpu_ms: f64,
    /// this thread's time packing and unpacking, and waiting for the GPU
    pub pack_ms: f64,
    pub wait_ms: f64,
}

/// A queue to the GPU with the tables of the maps and rules it has met. One for each thread.
pub struct LastGpu {
    h: *mut c_void,
    /// by the engine's address: engines must outlive this
    worlds: Vec<(usize, Option<u32>)>,
    rules: Vec<GRules>,
    walls: Vec<u8>,
    blocked: Vec<u8>,
    los: Vec<u8>,
    sweeps: Vec<GSweep>,
    aims: Vec<[i16; 2]>,
    pub trips: Trips,
    // kept with the GPU: every side met so far (None: it does not fit), by world and `side_key`
    sides: HashMap<u64, Option<Side>, std::hash::BuildHasherDefault<Stir>>,
    n_bodies: usize,
    n_turns: usize,
    // room used again on each trip
    games: Vec<GGame>,
    bodies: Vec<GBody>,
    turns: Vec<GTurn>,
    list: Vec<RawTurn>,
    held: Vec<bool>,
    /// what `duo_room` and `trio_room` made room for
    pub(crate) n_duos: usize,
    pub(crate) n_trios: usize,
    pub(crate) n_born: usize,
    /// longer games go by the tiles answers rest on (`duo_why`): the positions a move alone leads to are told
    /// even when their worth is known; and how many ticks the longest solve has
    pub tiles: bool,
    pub depth: u32,
    /// what a kill is worth on top of the hp it takes (of the worlds told of from now on)
    pub kill: i32,
    /// how far the tables for lists of turns go (`twos`)
    pub(crate) twos: usize,
    /// what `ends.rs` runs (none: there is no room for it yet), games it knows, and what came of it
    pub(crate) ends_runs: Vec<(u32, u32, Vec<(i32, i32)>)>,
    pub(crate) ends_games: u32,
    pub ends: crate::ends::Ends,
    /// words of the lists of turns that stay from solve to solve, and how many lists; what a solve left for the next one (its number)
    pub(crate) held_turns: usize,
    pub(crate) restored: usize,
    pub(crate) held_lists: usize,
    pub(crate) hints_of: u64,
}

unsafe impl Send for LastGpu {}

impl Drop for LastGpu {
    fn drop(&mut self) {
        unsafe { vlast_close(self.h) }
    }
}

impl LastGpu {
    pub fn open() -> Result<LastGpu, String> {
        // (WAVE_METAL=FOLDER: the kernels as they are in that folder now, to try a change without building)
        let now = std::env::var("WAVE_METAL").ok().map(|d| {
            ["step", "last", "cells", "chain", "stand", "sides", "ones", "stands", "mixed", "holds", "duo", "trio", "twos", "wave", "field", "wave2", "lists", "ends", "rows"].iter().map(|n| std::fs::read_to_string(format!("{d}/{n}.metal")).unwrap()).collect::<String>()
        });
        let src = CString::new(now.as_deref().unwrap_or(SHADER2)).unwrap();
        let entries = CString::new(KERNELS.map(|k| if ["play_lines", "line_bodies", "line_shots", "trio_birth"].contains(&k) || k.contains(['@', '#', '%']) { k.to_string() } else { format!("{k}@") }).join(",")).unwrap();
        let mut err = vec![0u8; 8192];
        let h = unsafe { vlast_open(src.as_ptr(), entries.as_ptr(), err.as_mut_ptr() as *mut c_char, err.len()) };
        if h.is_null() {
            let end = err.iter().position(|b| *b == 0).unwrap_or(err.len());
            return Err(String::from_utf8_lossy(&err[..end]).to_string());
        }
        Ok(LastGpu { h, worlds: Vec::new(), rules: Vec::new(), walls: Vec::new(), blocked: Vec::new(), los: Vec::new(), sweeps: Vec::new(), aims: Vec::new(), trips: Trips::default(), sides: HashMap::default(), n_bodies: 0, n_turns: 0, games: Vec::new(), bodies: Vec::new(), turns: Vec::new(), list: Vec::new(), held: Vec::new(), n_duos: 0, n_trios: 0, n_born: 0, tiles: false, kill: 0, depth: 1, twos: 0, ends_runs: Vec::new(), ends_games: 0, ends: Default::default(), held_turns: 0, restored: 0, held_lists: 0, hints_of: 0 })
    }

    fn buf<T>(&self, which: i32, n: usize) -> &mut [T] {
        self.buf_of(0, which, n)
    }
    /// A buffer of one of the slots (the shared ones are the same in all of them).
    pub(crate) fn buf_of<T>(&self, slot: usize, which: i32, n: usize) -> &mut [T] {
        unsafe {
            let p = vlast_buf(self.h, slot as i32, which, n.max(1) * std::mem::size_of::<T>()) as *mut T;
            assert!(!p.is_null(), "GPU buffer");
            std::slice::from_raw_parts_mut(p, n)
        }
    }
    /// Bytes of the GPU's own buffers, by buffer (without the tables of the caller's).
    pub fn bytes(&self) -> [u64; NBUF] {
        let mut b = [0; NBUF];
        unsafe { vlast_bytes(self.h, b.as_mut_ptr()) };
        b
    }
    pub(crate) fn send<T: Copy>(&self, which: i32, v: &[T]) {
        self.buf::<T>(which, v.len()).copy_from_slice(v);
    }

    /// The number of this engine's map and rules; None when the port does not hold them.
    pub fn world(&mut self, e: &Engine) -> Option<u32> {
        let at = e as *const Engine as usize;
        if let Some(k) = self.worlds.iter().find(|k| k.0 == at) {
            return k.1;
        }
        let guns = e.rules.attacks.iter().filter(|a| matches!(a.kind, AttackKind::Projectile { .. })).count();
        // (frost that goes off in the tick it is thrown would be a turn of its own)
        let slow = e.rules.attacks.iter().all(|a| !matches!(a.kind, AttackKind::Area { fuse, .. } if fuse < 1));
        let small = e.map.w < 120 && e.map.h < 120;
        let mut w = None;
        if let (Ok(mut g), true) = (g_rules(e, self.walls.len() as i32, self.los.len() as i32), guns <= 1 && slow && small && self.rules.len() < 127) {
            g.sweep_off = [-1; 4];
            let cooldown = e.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Projectile { .. })).map_or(1, |a| a.cooldown.max(1));
            g.kill = self.kill;
            g.hits = 1 + (self.depth.max(1) as i32 - 1) / cooldown;
            for (i, a) in e.rules.attacks.iter().enumerate() {
                if let AttackKind::Projectile { range, speed, .. } = a.kind {
                    g.sweep_off[i] = self.sweeps.len() as i32;
                    let sweeps = sweep_table(speed, range.map_or(UNLIMITED_TRAVEL as i32, |r| r * SUB as i32));
                    let aims = aims(&sweeps, e.rules.dash_distance);
                    // (every world has the same gun, or is the CPU's)
                    if !self.aims.is_empty() && self.aims != aims {
                        self.worlds.push((at, None));
                        return None;
                    }
                    self.aims = aims;
                    self.sweeps.extend(sweeps);
                }
            }
            let (a, b, l) = map_tables(e);
            self.walls.extend(a);
            self.blocked.extend(b);
            self.los.extend(l);
            w = Some(self.rules.len() as u32);
            self.rules.push(g);
            self.send(0, &self.rules);
            self.send(1, &self.walls);
            self.send(2, &self.blocked);
            self.send(3, &self.los);
            self.send(L_SWEEPS, &self.sweeps);
            self.send(L_AIMS, &self.aims);
        }
        self.worlds.push((at, w));
        w
    }

    /// Our floor and ceiling in each of `all`, in one trip; None where the CPU must work it
    /// out. `turns` lists a seat's turns.
    pub fn play(&mut self, all: &[Game], turns: &dyn Fn(&Engine, &State, usize, &mut Vec<RawTurn>), out: &mut Vec<Option<(i32, i32)>>) -> Result<(), String> {
        out.clear();
        if all.is_empty() {
            return Ok(());
        }
        let t0 = std::time::Instant::now();
        self.games.clear();
        self.held.clear();
        if self.n_turns > 8_000_000 {
            self.forget_sides();
        }
        let states = self.buf::<GState>(L_STATES, all.len()) as *mut [GState];
        let ways = self.buf::<GWay>(L_FLIGHTS, all.len() * GP) as *mut [GWay];
        // SAFETY: no other buffer of the queue is one of these two
        let (states, ways) = unsafe { (&mut *states, &mut *ways) };
        let mut flights = [GFlight::default(); GP];
        let (mut ends, mut any, mut first) = (0u32, 0u32, 0u32);
        for (g, q) in all.iter().enumerate() {
            let mut game = GGame { ends, any, first: [first; 2], state: g as u32, ..Default::default() };
            let (mut fits, from) = (false, first);
            if let Some(w) = self.world(q.e) {
                game.world_x = w | (q.x as u32) << 8;
                fits = pack(q.e, q.s, &mut states[g], &mut flights);
                for (w, (f, p)) in ways[g * GP..].iter_mut().zip(flights.iter().zip(q.s.projectiles())) {
                    *w = GWay::of(f, p);
                }
                if fits {
                    for z in 0..2 {
                        let Some(l) = self.side_of(w, q.e, q.s, if z == 0 { q.x } else { 1 - q.x }, turns) else {
                            fits = false;
                            break;
                        };
                        (game.nb[z], game.bodies[z], game.turns[z], game.first[z]) = (l.nb, l.bodies, l.turns, first);
                        first += l.nt;
                    }
                }
            }
            if fits {
                ends += game.nb[0] * game.nb[1];
                any += game.nb[0] + game.nb[1];
            } else {
                // (no pairs and no turns of it are played)
                first = from;
                (game.nb, game.first) = ([0; 2], [from; 2]);
            }
            self.held.push(fits);
            self.games.push(game);
        }
        self.commit_games(0, ends, any, first)?;
        let t1 = std::time::Instant::now();
        let ms = self.wait(0)?;
        let t2 = std::time::Instant::now();
        let got = self.buf::<GBounds>(L_BOUNDS, all.len());
        for ((q, b), held) in all.iter().zip(got.iter()).zip(&self.held) {
            let here = q.s.fighters[q.x].hp.max(0) - q.s.fighters[1 - q.x].hp.max(0);
            out.push((*held && b.flags == 0).then(|| (b.floor - here, b.ceiling - here)));
        }
        let t = &mut self.trips;
        t.trips += 1;
        t.games += all.len() as u64;
        t.pairs += ends as u64;
        t.turns += first as u64;
        t.back += out.iter().filter(|o| o.is_none()).count() as u64;
        t.gpu_ms += ms;
        t.wait_ms += (t2 - t1).as_secs_f64() * 1e3;
        t.pack_ms += ((t1 - t0) + t2.elapsed()).as_secs_f64() * 1e3;
        Ok(())
    }

    /// Sends the games gathered in `self.games`, with so many pairs, masks and turns in all.
    fn commit_games(&mut self, slot: usize, ends: u32, any: u32, first: u32) -> Result<(), String> {
        self.buf_of::<GGame>(slot, L_GAMES, self.games.len()).copy_from_slice(&self.games);
        let of = self.buf_of::<u32>(slot, L_PAIRS, ends as usize);
        for (g, q) in self.games.iter().enumerate() {
            of[q.ends as usize..(q.ends + q.nb[0] * q.nb[1]) as usize].fill(g as u32);
        }
        let of = self.buf_of::<u32>(slot, L_TURN_GAME, first as usize);
        for (g, q) in self.games.iter().enumerate() {
            let end = self.games.get(g + 1).map_or(first, |n| n.first[0]);
            of[q.first[0] as usize..q.first[1] as usize].fill(g as u32);
            of[q.first[1] as usize..end as usize].fill(g as u32 | 1 << 31);
        }
        self.buf_of::<u8>(slot, L_ENDS, ends as usize * END);
        self.buf_of::<[u32; 2]>(slot, L_HITS, first as usize);
        self.buf_of::<[u32; 2]>(slot, L_ANY, any as usize).fill([0; 2]);
        self.buf_of::<u32>(slot, 26, 64).fill(0);
        self.buf_of::<GBounds>(slot, L_BOUNDS, self.games.len()).fill(GBounds { floor: i32::MIN, ceiling: i32::MAX, flags: 0, pad: 0 });
        self.commit(slot, &[0, ends, 1, first, 2, first])
    }

    /// Runs kernels (a number and its threads each) one after another; returns at once.
    pub(crate) fn commit(&mut self, slot: usize, what: &[u32]) -> Result<(), String> {
        let rc = unsafe { vlast_commit(self.h, slot as i32, what.as_ptr(), (what.len() / 2) as i32) };
        if rc != 0 { Err(format!("commit failed ({rc})")) } else { Ok(()) }
    }

    /// Waits for a slot's kernels; the time they took on the GPU.
    pub fn wait(&mut self, slot: usize) -> Result<f64, String> {
        let mut ms = 0.0;
        let rc = unsafe { vlast_wait(self.h, slot as i32, &mut ms) };
        if rc != 0 { Err(format!("GPU batch failed ({rc})")) } else { Ok(ms) }
    }

    /// Has the GPU done all it was given in this slot?
    pub fn ready(&self, slot: usize) -> bool {
        unsafe { vlast_ready(self.h, slot as i32) != 0 }
    }

    /// The caller's memory (whole pages, kept for as long as this) as a shared buffer.
    pub(crate) fn wrap(&mut self, which: i32, at: *const u8, bytes: usize) {
        let rc = unsafe { vlast_wrap(self.h, which, at as *const c_void, bytes) };
        assert_eq!(rc, 0, "the GPU cannot read this memory");
    }

    /// What follows `play_lines` in a trip with room for `most` misses to have the last ticks
    /// worked out too.
    pub(crate) fn chain(&mut self, slot: usize, most: usize) -> Vec<u32> {
        assert!(self.n_turns == 0, "lists made here and there");
        let same = (2 * most).next_power_of_two();
        self.buf_of::<u32>(slot, C_PAIRS, CAP_ENDS + 32);
        self.buf_of::<u32>(slot, C_WIDE, most);
        self.buf_of::<u64>(slot, C_KEYS, most);
        self.buf_of::<[u32; 8]>(slot, C_MADE, CAP_STANDS);
        self.buf_of::<[u32; 4]>(slot, C_MIXED, most);
        self.buf_of::<u32>(slot, C_SAME, same);
        self.buf_of::<u32>(slot, C_GAME_MISS, most);
        self.buf_of::<u32>(slot, C_ASKED, 2 * same);
        self.buf_of::<u32>(slot, C_NEED_OF, 2 * most);
        self.buf_of::<[u32; 8]>(slot, C_NEEDS, CAP_NEED);
        self.buf_of::<u32>(slot, C_FOUND, CAP_NEED * SHOOTERS);
        self.buf_of::<GTurn>(slot, C_SHOTS, CAP_NEED * SHOOTERS * SHOTS);
        self.buf_of::<u32>(slot, C_BODY_STAND, CAP_ANY + 32);
        self.buf_of::<[u32; 4]>(slot, C_ALONE, CAP_ANY);
        self.buf_of::<u32>(slot, C_HARD, CAP_ENDS);
        self.buf::<GBody>(L_BODIES, CAP_BODIES);
        self.buf::<GTurn>(L_TURNS, CAP_TURNS);
        self.buf::<[u64; 4]>(L_SIDES, 1 << SIDE_BITS);
        self.buf::<[u64; 4]>(L_STANDS, 1 << STAND_BITS);
        self.buf::<[u32; 2]>(L_STAND_ENDS, CAP_STAND_ENDS);
        let heads = self.buf::<u32>(L_HEADS, 8);
        (heads[3], heads[4], heads[7]) = (CAP_BODIES as u32, CAP_TURNS as u32, CAP_STAND_ENDS as u32);
        let count = self.buf_of::<u32>(slot, 26, 96);
        count[21..27].copy_from_slice(&[most as u32, CAP_ENDS as u32, CAP_ANY as u32, 0, (1 << SIDE_BITS) - 1, same as u32 - 1]);
        count[38..40].copy_from_slice(&[CAP_NEED as u32, 2 * same as u32 - 1]);
        let (misses, ones, ends, plays, mixed, need, need_bodies) = (as_told(36), as_told(48), as_told(60), as_told(72), as_told(112), as_told(128), as_told(140));
        let (any, hard, wide, stands) = (as_told(164), as_told(176), as_told(356), as_told(372));
        #[rustfmt::skip]
        let runs = [
            kernel("miss_groups"), 1,
            at_place(L_ANY), C_SAME as u32, kernel("line_clear"), same as u32,
            at_place(L_ANY), C_ASKED as u32, kernel("line_clear"), 2 * same as u32,
            at_place(24), C_SAME as u32, at_place(22), C_GAME_MISS as u32, at_place(23), L_SIDES as u32,
            kernel("ones_same"), misses, kernel("ones_groups"), 1,
            // the stands there are not yet, and the lists of turns those need, first the bodies
            at_place(8), C_NEEDS as u32, at_place(9), C_KEYS as u32, at_place(10), C_MADE as u32, at_place(11), L_STANDS as u32, at_place(12), C_NEED_OF as u32,
            kernel("ones_need"), ones, kernel("need_groups"), 1,
            at_place(7), C_NEEDS as u32, at_place(8), L_BODIES as u32, at_place(24), L_HEADS as u32,
            kernel("sides_bodies"), need,
            // every pair of bodies, with nothing in the air
            at_place(11), C_NEED_OF as u32, at_place(12), C_NEEDS as u32, at_place(14), C_PAIRS as u32, at_place(15), C_ASKED as u32, at_place(17), C_BODY_STAND as u32,
            kernel("stands_make"), stands, kernel("ends_groups"), 1,
            at_place(11), L_STAND_ENDS as u32, at_place(13), C_ALONE as u32, at_place(15), C_HARD as u32,
            kernel("stand_alone"), any, kernel("stand_pairs"), ends, kernel("hard_groups"), 1,
            kernel("stand_bodies"), hard,
            // the new lists' shots, and both into their tables
            at_place(13), C_FOUND as u32, at_place(15), C_SHOTS as u32, at_place(17), L_AIMS as u32, at_place(9), L_TURNS as u32,
            kernel("sides_shots"), need_bodies, kernel("sides_put"), need,
            at_place(11), L_STANDS as u32, at_place(17), C_KEYS as u32,
            kernel("stands_put"), stands,
            // every game on its stand
            at_place(10), L_STAND_ENDS as u32, at_place(12), C_MIXED as u32, at_place(14), C_WIDE as u32, at_place(15), crate::lines::B_LIM as u32,
            kernel("ones_play"), plays, kernel("mixed_groups"), 1, kernel("ones_mixed"), mixed, kernel("wide_groups"), 1, kernel("ones_mixed_wide"), wide,
            kernel("cells_fill"), misses,
        ];
        runs.to_vec()
    }

    /// The lists of last ticks the GPU has made, and whether there is little room for more.
    pub fn lists_made(&self) -> (u32, bool) {
        let h = self.buf::<u32>(L_HEADS, 8);
        let stands = h[5] as usize > CAP_STAND_ENDS / 4 * 3 || h[6] > 1 << (STAND_BITS - 1);
        (h[2], stands || h[0] as usize > CAP_BODIES / 4 * 3 || h[1] as usize > CAP_TURNS / 4 * 3 || h[2] > 1 << (SIDE_BITS - 1))
    }
    /// What became of the last ticks of a trip's last round, to look into one that gets nowhere.
    pub fn last_ones(&self, slot: usize) -> String {
        let n = self.buf_of::<u32>(slot, 26, 96);
        let of = &self.buf_of::<u32>(slot, C_GAME_MISS, n[21] as usize)[..n[5] as usize];
        let misses = self.buf_of::<crate::lines::Miss>(slot, crate::lines::B_MISSES, n[21] as usize);
        // (what became of each, and why it was sent back)
        let mut why: std::collections::BTreeMap<(u16, i16), usize> = Default::default();
        for m in of {
            let m = &misses[*m as usize];
            *why.entry((m.what, if m.what == 3 { m.val } else { 0 })).or_default() += 1;
        }
        format!("misses {}, ones {}, new stands {}, pairs {}, bodies {}, lists needed {}, hard {}, mixed {}, wide {}; heads {:?}, became {why:x?}, caps {:?}", n[0], n[5], n[92], n[6], n[7], n[31], n[40], n[27], n[88], self.buf::<u32>(L_HEADS, 8), &n[21..27])
    }
    /// Forgets them (nothing may be on its way).
    pub fn forget_lists(&mut self) {
        self.buf::<u32>(L_HEADS, 8).fill(0);
        self.buf::<[u64; 4]>(L_SIDES, 1 << SIDE_BITS).fill([0; 4]);
        self.buf::<[u64; 4]>(L_STANDS, 1 << STAND_BITS).fill([0; 4]);
    }

    /// How much of the room for lists of turns is taken.
    pub fn sides_held(&self) -> usize {
        self.n_turns
    }
    /// Forgets them (nothing may be on its way).
    pub fn forget_sides(&mut self) {
        self.sides.clear();
        (self.n_bodies, self.n_turns) = (0, 0);
    }

    /// Seat `seat`'s turns, from those kept with the GPU or put there now. None: they do not fit.
    fn side_of(&mut self, w: u32, e: &Engine, s: &State, seat: usize, turns: &dyn Fn(&Engine, &State, usize, &mut Vec<RawTurn>)) -> Option<Side> {
        // (the key takes 48 bits)
        let k = (w as u64) << 48 | side_key(s, seat);
        if let Some(l) = self.sides.get(&k) {
            return *l;
        }
        let t0 = std::time::Instant::now();
        let mut list = std::mem::take(&mut self.list);
        turns(e, s, seat, &mut list);
        self.bodies.clear();
        self.turns.clear();
        let mut l = None;
        if self.split(e, &list).is_some() && !self.bodies.is_empty() {
            let (nb, nt) = (self.bodies.len(), self.turns.len());
            self.buf::<GBody>(L_BODIES, self.n_bodies + nb)[self.n_bodies..].copy_from_slice(&self.bodies);
            self.buf::<GTurn>(L_TURNS, self.n_turns + nt)[self.n_turns..].copy_from_slice(&self.turns);
            l = Some(Side { bodies: self.n_bodies as u32, nb: nb as u32, turns: self.n_turns as u32, nt: nt as u32 });
            self.n_bodies += nb;
            self.n_turns += nt;
        }
        self.list = list;
        self.sides.insert(k, l);
        self.trips.sides += 1;
        self.trips.sides_ms += t0.elapsed().as_secs_f64() * 1e3;
        l
    }

    /// A side's turns cut into bodies and shots; None when they do not fit.
    fn split(&mut self, e: &Engine, list: &[RawTurn]) -> Option<()> {
        // by move (none, 8 steps, 8 dashes) and with the repulsor or not: its body, 255 none
        let mut of = [[255u8; 2]; 17];
        for t in list {
            let go = match (t.mv, t.dash) {
                (_, DirIn::Dir(d)) => 9 + d as usize,
                (DirIn::Dir(d), _) => 1 + d as usize,
                (DirIn::None, DirIn::None) => 0,
                _ => return None,
            };
            let (burst, shot, aim) = match t.attack {
                AttackIn::None => (0, -1, [0; 2]),
                AttackIn::Named { attack, target } => match (&e.rules.attacks[attack as usize].kind, target) {
                    (AttackKind::Projectile { .. }, TargetIn::Tile(p)) => (0, attack as i16, [p[0] as i16, p[1] as i16]),
                    (AttackKind::Burst { .. }, _) => (1, -1, [0; 2]),
                    // frost thrown now hurts nobody this tick
                    (AttackKind::Area { .. }, _) => continue,
                    _ => return None,
                },
                _ => return None,
            };
            if of[go][burst] == 255 {
                // (the move alone comes before the same move with an attack on every list)
                if self.bodies.len() >= 64 || (burst == 1 && of[go][0] == 255) || shot >= 0 {
                    return None;
                }
                of[go][burst] = self.bodies.len() as u8;
                self.bodies.push(GBody { code: t.pack()?, bare: of[go][0] as u16, dash: (go > 8) as u16, any: 0, shots: 0 });
            }
            self.turns.push(GTurn { body: of[go][burst] as u16, shot, aim });
        }
        Some(())
    }
}
