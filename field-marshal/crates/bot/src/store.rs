//! The store of solved positions: a fingerprint of a position pointing to its answer.
//!
//! The fingerprint (`pattern`) keeps only what the pattern test showed an answer to depend
//! on, seen from the fighter that is to move:
//!   - where the other fighter stands relative to it,
//!   - walls, map edge, zone edge and pads within `NEAR` tiles of either fighter,
//!   - each fighter's hits left (not its exact hp), state and timers (a timer that cannot
//!     come ready within the solved ticks is one value),
//!   - shots in the air within `SHOT_NEAR` tiles of the fighter they can hit, and those flying
//!     at it (or able to bounce) from as far as they travel in the solved ticks on top of that;
//!     frost about to land near a fighter.
//! Where the fight is on the map, exact hp, and shots flying away are left out. The four
//! mirror images of a position (as it is, mirrored in x, in y, in both) share one fingerprint;
//! `pattern` also returns the mirror that was used, and the answer's turns are kept in that
//! mirrored frame (`pack` / `unpack`).
//!
//! On disk: `PATH` holds records sorted by fingerprint (found by bisection), `PATH.log` holds
//! new records in arrival order; `merge` folds the log into the sorted file. A record is
//! `RECORD` bytes: fingerprint, ticks solved, worth, and `MOVES` turns with their odds. Nearly
//! every answer is one turn; an answer of more than `MOVES` turns goes on in further records
//! under the fingerprint plus 1, plus 2, ... (up to `PARTS` records).

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use victris_engine::geom::{DIR_VEC, P, SUB};
use victris_engine::map::PadKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::zone_radius_at;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, ShoutIn, TargetIn};
use victris_engine::{Engine, State};

/// Tiles around each fighter whose walls, zone edge and pads are part of the fingerprint.
pub const NEAR: i32 = 3;
/// A shot in the air counts when it is this close to the fighter it can hit (see `print`).
pub const SHOT_NEAR: i32 = 4;
/// hp one shot takes: hp is kept as hits left.
pub const HIT: i32 = 12;
/// Turns in one record, and the most records one answer takes.
pub const MOVES: usize = 2;
pub const PARTS: usize = 8;
pub const RECORD: usize = 32;
const MAGIC: &[u8; 8] = b"VSTORE01";
/// Changes whenever `pattern` does, so an old file is never read with a new fingerprint.
pub const VERSION: u32 = 2;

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

/// The fingerprint of `s` for the fighter in seat `x` with `d` ticks solved, under one mirror.
fn print(e: &Engine, s: &State, x: usize, d: u32, t: Sym) -> u128 {
    let mut h = Hsh(0x452821E638D01377, 0xBE5466CF34E90C6C);
    let di = d as i32;
    let o = s.fighters[x].pos;
    let c = e.map.center;
    h.add(VERSION as i64);
    h.add(d as i64);
    // the game's last tick, when it falls inside the solved ticks
    h.add((e.rules.max_ticks - s.tick).clamp(0, di + 1) as i64);
    let later = zone_radius_at(&e.rules, &e.map, s.tick + di);
    let mut edge = false;
    for i in [x, 1 - x] {
        let f = &s.fighters[i];
        let rel = t.v(sub(f.pos, o));
        let until = |v: i32| (v - s.tick).clamp(-1, di + 1);
        let power = if f.power_until == NO_BUFF { -2 } else { until(f.power_until) };
        let hits = (f.hp.max(0) + HIT - 1) / HIT;
        for v in [rel[0], rel[1], hits, f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32, f.alive as i32, power] {
            h.add(v as i64);
        }
        let cd = |v: i32| v.clamp(0, di) as i64;
        h.add(cd(f.cd_move));
        h.add(cd(f.cd_dash));
        h.add(cd(f.cd_shout));
        for v in f.cd_attack.iter() {
            h.add(cd(*v));
        }
        // the tiles around it: wall or off the map, outside the zone now, outside it by the
        // end of the solved ticks, or free
        for dy in -NEAR..=NEAR {
            for dx in -NEAR..=NEAR {
                let q = t.v([dx, dy]);
                let p = [f.pos[0] + q[0], f.pos[1] + q[1]];
                let far = cheb(p, c);
                let code = if e.map.is_wall(p) {
                    1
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
    // when the zone's edge is near: ticks until it next moves
    let moves_in = if edge { (1..=di).find(|k| zone_radius_at(&e.rules, &e.map, s.tick + k) != s.zone_radius).unwrap_or(di + 1) } else { -1 };
    h.add(moves_in as i64);
    // pads near either fighter
    let mut pads: Vec<[i32; 5]> = Vec::new();
    for (i, p) in e.map.pads.iter().enumerate() {
        if cheb(p.pos, s.fighters[0].pos).min(cheb(p.pos, s.fighters[1].pos)) > NEAR {
            continue;
        }
        let rel = t.v(sub(p.pos, o));
        let st = s.pads[i];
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
    // shots coming at a fighter from close by
    let mut shots: Vec<[i32; 13]> = Vec::new();
    for p in s.projectiles() {
        let victim = s.fighters[1 - p.owner as usize].pos;
        let (dir, to) = (sub(p.target, p.origin), sub(victim, p.pos));
        let toward = dir[0] * to[0] + dir[1] * to[1] > 0;
        // A shot within `SHOT_NEAR` counts whichever way it flies (a dash or a push can carry
        // the fighter into it); one flying at the fighter, or with a bounce left, counts from as
        // far as it can travel in the solved ticks on top of that.
        let near = cheb(p.pos, victim);
        let reach = SHOT_NEAR + p.speed.max(1) * di;
        if near > reach || (near > SHOT_NEAR && !(toward || p.bounces_left > 0)) {
            continue;
        }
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
    // frost about to land near a fighter
    let mut areas: Vec<[i32; 8]> = Vec::new();
    for a in s.areas() {
        if cheb(a.pos, s.fighters[0].pos).min(cheb(a.pos, s.fighters[1].pos)) > a.radius + NEAR {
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
    let mut best = (u128::MAX, SYMS[0]);
    for t in SYMS {
        let k = print(e, s, x, d, t);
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
        let w = (self.worth * 100.0).round().clamp(-32000.0, 32000.0) as i16;
        let mut all = Vec::with_capacity(parts);
        for j in 0..parts {
            let k = key.wrapping_add(j as u128);
            let mut out = [0u8; RECORD];
            let here = &self.moves[(j * MOVES).min(self.moves.len())..((j + 1) * MOVES).min(self.moves.len())];
            out[..16].copy_from_slice(&k.to_be_bytes());
            out[16] = self.depth;
            out[17] = here.len() as u8 | if j + 1 < parts { 0x80 } else { 0 } | if self.cut { 0x40 } else { 0 };
            out[18..20].copy_from_slice(&w.to_le_bytes());
            for (i, (t, p)) in here.iter().enumerate() {
                let at = 20 + i * 6;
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
            let at = 20 + i * 6;
            moves.push((u32::from_le_bytes(rec[at..at + 4].try_into().unwrap()), u16::from_le_bytes(rec[at + 4..at + 6].try_into().unwrap()) as f32 / 65535.0));
        }
        (Answer { depth: rec[16], worth: i16::from_le_bytes(rec[18..20].try_into().unwrap()) as f32 / 100.0, moves, cut: rec[17] & 0x40 != 0 }, rec[17] & 0x80 != 0)
    }
}

fn header() -> [u8; 16] {
    let mut h = [0u8; 16];
    h[..8].copy_from_slice(MAGIC);
    h[8..12].copy_from_slice(&(RECORD as u32).to_le_bytes());
    h[12..16].copy_from_slice(&VERSION.to_le_bytes());
    h
}

fn load(path: &Path) -> io::Result<Vec<u8>> {
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut all = Vec::new();
    f.read_to_end(&mut all)?;
    if all.len() < 16 || all[..16] != header() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a store of this version", path.display())));
    }
    all.drain(..16);
    // a record cut short by a crash is dropped
    all.truncate(all.len() / RECORD * RECORD);
    Ok(all)
}

pub struct Store {
    path: PathBuf,
    /// the sorted file's records
    main: Vec<u8>,
    /// records added since the last merge
    new: HashMap<u128, [u8; RECORD]>,
    log: Option<File>,
}

impl Store {
    fn log_path(path: &Path) -> PathBuf {
        let mut p = path.as_os_str().to_owned();
        p.push(".log");
        PathBuf::from(p)
    }

    /// Opens the store at `path` (made on the first `put` when there is none yet).
    pub fn open(path: &Path) -> io::Result<Store> {
        let main = load(path)?;
        let mut new = HashMap::new();
        for rec in load(&Store::log_path(path))?.chunks_exact(RECORD) {
            let key = u128::from_be_bytes(rec[..16].try_into().unwrap());
            new.entry(key).or_insert_with(|| rec.try_into().unwrap());
        }
        Ok(Store { path: path.to_path_buf(), main, new, log: None })
    }

    /// Records held (an answer of more than `MOVES` turns is several).
    pub fn len(&self) -> usize {
        self.main.len() / RECORD + self.new.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn find(&self, key: u128) -> Option<&[u8]> {
        if let Some(r) = self.new.get(&key) {
            return Some(&r[..]);
        }
        let want = key.to_be_bytes();
        let (mut lo, mut hi) = (0usize, self.main.len() / RECORD);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let at = &self.main[mid * RECORD..mid * RECORD + 16];
            match at.cmp(&want[..]) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(&self.main[mid * RECORD..(mid + 1) * RECORD]),
            }
        }
        None
    }

    pub fn get(&self, key: u128) -> Option<Answer> {
        let (mut a, mut more) = Answer::read(self.find(key)?);
        let mut j = 1u128;
        while more {
            match self.find(key.wrapping_add(j)) {
                Some(r) => {
                    let (next, m) = Answer::read(r);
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

    /// Adds an answer unless the fingerprint already has one. `true` when it was added.
    pub fn put(&mut self, key: u128, a: &Answer) -> io::Result<bool> {
        if self.find(key).is_some() {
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
            self.log.as_mut().unwrap().write_all(&rec)?;
            self.new.insert(k, rec);
        }
        Ok(true)
    }

    /// Folds the new records into the sorted file (written beside it, then moved into place)
    /// and empties the log.
    pub fn merge(&mut self) -> io::Result<()> {
        if self.new.is_empty() && self.path.exists() {
            return Ok(());
        }
        let mut add: Vec<&[u8; RECORD]> = self.new.values().collect();
        add.sort_unstable_by(|a, b| a[..16].cmp(&b[..16]));
        let mut out = Vec::with_capacity(self.main.len() + add.len() * RECORD);
        let (mut i, n) = (0usize, self.main.len() / RECORD);
        for r in add {
            while i < n && self.main[i * RECORD..i * RECORD + 16] < r[..16] {
                out.extend_from_slice(&self.main[i * RECORD..(i + 1) * RECORD]);
                i += 1;
            }
            out.extend_from_slice(&r[..]);
        }
        out.extend_from_slice(&self.main[i * RECORD..]);
        let mut tmp = self.path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        {
            let mut f = File::create(&tmp)?;
            f.write_all(&header())?;
            f.write_all(&out)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)?;
        self.log = None;
        let lp = Store::log_path(&self.path);
        if lp.exists() {
            std::fs::remove_file(&lp)?;
        }
        self.main = out;
        self.new.clear();
        Ok(())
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
}
