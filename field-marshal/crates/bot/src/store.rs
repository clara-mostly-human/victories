//! The store of solved positions: a fingerprint of a position pointing to its answer.
//!
//! The fingerprint (`pattern`) keeps what an answer for the solved ticks can depend on, seen
//! from the fighter that is to move:
//!   - where the other fighter stands relative to it,
//!   - each fighter's state and timers (a timer that cannot come ready within the solved ticks
//!     is one value), and its hp only when it can matter in them (`onetick::hp_matters`: it can
//!     die, and a kill counts the hp that was left, or be healed to the full),
//!   - walls, map edge and zone edge around each fighter as far as it can be moved in the
//!     solved ticks (`reach`: its steps, a dash and a push when their timers allow), and a
//!     tick's worth farther when a shot can be in the air,
//!   - pads a fighter can get onto in that time, shots that can meet a fighter in that time
//!     (with the walls near them), frost a fighter can be in.
//! Where the fight is on the map, hp that cannot matter, and whatever is out of reach are left out. The four
//! mirror images of a position (as it is, mirrored in x, in y, in both) share one fingerprint;
//! `pattern` also returns the mirror that was used, and the answer's turns are kept in that
//! mirrored frame (`pack` / `unpack`).
//!
//! On disk: records sorted by fingerprint in a few files (`PATH`, `PATH.r1`, ...), read a
//! block at a time, never loaded whole; `PATH.log` holds new records in arrival order until
//! `flush` writes them as a sorted file of their own. A record is
//! `RECORD` bytes: fingerprint, ticks solved, worth (f32, so that worths read back can be
//! built on without rounding), and `MOVES` turns with their odds. Nearly
//! every answer is one turn; an answer of more than `MOVES` turns goes on in further records
//! under the fingerprint plus 1, plus 2, ... (up to `PARTS` records).

use crate::onetick::hp_matters;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use victris_engine::geom::{DIR_VEC, P, SUB};
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::zone_radius_at;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, ShoutIn, TargetIn};
use victris_engine::{Engine, State};

/// hp one shot takes: with a fixed `near` (counting only) hp is kept as hits left.
pub const HIT: i32 = 12;
/// Turns in one record, and the most records one answer takes.
pub const MOVES: usize = 2;
pub const PARTS: usize = 8;
pub const RECORD: usize = 36;
const MAGIC: &[u8; 8] = b"VSTORE01";
/// Changes whenever `pattern` does, so an old file is never read with a new fingerprint.
pub const VERSION: u32 = 6;

/// A mirror of the map about a fighter: the signs of x and y.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sym(pub i32, pub i32);
pub const SYMS: [Sym; 4] = [Sym(1, 1), Sym(-1, 1), Sym(1, -1), Sym(-1, -1)];

impl Sym {
    #[inline]
    pub fn v(&self, p: P) -> P {
        [self.0 * p[0], self.1 * p[1]]
    }
    pub fn dir(&self, d: u8) -> u8 {
        let w = self.v(DIR_VEC[d as usize]);
        DIR_VEC.iter().position(|q| *q == w).unwrap_or(d as usize) as u8
    }
}

struct Hsh(u64, u64);
impl Hsh {
    #[inline]
    fn add(&mut self, x: i64) {
        let x = x as u64;
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
    fn out(&self) -> u128 {
        ((self.0 as u128) << 64) | self.1 as u128
    }
}

fn cheb(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

/// How many times something on a timer can be used in `d` ticks: `cd` ticks until it is ready,
/// then once every `every`.
fn uses(cd: i32, every: i32, d: i32) -> i32 {
    if cd > d - 1 {
        0
    } else {
        1 + (d - 1 - cd) / every.max(1)
    }
}

/// The most tiles fighter `i` can be moved in `d` ticks: its steps, its dash when one comes
/// ready, and a push when the other's repulsor comes ready. Nothing farther from it than this
/// can be stood on, run into or picked up within the solved ticks.
pub fn reach(e: &Engine, s: &State, i: usize, d: i32) -> i32 {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    if !f.alive {
        return 0;
    }
    let mut r = uses(f.cd_move, e.rules.move_cooldown, d) + uses(f.cd_dash, e.rules.dash_cooldown, d) * e.rules.dash_distance;
    if o.alive {
        for (k, a) in e.rules.attacks.iter().enumerate() {
            if let AttackKind::Burst { push } = a.kind {
                r += uses(o.cd_attack[k], a.cooldown, d) * push;
            }
        }
    }
    r
}

/// Parts of the fingerprint that `pattern_without` can leave out, to count how many positions
/// each one keeps apart. Nothing that is stored is ever keyed with a part left out.
pub mod part {
    /// the tiles around each fighter (walls, map edge, zone edge)
    pub const TILES: u32 = 1;
    /// only the extra tiles looked at because a shot can be in the air
    pub const WIDE: u32 = 2;
    /// the zone: its edge among the tiles and the ticks until it moves
    pub const ZONE: u32 = 4;
    pub const PADS: u32 = 8;
    pub const SHOTS: u32 = 16;
    pub const FROST: u32 = 32;
    /// every cooldown
    pub const TIMERS: u32 = 64;
    /// hp, where it can matter
    pub const HITS: u32 = 128;
    pub const POWER: u32 = 256;
    /// the game's last tick
    pub const CLOCK: u32 = 512;
    /// stunned / dashing and until when, ticks outside the zone, invulnerable
    pub const STATE: u32 = 1024;
    pub const NAMES: [(&str, u32); 11] = [("tiles", TILES), ("wide", WIDE), ("zone", ZONE), ("pads", PADS), ("shots", SHOTS), ("frost", FROST), ("timers", TIMERS), ("hits", HITS), ("power", POWER), ("clock", CLOCK), ("state", STATE)];
}

/// The fingerprint of `s` for the fighter in seat `x` with `d` ticks solved, under one mirror.
/// `leave` (bits of `part`) and `near` (0 or more: look this many tiles around each fighter
/// instead of as far as it can be moved) are for counting only; the store uses 0 and -1.
fn print(e: &Engine, s: &State, x: usize, d: u32, t: Sym, leave: u32, near: i32) -> u128 {
    let has = |p: u32| leave & p == 0;
    let mut h = Hsh(0x452821E638D01377, 0xBE5466CF34E90C6C);
    let di = d as i32;
    let o = s.fighters[x].pos;
    let c = e.map.center;
    h.add(VERSION as i64);
    h.add(d as i64);
    // the game's last tick, when it falls inside the solved ticks
    if has(part::CLOCK) {
        h.add((e.rules.max_ticks - s.tick).clamp(0, di + 1) as i64);
    }
    let later = zone_radius_at(&e.rules, &e.map, s.tick + di);
    let mut edge = false;
    // how far each fighter can be moved in the solved ticks
    let far_as = if near >= 0 { [near, near] } else { [reach(e, s, 0, di), reach(e, s, 1, di)] };
    // a shot can be in the air during them: one flies now, or a gun comes ready. A wall can
    // then matter from `di` tiles farther off (a shot covers twice that, there and back).
    let guns = s.n_projectiles > 0
        || (0..2).any(|i| s.fighters[i].alive && e.rules.attacks.iter().enumerate().any(|(k, a)| matches!(a.kind, AttackKind::Projectile { .. }) && s.fighters[i].cd_attack[k] < di));
    for i in [x, 1 - x] {
        let f = &s.fighters[i];
        let rel = t.v(sub(f.pos, o));
        let until = |v: i32| (v - s.tick).clamp(-1, di + 1);
        let power = if f.power_until == NO_BUFF { -2 } else { until(f.power_until) };
        // exact hp only where it can matter: a kill counts the hp that was left
        let hits = if near >= 0 { (f.hp.max(0) + HIT - 1) / HIT } else if hp_matters(e, s, i, di, far_as) { f.hp } else { -1 };
        if leave == 0 {
            for v in [rel[0], rel[1], hits, f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32, f.alive as i32, power] {
                h.add(v as i64);
            }
        } else {
            for v in [rel[0], rel[1], f.alive as i32] {
                h.add(v as i64);
            }
            if has(part::HITS) {
                h.add(hits as i64);
            }
            if has(part::STATE) {
                for v in [f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32] {
                    h.add(v as i64);
                }
            }
            if has(part::POWER) {
                h.add(power as i64);
            }
        }
        let cd = |v: i32| v.clamp(0, di) as i64;
        if has(part::TIMERS) {
            h.add(cd(f.cd_move));
            h.add(cd(f.cd_dash));
            h.add(cd(f.cd_shout));
            for v in f.cd_attack.iter() {
                h.add(cd(*v));
            }
        }
        if !has(part::TILES) {
            continue;
        }
        // the tiles around it, as far as it can be moved (and a shot matter): wall or off the
        // map, outside the zone now, outside it by the end of the solved ticks, or free
        let around = (far_as[i] + if guns && near < 0 && has(part::WIDE) { di } else { 0 }).min(e.map.w.max(e.map.h));
        h.add(around as i64);
        for dy in -around..=around {
            for dx in -around..=around {
                let q = t.v([dx, dy]);
                let p = [f.pos[0] + q[0], f.pos[1] + q[1]];
                let far = cheb(p, c);
                let code = if e.map.is_wall(p) {
                    1
                } else if !has(part::ZONE) {
                    0
                } else if far > s.zone_radius {
                    edge = true;
                    2
                } else if far > later {
                    edge = true;
                    3
                } else {
                    0
                };
                h.add(code);
            }
        }
    }
    // when the zone's edge is near: ticks until it next moves (0: at the end of this very
    // tick, so whoever is outside the new edge is hurt from the next tick on)
    let moves_in = if edge { (0..=di).find(|k| zone_radius_at(&e.rules, &e.map, s.tick + k) != s.zone_radius).unwrap_or(di + 1) } else { -1 };
    h.add(moves_in as i64);
    // pads a fighter can get onto in the solved ticks, if they are stocked by then
    let mut pads: Vec<[i32; 5]> = Vec::new();
    for (i, p) in e.map.pads.iter().enumerate() {
        let st = s.pads[i];
        if !has(part::PADS) {
            break;
        }
        if (0..2).all(|k| cheb(p.pos, s.fighters[k].pos) > far_as[k]) || (!st.available && st.respawn_tick - s.tick > di) {
            continue;
        }
        let rel = t.v(sub(p.pos, o));
        let wait = if st.available { 0 } else { (st.respawn_tick - s.tick).clamp(-1, di + 2) };
        pads.push([rel[0], rel[1], matches!(p.kind, PadKind::Power) as i32, st.available as i32, wait]);
    }
    pads.sort_unstable();
    h.add(pads.len() as i64);
    for p in &pads {
        for v in p {
            h.add(*v as i64);
        }
    }
    // shots that can meet a fighter in the solved ticks: no farther from it than the shot
    // flies and the fighter can be moved in that time, whichever way the shot points (a dash or
    // a push can carry the fighter into it)
    let mut shots: Vec<[i32; 13]> = Vec::new();
    let mut walls_by_shot: Vec<(P, Vec<i64>)> = Vec::new();
    for p in s.projectiles() {
        if !has(part::SHOTS) {
            break;
        }
        let v = 1 - p.owner as usize;
        let victim = s.fighters[v].pos;
        if cheb(p.pos, victim) > p.speed.max(1) * di + far_as[v] + 1 {
            continue;
        }
        // the walls it can meet on the first half of its way (those on the second half are
        // within `di` of the fighter it reaches, and in the tiles around that fighter)
        let mut near_walls = Vec::new();
        for dy in -di..=di {
            for dx in -di..=di {
                let q = t.v([dx, dy]);
                near_walls.push(e.map.is_wall([p.pos[0] + q[0], p.pos[1] + q[1]]) as i64);
            }
        }
        walls_by_shot.push((t.v(sub(p.pos, o)), near_walls));
        let (a, b) = (t.v(sub(p.origin, o)), t.v(sub(p.target, o)));
        let k = SUB as i32;
        let ex = t.v([p.exact_pos[0] - o[0] * k, p.exact_pos[1] - o[1] * k]);
        shots.push([(p.owner as usize == x) as i32, p.attack as i32, a[0], a[1], b[0], b[1], ex[0], ex[1], p.traveled, p.max_travel, p.speed, p.damage, p.bounces_left]);
    }
    shots.sort_unstable();
    h.add(shots.len() as i64);
    for p in &shots {
        for v in p {
            h.add(*v as i64);
        }
    }
    walls_by_shot.sort_unstable();
    for (at, walls) in &walls_by_shot {
        h.add(at[0] as i64);
        h.add(at[1] as i64);
        for w in walls {
            h.add(*w);
        }
    }
    // frost a fighter can be in when it lands or while it slows
    let mut areas: Vec<[i32; 8]> = Vec::new();
    for a in s.areas() {
        if !has(part::FROST) {
            break;
        }
        if (0..2).all(|k| cheb(a.pos, s.fighters[k].pos) > a.radius + far_as[k]) {
            continue;
        }
        let rel = t.v(sub(a.pos, o));
        areas.push([(a.owner as usize == x) as i32, a.attack as i32, rel[0], rel[1], (a.explodes_tick - s.tick).clamp(-1, di + 1), a.radius, a.damage, a.slow]);
    }
    areas.sort_unstable();
    h.add(areas.len() as i64);
    for a in &areas {
        for v in a {
            h.add(*v as i64);
        }
    }
    h.out()
}

/// The fingerprint of `s` for the fighter in seat `x` with `d` ticks solved: the least of its
/// four mirror images, and the mirror that gives it.
pub fn pattern(e: &Engine, s: &State, x: usize, d: u32) -> (u128, Sym) {
    pattern_without(e, s, x, d, 0, -1)
}

/// `pattern` with parts of the fingerprint left out (bits of `part`), and, with `near` 0 or
/// more, looking that many tiles around each fighter. For counting, never for the store.
pub fn pattern_without(e: &Engine, s: &State, x: usize, d: u32, leave: u32, near: i32) -> (u128, Sym) {
    let mut best = (u128::MAX, SYMS[0]);
    for t in SYMS {
        let k = print(e, s, x, d, t, leave, near);
        if k < best.0 {
            best = (k, t);
        }
    }
    best
}

/// A turn of the fighter standing at `o`, in the mirrored frame, in 28 bits. `None` for a
/// turn a search never builds (malformed, or with a shout).
pub fn pack(t: &RawTurn, o: P, sym: Sym) -> Option<u32> {
    let dir = |d: DirIn| match d {
        DirIn::None => Some(8u32),
        DirIn::Dir(i) => Some(sym.dir(i) as u32),
        DirIn::Bad => None,
    };
    if t.shout != ShoutIn::None {
        return None;
    }
    let (a, flag, dx, dy) = match t.attack {
        AttackIn::None => (0u32, 0u32, 0i32, 0i32),
        AttackIn::Named { attack, target: TargetIn::Missing } => (attack as u32 + 1, 0, 0, 0),
        AttackIn::Named { attack, target: TargetIn::Tile(p) } => {
            let r = sym.v(sub(p, o));
            (attack as u32 + 1, 1, r[0], r[1])
        }
        _ => return None,
    };
    if a > 7 || dx.abs() > 127 || dy.abs() > 127 {
        return None;
    }
    Some(dir(t.mv)? | dir(t.dash)? << 4 | a << 8 | flag << 11 | ((dx as i8 as u8) as u32) << 12 | ((dy as i8 as u8) as u32) << 20)
}

/// The turn `pack` made, for the fighter standing at `o` under the mirror `sym`.
pub fn unpack(w: u32, o: P, sym: Sym) -> RawTurn {
    let dir = |v: u32| if v >= 8 { DirIn::None } else { DirIn::Dir(sym.dir(v as u8)) };
    let a = (w >> 8) & 7;
    let attack = if a == 0 {
        AttackIn::None
    } else if (w >> 11) & 1 == 0 {
        AttackIn::Named { attack: (a - 1) as u8, target: TargetIn::Missing }
    } else {
        let r = sym.v([((w >> 12) & 0xFF) as u8 as i8 as i32, ((w >> 20) & 0xFF) as u8 as i8 as i32]);
        AttackIn::Named { attack: (a - 1) as u8, target: TargetIn::Tile([o[0] + r[0], o[1] + r[1]]) }
    };
    RawTurn { mv: dir(w & 15), dash: dir((w >> 4) & 15), attack, shout: ShoutIn::None }
}

/// What the store holds for a position: the ticks it was solved for, what the position is
/// worth over them (hp lead gained), and the turns to play with their odds.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub depth: u8,
    pub worth: f32,
    /// packed turns (mirrored frame) and their odds, largest first
    pub moves: Vec<(u32, f32)>,
    /// the solved mix had more turns than an answer holds; the smallest were dropped
    pub cut: bool,
}

impl Answer {
    /// From a solved mix of turns for the fighter standing at `o`.
    pub fn of(depth: u32, worth: f64, mix: &[(RawTurn, f32)], o: P, sym: Sym) -> Option<Answer> {
        let mut moves: Vec<(u32, f32)> = Vec::new();
        for (t, p) in mix {
            moves.push((pack(t, o, sym)?, *p));
        }
        if moves.is_empty() {
            return None;
        }
        moves.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let cut = moves.len() > MOVES * PARTS;
        moves.truncate(MOVES * PARTS);
        let total: f32 = moves.iter().map(|m| m.1).sum();
        for m in moves.iter_mut() {
            m.1 /= total;
        }
        Some(Answer { depth: depth.min(255) as u8, worth: worth as f32, moves, cut })
    }

    /// The turns to play at this position (fighter at `o`, mirror from `pattern`).
    pub fn mix(&self, o: P, sym: Sym) -> Vec<(RawTurn, f32)> {
        self.moves.iter().map(|m| (unpack(m.0, o, sym), m.1)).collect()
    }

    /// The answer's records: the first under `key`, the rest under the keys after it.
    fn records(&self, key: u128) -> Vec<(u128, [u8; RECORD])> {
        let parts = self.moves.len().div_ceil(MOVES).clamp(1, PARTS);
        let mut all = Vec::with_capacity(parts);
        for j in 0..parts {
            let k = key.wrapping_add(j as u128);
            let mut out = [0u8; RECORD];
            let here = &self.moves[(j * MOVES).min(self.moves.len())..((j + 1) * MOVES).min(self.moves.len())];
            out[..16].copy_from_slice(&k.to_be_bytes());
            out[16] = self.depth;
            out[17] = here.len() as u8 | if j + 1 < parts { 0x80 } else { 0 } | if self.cut { 0x40 } else { 0 };
            out[20..24].copy_from_slice(&self.worth.to_le_bytes());
            for (i, (t, p)) in here.iter().enumerate() {
                let at = 24 + i * 6;
                out[at..at + 4].copy_from_slice(&t.to_le_bytes());
                out[at + 4..at + 6].copy_from_slice(&((p.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
            }
            all.push((k, out));
        }
        all
    }

    /// One record's part of an answer, and whether more records follow.
    fn read(rec: &[u8]) -> (Answer, bool) {
        let n = (rec[17] & 0x3F) as usize;
        let mut moves = Vec::with_capacity(n);
        for i in 0..n.min(MOVES) {
            let at = 24 + i * 6;
            moves.push((u32::from_le_bytes(rec[at..at + 4].try_into().unwrap()), u16::from_le_bytes(rec[at + 4..at + 6].try_into().unwrap()) as f32 / 65535.0));
        }
        (Answer { depth: rec[16], worth: f32::from_le_bytes(rec[20..24].try_into().unwrap()), moves, cut: rec[17] & 0x40 != 0 }, rec[17] & 0x80 != 0)
    }
}

fn header() -> [u8; 16] {
    let mut h = [0u8; 16];
    h[..8].copy_from_slice(MAGIC);
    h[8..12].copy_from_slice(&(RECORD as u32).to_le_bytes());
    h[12..16].copy_from_slice(&VERSION.to_le_bytes());
    h
}

fn bad(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a store of this version", path.display()))
}

/// The whole of a small file of records (the log), without its header.
fn load(path: &Path) -> io::Result<Vec<u8>> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut all = Vec::new();
    f.read_to_end(&mut all)?;
    if all.len() < 16 || all[..16] != header() {
        return Err(bad(path));
    }
    all.drain(..16);
    // a record cut short by a crash is dropped
    all.truncate(all.len() / RECORD * RECORD);
    Ok(all)
}

/// Records between two entries of the in-memory index: a lookup reads one such block.
const STRIDE: usize = 256;
/// A sorted file is merged with the one after it once it is no more than this many times its
/// size, so the files' sizes grow at least fourfold from the newest to the oldest: there are
/// few of them, and a record is rewritten only a few times however large the store grows.
const GROW: usize = 3;

fn top(key: &[u8]) -> u64 {
    u64::from_be_bytes(key[..8].try_into().unwrap())
}

/// One sorted file of records. It stays on disk; memory holds the first 8 bytes of every
/// `STRIDE`-th fingerprint, so a lookup reads one block.
struct Run {
    path: PathBuf,
    file: File,
    count: usize,
    index: Vec<u64>,
}

impl Run {
    fn attach(path: &Path) -> io::Result<Option<Run>> {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let len = file.metadata()?.len() as usize;
        let mut h = [0u8; 16];
        if len < 16 || file.read_at(&mut h, 0)? != 16 || h != header() {
            return Err(bad(path));
        }
        let count = (len - 16) / RECORD;
        let mut index = Vec::with_capacity(count / STRIDE + 1);
        let mut k = [0u8; 8];
        for i in (0..count).step_by(STRIDE) {
            file.read_exact_at(&mut k, (16 + i * RECORD) as u64)?;
            index.push(u64::from_be_bytes(k));
        }
        Ok(Some(Run { path: path.to_path_buf(), file, count, index }))
    }

    /// The record with this fingerprint in block `b`, and whether the block starts after it.
    fn in_block(&self, b: usize, want: &[u8; 16]) -> io::Result<(Option<[u8; RECORD]>, bool)> {
        let first = b * STRIDE;
        let n = STRIDE.min(self.count - first);
        let mut buf = [0u8; STRIDE * RECORD];
        self.file.read_exact_at(&mut buf[..n * RECORD], (16 + first * RECORD) as u64)?;
        let (mut lo, mut hi) = (0usize, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match buf[mid * RECORD..mid * RECORD + 16].cmp(&want[..]) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok((Some(buf[mid * RECORD..(mid + 1) * RECORD].try_into().unwrap()), false)),
            }
        }
        Ok((None, buf[..16] > want[..]))
    }

    fn find(&self, want: &[u8; 16]) -> Option<[u8; RECORD]> {
        if self.count == 0 {
            return None;
        }
        // the last block whose first fingerprint does not come after this one (by its first 8
        // bytes; where those tie, the block before is looked at too)
        let b = self.index.partition_point(|k| *k <= top(want)).saturating_sub(1);
        // a read that fails is a miss: the situation is then solved, never answered wrongly
        match self.in_block(b, want) {
            Ok((Some(r), _)) => Some(r),
            Ok((None, true)) if b > 0 => self.in_block(b - 1, want).ok().and_then(|r| r.0),
            _ => None,
        }
    }

    /// Its records in order, read from the start.
    fn records(&self) -> io::Result<Feed> {
        let mut f = File::open(&self.path)?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h)?;
        Ok(Feed { from: io::BufReader::with_capacity(1 << 20, f), left: self.count })
    }
}

struct Feed {
    from: io::BufReader<File>,
    left: usize,
}

impl Feed {
    fn next(&mut self) -> io::Result<Option<[u8; RECORD]>> {
        if self.left == 0 {
            return Ok(None);
        }
        let mut rec = [0u8; RECORD];
        self.from.read_exact(&mut rec)?;
        self.left -= 1;
        Ok(Some(rec))
    }
}

/// Writes the records of `runs` and `add` (sorted), in order, as one sorted file at `to`
/// (written beside it, then moved into place). A fingerprint held twice is written once.
fn write_sorted(runs: &[&Run], add: &[&[u8; RECORD]], to: &Path) -> io::Result<()> {
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut out = io::BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    out.write_all(&header())?;
    let mut feeds = Vec::new();
    let mut heads: Vec<Option<[u8; RECORD]>> = Vec::new();
    for r in runs {
        let mut f = r.records()?;
        heads.push(f.next()?);
        feeds.push(f);
    }
    let mut at = 0usize;
    let mut last: Option<[u8; 16]> = None;
    loop {
        // the least fingerprint among the files' next records and the next new record
        let mut best: Option<(usize, [u8; 16])> = None;
        for (i, h) in heads.iter().enumerate() {
            if let Some(h) = h {
                let k: [u8; 16] = h[..16].try_into().unwrap();
                if best.map(|b| k < b.1).unwrap_or(true) {
                    best = Some((i, k));
                }
            }
        }
        if let Some(r) = add.get(at) {
            let k: [u8; 16] = r[..16].try_into().unwrap();
            if best.map(|b| k < b.1).unwrap_or(true) {
                best = Some((usize::MAX, k));
            }
        }
        let Some((i, k)) = best else { break };
        let rec = if i == usize::MAX {
            at += 1;
            *add[at - 1]
        } else {
            let rec = heads[i].take().unwrap();
            heads[i] = feeds[i].next()?;
            rec
        };
        if last != Some(k) {
            out.write_all(&rec)?;
            last = Some(k);
        }
    }
    let f = out.into_inner().map_err(|e| e.into_error())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, to)
}

/// The store. Its records are in a few sorted files that stay on disk (PATH, then PATH.r1,
/// PATH.r2 ..., each newer and smaller than the one before), so it can be far larger than
/// memory. New records wait in memory and in the log (PATH.log) until `flush` writes them as
/// a sorted file of their own, which `put` does by itself once `merge_at` of them have
/// gathered; a file that has grown close to the size of the one before it is merged with it.
pub struct Store {
    path: PathBuf,
    /// oldest first
    runs: Vec<Run>,
    /// the number of the next sorted file
    seq: u64,
    /// records added since the last flush
    new: HashMap<u128, [u8; RECORD]>,
    log: Option<File>,
    /// records for the log not written to it yet (see `gather`)
    held: Vec<u8>,
    /// `add` leaves the log to `log_out`, so that many records go into it in one write
    pub gather: bool,
    /// `put` flushes once this many new records wait (0: only when `flush` or `merge` is called)
    pub merge_at: usize,
    /// `put` adds nothing once the store holds this many records (0: no limit)
    pub cap: usize,
}

impl Store {
    fn beside(path: &Path, tail: &str) -> PathBuf {
        let mut p = path.as_os_str().to_owned();
        p.push(tail);
        PathBuf::from(p)
    }

    fn log_path(path: &Path) -> PathBuf {
        Store::beside(path, ".log")
    }

    /// Opens the store at `path` (made on the first `put` when there is none yet).
    pub fn open(path: &Path) -> io::Result<Store> {
        let mut runs: Vec<Run> = Run::attach(path)?.into_iter().collect();
        // the newer sorted files, by their numbers
        let mut later: Vec<u64> = Vec::new();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if let Some(num) = n.strip_prefix(&format!("{name}.r")).and_then(|t| t.parse::<u64>().ok()) {
                    later.push(num);
                }
            }
        }
        later.sort_unstable();
        for n in &later {
            runs.extend(Run::attach(&Store::beside(path, &format!(".r{n}")))?);
        }
        let mut new = HashMap::new();
        for rec in load(&Store::log_path(path))?.chunks_exact(RECORD) {
            let key = u128::from_be_bytes(rec[..16].try_into().unwrap());
            new.entry(key).or_insert_with(|| rec.try_into().unwrap());
        }
        Ok(Store { path: path.to_path_buf(), runs, seq: later.last().map(|n| n + 1).unwrap_or(1), new, log: None, held: Vec::new(), gather: false, merge_at: 0, cap: 0 })
    }

    /// Records held (an answer of more than `MOVES` turns is several).
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| r.count).sum::<usize>() + self.new.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Records waiting in memory for the next flush.
    pub fn waiting(&self) -> usize {
        self.new.len()
    }

    /// Sorted files on disk.
    pub fn files(&self) -> usize {
        self.runs.len()
    }

    /// The store has reached its limit.
    pub fn full(&self) -> bool {
        self.cap > 0 && self.len() >= self.cap
    }

    fn find(&self, key: u128) -> Option<[u8; RECORD]> {
        if let Some(r) = self.new.get(&key) {
            return Some(*r);
        }
        let want = key.to_be_bytes();
        self.runs.iter().rev().find_map(|r| r.find(&want))
    }

    /// Whether this fingerprint has an answer.
    pub fn has(&self, key: u128) -> bool {
        self.find(key).is_some()
    }

    pub fn get(&self, key: u128) -> Option<Answer> {
        let (mut a, mut more) = Answer::read(&self.find(key)?);
        let mut j = 1u128;
        while more {
            match self.find(key.wrapping_add(j)) {
                Some(r) => {
                    let (next, m) = Answer::read(&r);
                    a.moves.extend(next.moves);
                    more = m;
                }
                None => {
                    a.cut = true;
                    more = false;
                }
            }
            j += 1;
        }
        Some(a)
    }

    /// Adds an answer unless the fingerprint already has one (or the store is at its limit).
    /// `true` when it was added.
    pub fn put(&mut self, key: u128, a: &Answer) -> io::Result<bool> {
        if self.find(key).is_some() {
            return Ok(false);
        }
        self.add(key, a)
    }

    /// `put` for a fingerprint the caller has just seen is not in the store (`has`): only the
    /// records waiting in memory are looked at again, not the files.
    pub fn add(&mut self, key: u128, a: &Answer) -> io::Result<bool> {
        if self.full() || self.new.contains_key(&key) {
            return Ok(false);
        }
        if self.log.is_none() {
            let lp = Store::log_path(&self.path);
            let fresh = !lp.exists();
            let mut f = OpenOptions::new().create(true).append(true).open(&lp)?;
            if fresh {
                f.write_all(&header())?;
            }
            self.log = Some(f);
        }
        for (k, rec) in a.records(key) {
            self.held.extend_from_slice(&rec);
            self.new.insert(k, rec);
        }
        if !self.gather {
            self.log_out()?;
        }
        if self.merge_at > 0 && self.new.len() >= self.merge_at {
            self.flush()?;
        }
        Ok(true)
    }

    /// Writes the records `add` has gathered to the log.
    pub fn log_out(&mut self) -> io::Result<()> {
        if let (false, Some(f)) = (self.held.is_empty(), self.log.as_mut()) {
            f.write_all(&self.held)?;
        }
        self.held.clear();
        Ok(())
    }

    fn forget_new(&mut self) -> io::Result<()> {
        self.held.clear();
        self.log = None;
        let lp = Store::log_path(&self.path);
        if lp.exists() {
            std::fs::remove_file(&lp)?;
        }
        self.new.clear();
        self.new.shrink_to_fit();
        Ok(())
    }

    /// Writes the new records as a sorted file of their own and empties the log, then merges
    /// files that have grown close in size. Memory used: the new records only.
    pub fn flush(&mut self) -> io::Result<()> {
        if !self.new.is_empty() {
            let mut add: Vec<&[u8; RECORD]> = self.new.values().collect();
            add.sort_unstable_by(|a, b| a[..16].cmp(&b[..16]));
            let to = Store::beside(&self.path, &format!(".r{}", self.seq));
            write_sorted(&[], &add, &to)?;
            self.seq += 1;
            self.runs.extend(Run::attach(&to)?);
            self.forget_new()?;
        }
        while self.runs.len() >= 2 && self.runs[self.runs.len() - 2].count <= GROW * self.runs[self.runs.len() - 1].count {
            let n = self.runs.len();
            let to = Store::beside(&self.path, &format!(".r{}", self.seq));
            write_sorted(&[&self.runs[n - 2], &self.runs[n - 1]], &[], &to)?;
            self.seq += 1;
            for old in self.runs.drain(n - 2..) {
                std::fs::remove_file(&old.path)?;
            }
            self.runs.extend(Run::attach(&to)?);
        }
        Ok(())
    }

    /// Everything into the one sorted file at PATH (needs as much free disk as the store's
    /// own size while it runs).
    pub fn merge(&mut self) -> io::Result<()> {
        if self.new.is_empty() && self.runs.len() == 1 && self.runs[0].path == self.path {
            return Ok(());
        }
        let mut add: Vec<&[u8; RECORD]> = self.new.values().collect();
        add.sort_unstable_by(|a, b| a[..16].cmp(&b[..16]));
        let whole = Store::beside(&self.path, ".whole");
        write_sorted(&self.runs.iter().collect::<Vec<_>>(), &add, &whole)?;
        for old in self.runs.drain(..) {
            std::fs::remove_file(&old.path)?;
        }
        std::fs::rename(&whole, &self.path)?;
        self.runs.extend(Run::attach(&self.path)?);
        self.forget_new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_survive_packing_under_every_mirror() {
        let o = [10, 7];
        for sym in SYMS {
            for d in 0..8u8 {
                for t in [RawTurn::step(d), RawTurn::dash(d), RawTurn::step(d).with_attack(0, [12, 3]), RawTurn::IDLE.with_burst(2), RawTurn::IDLE] {
                    let w = pack(&t, o, sym).unwrap();
                    assert_eq!(unpack(w, o, sym), t);
                }
            }
        }
    }

    #[test]
    fn a_mirrored_turn_is_the_mirror_of_the_turn() {
        // packed under one mirror and unpacked under none, a step east is a step west
        let w = pack(&RawTurn::step(2).with_attack(0, [13, 7]), [10, 7], Sym(-1, 1)).unwrap();
        assert_eq!(unpack(w, [10, 7], Sym(1, 1)), RawTurn::step(6).with_attack(0, [7, 7]));
    }

    #[test]
    fn records_come_back_after_a_merge() {
        let dir = std::env::temp_dir().join(format!("vstore-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("s.store");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(Store::log_path(&path));
        let ans = |i: u32| Answer { depth: 3, worth: (i % 100) as f32 - 5.5, moves: vec![(i, 0.75), (i + 1, 0.25)], cut: false };
        let key = |i: u32| (i as u128).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
        let mut s = Store::open(&path).unwrap();
        for i in 0..500 {
            assert!(s.put(key(i), &ans(i)).unwrap());
        }
        assert!(!s.put(key(7), &ans(9)).unwrap());
        drop(s);
        // from the log alone
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.len(), 500);
        s.merge().unwrap();
        for i in 500..600 {
            s.put(key(i), &ans(i)).unwrap();
        }
        drop(s);
        // from the sorted file and a new log
        let mut s = Store::open(&path).unwrap();
        assert_eq!(s.len(), 600);
        s.merge().unwrap();
        let s = Store::open(&path).unwrap();
        for i in 0..600 {
            let a = s.get(key(i)).unwrap();
            assert_eq!(a.depth, 3);
            assert!((a.worth - ((i % 100) as f32 - 5.5)).abs() < 0.006);
            assert_eq!(a.moves[0].0, i);
            assert!((a.moves[0].1 - 0.75).abs() < 1e-4);
        }
        assert!(s.get(key(601)).is_none());
        // an answer of five turns takes three records and comes back whole
        let mut s = s;
        let long = Answer { depth: 4, worth: 1.25, moves: vec![(11, 0.3), (12, 0.25), (13, 0.2), (14, 0.15), (15, 0.1)], cut: false };
        assert!(s.put(key(700), &long).unwrap());
        assert_eq!(s.len(), 603);
        s.merge().unwrap();
        let back = Store::open(&path).unwrap().get(key(700)).unwrap();
        assert_eq!(back.moves.iter().map(|m| m.0).collect::<Vec<_>>(), vec![11, 12, 13, 14, 15]);
        assert!((back.moves[4].1 - 0.1).abs() < 1e-4 && !back.cut);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_store_that_merges_by_itself_finds_everything() {
        let dir = std::env::temp_dir().join(format!("vstore-test2-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("m.store");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(Store::log_path(&path));
        let key = |i: u32| (i as u128 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
        let ans = |i: u32| Answer { depth: 2, worth: i as f32 * 0.25, moves: (0..1 + i % 5).map(|j| (i * 8 + j, 1.0 / (1 + i % 5) as f32)).collect(), cut: false };
        let mut s = Store::open(&path).unwrap();
        s.merge_at = 700;
        for i in 0..5000 {
            assert!(s.put(key(i), &ans(i)).unwrap());
        }
        assert!(s.waiting() < 700 + PARTS);
        // few files however many flushes there were
        assert!(s.files() >= 2 && s.files() <= 4, "{} files", s.files());
        drop(s);
        let mut s = Store::open(&path).unwrap();
        for i in 0..5000 {
            let a = s.get(key(i)).unwrap_or_else(|| panic!("record {i} lost"));
            let want = ans(i);
            assert_eq!((a.depth, a.worth, a.cut), (want.depth, want.worth, want.cut), "record {i}");
            assert_eq!(a.moves.iter().map(|m| m.0).collect::<Vec<_>>(), want.moves.iter().map(|m| m.0).collect::<Vec<_>>(), "record {i}");
            // odds are kept in 16 bits
            assert!(a.moves.iter().zip(&want.moves).all(|(x, y)| (x.1 - y.1).abs() < 1e-4), "record {i}");
            assert!(!s.put(key(i), &ans(i)).unwrap());
        }
        assert!(s.get(key(5000)).is_none());
        // at its limit nothing more goes in
        s.cap = s.len();
        assert!(s.full() && !s.put(key(6000), &ans(1)).unwrap());
        // and all of it in one file
        s.cap = 0;
        let n = s.len();
        s.merge().unwrap();
        assert_eq!((s.files(), s.len()), (1, n));
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!((s.files(), s.len()), (1, n));
        for i in (0..5000).step_by(7) {
            assert!(s.has(key(i)), "record {i} lost in the merge");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
