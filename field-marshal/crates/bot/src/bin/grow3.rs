//! grow3: what a position is worth over the next ticks when NEITHER fighter knows the other's
//! turn (each situation is a game between the two turn lists, solved with its true odds), the
//! horizon grown one tick at a time.
//!
//!   grow3 --list FILES.txt --ticks TICKS.txt --vs NAME --out OUT.jsonl [--max 15] [--budget 100]
//!         [--mode drop|full] [--merge 1] [--waste 1] [--check D] [--threads T] [--maxdist 99]
//!
//! Worth = the change in hp lead over the window, nothing after.
//! --mode full: every pair of turns at every situation.
//! --mode drop: moves that are certain never to be chosen are left out, three ways:
//!   1. --merge: two turns of one fighter that lead to the same situation against every turn
//!      of the other are one turn;
//!   2. --waste: a turn that leads to the same situations as another, only with its own timers
//!      no shorter, is left out (more of your own moves ready is never worse for you);
//!   3. a situation is first solved with the turns each side used one tick shallower; then every
//!      turn left out is tested against the answer, the best one that does better is put back
//!      and it is solved again, until none does better. The answer is then that of every pair.
//! A situation reached twice is looked up, not solved again: the same one in a solve's own
//! table, and one that `marshal::window` says must be worth the same in tables all threads share.
//! A pair of turns is played only when its cell of the game is asked for (`lean`).
//! --check D: also solves with --mode full down to D ticks and reports the difference.
//! --bound 1: a left-out turn is thrown out without solving it when, against the turns the other
//!   side answers with, its ceilings (we know their turns from there on) do not come to more than
//!   the answer; the same for their turns with the floors (they know ours).
//! Frost thrown with too few ticks left to go off or to slow a second step is not on the lists.
//! --one-tick 1 (default): the last tick of a solve, nearly all of its work, is a lookup: a
//!   game of one tick is worked out once for every situation where the same can happen in a tick.
//! --plain 1: where floor and ceiling of a situation agree, that is its worth; no game is solved.
//! --vary D [--vary-set small]: the pattern test. Each position is solved D ticks deep, then one
//!   detail is changed at a time (the map's mirrors and turns, the whole fight shifted, hp, each
//!   shot or frost in the air taken out) and it is solved again; reported per change: the new
//!   worth and what the first answer, moved with the change, loses there (0 = still right).

use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use std::time::Instant;
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::geom::{DIR_VEC, SUB};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};
use marshal::onetick::{Slab, NO, Cache, OneTick, Worth};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use marshal::store::{self, Answer, Store, Sym};
use marshal::window::Window;

mod grow3_lists;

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

const NCD: usize = 8;
type Cds = [i16; NCD];

/// Everything that decides what can still happen in `r` ticks, in two parts: all of it but
/// the fighters' own timers (move, dash, shout, attacks), and those timers per fighter. A timer
/// that runs past the horizon is one value (with `r` ticks to go it can never come ready).
fn parts(s: &State, r: u32) -> (u128, [Cds; 2]) {
    let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
    let ri = r as i32;
    h.add(r as i64);
    h.add(s.tick as i64);
    h.add(s.zone_radius as i64);
    h.add(match s.result {
        None => -1,
        Some(m) => m.winner.map(|w| w as i64 + 1).unwrap_or(0),
    });
    let mut cds = [[0i16; NCD]; 2];
    for (i, f) in s.fighters.iter().enumerate() {
        let cd = |v: i32| v.clamp(0, ri) as i16;
        let until = |v: i32| (v - s.tick).clamp(-1, ri + 1);
        let power = if f.power_until == victris_engine::state::NO_BUFF { -2 } else { until(f.power_until) };
        for v in [f.pos[0], f.pos[1], f.hp, f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32, f.alive as i32, power] {
            h.add(v as i64);
        }
        cds[i][0] = cd(f.cd_move);
        cds[i][1] = cd(f.cd_dash);
        cds[i][2] = cd(f.cd_shout);
        for (j, c) in f.cd_attack.iter().enumerate() {
            cds[i][3 + j] = cd(*c);
        }
    }
    h.add(s.n_projectiles as i64);
    for p in s.projectiles() {
        for v in [p.owner as i32, p.attack as i32, p.origin[0], p.origin[1], p.target[0], p.target[1], p.traveled, p.max_travel, p.exact_pos[0], p.exact_pos[1], p.speed, p.damage, p.bounces_left] {
            h.add(v as i64);
        }
    }
    h.add(s.n_areas as i64);
    for a in s.areas() {
        for v in [a.owner as i32, a.attack as i32, a.pos[0], a.pos[1], a.origin[0], a.origin[1], a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow] {
            h.add(v as i64);
        }
    }
    for p in &s.pads {
        h.add(p.available as i64);
        h.add(if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(-1, ri + 2) as i64 });
    }
    (h.out(), cds)
}

fn whole(base: u128, cds: &[Cds; 2]) -> u128 {
    let mut h = Hsh((base >> 64) as u64, base as u64);
    for c in cds {
        for v in c {
            h.add(*v as i64);
        }
    }
    h.out()
}

fn key(s: &State, r: u32) -> u128 {
    let (b, c) = parts(s, r);
    whole(b, &c)
}

fn lead(s: &State, x: usize) -> i32 {
    s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)
}

/// --every 0: the short list of aims the solver had before Dec 22 (it misses shots: only to compare)
static EVERY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// --best 0: keep also the shots that another shot stands for
static BEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Aims are offsets up to this from the tile a move should end on.
const REACH: i32 = 32;

/// The lines a shot can fly along, told apart by the tiles it crosses in `r` ticks on open
/// ground: whatever walls it meets, aims along one line here do the same.
struct Lines {
    wide: i32,
    /// for every offset up to `wide`, its line (`NONE` for no offset)
    of: Vec<u16>,
    /// the plainest offset of each line
    first: Vec<P>,
    /// the offsets up to `REACH`, the plainest first
    all: Vec<P>,
}

const NONE: u16 = u16::MAX;

impl Lines {
    fn new(e: &Engine, attack: usize, r: u32, wide: i32) -> Lines {
        let AttackKind::Projectile { speed, .. } = e.rules.attacks[attack].kind else { panic!("not a gun") };
        let mut dirs: Vec<P> = (-wide..=wide).flat_map(|y| (-wide..=wide).map(move |x| [x, y])).filter(|d| *d != [0, 0]).collect();
        dirs.sort_by_key(|d| (d[0].abs().max(d[1].abs()), d[0].abs() + d[1].abs(), *d));
        let mut l = Lines { wide, of: vec![NONE; ((2 * wide + 1) * (2 * wide + 1)) as usize], first: Vec::new(), all: Vec::new() };
        let mut seen: HashMap<Vec<P>, u16> = HashMap::new();
        let mut buf = victris_engine::geom::ShotBuf::new();
        for d in &dirs {
            let ray = victris_engine::geom::Ray::new([0, 0], *d);
            let mut on: Vec<P> = Vec::new();
            for k in 0..r as i64 {
                let (at, to) = (k * speed as i64 * SUB, (k + 1) * speed as i64 * SUB);
                victris_engine::geom::shot_tiles(&ray, at, to, &mut buf);
                on.extend(buf.as_slice().iter().map(|t| t.tile));
                // the tile it rests on between ticks
                let rest = victris_engine::geom::sub_to_tile(victris_engine::geom::ray_point(&ray, to));
                on.push([1000 + rest[0] as i32, rest[1] as i32]);
            }
            let n = seen.len() as u16;
            let i = *seen.entry(on).or_insert_with(|| {
                l.first.push(*d);
                n
            });
            let at = l.at(*d);
            l.of[at] = i;
        }
        l.all = dirs.into_iter().filter(|d| d[0].abs().max(d[1].abs()) <= REACH.max(8 * r as i32)).collect();
        l
    }

    fn at(&self, d: P) -> usize {
        ((d[1] + self.wide) * (2 * self.wide + 1) + d[0] + self.wide) as usize
    }

    /// The lines over `r` ticks, worked out once a process (one rule set a process). Offsets
    /// up to 4 x the tiles a shot flies in that time give every line there is (`--lines W`
    /// counts them with offsets up to W).
    fn over(e: &Engine, attack: usize, r: u32) -> &'static Lines {
        static ALL: [std::sync::OnceLock<Lines>; 16] = [const { std::sync::OnceLock::new() }; 16];
        ALL[r as usize].get_or_init(|| Lines::new(e, attack, r, (8 * r as i32).max(REACH) + 4))
    }
}

/// What decides which shots there are to choose from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Aim {
    e: usize,
    /// where the shooter's turn starts, where its move ends, where the other stands
    start: P,
    from: P,
    you: P,
    /// ticks until the other can step and dash, until the shooter can use its repulsor (not in
    /// the tick it fires), and whether the other's is ready
    step: u8,
    dash: u8,
    burst: [u8; 2],
    /// the move is a dash
    dashes: bool,
    r: u8,
    /// a shot that does all another does, and maybe more, stands for it
    best: bool,
}

/// How far a repulsor pushes.
fn push(e: &Engine) -> i32 {
    e.rules.attacks.iter().find_map(|a| if let AttackKind::Burst { push } = a.kind { Some(push) } else { None }).unwrap_or(0)
}

/// The tiles of a step or a dash from `a` to `b`, both with it.
fn between(a: P, b: P) -> Vec<P> {
    let d = [(b[0] - a[0]).signum(), (b[1] - a[1]).signum()];
    let mut v = vec![a];
    while v[v.len() - 1] != b {
        let p = v[v.len() - 1];
        v.push([p[0] + d[0], p[1] + d[1]]);
    }
    v
}

/// The tiles the other fighter can be on when a shot meets it, for each of the `a.r` ticks: it
/// steps, dashes (and cannot be hit in that tick) and is pushed. Never one too few.
fn stands(e: &Engine, a: &Aim) -> Vec<Vec<P>> {
    treads(e, a).0
}

/// `stands`, and the tiles the other can step from in each tick.
fn treads(e: &Engine, a: &Aim) -> (Vec<Vec<P>>, Vec<Vec<P>>) {
    let map = &e.map;
    let next_to = |p: P, d: u8| [p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]];
    // (tile, ticks until a step, ticks until a dash), and by tile which of those are in the list,
    // one bit each; one that is no later in both stands for another
    const WIDE: usize = 11;
    let last = (a.r as i32).min(WIDE as i32 - 1);
    let below: &[u128; WIDE * WIDE] = {
        static BELOW: std::sync::OnceLock<[u128; WIDE * WIDE]> = std::sync::OnceLock::new();
        BELOW.get_or_init(|| std::array::from_fn(|i| (0..WIDE * WIDE).filter(|j| j / WIDE <= i / WIDE && j % WIDE <= i % WIDE).map(|j| 1u128 << j).sum()))
    };
    let tiles = (map.w * map.h) as usize;
    let at = |p: P| (p[1] * map.w + p[0]) as usize;
    let mut have = vec![0u128; tiles];
    let put = |l: &mut Vec<(P, i32, i32)>, have: &mut [u128], q: (P, i32, i32)| {
        // (a timer that does not run out within the ticks looked at never does)
        let q = (q.0, q.1.clamp(0, last), q.2.clamp(0, last));
        let (h, i) = (&mut have[at(q.0)], q.1 as usize * WIDE + q.2 as usize);
        if *h & below[i] == 0 {
            *h |= 1 << i;
            l.push(q);
        }
    };
    let way = between(a.start, a.from);
    let (mut on, mut steps) = (Vec::new(), Vec::new());
    let mut now = vec![(a.you, a.step as i32, a.dash as i32)];
    for k in 0..a.r as i32 {
        let mut from: Vec<P> = now.iter().filter(|q| q.1 <= 0).map(|q| q.0).collect();
        from.sort();
        from.dedup();
        steps.push(from);
        let (mut next, mut here) = (Vec::new(), Vec::new());
        for &(p, step, dash) in &now {
            put(&mut next, &mut have, (p, step - 1, dash - 1));
            here.push(p);
            if step <= 0 {
                for d in (0..8u8).filter(|d| !map.step_blocked(p, *d)) {
                    put(&mut next, &mut have, (next_to(p, d), e.rules.move_cooldown - 1, dash - 1));
                    here.push(next_to(p, d));
                }
            }
            if dash <= 0 {
                let after = (step - 1).max(e.rules.dash_recovery);
                for d in 0..8u8 {
                    let mut q = p;
                    for _ in 0..e.rules.dash_distance {
                        if map.step_blocked(q, d) {
                            break;
                        }
                        // it stops early only at a wall or at the shooter
                        let t = next_to(q, d);
                        if k > 0 || way.contains(&t) {
                            put(&mut next, &mut have, (q, after, e.rules.dash_cooldown));
                        }
                        q = t;
                    }
                    put(&mut next, &mut have, (q, after, e.rules.dash_cooldown));
                }
            }
        }
        // pushed by the shooter's repulsor (not in the tick it fires)
        if k > 0 && a.burst[0] as i32 <= k {
            for i in 0..next.len() {
                let (p, step, dash) = next[i];
                for d in 0..8u8 {
                    let mut q = p;
                    for _ in 0..push(e) {
                        if map.step_blocked(q, d) {
                            break;
                        }
                        q = next_to(q, d);
                        put(&mut next, &mut have, (q, step, dash));
                        here.push(q);
                    }
                }
            }
        }
        let mut seen = [0u64; 8];
        here.retain(|p| {
            let (w, b) = (at(*p) >> 6, 1u64 << (at(*p) & 63));
            let new = seen[w] & b == 0;
            seen[w] |= b;
            new
        });
        on.push(here);
        for q in &next {
            have[at(q.0)] = 0;
        }
        now = next;
    }
    (on, steps)
}

/// The shots worth telling apart for a fighter whose move ends on `a.from`, as offsets: every
/// line that crosses, in some tick, a tile the other can be on in that tick. Of lines that cross
/// the same such tiles one is kept, and with `a.best` none that crosses only tiles another
/// crosses in the same ticks: that other shot hits whenever it does and no later (see
/// `sooner_is_better`).
fn aims(e: &Engine, gun: usize, a: Aim, s: &State, seat: usize, mv: RawTurn) -> std::sync::Arc<[[i8; 2]]> {
    // (worked out once for all threads)
    type Shelf = std::sync::RwLock<HashMap<Aim, std::sync::Arc<[[i8; 2]]>>>;
    static ALL: [std::sync::OnceLock<Shelf>; 64] = [const { std::sync::OnceLock::new() }; 64];
    let shelf = ALL[((a.from[0] * 7 + a.from[1] * 13 + a.you[0] * 3 + a.you[1] * 29) & 63) as usize].get_or_init(Default::default);
    if let Some(v) = shelf.read().unwrap().get(&a) {
        return v.clone();
    }
    let map = &e.map;
    let tiles = (map.w * map.h) as usize;
    let at = |p: P| (p[1] * map.w + p[0]) as usize;
    let on = stands(e, &a);
    // those tiles as bits, tick after tick
    let mut bit = vec![u16::MAX; tiles * a.r as usize];
    let mut n = 0;
    for (k, l) in on.iter().enumerate() {
        for p in l {
            bit[k * tiles + at(*p)] = n;
            n += 1;
        }
    }
    let (ends, origins) = leaves(e, s, seat, mv, a.from);
    // an aim is a tile, so from another tile it is another line: aims are told apart by their
    // lines from all the tiles the move can end on
    let ways = Ways::over(e, gun, a.r as u32);
    let some = apart(ways.lines, &ends.iter().map(|p| [a.from[0] - p[0], a.from[1] - p[1]]).collect::<Vec<P>>());
    let words = (n as usize).div_ceil(64);
    // (the last word: from which of the tiles the move can end on it is no shot at all, being
    // aimed at that very tile, and the gun stays ready)
    let wide = words * origins.len() + 1;
    let fans: Vec<(usize, &Fan)> = origins.iter().map(|(end, o)| (ends.iter().position(|p| p == end).unwrap(), ways.from(*o))).collect();
    // for every aim kept: which one, how many tiles it crosses, and them as bits in `bits`
    let mut kept: Vec<(u32, u32)> = Vec::new();
    let mut bits: Vec<u64> = Vec::new();
    let mut hits = vec![0u64; wide];
    let mut seen: std::collections::HashSet<(u64, u64)> = Default::default();
    for i in 0..some.aims.len() {
        hits.fill(0);
        for (z, (end, fan)) in fans.iter().enumerate() {
            let line = some.lines[i * ends.len() + end];
            if line == NONE {
                hits[wide - 1] |= 1 << end;
                continue;
            }
            for t in fan.way(line) {
                let b = bit[t[0] as usize * tiles + at([t[1] as i32, t[2] as i32])];
                if b != u16::MAX {
                    hits[z * words + (b >> 6) as usize] |= 1 << (b & 63);
                }
            }
        }
        let many = hits.iter().map(|w| w.count_ones()).sum::<u32>();
        // (without a hit it is the move alone, or worse)
        if hits[..wide - 1].iter().all(|w| *w == 0) {
            continue;
        }
        let h = hits.iter().fold((1u64, 2u64), |h, w| ((h.0 ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29), (h.1.rotate_left(31) ^ w).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)));
        if seen.insert(h) {
            kept.push((i as u32, many));
            bits.extend_from_slice(&hits);
        }
    }
    let mut order: Vec<usize> = (0..kept.len()).collect();
    if a.best {
        order.sort_by_key(|k| std::cmp::Reverse(kept[*k].1));
        let row = |k: usize| &bits[k * wide..(k + 1) * wide];
        let mut top: Vec<usize> = Vec::new();
        for k in order {
            if !top.iter().any(|t| row(*t).iter().zip(row(k)).all(|(t, k)| k & !t == 0)) {
                top.push(k);
            }
        }
        order = top;
    }
    let v: std::sync::Arc<[[i8; 2]]> = order.into_iter().map(|k| some.aims[kept[k].0 as usize]).collect();
    let mut all = shelf.write().unwrap();
    if all.len() > 40_000 {
        all.clear();
    }
    all.insert(a, v.clone());
    v
}

/// The tiles worth throwing ice at with a move that ends on `a.from`. Ice slows a step the other
/// makes from inside it, from the tick after it is thrown until it goes off, and hits then. What
/// counts is which of the tiles the other can be on in those ticks it covers (a slowed step
/// only counts when the next one would still have come in time). Of throws that cover the same
/// one is kept, and none that covers only what another does. A target out of range or out of
/// sight from a tile the move can end on is no throw there, and the ice stays ready.
fn throws(e: &Engine, ice: usize, a: Aim, s: &State, seat: usize, mv: RawTurn) -> std::sync::Arc<[[i8; 2]]> {
    type Shelf = std::sync::RwLock<HashMap<Aim, std::sync::Arc<[[i8; 2]]>>>;
    static ALL: std::sync::OnceLock<Shelf> = std::sync::OnceLock::new();
    let shelf = ALL.get_or_init(Default::default);
    if let Some(v) = shelf.read().unwrap().get(&a) {
        return v.clone();
    }
    let AttackKind::Area { range, fuse, radius, .. } = e.rules.attacks[ice].kind else { panic!("not ice") };
    let map = &e.map;
    let r = a.r as i32;
    let (on, steps) = treads(e, &a);
    let mut near: Vec<(i32, P)> = Vec::new();
    for k in 1..=fuse.min(r - 1 - e.rules.move_cooldown) {
        near.extend(steps[k as usize].iter().map(|p| (k, *p)));
    }
    if fuse < r {
        near.extend(on[fuse as usize].iter().map(|p| (100, *p)));
    }
    let (ends, _) = leaves(e, s, seat, mv, a.from);
    let words = near.len().div_ceil(64);
    let wide = words * ends.len() + 1;
    let mut kept: Vec<(P, Vec<u64>, u32)> = Vec::new();
    for y in 0..map.h {
        for x in 0..map.w {
            let q = [x, y];
            if map.is_wall(q) {
                continue;
            }
            let covers: Vec<usize> = (0..near.len()).filter(|i| map.in_blast(q, radius, near[*i].1)).collect();
            if covers.is_empty() {
                continue;
            }
            let mut row = vec![0u64; wide];
            for (z, p) in ends.iter().enumerate() {
                let far = (p[0] - x).abs().max((p[1] - y).abs());
                if far == 0 || far > range || far > e.rules.sight_radius || !map.has_line_of_sight(*p, q) {
                    row[wide - 1] |= 1 << z;
                    continue;
                }
                for i in &covers {
                    row[z * words + i / 64] |= 1 << (i % 64);
                }
            }
            if row[..wide - 1].iter().all(|w| *w == 0) || kept.iter().any(|k| k.1 == row) {
                continue;
            }
            let n = row.iter().map(|w| w.count_ones()).sum();
            kept.push((q, row, n));
        }
    }
    if a.best {
        kept.sort_by_key(|k| std::cmp::Reverse(k.2));
        let mut top: Vec<(P, Vec<u64>, u32)> = Vec::new();
        for k in kept {
            if !top.iter().any(|t| t.1.iter().zip(&k.1).all(|(t, k)| k & !t == 0)) {
                top.push(k);
            }
        }
        kept = top;
    }
    let v: std::sync::Arc<[[i8; 2]]> = kept.iter().map(|k| [(k.0[0] - a.from[0]) as i8, (k.0[1] - a.from[1]) as i8]).collect();
    let mut all = shelf.write().unwrap();
    if all.len() > 100_000 {
        all.clear();
    }
    all.insert(a, v.clone());
    v
}

/// Where the turn `mv` can end before any push (`from`, with the other out of its way, first),
/// and where a shot fired with it then leaves from: that tile, or where the other's repulsor puts
/// the shooter. Found by playing every move of the other with the engine.
fn leaves(e: &Engine, s: &State, seat: usize, mv: RawTurn, from: P) -> (Vec<P>, Vec<(P, P)>) {
    let burst = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let (mut ends, mut origins) = (vec![from], vec![(from, from)]);
    let mut st = s.clone();
    // (what flies or lies there does not move anyone)
    st.n_projectiles = 0;
    st.n_areas = 0;
    let end = |t: RawTurn| {
        let mut n = st.clone();
        e.step(&mut n, &if seat == 0 { [mv, t] } else { [t, mv] });
        n.fighters[seat].pos
    };
    for t in std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)) {
        let p = end(t);
        if !ends.contains(&p) {
            ends.push(p);
        }
        for o in std::iter::once(p).chain(burst.map(|b| end(t.with_burst(b as u8)))) {
            if !origins.contains(&(p, o)) {
                origins.push((p, o));
            }
        }
    }
    (ends, origins)
}

/// The aims to tell apart when a move can end on several tiles.
struct Apart {
    aims: Vec<[i8; 2]>,
    /// for every aim, its line from each of the tiles
    lines: Vec<u16>,
}

/// `off`: what to add to an offset from the tile the move should end on for each tile it can end
/// on (the first is that tile itself: nothing).
fn apart(l: &'static Lines, off: &[P]) -> &'static Apart {
    type Kept = std::sync::RwLock<HashMap<(usize, Vec<P>), &'static Apart>>;
    static ALL: std::sync::OnceLock<Kept> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(Default::default);
    let k = (l as *const Lines as usize, off.to_vec());
    if let Some(v) = all.read().unwrap().get(&k) {
        return v;
    }
    let mut v = Apart { aims: Vec::new(), lines: Vec::new() };
    let mut told = std::collections::HashSet::new();
    for d in if off.len() == 1 { l.first.iter().chain(&[]) } else { l.all.iter().chain(&[[0, 0]]) } {
        let from: Vec<u16> = off.iter().map(|o| l.of[l.at([d[0] + o[0], d[1] + o[1]])]).collect();
        if told.insert(from.clone()) {
            v.aims.push([d[0] as i8, d[1] as i8]);
            v.lines.extend(from);
        }
    }
    all.write().unwrap().entry(k).or_insert_with(|| Box::leak(Box::new(v)))
}

/// How many pads of a kind fighter `i` can get to within `r` ticks that are stocked by then.
fn pads_near(e: &Engine, s: &State, i: usize, r: u32, kind: PadKind) -> i32 {
    if e.rules.pickups.is_none() {
        return 0;
    }
    let r = r as i32;
    let f = &s.fighters[i];
    let steps = if f.cd_move >= r { 0 } else { 1 + (r - 1 - f.cd_move.max(0)) / e.rules.move_cooldown.max(1) };
    let dash = if f.cd_dash < r { e.rules.dash_distance } else { 0 };
    let pushed = e.rules.attacks.iter().enumerate().any(|(n, a)| matches!(a.kind, AttackKind::Burst { .. }) && s.fighters[1 - i].cd_attack[n] < r);
    let far = steps + dash + if pushed { push(e) } else { 0 };
    e.map.pads.iter().zip(&s.pads).filter(|(p, q)| p.kind == kind && (q.available || q.respawn_tick <= s.tick + r) && (p.pos[0] - f.pos[0]).abs().max((p.pos[1] - f.pos[1]).abs()) <= far).count() as i32
}

/// What one shot of fighter `i` takes at most, and all the other can lose, in the next `r` ticks.
fn harm(e: &Engine, s: &State, i: usize, r: u32) -> (i32, i32) {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let runs = f.power_until != victris_engine::state::NO_BUFF || pads_near(e, s, i, r, PadKind::Power) > 0;
    let r = r as i32;
    let power = |v: i32| match e.rules.pickups.as_ref().and_then(|p| p.power) {
        Some(p) if runs => (v as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
        _ => v,
    };
    let hurt = |v: i32| power((v - e.rules.armor).max(1));
    let (mut shot, mut most) = (0, 0);
    for (n, a) in e.rules.attacks.iter().enumerate() {
        let times = if f.cd_attack[n] >= r { 0 } else { 1 + (r - 1 - f.cd_attack[n].max(0)) / a.cooldown.max(1) };
        most += times * hurt(a.damage);
        if matches!(a.kind, AttackKind::Burst { .. }) {
            most += times * (power(e.rules.wall_slam_damage) + power(e.rules.fighter_collision_damage));
        }
        if matches!(a.kind, AttackKind::Projectile { .. }) {
            shot = shot.max(hurt(a.damage));
        }
    }
    most += s.projectiles().iter().filter(|p| p.owner as usize == i).map(|p| hurt(p.damage)).sum::<i32>();
    most += s.areas().iter().filter(|a| a.owner as usize == i).map(|a| hurt(a.damage)).sum::<i32>();
    // its own repulsor can put it against a fighter too, and the zone takes what it takes
    most += power(e.rules.fighter_collision_damage) + r * (e.rules.zone.damage_base + e.rules.zone.damage_step * ((o.ticks_outside + r) / e.rules.zone.damage_step_ticks.max(1)));
    (shot, most)
}

/// Is a shot of fighter `i` that hits whenever another does, no later, at least as good over
/// `r` ticks? In the last tick always. Else a later hit can be the better one when `i` gets a
/// power pad in between, when the other is healed to the full in between (what a hit took
/// before is given back), or when the hit kills and `i` could still have been healed.
fn sooner_is_better(e: &Engine, s: &State, i: usize, r: u32) -> bool {
    if r == 1 {
        return true;
    }
    let heals = pads_near(e, s, 1 - i, r, PadKind::Health);
    let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
    pads_near(e, s, i, r, PadKind::Power) == 0
        && (heals == 0 || s.fighters[1 - i].hp + heals * heal <= e.rules.max_hp)
        && (pads_near(e, s, i, r, PadKind::Health) == 0 || s.fighters[1 - i].hp > harm(e, s, i, r).1)
}

/// How far fighter `i` can be from the tile it is on at `s` when a shot meets it in tick `k`
/// from there (0: the one about to be played): its steps, a dash ended before (a dashing
/// fighter cannot be hit), and the other's push.
fn strays(e: &Engine, s: &State, i: usize, k: i32) -> i32 {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let steps = if f.cd_move > k { 0 } else { 1 + (k - f.cd_move.max(0)) / e.rules.move_cooldown.max(1) };
    let dash = if f.cd_dash < k { e.rules.dash_distance } else { 0 };
    let apart = (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs());
    // in the first tick the pusher gets no nearer than its own dash or step and the other's step
    let near = k > 0 || apart <= 2 + if o.cd_dash <= 0 { e.rules.dash_distance } else { 1 };
    let push = e.rules.attacks.iter().enumerate().find_map(|(n, a)| if let AttackKind::Burst { push } = a.kind { Some(if o.cd_attack[n] <= k && near { push } else { 0 }) } else { None });
    steps + dash + push.unwrap_or(0)
}

/// Every turn the rules allow a fighter that can change anything within `r` ticks: each move,
/// also onto the tile the other stands on, with nothing, the repulsor or a shot along every
/// line that crosses a tile the other can be on when the shot gets there. Lines that cross the
/// same such tiles at the same ticks are one. Ice where it covers a tile the other can step from
/// or be hit on in time (`throws`).
fn every_turn(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    // (its shots are left out below: those are `aims`)
    turns_full(e, s, seat, &[None; 3], 0, out);
    late_frost_out(e, r, out);
    if f.state != FState::Idle || !f.alive || !o.alive {
        return;
    }
    out.retain(|t| !matches!(t.attack, AttackIn::Named { attack, .. } if !matches!(e.rules.attacks[attack as usize].kind, AttackKind::Burst { .. })));
    // the step onto the other's tile
    if f.cd_move == 0 {
        for d in 0..8u8 {
            if [f.pos[0] + DIR_VEC[d as usize][0], f.pos[1] + DIR_VEC[d as usize][1]] == o.pos && !e.map.step_blocked(f.pos, d) {
                let mv = RawTurn::step(d);
                out.push(mv);
                if let Some((i, _)) = e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && matches!(a.kind, AttackKind::Burst { .. })) {
                    out.push(mv.with_burst(i as u8));
                }
            }
        }
    }
    let ready = |f_: fn(&AttackKind) -> bool| e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && f_(&a.kind)).map(|k| k.0);
    let gun = ready(|k| matches!(k, AttackKind::Projectile { .. }));
    // (ice that neither goes off nor slows a step in time is its move alone)
    let ice = ready(|k| matches!(k, AttackKind::Area { .. })).filter(|_| r as i32 > e.rules.move_cooldown + 1);
    if gun.is_none() && ice.is_none() {
        return;
    }
    // in the last tick a shot that hits more is better whatever else happens
    let best = BEST.load(std::sync::atomic::Ordering::Relaxed) && sooner_is_better(e, s, seat, r);
    let wait = |v: i32| v.clamp(0, r as i32) as u8;
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    let n = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let burst = [n.map_or(r as u8, |n| wait(f.cd_attack[n])), n.map_or(r as u8, |n| wait(o.cd_attack[n].max(held)))];
    // (the shots of a move come after the move alone)
    let mut l = Vec::with_capacity(8 * out.len());
    for mv in out.drain(..) {
        l.push(mv);
        if mv.attack != AttackIn::None {
            continue;
        }
        // where the shot leaves from: the tile the move ends on with the other out of the way
        let from = match (mv.mv, mv.dash) {
            (_, DirIn::Dir(d)) => {
                let mut p = f.pos;
                for _ in 0..e.rules.dash_distance {
                    let q = [p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]];
                    if e.map.step_blocked(p, d) {
                        break;
                    }
                    p = q;
                }
                p
            }
            (DirIn::Dir(d), _) => [f.pos[0] + DIR_VEC[d as usize][0], f.pos[1] + DIR_VEC[d as usize][1]],
            _ => f.pos,
        };
        let a = Aim { e: e as *const Engine as usize, start: f.pos, from, you: o.pos, step: wait(o.cd_move.max(held)), dash: wait(o.cd_dash.max(held)), burst: [burst[0].max(1), burst[1].min(1)], dashes: matches!(mv.dash, DirIn::Dir(_)), r: r as u8, best };
        for (n, l_) in [gun.map(|g| (g, aims(e, g, a, s, seat, mv))), ice.map(|i| (i, throws(e, i, Aim { best: BEST.load(std::sync::atomic::Ordering::Relaxed), ..a }, s, seat, mv)))].into_iter().flatten() {
            l.extend(l_.iter().map(|d| mv.with_attack(n as u8, [from[0] + d[0] as i32, from[1] + d[1] as i32])));
        }
    }
    *out = l;
}

/// All that `every_turn` looks at, in one number (but for the map and the rules): one number,
/// one list.
fn turns_key(e: &Engine, s: &State, seat: usize, r: u32) -> u64 {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    let mut k = 0u64;
    let mut put = |v: i32, bits: u32| {
        debug_assert!(v >= 0 && v < 1 << bits);
        k = k << bits | v as u64;
    };
    for v in [f.pos[0], f.pos[1], o.pos[0], o.pos[1]] {
        put(v, 5);
    }
    let idle = f.state == FState::Idle && f.alive && o.alive;
    put(idle as i32, 1);
    put(r.min(16) as i32, 5);
    if !idle {
        return k;
    }
    for v in [f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], f.cd_attack[3]] {
        put((v == 0) as i32, 1);
    }
    put(sooner_is_better(e, s, seat, r) as i32, 1);
    let wait = |v: i32| v.clamp(0, r as i32).min(16);
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    let n = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    put(wait(o.cd_move.max(held)), 5);
    put(wait(o.cd_dash.max(held)), 5);
    put(n.map_or(16, |n| wait(f.cd_attack[n])), 5);
    put(n.map_or(16, |n| wait(o.cd_attack[n].max(held))), 5);
    k
}

/// A fighter's turns: the engine's full list, and its shots led onto every tile the other can
/// step to this tick.
fn turns(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    if EVERY.load(std::sync::atomic::Ordering::Relaxed) {
        return every_turn(e, s, seat, r, out);
    }
    listed_turns(e, s, seat, r, out)
}

/// Frost thrown now goes off after its fuse, and until then only makes the wait after a step
/// longer: with too few ticks left for either, it is its move alone.
fn late_frost_out(e: &Engine, r: u32, out: &mut Vec<RawTurn>) {
    out.retain(|t| !matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Area { fuse, .. } if r as i32 <= fuse.min(e.rules.move_cooldown + 1))));
}

fn listed_turns(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    turns_full(e, s, seat, &[None; 3], 2, out);
    late_frost_out(e, r, out);
    let o = 1 - seat;
    let at = s.fighters[o].pos;
    // the tiles the other can step to this tick, for a shot to be led onto
    let f = &s.fighters[o];
    let mut reach = Vec::with_capacity(8);
    if f.alive && f.state == FState::Idle && f.cd_move <= 0 {
        for d in 0..8u8 {
            let p = [at[0] + DIR_VEC[d as usize][0], at[1] + DIR_VEC[d as usize][1]];
            if !e.map.step_blocked(at, d) && p != s.fighters[seat].pos {
                reach.push(p);
            }
        }
    }
    let n = out.len();
    for i in 0..n {
        let t = out[i];
        if let AttackIn::Named { attack, target: TargetIn::Tile(p) } = t.attack {
            if p == at && matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                for q in &reach {
                    out.push(RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(*q) }, ..t });
                }
            }
        }
    }
}

/// What the row mix `x` holds against every column, and the most the column mix `y` gives to
/// any row: the game's worth lies between the two, and they meet when both mixes are right.
fn holds_between(m: &[f64], nr: usize, nc: usize, x: &[f64], y: &[f64]) -> (f64, f64) {
    let lo = (0..nc).map(|b| (0..nr).map(|a| x[a] * m[a * nc + b]).sum::<f64>()).fold(f64::INFINITY, f64::min);
    let hi = (0..nr).map(|a| (0..nc).map(|b| y[b] * m[a * nc + b]).sum::<f64>()).fold(f64::NEG_INFINITY, f64::max);
    (lo, hi)
}

/// The game with our worth `m[a * nc + b]` for our row `a` against their column `b`, neither
/// seeing the other's choice: its worth, our best mix of rows and their best mix of columns.
/// Solved exactly as a linear program (simplex on the column side, our mix from the duals).
fn lp_game(m: &[f64], nr: usize, nc: usize) -> (f64, Vec<f64>, Vec<f64>) {
    if nr == 1 {
        let (mut b, mut v) = (0, f64::INFINITY);
        for j in 0..nc {
            if m[j] < v {
                (b, v) = (j, m[j]);
            }
        }
        let mut y = vec![0.0; nc];
        y[b] = 1.0;
        return (v, vec![1.0], y);
    }
    if nc == 1 {
        let (mut a, mut v) = (0, f64::NEG_INFINITY);
        for i in 0..nr {
            if m[i] > v {
                (a, v) = (i, m[i]);
            }
        }
        let mut x = vec![0.0; nr];
        x[a] = 1.0;
        return (v, x, vec![1.0]);
    }
    // a row that holds its worth against every column, met by a column that gives no more to
    // any row: the answer without mixing
    {
        let (mut lo, mut la) = (f64::NEG_INFINITY, 0);
        for a in 0..nr {
            let v = m[a * nc..(a + 1) * nc].iter().copied().fold(f64::INFINITY, f64::min);
            if v > lo {
                (lo, la) = (v, a);
            }
        }
        let (mut hi, mut hb) = (f64::INFINITY, 0);
        for b in 0..nc {
            let v = (0..nr).map(|a| m[a * nc + b]).fold(f64::NEG_INFINITY, f64::max);
            if v < hi {
                (hi, hb) = (v, b);
            }
        }
        if hi - lo <= 1e-12 {
            let (mut x, mut y) = (vec![0.0; nr], vec![0.0; nc]);
            x[la] = 1.0;
            y[hb] = 1.0;
            return (lo, x, y);
        }
    }
    // solved, then checked: our mix must hold the worth against every column and their mix must
    // give no row more. A solve that fails the check is done again another way.
    LP_COUNT[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut best: Option<(f64, (f64, Vec<f64>, Vec<f64>))> = None;
    for (way, (bland, nudge)) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
        let (v, x, y) = simplex(m, nr, nc, bland, nudge);
        let (lo, hi) = holds_between(m, nr, nc, &x, &y);
        let gap = hi - lo;
        if gap.is_finite() && gap <= 1e-7 && (v - lo).abs() <= 1e-6 {
            if way > 0 {
                LP_COUNT[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return (v, x, y);
        }
        if gap.is_finite() && best.as_ref().map_or(true, |b| gap < b.0) {
            best = Some((gap, ((lo + hi) / 2.0, x, y)));
        }
    }
    LP_COUNT[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    match best {
        Some((gap, out)) => {
            let worst = LP_WORST.load(std::sync::atomic::Ordering::Relaxed);
            if (gap * 1e6) as u64 > worst {
                LP_WORST.store((gap * 1e6) as u64, std::sync::atomic::Ordering::Relaxed);
            }
            out
        }
        None => (0.0, vec![1.0 / nr as f64; nr], vec![1.0 / nc as f64; nc]),
    }
}

/// Games solved by the simplex, those that needed a second way, those no way got right, and
/// the largest gap left in one of those (millionths of an hp).
static LP_COUNT: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
static LP_WORST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The simplex on the column side (our mix from the duals). `bland`: the first column that
/// improves enters and ties leave by lowest index, which cannot go round in circles; `nudge`:
/// each row's limit is moved by a tiny, different amount so that no two ties are exact.
fn simplex(m: &[f64], nr: usize, nc: usize, bland: bool, nudge: bool) -> (f64, Vec<f64>, Vec<f64>) {
    let mn = m.iter().copied().fold(f64::INFINITY, f64::min);
    let shift = 1.0 - mn;
    let w = nc + nr + 1;
    let mut t = vec![0.0f64; (nr + 1) * w];
    for a in 0..nr {
        for b in 0..nc {
            t[a * w + b] = m[a * nc + b] + shift;
        }
        t[a * w + nc + a] = 1.0;
        t[a * w + w - 1] = if nudge { 1.0 + 1e-9 * (1.0 + ((a * 7919) % 1009) as f64 / 1009.0) } else { 1.0 };
    }
    for b in 0..nc {
        t[nr * w + b] = -1.0;
    }
    let mut basis: Vec<usize> = (0..nr).map(|a| nc + a).collect();
    let mut iters = 0usize;
    let cap = 50 * (nr + nc) + 1000;
    loop {
        let mut enter = None;
        if bland {
            enter = (0..w - 1).find(|j| t[nr * w + j] < -1e-9);
        } else {
            let mut best = -1e-9;
            for j in 0..w - 1 {
                if t[nr * w + j] < best {
                    best = t[nr * w + j];
                    enter = Some(j);
                }
            }
        }
        let Some(en) = enter else { break };
        let mut leave: Option<usize> = None;
        let mut ratio = f64::INFINITY;
        for i in 0..nr {
            let v = t[i * w + en];
            if v > 1e-9 {
                let q = t[i * w + w - 1].max(0.0) / v;
                if q < ratio - 1e-12 || (q <= ratio + 1e-12 && leave.map_or(true, |l| basis[i] < basis[l])) {
                    ratio = ratio.min(q);
                    leave = Some(i);
                }
            }
        }
        let Some(lv) = leave else { break };
        let p = t[lv * w + en];
        for j in 0..w {
            t[lv * w + j] /= p;
        }
        for i in 0..=nr {
            if i != lv {
                let f = t[i * w + en];
                if f != 0.0 {
                    for j in 0..w {
                        t[i * w + j] -= f * t[lv * w + j];
                    }
                }
            }
        }
        basis[lv] = en;
        iters += 1;
        if iters > cap {
            break;
        }
    }
    let total = t[nr * w + w - 1];
    let v = 1.0 / total;
    let mut y = vec![0.0; nc];
    for (i, b) in basis.iter().enumerate() {
        if *b < nc {
            y[*b] = (t[i * w + w - 1] * v).max(0.0);
        }
    }
    let mut x: Vec<f64> = (0..nr).map(|a| (t[nr * w + nc + a] * v).max(0.0)).collect();
    let (sx, sy): (f64, f64) = (x.iter().sum(), y.iter().sum());
    x.iter_mut().for_each(|p| *p /= sx);
    y.iter_mut().for_each(|p| *p /= sy);
    (v - shift, x, y)
}

struct Node {
    v: f64,
    xs: Vec<(RawTurn, f32)>,
    ys: Vec<(RawTurn, f32)>,
}

#[derive(Clone, Copy)]
struct Pair {
    k: u128,
    g: i32,
    c: [Cds; 2],
}

#[derive(Default, Clone)]
struct Count {
    nodes: u64,
    hits: u64,
    steps: u64,
    kids: u64,
    lps: u64,
    rows: u64,
    cols: u64,
    rows_merged: u64,
    cols_merged: u64,
    rows_used: u64,
    cols_used: u64,
    put_back: u64,
    /// moves whose shots were all ruled out at once
    idle: u64,
    /// left-out turns thrown out by the floor or ceiling without solving them, and those solved
    cut: u64,
    tested: u64,
    /// situations where floor and ceiling agree (no game to solve)
    plain: u64,
    pure_nodes: u64,
    /// situations another thread or position had solved
    shared: u64,
    /// pairs played on the GPU, those it sent back to be played here, tables it could not take
    gpu: u64,
    gpu_flagged: u64,
    gpu_unfit: u64,
    /// last ticks looked up, and those not met before (worked out)
    ones: u64,
    ones_new: u64,
    /// of those, answered by the GPU
    fed: u64,
    /// slabs of the last tick worked out
    slabs_new: u64,
}

#[derive(Clone, Copy)]
struct PEntry {
    v: i32,
    /// 0 exact, 1 at least v, 2 at most v
    flag: u8,
    best: Option<RawTurn>,
}

struct Ctx<'a> {
    e: &'a Engine,
    win: &'a Window<'a>,
    x: usize,
    full: bool,
    merge: bool,
    waste: bool,
    /// throw out left-out turns by the floor (they know our turn) and ceiling (we know theirs)
    bound: bool,
    /// where floor and ceiling agree, take that as the answer without solving the game
    plain: bool,
    /// per fighter: what it can guarantee when the other answers knowing its turn
    pure: [HashMap<u128, PEntry>; 2],
    memo: HashMap<u128, Node>,
    n: Count,
    t0: Instant,
    budget: f64,
    max_entries: usize,
    stop: bool,
    /// answers for the store: every solved situation at least `keep_min` ticks deep, once from
    /// each fighter's side
    keep: Option<Vec<(u128, Answer, u128, Digest, Option<Box<State>>)>>,
    keep_states: bool,
    keep_min: u32,
    /// the store to look situations up in before solving them (at least `keep_min` ticks deep)
    shelf: Option<&'a std::sync::RwLock<Store>>,
    store_hits: u64,
    /// fold: inside one solve too, a situation whose fingerprint was already solved is not
    /// solved again (`fresh` holds this solve's answers by fingerprint)
    fold: bool,
    fresh: HashMap<u128, Answer>,
    fold_hits: u64,
    /// --gpu 1: the move-pair tables played on the GPU
    gpu: Option<GpuLink<'a>>,
    /// --feeders N: this solve steps aside while the GPU works its last ticks out
    aside: Option<Aside<'a>>,
    /// --one-tick 1: the last tick of a solve is looked up (`one_tick`), not solved again
    last: Option<Last<'a>>,
    /// per fighter: the turns that did best, and the answers that hurt it most, in the bound
    /// searches that many ticks from the end just before (they usually do so again)
    kill: [[[Vec<RawTurn>; 2]; 2]; LONG + 1],
    /// what every thread has found so far, by what can matter (`Window::key`)
    near: Option<Near<'a>>,
    /// the ticks the position itself is being solved for: its own answer is always worked out
    /// (it is asked for with its mixes), whatever another thread found
    depth: u32,
}

/// Worths and bounds of situations two or more ticks from the end, shared by every thread and
/// every position: one entry for all the situations where the same can happen.
#[derive(Clone, Copy)]
struct Near<'a> {
    worths: &'a Cache,
    bounds: &'a Cache,
}

/// The one-tick games already worked out, by every thread, and this map's rules for them.
#[derive(Clone, Copy)]
struct Last<'a> {
    rules: &'a OneTick<'a>,
    games: &'a Cache,
}

/// The GPU's side of a solve: the pool every thread shares, this map's world on it, and the
/// smallest table worth sending (a small one is quicker on the CPU than the trip there).
#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
struct GpuLink<'a> {
    pool: &'a victris_gpu::pool::Pool,
    world: u32,
    min: usize,
}
#[cfg(not(feature = "gpu"))]
#[derive(Clone, Copy)]
struct GpuLink<'a>(std::marker::PhantomData<&'a ()>);

/// Who a solve steps aside for.
#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
enum Wait<'a> {
    /// --feeders N: a feeder has the GPU work one of its last ticks out
    Feed(&'a marshal::feed::Pause<'a>),
    /// --mills N: the GPU's own solver works the whole position out
    Mill(&'a marshal::mill::Pause<'a>),
}

/// A position solved by the GPU's own solver, while others go on on this thread.
#[cfg(feature = "gpu")]
fn from_mill(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    let Aside { pause: Wait::Mill(pause), e } = c.aside? else { return None };
    if r < 2 || c.full {
        return None;
    }
    // the turns that were right one tick shallower
    let turns = |l: &[(RawTurn, f32)]| l.iter().map(|k| k.0).collect();
    let from = c.memo.get(&key(s, r - 1)).map(|n| [turns(&n.xs), turns(&n.ys)]).unwrap_or_default();
    let a = pause.solve(e, s, c.x, r, from);
    c.n.nodes += 1;
    Some(Node { v: a.v, xs: a.xs, ys: a.ys })
}
#[cfg(not(feature = "gpu"))]
fn from_mill(_: &mut Ctx, _: &State, _: u32) -> Option<Node> {
    None
}

#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
struct Aside<'a> {
    pause: Wait<'a>,
    /// the solve's engine: the GPU's tables go by it, so it is kept for the whole run
    e: &'static Engine,
}
#[cfg(not(feature = "gpu"))]
#[derive(Clone, Copy)]
struct Aside<'a>(std::marker::PhantomData<&'a ()>);

/// The floor and ceiling of the last tick from `s`, from the GPU, while other solves go on on
/// this thread. None: not asked, or not for the GPU.
#[cfg(feature = "gpu")]
fn from_gpu(c: &mut Ctx, s: &State) -> Option<(i32, i32)> {
    let Aside { pause: Wait::Feed(pause), e } = c.aside? else { return None };
    let (got, stood) = pause.ask(e, s, c.x);
    // the time a solve stands still is not its own
    c.t0 += stood;
    c.n.fed += got.is_some() as u64;
    if BENCH.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        let mut l = BENCHED.lock().unwrap();
        if l.len() < BENCH.load(std::sync::atomic::Ordering::Relaxed) {
            l.push((e, *s, c.x));
        }
    }
    got
}
/// --feed-bench N: the first N last ticks asked for are kept, and timed on their own at the end
#[cfg(feature = "gpu")]
static BENCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "gpu")]
static BENCHED: std::sync::Mutex<Vec<(&'static Engine, State, usize)>> = std::sync::Mutex::new(Vec::new());

/// What a last tick costs one CPU thread, and what it costs a feeder and the GPU, by the size of
/// a trip, on the fast cores and on the slow ones.
#[cfg(feature = "gpu")]
fn feed_bench() {
    use victris_gpu::last::{Game, LastGpu};
    let all = std::mem::take(&mut *BENCHED.lock().unwrap());
    let list = |e: &Engine, s: &State, seat: usize, l: &mut Vec<RawTurn>| turns(e, s, seat, 1, l);
    for class in [21, 9] {
        let all = &all;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                marshal::feed::class_of_work(class);
                let n = all.len() as f64;
                let mut want = Vec::with_capacity(all.len());
                for pass in 0..2 {
                    want.clear();
                    let (mut lists, mut open, t0) = (0.0, 0, Instant::now());
                    for (e, s, x) in all {
                        let t1 = Instant::now();
                        let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
                        list(e, s, *x, &mut ours);
                        list(e, s, 1 - *x, &mut theirs);
                        lists += t1.elapsed().as_secs_f64();
                        let b = OneTick::new(e).play(s, *x, &mut ours, &mut theirs).bounds();
                        open += (b.0 != b.1) as usize;
                        want.push(b);
                    }
                    if pass == 1 {
                        println!("class {class}: CPU {:.2} us a last tick, {:.2} of it the lists; {open} of {n} open", t0.elapsed().as_secs_f64() * 1e6 / n, lists * 1e6 / n);
                    }
                }
                let mut gpu = LastGpu::open().expect("cannot open the GPU");
                let games: Vec<Game> = all.iter().map(|(e, s, x)| Game { e, s, x: *x }).collect();
                let mut out = Vec::new();
                for size in [4096, 64, 256, 1024, 4096] {
                    let was = gpu.trips;
                    let (mut wrong, t0) = (0, Instant::now());
                    for (part, w) in games.chunks(size).zip(want.chunks(size)) {
                        gpu.play(part, &list, &mut out).unwrap();
                        wrong += out.iter().zip(w).filter(|k| k.0.is_some_and(|o| o != *k.1)).count();
                    }
                    let (t, us) = (gpu.trips, |ms: f64| ms * 1e3 / n);
                    println!("class {class}: trips of {size}: {:.2} us a last tick, feeder at work {:.2} ({:.2} on {} new sides), GPU at work {:.2}, waiting {:.2}; {wrong} wrong, {} sent back, {:.0} pairs and {:.0} turns each",
                        t0.elapsed().as_secs_f64() * 1e6 / n, us(t.pack_ms - was.pack_ms), us(t.sides_ms - was.sides_ms), t.sides - was.sides, us(t.gpu_ms - was.gpu_ms), us(t.wait_ms - was.wait_ms), t.back - was.back, (t.pairs - was.pairs) as f64 / n, (t.turns - was.turns) as f64 / n);
                }
            });
        });
    }
}

#[cfg(not(feature = "gpu"))]
fn from_gpu(c: &mut Ctx, _s: &State) -> Option<(i32, i32)> {
    c.aside.and(None)
}

/// --gpu-check N: the first N tables the GPU plays are played on the CPU too and compared
static GPU_CHECK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GPU_CHECKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GPU_WRONG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Every pair of the table played on the GPU (false: not sent, play it here). A pair the GPU
/// could not hold exactly comes back flagged and is played here.
#[cfg(feature = "gpu")]
fn gpu_pairs(c: &mut Ctx, s: &State, r: u32, ours: &[RawTurn], theirs: &[RawTurn], pairs: &mut Vec<Pair>) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(l) = c.gpu else { return false };
    let (nr, nc) = (ours.len(), theirs.len());
    if nr * nc < l.min || r > 200 {
        return false;
    }
    let mut out = Vec::new();
    if !l.pool.pairs(c.e, l.world, s, c.x, r - 1, ours, theirs, &mut out) {
        c.n.gpu_unfit += 1;
        return false;
    }
    let here = lead(s, c.x);
    for (q, o) in out.iter().enumerate() {
        if o.flags != 0 {
            let st = step(c, s, ours[q / nc], theirs[q % nc]);
            let (kb, cds) = parts(&st, r - 1);
            pairs.push(Pair { k: kb, g: lead(&st, c.x) - here, c: cds });
            c.n.gpu_flagged += 1;
        } else {
            let mut cds = [[0i16; NCD]; 2];
            cds[0].copy_from_slice(&o.c[..NCD]);
            cds[1].copy_from_slice(&o.c[NCD..]);
            pairs.push(Pair { k: ((o.k_hi as u128) << 64) | o.k_lo as u128, g: o.g, c: cds });
        }
    }
    c.n.gpu += out.len() as u64;
    c.n.steps += out.len() as u64;
    if GPU_CHECK.load(Relaxed) > 0 && GPU_CHECK.fetch_sub(1, Relaxed) > 0 {
        let mut bad = 0u64;
        for (q, p) in pairs.iter().enumerate() {
            let mut st = *s;
            let mut pair = [RawTurn::IDLE; 2];
            pair[c.x] = ours[q / nc];
            pair[1 - c.x] = theirs[q % nc];
            c.e.step(&mut st, &pair);
            let (kb, cds) = parts(&st, r - 1);
            if kb != p.k || cds != p.c || lead(&st, c.x) - here != p.g {
                bad += 1;
            }
        }
        GPU_CHECKED.fetch_add(pairs.len() as u64, Relaxed);
        if bad > 0 && GPU_WRONG.fetch_add(bad, Relaxed) == 0 {
            eprintln!("GPU WRONG: {bad} of {} pairs differ at tick {} r {r}: {:?}", pairs.len(), s.tick, s);
        }
    }
    // the stop check the CPU's steps would have made
    if c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries {
        c.stop = true;
    }
    true
}
#[cfg(not(feature = "gpu"))]
fn gpu_pairs(c: &mut Ctx, _s: &State, _r: u32, _ours: &[RawTurn], _theirs: &[RawTurn], _pairs: &mut Vec<Pair>) -> bool {
    c.gpu.is_some() && false
}

fn step(c: &mut Ctx, s: &State, ours: RawTurn, theirs: RawTurn) -> State {
    let mut st = *s;
    let mut pair = [RawTurn::IDLE; 2];
    pair[c.x] = ours;
    pair[1 - c.x] = theirs;
    c.e.step(&mut st, &pair);
    c.n.steps += 1;
    if c.n.steps & 0x3FFF == 0 && (c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries) {
        c.stop = true;
    }
    st
}

const INF: i32 = 1_000_000;

/// The store's answer for this situation solved `r` ticks deep, when it has one: nothing is
/// solved again. Our mix comes from our side's record, theirs from their side's (if stored).
fn stored(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    if r < c.keep_min || (c.shelf.is_none() && !c.fold) {
        return None;
    }
    let (k, sym) = c.win.key(s, c.x, r);
    let (k2, sym2) = c.win.key(s, 1 - c.x, r);
    let ok = |a: &Answer| a.depth as u32 == r && !a.cut;
    if c.fold {
        if let Some(a) = c.fresh.get(&k).filter(|a| ok(a)) {
            let ys = c.fresh.get(&k2).filter(|b| ok(b)).map(|b| b.mix(s.fighters[1 - c.x].pos, sym2)).unwrap_or_default();
            c.fold_hits += 1;
            return Some(Node { v: a.worth as f64, xs: a.mix(s.fighters[c.x].pos, sym), ys });
        }
    }
    let st = c.shelf?.read().unwrap();
    let a = st.get(k).filter(|a| ok(a))?;
    let ys = st.get(k2).filter(|b| ok(b)).map(|b| b.mix(s.fighters[1 - c.x].pos, sym2)).unwrap_or_default();
    c.store_hits += 1;
    Some(Node { v: a.worth as f64, xs: a.mix(s.fighters[c.x].pos, sym), ys })
}

/// A short description of a situation, to show two situations that share a fingerprint.
type Digest = [i16; 58];
fn digest(s: &State, seat: usize) -> Digest {
    let mut d = [0i16; 58];
    d[0] = s.tick as i16;
    d[1] = s.zone_radius as i16;
    d[57] = seat as i16;
    for (i, f) in s.fighters.iter().enumerate() {
        let power = if f.power_until == victris_engine::state::NO_BUFF { -1 } else { f.power_until - s.tick };
        let v = [f.pos[0], f.pos[1], f.hp, f.state as i32, f.state_end - s.tick, f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], f.cd_attack[3], power];
        for (j, x) in v.iter().enumerate() {
            d[2 + i * 12 + j] = (*x).clamp(-999, 999) as i16;
        }
    }
    d[26] = s.n_projectiles as i16;
    for (i, p) in s.projectiles().iter().take(3).enumerate() {
        let v = [p.owner as i32, p.pos[0], p.pos[1], p.target[0], p.target[1], p.traveled, p.bounces_left];
        for (j, x) in v.iter().enumerate() {
            d[27 + i * 7 + j] = *x as i16;
        }
    }
    d[48] = s.n_areas as i16;
    for (i, a) in s.areas().iter().take(2).enumerate() {
        let v = [a.owner as i32, a.pos[0], a.pos[1], a.explodes_tick - s.tick];
        for (j, x) in v.iter().enumerate() {
            d[49 + i * 4 + j] = *x as i16;
        }
    }
    d
}
fn digest_json(d: &Digest) -> serde_json::Value {
    let f = |i: usize| json!({ "pos": [d[2 + i * 12], d[3 + i * 12]], "hp": d[4 + i * 12], "state": d[5 + i * 12], "state_left": d[6 + i * 12], "cd_move": d[7 + i * 12], "cd_dash": d[8 + i * 12], "cd_attack": [d[9 + i * 12], d[10 + i * 12], d[11 + i * 12], d[12 + i * 12]], "power": d[13 + i * 12] });
    let shots: Vec<_> = (0..(d[26] as usize).min(3)).map(|i| json!({ "owner": d[27 + i * 7], "pos": [d[28 + i * 7], d[29 + i * 7]], "target": [d[30 + i * 7], d[31 + i * 7]], "traveled": d[32 + i * 7], "bounces": d[33 + i * 7] })).collect();
    let areas: Vec<_> = (0..(d[48] as usize).min(2)).map(|i| json!({ "owner": d[49 + i * 4], "pos": [d[50 + i * 4], d[51 + i * 4]], "in": d[52 + i * 4] })).collect();
    json!({ "tick": d[0], "zone": d[1], "seat": d[57], "f0": f(0), "f1": f(1), "n_shots": d[26], "shots": shots, "n_areas": d[48], "areas": areas })
}

/// How many turns the answers handed to the store had (16 = 16 or more).
static MIX_SIZES: [std::sync::atomic::AtomicU64; 17] = [const { std::sync::atomic::AtomicU64::new(0) }; 17];

/// Hands a solved situation to the store's list, from both fighters' sides.
fn keep(c: &mut Ctx, s: &State, r: u32, v: f64, xs: &[(RawTurn, f32)], ys: &[(RawTurn, f32)]) {
    if (c.keep.is_none() && !c.fold) || r < c.keep_min {
        return;
    }
    for (seat, worth, mix) in [(c.x, v, xs), (1 - c.x, -v, ys)] {
        MIX_SIZES[mix.len().min(16)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (k, sym) = c.win.key(s, seat, r);
        if let Some(a) = Answer::of(r, worth, mix, s.fighters[seat].pos, sym) {
            if c.fold {
                c.fresh.entry(k).or_insert_with(|| a.clone());
            }
            if c.keep.is_some() {
                let full = if c.keep_states { Some(Box::new(*s)) } else { None };
                c.keep.as_mut().unwrap().push((k, a, key(s, r), digest(s, seat), full));
            }
        }
    }
}

/// `seat`'s turns, the likeliest best for it first (by its lead after the tick if the other
/// idles), or the other's turns, the worst for `seat` first.
fn ordered(c: &mut Ctx, s: &State, seat: usize, whose: usize, r: u32) -> Vec<RawTurn> {
    let mut v = Vec::with_capacity(256);
    turns(c.e, s, whose, r, &mut v);
    let mut scored: Vec<(i32, RawTurn)> = v
        .into_iter()
        .map(|t| {
            let st = if whose == c.x { step(c, s, t, RawTurn::IDLE) } else { step(c, s, RawTurn::IDLE, t) };
            (lead(&st, seat), t)
        })
        .collect();
    if whose == seat {
        scored.sort_by_key(|k| -k.0);
    } else {
        scored.sort_by_key(|k| k.0);
    }
    scored.into_iter().map(|k| k.1).collect()
}

/// One engine for all the games on one map under one set of rules: what an engine finds out
/// about its map as it goes (who sees whom) then serves them all.
/// A position from what `Engine::state_json` writes. Panics when it does not come out the same.
fn state_of(e: &Engine, j: &serde_json::Value) -> State {
    let int = |v: &serde_json::Value, k: &str| v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"));
    let n = |v: &serde_json::Value, k: &str| int(v, k) as i32;
    let at = |v: &serde_json::Value, k: &str| [0, 1].map(|i| v[k][i].as_i64().unwrap() as i32);
    let attack = |v: &serde_json::Value| e.rules.attack_index(v["attack"].as_str().unwrap()).unwrap();
    let list = |k: &str| j[k].as_array().unwrap();
    let mut s = e.new_match(int(j, "seed"));
    (s.tick, s.next_projectile_id, s.zone_radius, s.rng) = (n(j, "tick"), int(j, "next_projectile_id") as u32, n(&j["zone"], "radius"), j["rng"]["s"].as_str().unwrap().parse().unwrap());
    for (f, v) in s.fighters.iter_mut().zip(list("fighters")) {
        use victris_engine::state::FState;
        (f.pos, f.hp, f.alive, f.invulnerable) = (at(v, "pos"), n(v, "hp"), v["alive"] == true, v["invulnerable"] == true);
        f.state = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead].into_iter().find(|k| v["state"] == k.name()).unwrap();
        (f.state_end, f.ticks_outside, f.damage_dealt) = (n(v, "state_end"), n(v, "ticks_outside"), n(v, "damage_dealt"));
        f.power_until = v["buffs"]["power"].as_i64().map_or(victris_engine::state::NO_BUFF, |t| t as i32);
        for (name, slot) in &e.rules.cooldown_keys {
            use victris_engine::rules::CdSlot;
            let c = n(&v["cooldowns"], name);
            match slot {
                CdSlot::Move => f.cd_move = c,
                CdSlot::Dash => f.cd_dash = c,
                CdSlot::Shout => f.cd_shout = c,
                CdSlot::Attack(a) => f.cd_attack[*a as usize] = c,
            }
        }
    }
    s.n_projectiles = list("projectiles").len() as u8;
    for (p, v) in s.projectiles.iter_mut().zip(list("projectiles")) {
        (p.id, p.owner, p.attack) = (int(v, "id") as u32, n(v, "owner") as u8 - 1, attack(v));
        (p.origin, p.target, p.pos, p.exact_pos) = (at(v, "origin"), at(v, "target"), at(v, "pos"), at(v, "exact_pos"));
        (p.traveled, p.max_travel, p.speed, p.damage, p.bounces_left) = (n(v, "traveled"), n(v, "max_travel"), n(v, "speed"), n(v, "damage"), n(v, "bounces_left"));
    }
    s.n_areas = list("areas").len() as u8;
    for (a, v) in s.areas.iter_mut().zip(list("areas")) {
        (a.id, a.owner, a.attack) = (int(v, "id") as u32, n(v, "owner") as u8 - 1, attack(v));
        (a.pos, a.origin) = (at(v, "pos"), at(v, "origin"));
        (a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow) = (n(v, "launched_tick"), n(v, "explodes_tick"), n(v, "radius"), n(v, "damage"), n(v, "slow"));
    }
    for (p, v) in s.pads.iter_mut().zip(list("pickups")) {
        (p.available, p.respawn_tick) = (v["available"] == true, n(v, "respawn_tick"));
    }
    let mut text = String::new();
    e.state_json(&s, &mut text);
    assert_eq!(&serde_json::from_str::<serde_json::Value>(&text).unwrap(), j, "the position does not come out the same");
    s
}

fn kept_engine(e: &Engine) -> &'static Engine {
    static ALL: std::sync::Mutex<Vec<&'static Engine>> = std::sync::Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap();
    let same = |k: &Engine| {
        k.rules.hash == e.rules.hash
            && k.rules.legacy_pickups == e.rules.legacy_pickups
            && k.map.name == e.map.name
            && [k.map.w, k.map.h] == [e.map.w, e.map.h]
            && (0..e.map.w * e.map.h).all(|i| k.map.is_wall([i % e.map.w, i / e.map.w]) == e.map.is_wall([i % e.map.w, i / e.map.w]))
            && k.map.pads.iter().map(|p| (p.pos, p.kind)).eq(e.map.pads.iter().map(|p| (p.pos, p.kind)))
    };
    if let Some(k) = all.iter().find(|k| same(k)) {
        return k;
    }
    all.push(Box::leak(Box::new(e.clone())));
    all[all.len() - 1]
}

/// The game with equal rows and equal columns taken once, and which rows and columns those are.
fn distinct(g: &[i32], nr: usize, nc: usize) -> (Vec<f64>, Vec<usize>, Vec<usize>) {
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<usize> = (0..nr).filter(|i| seen.insert(g[i * nc..(i + 1) * nc].to_vec())).collect();
    seen.clear();
    let cols: Vec<usize> = (0..nc).filter(|j| seen.insert(rows.iter().map(|i| g[i * nc + j]).collect())).collect();
    let m = rows.iter().flat_map(|&i| cols.iter().map(move |j| (i, *j))).map(|(i, j)| g[i * nc + j] as f64).collect();
    (m, rows, cols)
}

/// The answer one tick from the end with both sides' mixes, from the last tick's table.
fn last(c: &mut Ctx, l: &Last, s: &State) -> Node {
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    c.n.nodes += 1;
    c.n.rows += ours.len() as u64;
    c.n.cols += theirs.len() as u64;
    let t = l.rules.play(s, c.x, &mut ours, &mut theirs);
    c.n.steps += t.steps;
    let (m, rows, cols) = distinct(&t.gains(), ours.len(), theirs.len());
    c.n.lps += 1;
    let (v, x, y) = lp_game(&m, rows.len(), cols.len());
    c.n.rows_used += rows.len() as u64;
    c.n.cols_used += cols.len() as u64;
    let mix = |at: &[usize], odds: &[f64], l: &[RawTurn]| at.iter().zip(odds).filter(|k| *k.1 > 1e-9).map(|k| (l[*k.0], *k.1 as f32)).collect();
    Node { v, xs: mix(&rows, &x, &ours), ys: mix(&cols, &y, &theirs) }
}

/// The game of one tick from `s`, looked up, or worked out once. None when this solve does not
/// look its last tick up.
fn one_tick(c: &mut Ctx, s: &State) -> Option<Worth> {
    let l = c.last?;
    if s.result.is_some() {
        return Some(Worth { v: 0.0, floor: [0, 0] });
    }
    c.n.ones += 1;
    let look = c.win.look(s, 1);
    if let Some(v) = c.win.settled(s, c.x, &look) {
        return Some(Worth { v: v as f64, floor: [v, -v] });
    }
    let k = c.win.key_of(s, c.x, &look).0;
    if let Some(w) = l.games.get(k) {
        return Some(w);
    }
    c.n.ones_new += 1;
    let far = from_gpu(c, s);
    if let Some((floor, ceiling)) = far.filter(|f| f.0 == f.1 && !ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) && !FEED_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
        let w = Worth { v: floor as f64, floor: [floor, -ceiling] };
        l.games.put(k, w);
        l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -w.v, floor: [-ceiling, floor] });
        return Some(w);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let t = l.rules.play(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    if ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        let here = lead(s, c.x);
        for (q, had) in t.gains().iter().enumerate() {
            let st = step(c, s, ours[q / nc], theirs[q % nc]);
            if lead(&st, c.x) - here != *had && ONE_WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                eprintln!("ONE TICK WRONG: {had} v {} for {:?} {:?} at tick {}: {:?}", lead(&st, c.x) - here, ours[q / nc], theirs[q % nc], s.tick, s);
            }
        }
    }
    let (floor, ceiling) = t.bounds();
    if far.is_some_and(|f| f != (floor, ceiling)) && ONE_WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
        eprintln!("GPU LAST TICK WRONG: {far:?} v {floor} {ceiling} at tick {}: {:?}", s.tick, s);
    }
    let v = if floor == ceiling {
        floor as f64
    } else {
        let (m, rows, cols) = distinct(&t.gains(), nr, nc);
        lp_game(&m, rows.len(), cols.len()).0
    };
    let w = Worth { v, floor: [floor, -ceiling] };
    l.games.put(k, w);
    // the same game seen from the other side
    l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -v, floor: [-ceiling, floor] });
    // the stop check `step` would have made
    let before = c.n.steps;
    c.n.steps += t.steps;
    if before >> 14 != c.n.steps >> 14 && (c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries) {
        c.stop = true;
    }
    Some(w)
}

/// --one-check 1: every one-tick table is also played pair by pair by the engine
static ONE_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// --feed-check 1: every last tick the GPU answers is also worked out here and compared
static FEED_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ONE_WRONG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where the bound search keeps what it finds for a situation: by the situation itself in this
/// solve's own table, or by what can matter in it in the one all threads share.
#[derive(Clone, Copy)]
enum Spot {
    Own(u128),
    Shared(u128, Sym),
}

impl Spot {
    fn of(c: &Ctx, seat: usize, s: &State, r: u32) -> Spot {
        match c.near {
            Some(_) => {
                let (k, sym) = c.win.key(s, seat, r);
                Spot::Shared(k, sym)
            }
            None => Spot::Own(key(s, r)),
        }
    }
    fn bound(&self, c: &Ctx, seat: usize, s: &State) -> Option<PEntry> {
        match self {
            Spot::Own(k) => c.pure[seat].get(k).copied(),
            Spot::Shared(k, sym) => {
                let w = c.near?.bounds.get(*k)?;
                let turn = w.floor[1] as u32 >> 2;
                Some(PEntry { v: w.floor[0], flag: (w.floor[1] & 3) as u8, best: if turn == 0 { None } else { Some(store::unpack(turn, s.fighters[seat].pos, *sym)) } })
            }
        }
    }
    fn keep(&self, c: &mut Ctx, seat: usize, s: &State, e: PEntry) {
        match self {
            Spot::Own(k) => {
                c.pure[seat].insert(*k, e);
            }
            Spot::Shared(k, sym) => {
                let turn = e.best.and_then(|t| store::pack(&t, s.fighters[seat].pos, *sym)).unwrap_or(0);
                if let Some(n) = c.near {
                    n.bounds.put(*k, Worth { v: 0.0, floor: [e.v, (turn << 2 | e.flag as u32) as i32] });
                }
            }
        }
    }
}

/// The change in its hp lead `seat` can guarantee from `s` over `r` ticks when the other
/// answers each tick knowing its turn. Every turn of both is tried; an answer is skipped only
/// when it cannot change the result. Exact inside (alpha, beta); at or under alpha it says
/// "no more than", at or over beta "at least". For us this is a floor under the true-odds
/// worth; for them, with the sign turned, a ceiling over it.
fn pure(c: &mut Ctx, seat: usize, s: &State, r: u32, alpha: i32, beta: i32) -> i32 {
    if r == 0 || s.result.is_some() || c.stop {
        return 0;
    }
    if r == 1 {
        if let Some(w) = one_tick(c, s) {
            return w.floor[(seat != c.x) as usize];
        }
    }
    let k = Spot::of(c, seat, s, r);
    let mut hint = None;
    if let Some(e) = k.bound(c, seat, s) {
        if e.flag == 0 || (e.flag == 1 && e.v >= beta) || (e.flag == 2 && e.v <= alpha) {
            return e.v;
        }
        hint = e.best;
    }
    c.n.pure_nodes += 1;
    if r == 2 && c.last.is_some() {
        if beta == alpha + 1 && SLABS.load(std::sync::atomic::Ordering::Relaxed) {
            return pure_two_quick(c, seat, s, k, hint, alpha);
        }
        return pure_two(c, seat, s, k, hint, alpha, beta);
    }
    if r > 2 && c.last.is_some() && r as usize <= LONG {
        return pure_deep(c, seat, s, r, k, hint, alpha, beta);
    }
    let mut mine = ordered(c, s, seat, seat, r);
    if let Some(h) = hint {
        if let Some(i) = mine.iter().position(|m| *m == h) {
            let m = mine.remove(i);
            mine.insert(0, m);
        }
    }
    let theirs = ordered(c, s, seat, 1 - seat, r);
    let here = lead(s, seat);
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    let mut seen: std::collections::HashSet<u128> = std::collections::HashSet::new();
    let mut kids: Vec<State> = Vec::with_capacity(if r == 1 { 0 } else { theirs.len() });
    let mut by_lead: Vec<(i32, u32)> = Vec::with_capacity(theirs.len());
    for m in mine {
        let mut v = INF;
        if r == 1 {
            // the last tick: only the worst answer's lead counts, no situation is kept
            for t in &theirs {
                let st = if seat == c.x { step(c, s, m, *t) } else { step(c, s, *t, m) };
                v = v.min(lead(&st, seat) - here);
            }
        }
        kids.clear();
        by_lead.clear();
        if r > 1 {
            for t in &theirs {
                let st = if seat == c.x { step(c, s, m, *t) } else { step(c, s, *t, m) };
                by_lead.push((lead(&st, seat), kids.len() as u32));
                kids.push(st);
            }
            // lowest lead first, equal leads in the turns' order
            by_lead.sort();
        }
        seen.clear();
        for &(_, at) in &by_lead {
            let st = &kids[at as usize];
            let d = lead(st, seat) - here;
            if !seen.insert(key(st, r - 1)) {
                continue;
            }
            let val = d + pure(c, seat, st, r - 1, a - d, beta.min(v) - d);
            v = v.min(val);
            if v <= a || c.stop {
                break;
            }
        }
        if c.stop {
            return 0;
        }
        if v > best {
            best = v;
            best_turn = Some(m);
        }
        a = a.max(best);
        if a >= beta {
            break;
        }
    }
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    best
}

/// A hasher for keys that are digests already.
#[derive(Default)]
struct Asis(u64);
impl std::hash::Hasher for Asis {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = v;
    }
}

/// The pairs of turns of one situation two ticks from the end, each played once per outcome
/// and not once per line of fire. A pair of moves brings both fighters to two tiles; a shot
/// fired with one then either hits, or crosses tiles the other can still be on, or neither.
/// Shots that do the same after the same two moves are one pair: the engine plays the first
/// of them, and the rest read its gain and worth.
struct Fold {
    /// each turn without its shot: which body, and the tile aimed at
    of: [Vec<(u16, Option<P>)>; 2],
    bodies: [Vec<RawTurn>; 2],
    /// the same move without the repulsor
    bare: [Vec<u16>; 2],
    ways: Option<&'static Ways>,
    /// for every pair of bodies: where both end
    base: Vec<Option<Base>>,
    got: HashMap<u64, (i32, Worth), std::hash::BuildHasherDefault<Asis>>,
    r: u32,
}

/// Ticks a fold can look ahead.
const LONG: usize = 15;

#[derive(Clone, Copy)]
struct Base {
    at: [P; 2],
    dash: [bool; 2],
    /// how far each can be from there when a shot meets it in each of the ticks after this one
    far: [[i8; LONG]; 2],
    over: bool,
}

impl Fold {
    fn new(c: &Ctx, lists: [&[RawTurn]; 2], r: u32) -> Fold {
        let gun = c.e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(usize::MAX);
        let (mut of, mut bodies, mut bare): ([Vec<_>; 2], [Vec<RawTurn>; 2], [Vec<u16>; 2]) = Default::default();
        for z in 0..2 {
            of[z].reserve_exact(lists[z].len());
            for t in lists[z] {
                let (body, aim) = match t.attack {
                    AttackIn::Named { attack, target: TargetIn::Tile(p) } if attack as usize == gun => (RawTurn { attack: RawTurn::IDLE.attack, ..*t }, Some(p)),
                    _ => (*t, None),
                };
                let mut find = |body: RawTurn| {
                    bodies[z].iter().rposition(|b| *b == body).unwrap_or_else(|| {
                        bodies[z].push(body);
                        bodies[z].len() - 1
                    })
                };
                let without = find(RawTurn { attack: RawTurn::IDLE.attack, ..body });
                let b = find(body);
                bare[z].resize(bodies[z].len(), without as u16);
                bare[z][b] = without as u16;
                of[z].push((b as u16, aim));
            }
        }
        let n = bodies[0].len() * bodies[1].len();
        Fold { of, bodies, bare, ways: (gun != usize::MAX).then(|| Ways::over(c.e, gun, r)), r, base: vec![None; n], got: HashMap::with_capacity_and_hasher(512, Default::default()) }
    }

    /// Where the bodies `a` of the fighter `c.x` and `b` of the other end.
    fn base(&mut self, c: &mut Ctx, s: &State, a: usize, b: usize) -> Base {
        let n = a * self.bodies[1].len() + b;
        if let Some(q) = self.base[n] {
            return q;
        }
        let st = step(c, s, self.bodies[0][a], self.bodies[1][b]);
        let (x, o) = (c.x, 1 - c.x);
        let q = Base {
            at: [st.fighters[x].pos, st.fighters[o].pos],
            dash: [matches!(self.bodies[0][a].dash, DirIn::Dir(_)), matches!(self.bodies[1][b].dash, DirIn::Dir(_))],
            far: [x, o].map(|i| std::array::from_fn(|k| if k + 1 < self.r as usize { strays(c.e, &st, i, k as i32) as i8 } else { 0 })),
            over: st.result.is_some(),
        };
        self.base[n] = Some(q);
        q
    }

    /// What the shot of side `z` aimed at `aim` does after these two bodies: 0 nothing, 1 it
    /// hits this tick, else a digest of the tiles it crosses in the ticks after on which the
    /// other can be.
    fn does(&mut self, c: &mut Ctx, s: &State, q: &Base, z: usize, a: usize, b: usize, aim: P) -> u64 {
        // the aim is set where the move ended, before any push
        let (ra, rb) = (self.bare[0][a] as usize, self.bare[1][b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.base(c, s, ra, rb).at[z] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let line = self.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide).map_or(NONE, |w| w.lines.of[w.lines.at(dir)]);
        let (Some(ways), false) = (self.ways, line == NONE) else {
            return 2 | (dir[0] as u16 as u64) << 48 | (dir[1] as u16 as u64) << 32;
        };
        let you = q.at[1 - z];
        let mut h = 0u64;
        for t in ways.from(q.at[z]).way(line) {
            let (k, t) = (t[0], [t[1] as i32, t[2] as i32]);
            let d = (t[0] - you[0]).abs().max((t[1] - you[1]).abs());
            if k == 0 {
                if d == 0 && !q.dash[1 - z] {
                    return 1;
                }
            } else if d <= q.far[1 - z][k as usize - 1] as i32 {
                h = (h ^ ((t[1] as u64) << 8 | t[0] as u64 | (k as u64) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
            }
        }
        if h == 0 { 0 } else { h | 4 }
    }

    /// A digest of what comes of the pair `i`, `j`: pairs with one digest lead to one situation.
    #[inline]
    fn code(&mut self, c: &mut Ctx, s: &State, i: usize, j: usize) -> u64 {
        let ((a, aim), (b, bim)) = (self.of[0][i], self.of[1][j]);
        let (a, b) = (a as usize, b as usize);
        let q = self.base(c, s, a, b);
        let mut h = ((a as u64) << 32 | (b as u64) << 16 | (aim.is_some() as u64) << 1 | bim.is_some() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for (z, t) in [aim, bim].into_iter().enumerate() {
            let does = match t {
                Some(p) if q.over => 2 | (p[0] as u16 as u64) << 48 | (p[1] as u16 as u64) << 32,
                Some(p) => self.does(c, s, &q, z, a, b, p),
                None => 0,
            };
            h = (h ^ does).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            h ^= h >> 29;
        }
        h
    }

    /// The tick's gain and what is left to win in the last tick, for the pair `i`, `j`.
    fn cell(&mut self, c: &mut Ctx, s: &State, ours: &[RawTurn], theirs: &[RawTurn], i: usize, j: usize) -> (i32, Worth) {
        let h = self.code(c, s, i, j);
        let had = self.got.get(&h).copied();
        if let (Some(w), false) = (had, FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
            return w;
        }
        let st = step(c, s, ours[i], theirs[j]);
        let w = (lead(&st, c.x) - lead(s, c.x), one_tick(c, &st).unwrap_or(Worth { v: 0.0, floor: [0, 0] }));
        if let Some(q) = had {
            let wrong = q.0 != w.0 || (q.1.v - w.1.v).abs() > 1e-9 || q.1.floor != w.1.floor;
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("FOLD WRONG: {q:?} v {w:?} for {:?} {:?} at tick {}: {:?}", ours[i], theirs[j], s.tick, s);
            }
        }
        self.got.insert(h, w);
        w
    }
}

/// The situations the pairs of turns of one situation lead to, three or more ticks from the
/// end, each played, looked up and searched once.
struct Kids {
    fold: Fold,
    got: HashMap<u64, u32, std::hash::BuildHasherDefault<Asis>>,
    list: Vec<Kid>,
}

struct Kid {
    st: State,
    /// the tick's gain for the fighter `c.x`
    g: i32,
    /// its worth to `c.x` with the ticks left, and with one: NaN when not asked yet
    worth: f64,
    near: f64,
    asked: bool,
    /// per seat, what the bound search has found: no less than, no more than
    least: [i32; 2],
    most: [i32; 2],
}

impl Kids {
    fn new(c: &Ctx, ours: &[RawTurn], theirs: &[RawTurn], r: u32) -> Kids {
        Kids { fold: Fold::new(c, [ours, theirs], r), got: HashMap::with_capacity_and_hasher(512, Default::default()), list: Vec::with_capacity(64) }
    }

    fn at(&mut self, c: &mut Ctx, s: &State, ours: &[RawTurn], theirs: &[RawTurn], i: usize, j: usize) -> usize {
        let h = self.fold.code(c, s, i, j);
        if let Some(n) = self.got.get(&h) {
            if !FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                return *n as usize;
            }
            // (played too: does it lead to the same as far as can matter)
            let (st, had) = (step(c, s, ours[i], theirs[j]), &self.list[*n as usize]);
            let r = self.fold.r - 1;
            let wrong = lead(&st, c.x) - lead(s, c.x) != had.g || st.result.is_some() != had.st.result.is_some() || st.result.is_none() && c.win.key(&st, c.x, r).0 != c.win.key(&had.st, c.x, r).0;
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("FOLD WRONG over {} ticks for {:?} {:?} at tick {}: {:?}", r + 1, ours[i], theirs[j], s.tick, s);
            }
            return *n as usize;
        }
        let st = step(c, s, ours[i], theirs[j]);
        let g = lead(&st, c.x) - lead(s, c.x);
        let over = st.result.is_some();
        let (least, most) = if over { ([0; 2], [0; 2]) } else { ([-INF; 2], [INF; 2]) };
        self.list.push(Kid { st, g, worth: if over { 0.0 } else { f64::NAN }, near: if over { 0.0 } else { f64::NAN }, asked: over, least, most });
        self.got.insert(h, self.list.len() as u32 - 1);
        self.list.len() - 1
    }

    /// `pure` for `seat` on the situation `n`.
    fn bound(&mut self, c: &mut Ctx, seat: usize, n: usize, alpha: i32, beta: i32) -> i32 {
        let k = &mut self.list[n];
        if k.least[seat] >= beta || k.least[seat] == k.most[seat] {
            return k.least[seat];
        }
        if k.most[seat] <= alpha {
            return k.most[seat];
        }
        let v = pure(c, seat, &k.st, self.fold.r - 1, alpha, beta);
        if !c.stop {
            if v < beta {
                k.most[seat] = k.most[seat].min(v);
            }
            if v > alpha {
                k.least[seat] = k.least[seat].max(v);
            }
        }
        v
    }

    /// Its worth to `c.x` with one tick left.
    fn near(&mut self, c: &mut Ctx, n: usize) -> f64 {
        let k = &mut self.list[n];
        if k.near.is_nan() {
            k.near = one_tick(c, &k.st).map_or(0.0, |w| w.v);
        }
        k.near
    }

    /// Its worth to `c.x` when that is known already.
    fn known(&mut self, c: &mut Ctx, n: usize) -> Option<f64> {
        let r = self.fold.r - 1;
        let k = &mut self.list[n];
        if !k.asked {
            k.asked = true;
            k.worth = known(c, &k.st, r).unwrap_or(f64::NAN);
        }
        Some(k.worth).filter(|v| !v.is_nan())
    }

    fn worth(&mut self, c: &mut Ctx, n: usize) -> f64 {
        if self.list[n].worth.is_nan() {
            c.n.kids += 1;
            let v = value(c, &self.list[n].st, self.fold.r - 1);
            if c.stop {
                return 0.0;
            }
            self.list[n].worth = v;
        }
        self.list[n].worth
    }
}

/// --fold-check 1: every pair a fold answers is also played
static FOLD_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FOLDED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];


/// For every tile of a map, the ways of the shots fired from it, one for each line of `Lines`:
/// the tiles a shot crosses in the next `ticks` ticks with nobody in its way, each as (tick,
/// x, y). A tile's are worked out once a process.
struct Ways {
    e: &'static Engine,
    attack: usize,
    ticks: u32,
    lines: &'static Lines,
    of: Vec<std::sync::OnceLock<Fan>>,
}

/// The ways from one tile: way `i` is `tiles[ends[i]..ends[i + 1]]`.
struct Fan {
    ends: Vec<u32>,
    tiles: Vec<[u8; 3]>,
}

impl Fan {
    #[inline]
    fn way(&self, i: u16) -> &[[u8; 3]] {
        &self.tiles[self.ends[i as usize] as usize..self.ends[i as usize + 1] as usize]
    }
}

impl Ways {
    fn over(e: &Engine, attack: usize, ticks: u32) -> &'static Ways {
        static ALL: std::sync::RwLock<Vec<((usize, u32), &'static Ways)>> = std::sync::RwLock::new(Vec::new());
        let at = (e as *const Engine as usize, ticks);
        if let Some(w) = ALL.read().unwrap().iter().find(|w| w.0 == at) {
            return w.1;
        }
        let mut all = ALL.write().unwrap();
        if let Some(w) = all.iter().find(|w| w.0 == at) {
            return w.1;
        }
        let w: &'static Ways = Box::leak(Box::new(Ways { e: kept_engine(e), attack, ticks, lines: Lines::over(e, attack, ticks), of: (0..e.map.w * e.map.h).map(|_| Default::default()).collect() }));
        all.push((at, w));
        w
    }

    fn from(&self, p: P) -> &Fan {
        let e = self.e;
        self.of[(p[1] * e.map.w + p[0]) as usize].get_or_init(|| {
            let mut f = Fan { ends: vec![0], tiles: Vec::new() };
            let mut now = Vec::new();
            for d in &self.lines.first {
                let mut p = victris_engine::step::fired(&e.rules, self.attack, p, *d).unwrap();
                for k in 0..self.ticks {
                    let flies = victris_engine::step::fly_on(&e.map, &mut p, &mut now);
                    f.tiles.extend(now.iter().map(|t| [k as u8, t[0] as u8, t[1] as u8]));
                    if !flies {
                        break;
                    }
                }
                f.ends.push(f.tiles.len() as u32);
            }
            f
        })
    }
}

/// What the GPU needs to list a seat's turns two ticks from the end by itself (`twos.metal`):
/// `Lines`, the aims to look at, and `Ways` from every tile. None: it cannot.
fn twos(e: &Engine) -> Option<victris_gpu::twos::Twos> {
    use victris_gpu::twos::{Twos, WAY};
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. }))?;
    if !BEST.load(std::sync::atomic::Ordering::Relaxed) || !EVERY.load(std::sync::atomic::Ordering::Relaxed) || e.map.w > 32 || e.map.h > 32 || e.rules.move_cooldown < 1 {
        return None;
    }
    let ways = Ways::over(e, gun, 2);
    let l = ways.lines;
    let off = |d: P| [d[0] as i8, d[1] as i8];
    // for a move that can be stopped on its way in direction `d`: one aim for all that give the
    // same lines from every tile of the way
    let stopped = |d: usize, far: i32| -> Vec<[i8; 2]> {
        let mut told = std::collections::HashSet::new();
        l.all.iter().chain(&[[0, 0]]).filter(|a| told.insert((0..=far).map(|k| l.of[l.at([a[0] + k * DIR_VEC[d][0], a[1] + k * DIR_VEC[d][1]])]).collect::<Vec<u16>>())).map(|a| off(*a)).collect()
    };
    let mut lists = vec![l.first.iter().map(|d| off(*d)).collect(), l.all.iter().chain(&[[0, 0]]).map(|d| off(*d)).collect()];
    lists.extend((0..8).map(|d| stopped(d, e.rules.dash_distance)));
    lists.extend((0..8).map(|d| stopped(d, 1)));
    let mut fans = vec![0u16; (e.map.w * e.map.h) as usize * l.first.len() * WAY];
    for (at, f) in fans.chunks_exact_mut(l.first.len() * WAY).enumerate() {
        let p = [at as i32 % e.map.w, at as i32 / e.map.w];
        if e.map.is_wall(p) {
            continue;
        }
        for (i, f) in f.chunks_exact_mut(WAY).enumerate() {
            let way = ways.from(p).way(i as u16);
            // (one that is too long for it says so)
            f[4] = if way.len() <= WAY - 5 { way.len() as u16 } else { u16::MAX };
            for t in way {
                let square = (t[2] / 4 * 8 + t[1] / 4) as usize;
                f[square / 16] |= 1 << (square % 16);
            }
            f[5..].iter_mut().zip(way).for_each(|(f, t)| *f = (t[0] as u16) << 10 | (t[2] as u16) << 5 | t[1] as u16);
        }
    }
    if std::env::var("MILL_LOG").is_ok() {
        let long = fans.chunks_exact(WAY).map(|f| f[4]).filter(|n| *n < u16::MAX).max();
        eprintln!("lists of turns by the GPU: {} lines, aims {:?}, up to {long:?} tiles, {} MB", l.first.len(), lists.iter().map(|l| l.len()).collect::<Vec<_>>(), fans.len() >> 19);
    }
    Some(Twos { wide: l.wide, of: l.of.clone(), lists, lines: l.first.len(), fans })
}

/// `pure` two ticks from the end, where what a pair of turns leads to is one lookup: the
/// answers are tried one by one, the ones that hurt most lately first, and none is played
/// before it is needed.
fn pure_two(c: &mut Ctx, seat: usize, s: &State, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    let (mut mine, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, seat, 2, &mut mine);
    turns(c.e, s, 1 - seat, 2, &mut theirs);
    let mut fold = Fold::new(c, if seat == c.x { [&mine, &theirs] } else { [&theirs, &mine] }, 2);
    // the turns met lately to the front, the latest first
    let front = |l: &[RawTurn], first: &[RawTurn]| -> Vec<u32> {
        let mut o: Vec<u32> = (0..l.len() as u32).collect();
        let mut n = 0;
        for t in first {
            if let Some(i) = o[n..].iter().position(|q| l[*q as usize] == *t) {
                o[n..=n + i].rotate_right(1);
                n += 1;
            }
        }
        o
    };
    let mut lately = std::mem::take(&mut c.kill[2][seat]);
    if let Some(h) = hint {
        lately[0].insert(0, h);
    }
    let on_mine = front(&mine, &lately[0]);
    let mut on_theirs = front(&theirs, &lately[1]);
    if hint.is_some() {
        lately[0].remove(0);
    }
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    for m in on_mine {
        let mut v = INF;
        for i in 0..on_theirs.len() {
            let t = on_theirs[i];
            let val = if seat == c.x {
                let (g, w) = fold.cell(c, s, &mine, &theirs, m as usize, t as usize);
                g + w.floor[0]
            } else {
                let (g, w) = fold.cell(c, s, &theirs, &mine, t as usize, m as usize);
                w.floor[1] - g
            };
            v = v.min(val);
            if c.stop {
                break;
            }
            if v <= a {
                note(&mut lately[1], theirs[t as usize]);
                on_theirs[..=i].rotate_right(1);
                break;
            }
        }
        if c.stop {
            c.kill[2][seat] = lately;
            return 0;
        }
        if v > best {
            best = v;
            best_turn = Some(mine[m as usize]);
        }
        a = a.max(best);
        if a >= beta {
            break;
        }
    }
    if best > alpha {
        if let Some(t) = best_turn {
            note(&mut lately[0], t);
        }
    }
    c.kill[2][seat] = lately;
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    best
}

/// --slabs 0: two ticks from the end every shot is played
static SLABS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The slab of `s` for fighter `x`, worked out once for all threads.
fn slab_of(c: &mut Ctx, s: &State, x: usize) -> std::sync::Arc<Slab> {
    type Shelf = std::sync::RwLock<HashMap<u128, std::sync::Arc<Slab>>>;
    static ALL: [std::sync::OnceLock<Shelf>; 64] = [const { std::sync::OnceLock::new() }; 64];
    let rules = c.last.unwrap().rules;
    let k = rules.slab_key(s, x);
    let shelf = ALL[(k >> 64) as usize & 63].get_or_init(Default::default);
    if let Some(v) = shelf.read().unwrap().get(&k) {
        return v.clone();
    }
    c.n.slabs_new += 1;
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, x, 1, &mut ours);
    turns(c.e, s, 1 - x, 1, &mut theirs);
    let v = std::sync::Arc::new(rules.slab(s, x, ours, theirs));
    let mut all = shelf.write().unwrap();
    if all.len() >= 1500 {
        all.clear();
    }
    all.insert(k, v.clone());
    v
}

/// What a shot of this tick does after a pair of bodies.
#[derive(Clone, Copy)]
enum Does {
    /// it hits in this tick
    Now,
    /// the tiles it crosses in the last tick, numbered from the other's (none: it does nothing)
    Later(u128),
    /// not known here: played
    Odd,
}

/// A pair of bodies two ticks from the end, side 0 being the fighter that shows its turns.
struct Duel {
    /// the situation after them; None: every pair of turns with these bodies is played (the
    /// game ends, or someone may die)
    st: Option<Box<State>>,
    /// its last tick, by who has fired in this one (1: side 0, 2: side 1) and has no gun left
    slab: [Option<std::sync::Arc<Slab>>; 4],
    /// side 0's gain in this tick without this tick's shots
    gain: i32,
    /// what the shots in the air from before change in the last tick, by pair of its bodies
    air: Vec<i16>,
    /// what a hit in this tick by each side's shot takes, once asked
    now: [Option<i32>; 2],
}

/// The game two ticks from the end for the bound search: is there a turn of `seat` whose worth
/// is over `t` whatever the other answers?
struct Brink<'b> {
    seat: usize,
    s: &'b State,
    /// `seat`'s turns and the other's
    l: [&'b [RawTurn]; 2],
    fold: Fold,
    /// for every body of each side its turns with a shot
    shots: [Vec<Vec<(u32, P)>>; 2],
    duels: Vec<Option<Duel>>,
    t: i32,
    /// what one hit of the gun takes, by a fighter without power and with it
    hit: [i32; 2],
    gun: usize,
}

/// Rows of a slab against a threshold: each must cover all of its tiles.
type Needs = Vec<u128>;

impl Brink<'_> {
    /// the side in `fold`'s lists of side `z` here (there `c.x` comes first)
    fn side(&self, c: &Ctx, z: usize) -> usize {
        if self.seat == c.x { z } else { 1 - z }
    }

    fn duel(&mut self, c: &mut Ctx, a: usize, b: usize) -> usize {
        let n = a * self.shots[1].len() + b;
        if self.duels[n].is_some() {
            return n;
        }
        let (x, o) = (self.seat, 1 - self.seat);
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (ta, tb) = (self.fold.bodies[za][a], self.fold.bodies[zb][b]);
        let st = if x == c.x { step(c, self.s, ta, tb) } else { step(c, self.s, tb, ta) };
        let gain = lead(&st, x) - lead(self.s, x);
        let mut d = Duel { st: None, slab: Default::default(), gain, air: Vec::new(), now: [None; 2] };
        if st.result.is_none() {
            let rules = c.last.unwrap().rules;
            // (the most they can take: a gun that is left takes more than one that is not)
            let slab = slab_of(c, &st, x);
            // the shots in the air: whose, what they take, the tiles they cross
            let mut fly: Vec<(usize, i32, u128)> = Vec::new();
            let mut more = [self.hit[1]; 2];
            for p in st.projectiles() {
                let z = (p.owner as usize != x) as usize;
                let on = rules.crosses(p, st.fighters[if z == 0 { o } else { x }].pos);
                if on != 0 {
                    more[1 - z] += rules.hit(p.damage, true);
                    fly.push((z, p.damage, on));
                }
            }
            if slab.holds(c.e, [st.fighters[x].hp, st.fighters[o].hp], more) {
                if !fly.is_empty() {
                    d.air = (0..slab.at[0].len())
                        .map(|n| {
                            let mut v = 0;
                            for (z, damage, on) in &fly {
                                let at = slab.at[1 - z][n];
                                if on >> at & 1 != 0 {
                                    v += rules.hit(*damage, slab.powered[*z][n]) * if *z == 0 { 1 } else { -1 };
                                }
                            }
                            v as i16
                        })
                        .collect();
                    if d.air.iter().all(|v| *v == 0) {
                        d.air = Vec::new();
                    }
                }
                d.slab[0] = Some(slab);
                d.st = Some(Box::new(st));
            }
        }
        self.duels[n] = Some(d);
        n
    }

    /// The last tick after the pair `n` and these shots of this tick.
    fn slab(&mut self, c: &mut Ctx, n: usize, fired: usize) {
        let d = self.duels[n].as_mut().unwrap();
        if d.slab[fired].is_none() {
            let st = d.st.as_mut().unwrap();
            let had = [0, 1].map(|i| st.fighters[i].cd_attack[self.gun]);
            for (z, i) in [self.seat, 1 - self.seat].into_iter().enumerate() {
                if fired >> z & 1 != 0 {
                    st.fighters[i].cd_attack[self.gun] = c.e.rules.attacks[self.gun].cooldown;
                }
            }
            let v = slab_of(c, st, self.seat);
            for i in 0..2 {
                st.fighters[i].cd_attack[self.gun] = had[i];
            }
            d.slab[fired] = Some(v);
        }
    }

    /// What the shot of side `z` at `aim` does after the bodies `a` (side 0) and `b`.
    fn does(&mut self, c: &mut Ctx, z: usize, a: usize, b: usize, aim: P) -> Does {
        let (fa, fb) = if self.seat == c.x { (a, b) } else { (b, a) };
        let y = self.side(c, z);
        let q = self.fold.base(c, self.s, fa, fb);
        let (ra, rb) = (self.fold.bare[0][fa] as usize, self.fold.bare[1][fb] as usize);
        let moved = if (ra, rb) == (fa, fb) { q.at[y] } else { self.fold.base(c, self.s, ra, rb).at[y] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let Some(ways) = self.fold.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide) else { return Does::Odd };
        let line = ways.lines.of[ways.lines.at(dir)];
        if line == NONE {
            return Does::Odd;
        }
        let you = q.at[1 - y];
        let mut on = 0u128;
        for t in ways.from(q.at[y]).way(line) {
            let p = [t[1] as i32, t[2] as i32];
            if t[0] == 0 {
                if p == you && !q.dash[1 - y] {
                    return Does::Now;
                }
            } else if let Some(n) = Slab::spot(you, p) {
                on |= 1 << n;
            }
        }
        Does::Later(on)
    }

    /// What a hit in this tick by side `z`'s shot adds to side 0's gain (the turns with it).
    fn now(&mut self, c: &mut Ctx, n: usize, z: usize, i: usize, j: usize) -> i32 {
        if let Some(v) = self.duels[n].as_ref().unwrap().now[z] {
            return v;
        }
        let (mut t, other) = ([self.l[0][i], self.l[1][j]], 1 - z);
        t[other] = if t[other].attack == AttackIn::None || !shoots(c.e, &t[other]) { t[other] } else { RawTurn { attack: AttackIn::None, ..t[other] } };
        let st = if self.seat == c.x { step(c, self.s, t[0], t[1]) } else { step(c, self.s, t[1], t[0]) };
        let d = self.duels[n].as_mut().unwrap();
        let v = lead(&st, self.seat) - lead(self.s, self.seat) - d.gain;
        d.now[z] = Some(v);
        v
    }

    /// The rows of the pair `n` that are over `t` in the last tick with the shots `add` in the
    /// air besides those from before (side 0's, side 1's). `fired`: see `Duel::slab`. `open` 0: over it once side 0's own
    /// shot crosses all the tiles given; 1: until side 1's shot crosses one of them. None: a row
    /// is over it as things are, and stays so.
    fn needs(&mut self, c: &mut Ctx, n: usize, fired: usize, t: i32, add: [u128; 2], open: usize) -> Option<Needs> {
        self.slab(c, n, fired);
        let d = self.duels[n].as_ref().unwrap();
        let s = d.slab[fired].as_ref().unwrap();
        let nb = s.bodies[1];
        let mut all: Needs = Vec::new();
        'rows: for (a, g) in &s.rows {
            let from = *a as usize * nb;
            let mut need = 0u128;
            for b in 0..nb {
                let k = from + b;
                let mut v = g[b] as i32;
                if !d.air.is_empty() {
                    v += d.air[k] as i32;
                }
                let (me, you) = (s.at[0][k], s.at[1][k]);
                if add[0] >> you & 1 != 0 {
                    v += self.hit[s.powered[0][k] as usize];
                }
                if add[1] >> me & 1 != 0 {
                    v -= self.hit[s.powered[1][k] as usize];
                }
                if open == 0 {
                    if v <= t {
                        if you == NO || v + self.hit[s.powered[0][k] as usize] <= t {
                            continue 'rows;
                        }
                        need |= 1 << you;
                    }
                } else {
                    if v <= t {
                        continue 'rows;
                    }
                    if me != NO && v - self.hit[s.powered[1][k] as usize] <= t {
                        need |= 1 << me;
                    }
                }
            }
            if need == 0 {
                return None;
            }
            if !all.iter().any(|m| m & !need == 0) {
                all.retain(|m| need & !m != 0);
                all.push(need);
            }
        }
        Some(all)
    }

    /// The pair of turns `i`, `j` played: is it over `t`?
    fn played(&mut self, c: &mut Ctx, i: usize, j: usize) -> bool {
        let v = if self.seat == c.x {
            let (g, w) = self.fold.cell(c, self.s, self.l[0], self.l[1], i, j);
            g + w.floor[0]
        } else {
            let (g, w) = self.fold.cell(c, self.s, self.l[1], self.l[0], j, i);
            w.floor[1] - g
        };
        v > self.t
    }

    /// Is side 0's turn `i` (its body, and what it aims at) over `t` against the turn `j`?
    /// `kept`: the rows for this body and `j` when side 0's shot flies on.
    fn over(&mut self, c: &mut Ctx, i: usize, j: usize, kept: &mut Vec<(u32, u32, bool, Option<Needs>)>) -> bool {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let ((a, aim), (b, bim)) = (self.fold.of[za][i], self.fold.of[zb][j]);
        let n = self.duel(c, a as usize, b as usize);
        if self.duels[n].as_ref().unwrap().st.is_none() {
            return self.played(c, i, j);
        }
        let fired = aim.is_some() as usize | (bim.is_some() as usize) << 1;
        let mine = aim.map_or(Does::Later(0), |p| self.does(c, 0, a as usize, b as usize, p));
        if let (Does::Later(on), Some(k)) = (mine, kept.iter().find(|k| k.0 == a as u32 && k.1 == j as u32 && k.2 == aim.is_some())) {
            return k.3.as_ref().is_none_or(|l| l.iter().any(|m| m & !on == 0));
        }
        let yours = bim.map_or(Does::Later(0), |p| self.does(c, 1, a as usize, b as usize, p));
        let mut t = self.t - self.duels[n].as_ref().unwrap().gain;
        let mut add = [0, 0];
        match yours {
            Does::Odd => return self.played(c, i, j),
            Does::Now => t -= self.now(c, n, 1, i, j),
            Does::Later(on) => add[1] = on,
        }
        match mine {
            Does::Odd => self.played(c, i, j),
            Does::Now => {
                t -= self.now(c, n, 0, i, j);
                self.needs(c, n, fired, t, add, 0).is_none()
            }
            Does::Later(on) => {
                let l = self.needs(c, n, fired, t, add, 0);
                let v = l.as_ref().is_none_or(|l| l.iter().any(|m| m & !on == 0));
                kept.push((a as u32, j as u32, aim.is_some(), l));
                v
            }
        }
    }

    /// The first turn of the other that keeps side 0's turn `i` at `t` or under, if there is one.
    fn answer(&mut self, c: &mut Ctx, i: usize) -> Option<usize> {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (a, aim) = self.fold.of[za][i];
        let a = a as usize;
        for b in 0..self.shots[1].len() {
            // (its turn without a shot, which is on every list)
            let bare = self.fold.of[zb].iter().position(|q| q.0 as usize == b && q.1.is_none());
            let n = self.duel(c, a, b);
            let shots = std::mem::take(&mut self.shots[1][b]);
            let slab = self.duels[n].as_ref().unwrap().st.is_some();
            let fired = aim.is_some() as usize;
            let mine = if slab { aim.map_or(Does::Later(0), |p| self.does(c, 0, a, b, p)) } else { Does::Odd };
            let found = if let (true, false, Some(j)) = (slab, matches!(mine, Does::Odd), bare) {
                let mut t = self.t - self.duels[n].as_ref().unwrap().gain;
                let mut add = [0, 0];
                match mine {
                    Does::Now => t -= self.now(c, n, 0, i, j),
                    Does::Later(on) => add[0] = on,
                    Does::Odd => unreachable!(),
                }
                if self.needs(c, n, fired, t, add, 1).is_some_and(|l| l.is_empty()) {
                    Some(j)
                } else if shots.is_empty() {
                    None
                } else {
                    let rows = self.needs(c, n, fired | 2, t, add, 1);
                    // (a hit in this tick is another threshold)
                    let mut hurt: Option<bool> = None;
                    let mut found = None;
                    for (j, p) in &shots {
                        let down = match self.does(c, 1, a, b, *p) {
                            Does::Later(on) => rows.as_ref().is_some_and(|l| l.iter().all(|m| m & on != 0)),
                            Does::Now => {
                                if hurt.is_none() {
                                    let v = self.now(c, n, 1, i, *j as usize);
                                    hurt = Some(self.needs(c, n, fired | 2, t - v, add, 1).is_some_and(|l| l.is_empty()));
                                }
                                hurt.unwrap()
                            }
                            Does::Odd => !self.played(c, i, *j as usize),
                        };
                        if down {
                            found = Some(*j as usize);
                            break;
                        }
                    }
                    found
                }
            } else {
                bare.into_iter().chain(shots.iter().map(|q| q.0 as usize)).find(|j| !self.played(c, i, *j))
            };
            self.shots[1][b] = shots;
            if found.is_some() || c.stop {
                return found;
            }
        }
        None
    }
}

/// `pure_two` when only one thing is asked: can `seat` guarantee more than `alpha`? What a
/// shot does in the last tick is read off the tiles it crosses, on the game of that tick with
/// nothing in the air (`Slab`), so the shots of one move are answered together.
fn pure_two_quick(c: &mut Ctx, seat: usize, s: &State, k: Spot, hint: Option<RawTurn>, alpha: i32) -> i32 {
    let (mut mine, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, seat, 2, &mut mine);
    turns(c.e, s, 1 - seat, 2, &mut theirs);
    let fold = Fold::new(c, if seat == c.x { [&mine, &theirs] } else { [&theirs, &mine] }, 2);
    let rules = c.last.unwrap().rules;
    let gun = c.e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(0);
    let hit = [false, true].map(|p| rules.hit(c.e.rules.attacks[gun].damage, p));
    let mut b = Brink { seat, s, l: [&mine, &theirs], fold, shots: Default::default(), duels: Vec::new(), t: alpha, hit, gun };
    for z in 0..2 {
        let y = b.side(c, z);
        b.shots[z] = vec![Vec::new(); b.fold.bodies[y].len()];
        for (i, (body, aim)) in b.fold.of[y].iter().enumerate() {
            if let Some(p) = aim {
                b.shots[z][*body as usize].push((i as u32, *p));
            }
        }
    }
    b.duels.resize_with(b.shots[0].len() * b.shots[1].len(), || None);
    let mut lately = std::mem::take(&mut c.kill[2][seat]);
    // the answers that did it lately, as places in the list
    let mut down: Vec<usize> = lately[1].iter().filter_map(|t| theirs.iter().position(|q| q == t)).collect();
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let first: Vec<usize> = hint.iter().chain(&lately[0]).filter_map(|t| mine.iter().position(|q| q == t)).collect();
    let mut kept = Vec::new();
    let mut best = None;
    'mine: for (n, i) in first.iter().copied().chain(0..mine.len()).enumerate() {
        if n >= first.len() && first.contains(&i) || n < first.len() && first[..n].contains(&i) {
            continue;
        }
        for q in 0..down.len() {
            if !b.over(c, i, down[q], &mut kept) {
                if q > 0 {
                    down[..=q].rotate_right(1);
                }
                continue 'mine;
            }
        }
        match b.answer(c, i) {
            Some(j) => {
                note(&mut lately[1], theirs[j]);
                down.insert(0, j);
                down.truncate(KILLERS);
            }
            None => {
                best = Some(i);
                break;
            }
        }
    }
    if let Some(i) = best {
        note(&mut lately[0], mine[i]);
    }
    if let Some(j) = down.first() {
        note(&mut lately[1], theirs[*j]);
    }
    c.kill[2][seat] = lately;
    let (v, flag) = if best.is_some() { (alpha + 1, 1) } else { (alpha, 2) };
    if SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        let had = c.kill[2][seat].clone();
        let w = pure_two(c, seat, s, k, hint, alpha, alpha + 1);
        c.kill[2][seat] = had;
        let wrong = (w > alpha) != best.is_some();
        if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
            eprintln!("SLAB WRONG: over {alpha}? {:?} v {w} for fighter {} at {:?}", best.map(|i| mine[i]), seat + 1, s);
        }
    }
    k.keep(c, seat, s, PEntry { v, flag, best: best.map(|i| mine[i]) });
    v
}

/// --slab-check 1: every bound two ticks from the end is also searched the plain way
static SLAB_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `pure` three or more ticks from the end: no pair is played before it is needed. An answer
/// that has refuted a turn lately is tried first; if none does, the answers go in the order of
/// what they are worth one tick on. The turns too, against the two answers in front.
fn pure_deep(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    let (mut mine, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, seat, r, &mut mine);
    turns(c.e, s, 1 - seat, r, &mut theirs);
    let ours = seat == c.x;
    let sign = if ours { 1 } else { -1 };
    let mut kids = if ours { Kids::new(c, &mine, &theirs, r) } else { Kids::new(c, &theirs, &mine, r) };
    macro_rules! kid {
        ($m:expr, $t:expr) => {
            if ours { kids.at(c, s, &mine, &theirs, $m as usize, $t as usize) } else { kids.at(c, s, &theirs, &mine, $t as usize, $m as usize) }
        };
    }
    let hint = hint.or_else(|| Spot::of(c, seat, s, r - 1).bound(c, seat, s).and_then(|e| e.best));
    let front = |l: &[RawTurn], first: &[RawTurn]| -> (Vec<u32>, usize) {
        let mut o: Vec<u32> = (0..l.len() as u32).collect();
        let mut n = 0;
        for t in first {
            if let Some(i) = o[n..].iter().position(|q| l[*q as usize] == *t) {
                o[n..=n + i].rotate_right(1);
                n += 1;
            }
        }
        (o, n)
    };
    let mut lately = std::mem::take(&mut c.kill[r as usize][seat]);
    if let Some(h) = hint {
        lately[0].insert(0, h);
    }
    let (mut on_mine, known_mine) = front(&mine, &lately[0]);
    let (mut on_theirs, mut known_theirs) = front(&theirs, &lately[1]);
    if hint.is_some() {
        lately[0].remove(0);
    }
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    let mut rest: Vec<(i32, u32)> = Vec::new();
    for at in 0..on_mine.len() {
        if at == known_mine && on_mine.len() - at > 1 {
            // the turns not met lately: the best against the first answers first
            let mut order: Vec<(i32, u32)> = Vec::with_capacity(on_mine.len() - at);
            for m in &on_mine[at..] {
                let mut v = INF;
                for t in &on_theirs[..on_theirs.len().min(2)] {
                    let n = kid!(*m, *t);
                    v = v.min(sign * (kids.list[n].g + kids.near(c, n) as i32));
                }
                order.push((-v, *m));
            }
            order.sort_by_key(|k| k.0);
            for (o, k) in on_mine[at..].iter_mut().zip(&order) {
                *o = k.1;
            }
        }
        let m = on_mine[at];
        let mut v = INF;
        let mut by = None;
        for i in 0..known_theirs {
            let n = kid!(m, on_theirs[i]);
            let d = sign * kids.list[n].g;
            v = v.min(d + kids.bound(c, seat, n, a - d, beta.min(v) - d));
            if v <= a || c.stop {
                by = Some(i);
                break;
            }
        }
        if by.is_none() {
            rest.clear();
            for i in known_theirs..on_theirs.len() {
                let n = kid!(m, on_theirs[i]);
                rest.push((sign * (kids.list[n].g + kids.near(c, n) as i32), i as u32));
            }
            rest.sort();
            for &(_, i) in &rest {
                let n = kid!(m, on_theirs[i as usize]);
                let d = sign * kids.list[n].g;
                v = v.min(d + kids.bound(c, seat, n, a - d, beta.min(v) - d));
                if v <= a || c.stop {
                    by = Some(i as usize);
                    break;
                }
            }
        }
        if c.stop {
            c.kill[r as usize][seat] = lately;
            return 0;
        }
        if let Some(i) = by {
            note(&mut lately[1], theirs[on_theirs[i] as usize]);
            on_theirs[..=i].rotate_right(1);
            known_theirs = known_theirs.max(1).max(if i >= known_theirs { known_theirs + 1 } else { 0 });
        }
        if v > best {
            best = v;
            best_turn = Some(mine[m as usize]);
        }
        a = a.max(best);
        if a >= beta {
            note(&mut lately[0], mine[m as usize]);
            break;
        }
    }
    c.kill[r as usize][seat] = lately;
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    best
}

/// how many of the turns met lately are tried first
const KILLERS: usize = 6;

/// A pair in 64 bits twice: where it leads and its gain with fighter `x`'s timers, and the
/// same with the other fighter's. Pairs that differ give different digests (but for chance).
#[inline]
fn pair_digest(p: &Pair, x: usize) -> (u64, u64) {
    let base = ((p.k >> 64) as u64 ^ (p.k as u64).rotate_left(32).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (p.g as u32 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    let with = |c: &Cds| {
        let mut h = base;
        for half in c.chunks_exact(4) {
            let w = (half[0] as u16 as u64) | (half[1] as u16 as u64) << 16 | (half[2] as u16 as u64) << 32 | (half[3] as u16 as u64) << 48;
            h = (h.rotate_left(27) ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        h ^ (h >> 29)
    };
    (with(&p.c[x]), with(&p.c[1 - x]))
}

/// The lines (rows, or columns) worth keeping: one of each set that lead to the same
/// situations against everything across, and with `waste` none that leads to the same
/// situations as another line only with the owner's timers no shorter. `own`: whose lines.
/// Returns the kept lines and, for every line, the kept line that stands for it.
/// `pairs` is the table (`nc` columns); the lines are its rows (`by_rows`) or its columns.
/// `dig` holds, for every pair, `pair_digest` of it with the timers of the fighter that is not the
/// lines' owner.
#[allow(clippy::too_many_arguments)]
fn reduce(lines: usize, across: &[usize], pairs: &[Pair], nc: usize, by_rows: bool, dig: &[u64], own: usize, merge: bool, waste: bool) -> (Vec<usize>, Vec<usize>) {
    if !merge {
        return ((0..lines).collect(), (0..lines).collect());
    }
    let at = |i: usize, j: usize| if by_rows { i * nc + j } else { j * nc + i };
    // group by everything but the owner's timers: lines with one signature, in the lines' order
    let mut sigs: Vec<(u128, usize)> = Vec::with_capacity(lines);
    for i in 0..lines {
        let mut h = Hsh(0x1234_5678_9ABC_DEF0, 0x0FED_CBA9_8765_4321);
        for j in across {
            h.add(dig[at(i, *j)] as i64);
        }
        sigs.push((h.out(), i));
    }
    sigs.sort_unstable();
    // the groups, in the order of their first lines
    let mut groups: Vec<(usize, usize, usize)> = Vec::new();
    let mut a = 0;
    while a < sigs.len() {
        let mut b = a + 1;
        while b < sigs.len() && sigs[b].0 == sigs[a].0 {
            b += 1;
        }
        groups.push((sigs[a].1, a, b));
        a = b;
    }
    groups.sort_unstable();
    let mut stands = vec![usize::MAX; lines];
    let mut kept = Vec::new();
    // -1: i's timers are all no longer than j's (i at least as good), 1: the reverse, 0: the same, 2: mixed
    let cmp = |i: usize, j: usize| -> i32 {
        let (mut le, mut ge) = (true, true);
        for a in across {
            let (p, q) = (&pairs[at(i, *a)], &pairs[at(j, *a)]);
            for k in 0..NCD {
                if p.c[own][k] < q.c[own][k] {
                    ge = false;
                }
                if p.c[own][k] > q.c[own][k] {
                    le = false;
                }
            }
        }
        match (le, ge) {
            (true, true) => 0,
            (true, false) => -1,
            (false, true) => 1,
            _ => 2,
        }
    };
    let mut local: Vec<usize> = Vec::new();
    for &(_, from, to) in &groups {
        if to - from == 1 {
            // a line alone in its group stands for itself
            let i = sigs[from].1;
            stands[i] = i;
            kept.push(i);
            continue;
        }
        local.clear();
        for &(_, i) in &sigs[from..to] {
            let mut placed = false;
            for slot in local.iter_mut() {
                let r = cmp(i, *slot);
                if r == 0 || (waste && r == 1) {
                    // the same, or i is the wasteful one
                    stands[i] = *slot;
                    placed = true;
                    break;
                }
                if waste && r == -1 {
                    // i is at least as good: it takes the slot
                    let old = *slot;
                    *slot = i;
                    for s in stands.iter_mut() {
                        if *s == old {
                            *s = i;
                        }
                    }
                    stands[old] = i;
                    stands[i] = i;
                    placed = true;
                    break;
                }
            }
            if !placed {
                stands[i] = i;
                local.push(i);
            }
        }
        // a line that took a slot may also beat other slots: one more pass
        if waste && local.len() > 1 {
            let mut keep: Vec<usize> = Vec::new();
            for &i in &local {
                if let Some(j) = keep.iter().copied().find(|&j| matches!(cmp(i, j), 0 | 1)) {
                    for s in stands.iter_mut() {
                        if *s == i {
                            *s = j;
                        }
                    }
                } else {
                    keep.push(i);
                }
            }
            local = keep;
        }
        kept.extend(local.iter().copied());
    }
    kept.sort_unstable();
    (kept, stands)
}

/// --groups 0: every shot is tried by itself
static GROUPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn shoots(e: &Engine, t: &RawTurn) -> bool {
    matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }))
}

/// The most hp a shot fired now by fighter `i` can add over `r` ticks to what its move alone is
/// worth: what one hit takes. With the shot in the air the other can still play as if there were
/// none, and then loses that much more at most (a heal only gives some of it back). That holds
/// as long as the other cannot die: the game would end, and with it the hits it still had to
/// give. None: not sure here, or no shot.
fn shot_worth(e: &Engine, s: &State, i: usize, r: u32) -> Option<f64> {
    if !e.rules.attacks.iter().enumerate().any(|(n, a)| s.fighters[i].cd_attack[n] == 0 && matches!(a.kind, AttackKind::Projectile { .. })) {
        return None;
    }
    let (shot, most) = harm(e, s, i, r);
    (s.fighters[1 - i].hp > most).then_some(shot as f64)
}

/// The most that shots of fighter `i` that are in the air already add over `r` ticks: as many as it can have
/// fired before in a solve of `depth` ticks. None: the other may not live through it.
fn hit_worth(e: &Engine, s: &State, i: usize, r: u32, depth: u32) -> Option<f64> {
    let cooldown = e.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Projectile { .. })).map_or(1, |a| a.cooldown.max(1));
    let (shot, most) = harm(e, s, i, r);
    let hits = (1 + (depth.max(1) as i32 - 1) / cooldown) * shot;
    (s.fighters[1 - i].hp > most + hits).then_some(hits as f64)
}

/// The table of cells of one situation, NaN where not known yet. Few cells are ever asked for,
/// so a thread keeps its tables and wipes only what was written.
struct Cells {
    v: Vec<f64>,
    set: Vec<u32>,
}

thread_local!(static SPARE: std::cell::RefCell<Vec<(Vec<f64>, Vec<u32>)>> = const { std::cell::RefCell::new(Vec::new()) });

impl Cells {
    fn new(n: usize) -> Cells {
        let (mut v, set) = SPARE.with(|s| s.borrow_mut().pop()).unwrap_or_default();
        if v.len() < n {
            v.resize(n, f64::NAN);
        }
        Cells { v, set }
    }

    #[inline]
    fn get(&self, i: usize) -> f64 {
        self.v[i]
    }

    #[inline]
    fn put(&mut self, i: usize, v: f64) {
        self.v[i] = v;
        self.set.push(i as u32);
    }
}

impl Drop for Cells {
    fn drop(&mut self) {
        for i in &self.set {
            self.v[*i as usize] = f64::NAN;
        }
        self.set.clear();
        let kept = (std::mem::take(&mut self.v), std::mem::take(&mut self.set));
        let _ = SPARE.try_with(|s| s.borrow_mut().push(kept));
    }
}

/// One cell a left-out turn is tested on: the odds the other side plays it with, the pair of
/// turns and where the cell is in the table.
struct Meet {
    odds: f64,
    ours: RawTurn,
    theirs: RawTurn,
    at: usize,
}

/// The worth of `s` over `r` ticks when it is already known.
fn known(c: &mut Ctx, s: &State, r: u32) -> Option<f64> {
    if let Some(n) = c.near {
        let w = n.worths.get(c.win.key(s, c.x, r).0);
        c.n.shared += w.is_some() as u64;
        return w.map(|w| w.v);
    }
    let v = c.memo.get(&key(s, r)).map(|n| n.v);
    c.n.hits += v.is_some() as u64;
    v
}

/// Is a left-out turn of fighter `p` worth more than `need` to `p` against the other side's
/// mix (`on`, its cells)? None: certainly not. Else its worth to `p`, exactly. The cells not
/// known yet are first tried with their ceilings (what `p` could get if it knew the other's
/// turns from there on), which are far cheaper than their worths: when even those do not come
/// to more than `need`, the turn is out. Each cell gets a share of what is left up to `need`,
/// by its one-tick worth; one whose ceiling is over its share is solved. (`only`: nothing is
/// solved; where the ceilings do not settle it the answer is no number.)
fn beats(c: &mut Ctx, s: &State, r: u32, p: usize, on: &[Meet], cell: &mut Cells, need: f64, only: bool) -> Option<f64> {
    let sign = if p == c.x { 1.0 } else { -1.0 };
    let here = lead(s, c.x);
    let mut sum = 0.0;
    // a cell not known yet: which, the situation there, the tick's gain, its one-tick worth to p
    struct Open {
        n: usize,
        st: State,
        g: i32,
        near: f64,
    }
    let mut open: Vec<Open> = Vec::new();
    for (n, m) in on.iter().enumerate() {
        if cell.get(m.at).is_nan() {
            let st = step(c, s, m.ours, m.theirs);
            let g = lead(&st, c.x) - here;
            if st.result.is_some() {
                cell.put(m.at, g as f64);
            } else if let Some(v) = known(c, &st, r - 1) {
                cell.put(m.at, g as f64 + v);
            } else {
                let near = one_tick(c, &st).map(|w| sign * w.v).unwrap_or(0.0);
                open.push(Open { n, st, g, near });
                continue;
            }
        }
        sum += m.odds * sign * cell.get(m.at);
    }
    open.sort_by(|a, b| on[b.n].odds.total_cmp(&on[a.n].odds));
    let mut capped: Vec<usize> = Vec::new();
    for i in 0..open.len() {
        // what is left for the open cells, shared out evenly over their one-tick worths
        let (mut odds, mut guess) = (0.0, 0.0);
        for o in &open[i..] {
            odds += on[o.n].odds;
            guess += on[o.n].odds * (sign * o.g as f64 + o.near);
        }
        let more = (need - sum - guess) / odds;
        let o = &open[i];
        let m = &on[o.n];
        let t = (o.near + more).floor() as i32;
        // ceiling <= t  <=>  what the other can guarantee >= -t
        let low = pure(c, 1 - p, &o.st, r - 1, -t - 1, -t);
        if c.stop {
            return None;
        }
        if low >= -t {
            sum += m.odds * (sign * o.g as f64 - low as f64);
            capped.push(i);
            continue;
        }
        if only {
            return Some(f64::NAN);
        }
        c.n.kids += 1;
        let v = value(c, &o.st, r - 1);
        if c.stop {
            return None;
        }
        cell.put(m.at, o.g as f64 + v);
        sum += m.odds * sign * cell.get(m.at);
    }
    if sum <= need {
        c.n.cut += 1;
        return None;
    }
    if only {
        return Some(f64::NAN);
    }
    c.n.tested += 1;
    for i in capped {
        let o = &open[i];
        c.n.kids += 1;
        let v = value(c, &o.st, r - 1);
        if c.stop {
            return None;
        }
        cell.put(on[o.n].at, o.g as f64 + v);
    }
    Some(on.iter().map(|m| m.odds * sign * cell.get(m.at)).sum())
}

/// `beats` where the situations of the pairs are kept (`Kids`): the pair of a cell is `i`, `j` in
/// the lists, and each situation is played, looked up, bounded and solved once.
fn beats_kids(c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], kids: &mut Kids, p: usize, on: &[(f64, usize, usize)], need: f64, only: bool) -> Option<f64> {
    let sign = if p == c.x { 1.0 } else { -1.0 };
    let mut sum = 0.0;
    // the cells not known yet: odds, situation, its one-tick worth to p with the tick's gain
    let mut open: Vec<(f64, usize, f64)> = Vec::new();
    let mut all: Vec<(f64, usize)> = Vec::with_capacity(on.len());
    for &(w, i, j) in on {
        let n = kids.at(c, s, lists[0], lists[1], i, j);
        all.push((w, n));
        match kids.known(c, n) {
            Some(v) => sum += w * sign * (kids.list[n].g as f64 + v),
            None => {
                let near = kids.near(c, n);
                open.push((w, n, sign * (kids.list[n].g as f64 + near)));
            }
        }
    }
    open.sort_by(|a, b| b.0.total_cmp(&a.0));
    for i in 0..open.len() {
        let (mut odds, mut guess) = (0.0, 0.0);
        for o in &open[i..] {
            odds += o.0;
            guess += o.0 * o.2;
        }
        let more = (need - sum - guess) / odds;
        let (w, n, near) = open[i];
        let g = sign as i32 * kids.list[n].g;
        // (its worth may have been solved for an earlier cell of this row)
        if let Some(v) = kids.known(c, n) {
            sum += w * (g as f64 + sign * v);
            continue;
        }
        let t = (near - g as f64 + more).floor() as i32;
        // ceiling <= t  <=>  what the other can guarantee >= -t
        let low = kids.bound(c, 1 - p, n, -t - 1, -t);
        if c.stop {
            return None;
        }
        if low >= -t {
            sum += w * (g - low) as f64;
            continue;
        }
        if only {
            return Some(f64::NAN);
        }
        let v = kids.worth(c, n);
        if c.stop {
            return None;
        }
        sum += w * (g as f64 + sign * v);
    }
    if sum <= need {
        c.n.cut += 1;
        return None;
    }
    if only {
        return Some(f64::NAN);
    }
    c.n.tested += 1;
    let mut sum = 0.0;
    for (w, n) in all {
        let v = kids.worth(c, n);
        if c.stop {
            return None;
        }
        sum += w * sign * (kids.list[n].g as f64 + v);
    }
    Some(sum)
}

/// `value` two or more ticks from the end, when the last tick is looked up: a pair of turns is
/// played only when its cell is asked for. It starts from one good turn a side (or those that
/// were right one tick shallower) and puts back what does better, so most pairs never are.
fn lean(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    c.n.nodes += 1;
    c.n.rows += nr as u64;
    c.n.cols += nc as u64;
    let mut fold = (r == 2).then(|| Fold::new(c, [&ours, &theirs], 2));
    let mut kids = (r > 2).then(|| Kids::new(c, &ours, &theirs, r));
    // the most a shot of ours, and of theirs, adds to its move
    let hit = if r > 2 && GROUPS.load(std::sync::atomic::Ordering::Relaxed) { [shot_worth(c.e, s, c.x, r), shot_worth(c.e, s, 1 - c.x, r)] } else { [None; 2] };
    let mut cell = Cells::new(nr * nc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let v = if let Some(f) = &mut fold {
                    c.n.kids += 1;
                    let (g, w) = f.cell(c, s, &ours, &theirs, i, j);
                    g as f64 + w.v
                } else {
                    let k = kids.as_mut().unwrap();
                    let n = k.at(c, s, &ours, &theirs, i, j);
                    let v = k.known(c, n).unwrap_or_else(|| k.worth(c, n));
                    k.list[n].g as f64 + v
                };
                cell.put(i * nc + j, v);
            }
            cell.get(i * nc + j)
        }};
    }
    let (mut rr, mut cc): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    if let Some(n) = c.memo.get(&key(s, r - 1)) {
        rr.extend(n.xs.iter().filter_map(|t| ours.iter().position(|q| *q == t.0)));
        cc.extend(n.ys.iter().filter_map(|t| theirs.iter().position(|q| *q == t.0)));
    }
    // else the turn the bound search found best here, or lately
    for (seat, l, on) in [(c.x, &ours, &mut rr), (1 - c.x, &theirs, &mut cc)] {
        if on.is_empty() {
            let best = Spot::of(c, seat, s, r).bound(c, seat, s).and_then(|e| e.best);
            let i = best.iter().chain(c.kill[(r as usize).min(LONG)][seat][0].iter()).find_map(|t| l.iter().position(|q| q == t));
            on.push(i.unwrap_or(0));
        }
    }
    loop {
        let mut m = vec![0.0; rr.len() * cc.len()];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                m[a * cc.len() + b] = at!(*i, *j);
                if c.stop {
                    return None;
                }
            }
        }
        c.n.lps += 1;
        let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
        // every turn left out, against the other side's mix: put back the best that does better
        let mut best = [(None, gv + 1e-7), (None, -(gv - 1e-7))];
        for (z, n) in [(0, nr), (1, nc)] {
            let (own, other, odds) = if z == 0 { (&rr, &cc, &gy) } else { (&cc, &rr, &gx) };
            let sign = if z == 0 { 1.0 } else { -1.0 };
            // the shots of the move last looked at cannot make it good enough
            let mut idle = false;
            for q in 0..n {
                let t = if z == 0 { ours[q] } else { theirs[q] };
                if let Some(worth) = hit[z] {
                    if t.attack == AttackIn::None {
                        let on: Vec<(f64, usize, usize)> = other.iter().zip(odds).filter(|k| *k.1 > 1e-12).map(|(o, w)| if z == 0 { (*w, q, *o) } else { (*w, *o, q) }).collect();
                        idle = beats_kids(c, s, [&ours, &theirs], kids.as_mut().unwrap(), if z == 0 { c.x } else { 1 - c.x }, &on, best[z].1 - worth, true).is_none();
                        if c.stop {
                            return None;
                        }
                        c.n.idle += idle as u64;
                    }
                    if idle && (t.attack == AttackIn::None || shoots(c.e, &t)) {
                        continue;
                    }
                }
                if own.contains(&q) {
                    continue;
                }
                let met = other.iter().zip(odds).filter(|k| *k.1 > 1e-12);
                let u = if r == 2 {
                    let mut u = 0.0;
                    for (o, w) in met {
                        u += w * if z == 0 { at!(q, *o) } else { at!(*o, q) };
                    }
                    Some(sign * u)
                } else {
                    let on: Vec<(f64, usize, usize)> = met.map(|(o, w)| if z == 0 { (*w, q, *o) } else { (*w, *o, q) }).collect();
                    beats_kids(c, s, [&ours, &theirs], kids.as_mut().unwrap(), if z == 0 { c.x } else { 1 - c.x }, &on, best[z].1, false)
                };
                if c.stop {
                    return None;
                }
                if let Some(u) = u.filter(|u| *u > best[z].1) {
                    best[z] = (Some(q), u);
                }
            }
        }
        if best[0].0.is_none() && best[1].0.is_none() {
            c.n.rows_used += rr.len() as u64;
            c.n.cols_used += cc.len() as u64;
            let xs = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-9).map(|k| (ours[*k.0], *k.1 as f32)).collect();
            let ys = cc.iter().zip(&gy).filter(|k| *k.1 > 1e-9).map(|k| (theirs[*k.0], *k.1 as f32)).collect();
            return Some(Node { v: gv, xs, ys });
        }
        rr.extend(best[0].0);
        cc.extend(best[1].0);
        c.n.put_back += best.iter().filter(|b| b.0.is_some()).count() as u64;
    }
}

/// What `s` is worth to us over `r` ticks when each tick both choose without seeing the other's turn.
fn value(c: &mut Ctx, s: &State, r: u32) -> f64 {
    if r == 0 || s.result.is_some() || c.stop {
        return 0.0;
    }
    let k = key(s, r);
    if let Some(n) = c.memo.get(&k) {
        c.n.hits += 1;
        return n.v;
    }
    let shared = c.near.filter(|_| r < c.depth).map(|n| (n, c.win.key(s, c.x, r).0));
    if let Some((n, wk)) = shared {
        if let Some(w) = n.worths.get(wk) {
            c.n.shared += 1;
            c.memo.insert(k, Node { v: w.v, xs: Vec::new(), ys: Vec::new() });
            return w.v;
        }
    }
    if let Some(n) = stored(c, s, r) {
        let v = n.v;
        c.memo.insert(k, n);
        return v;
    }
    if let Some(n) = from_mill(c, s, r) {
        let v = n.v;
        keep(c, s, r, v, &n.xs, &n.ys);
        c.memo.insert(k, n);
        return v;
    }
    if c.plain && !c.full {
        // floor and ceiling: where they agree that is the worth, and each side has one right turn
        let lo = pure(c, c.x, s, r, -INF, INF);
        let hi = -pure(c, 1 - c.x, s, r, -INF, INF);
        if c.stop {
            return 0.0;
        }
        if lo == hi {
            c.n.plain += 1;
            let xs = c.pure[c.x].get(&k).and_then(|e| e.best).map(|t| vec![(t, 1.0)]).unwrap_or_default();
            let ys = c.pure[1 - c.x].get(&k).and_then(|e| e.best).map(|t| vec![(t, 1.0)]).unwrap_or_default();
            keep(c, s, r, lo as f64, &xs, &ys);
            c.memo.insert(k, Node { v: lo as f64, xs, ys });
            return lo as f64;
        }
    }
    if c.last.is_some() && (r == 1 && !c.full || r > 1 && c.gpu.is_none()) {
        let n = match c.last.filter(|_| r == 1) {
            Some(l) => last(c, &l, s),
            None => match lean(c, s, r) {
                Some(n) => n,
                None => return 0.0,
            },
        };
        let v = n.v;
        keep(c, s, r, v, &n.xs, &n.ys);
        if let Some((near, wk)) = shared {
            near.worths.put(wk, Worth { v, floor: [0; 2] });
            near.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
        }
        c.memo.insert(k, n);
        return v;
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    let here = lead(s, c.x);
    let mut pairs: Vec<Pair> = Vec::with_capacity(nr * nc);
    if !gpu_pairs(c, s, r, &ours, &theirs, &mut pairs) {
        for o in &ours {
            for t in &theirs {
                let st = step(c, s, *o, *t);
                let (kb, cds) = parts(&st, r - 1);
                pairs.push(Pair { k: kb, g: lead(&st, c.x) - here, c: cds });
            }
        }
    }
    let all_cols: Vec<usize> = (0..nc).collect();
    // every pair's digest with their timers (to merge our rows) and with ours (their columns)
    let (mut dig_r, mut dig_c): (Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new());
    if c.merge {
        dig_r.reserve_exact(pairs.len());
        dig_c.reserve_exact(pairs.len());
        for p in &pairs {
            let (a, b) = pair_digest(p, c.x);
            dig_r.push(b);
            dig_c.push(a);
        }
    }
    let (rows, row_of) = reduce(nr, &all_cols, &pairs, nc, true, &dig_r, c.x, c.merge, c.waste);
    let (cols, col_of) = reduce(nc, &rows, &pairs, nc, false, &dig_c, 1 - c.x, c.merge, c.waste);
    let (mr, mc) = (rows.len(), cols.len());
    c.n.nodes += 1;
    c.n.rows += nr as u64;
    c.n.cols += nc as u64;
    c.n.rows_merged += mr as u64;
    c.n.cols_merged += mc as u64;
    // a cell: the gain of the tick plus what the situation it leads to is worth
    let mut cell = Cells::new(mr * mc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * mc + j).is_nan() {
                let p = pairs[rows[i] * nc + cols[j]];
                let v = if r == 1 {
                    p.g as f64
                } else {
                    let ck = whole(p.k, &p.c);
                    let below = match c.memo.get(&ck) {
                        Some(n) => {
                            c.n.hits += 1;
                            n.v
                        }
                        None => {
                            let st = step(c, s, ours[rows[i]], theirs[cols[j]]);
                            c.n.kids += 1;
                            // (a last tick is not kept in this solve's own table: the lookup has it)
                            match if r == 2 { one_tick(c, &st) } else { None } {
                                Some(w) => w.v,
                                None => value(c, &st, r - 1),
                            }
                        }
                    };
                    p.g as f64 + below
                };
                cell.put(i * mc + j, v);
            }
            cell.get(i * mc + j)
        }};
    }
    let (v, x, y, used_r, used_c): (f64, Vec<f64>, Vec<f64>, Vec<usize>, Vec<usize>);
    if c.full || r == 1 || (mr <= 2 && mc <= 2) {
        let mut m = vec![0.0; mr * mc];
        for i in 0..mr {
            for j in 0..mc {
                m[i * mc + j] = at!(i, j);
                if c.stop {
                    return 0.0;
                }
            }
        }
        c.n.lps += 1;
        let (gv, gx, gy) = lp_game(&m, mr, mc);
        (v, x, y, used_r, used_c) = (gv, gx, gy, (0..mr).collect(), (0..mc).collect());
    } else {
        // start from the turns each side used one tick shallower (else from the one-tick game)
        let pos_r = |a: usize| rows.iter().position(|q| *q == row_of[a]);
        let pos_c = |b: usize| cols.iter().position(|q| *q == col_of[b]);
        let (mut rr, mut cc): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        if let Some(n) = c.memo.get(&key(s, r - 1)) {
            for (t, _) in &n.xs {
                if let Some(i) = ours.iter().position(|q| q == t).and_then(pos_r) {
                    if !rr.contains(&i) {
                        rr.push(i);
                    }
                }
            }
            for (t, _) in &n.ys {
                if let Some(j) = theirs.iter().position(|q| q == t).and_then(pos_c) {
                    if !cc.contains(&j) {
                        cc.push(j);
                    }
                }
            }
        }
        if rr.is_empty() || cc.is_empty() {
            let mut m = vec![0.0; mr * mc];
            for i in 0..mr {
                for j in 0..mc {
                    m[i * mc + j] = pairs[rows[i] * nc + cols[j]].g as f64;
                }
            }
            let (_, gx, gy) = lp_game(&m, mr, mc);
            rr = (0..mr).filter(|i| gx[*i] > 1e-9).collect();
            cc = (0..mc).filter(|j| gy[*j] > 1e-9).collect();
            if rr.is_empty() {
                rr.push(0);
            }
            if cc.is_empty() {
                cc.push(0);
            }
        }
        // a turn is tested by a bound only where that is cheaper than the answer itself: with the
        // last tick looked up it is not, one tick from it
        let bound = c.bound && !(r == 2 && c.last.is_some());
        loop {
            let mut m = vec![0.0; rr.len() * cc.len()];
            for (a, i) in rr.iter().enumerate() {
                for (b, j) in cc.iter().enumerate() {
                    m[a * cc.len() + b] = at!(*i, *j);
                    if c.stop {
                        return 0.0;
                    }
                }
            }
            c.n.lps += 1;
            let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
            // every turn left out, against the other side's mix: put back the best that does better
            let (mut best_r, mut gain_r) = (None, gv + 1e-7);
            for i in 0..mr {
                if rr.contains(&i) {
                    continue;
                }
                if bound {
                    let on: Vec<Meet> = cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| {
                        Meet { odds: *w, ours: ours[rows[i]], theirs: theirs[cols[*j]], at: i * mc + j }
                    }).collect();
                    let got = beats(c, s, r, c.x, &on, &mut cell, gain_r, false);
                    if c.stop {
                        return 0.0;
                    }
                    if let Some(u) = got {
                        if u > gain_r {
                            (best_r, gain_r) = (Some(i), u);
                        }
                    }
                    continue;
                }
                let mut u = 0.0;
                for (b, j) in cc.iter().enumerate() {
                    if gy[b] > 1e-12 {
                        u += gy[b] * at!(i, *j);
                        if c.stop {
                            return 0.0;
                        }
                    }
                }
                if u > gain_r {
                    (best_r, gain_r) = (Some(i), u);
                }
            }
            let (mut best_c, mut gain_c) = (None, gv - 1e-7);
            for j in 0..mc {
                if cc.contains(&j) {
                    continue;
                }
                if bound {
                    let on: Vec<Meet> = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| {
                        Meet { odds: *w, ours: ours[rows[*i]], theirs: theirs[cols[j]], at: i * mc + j }
                    }).collect();
                    let got = beats(c, s, r, 1 - c.x, &on, &mut cell, -gain_c, false);
                    if c.stop {
                        return 0.0;
                    }
                    if let Some(u) = got {
                        if -u < gain_c {
                            (best_c, gain_c) = (Some(j), -u);
                        }
                    }
                    continue;
                }
                let mut l = 0.0;
                for (a, i) in rr.iter().enumerate() {
                    if gx[a] > 1e-12 {
                        l += gx[a] * at!(*i, j);
                        if c.stop {
                            return 0.0;
                        }
                    }
                }
                if l < gain_c {
                    (best_c, gain_c) = (Some(j), l);
                }
            }
            if best_r.is_none() && best_c.is_none() {
                (v, x, y, used_r, used_c) = (gv, gx, gy, rr, cc);
                break;
            }
            if let Some(i) = best_r {
                rr.push(i);
                c.n.put_back += 1;
            }
            if let Some(j) = best_c {
                cc.push(j);
                c.n.put_back += 1;
            }
        }
    }
    if c.stop {
        return 0.0;
    }
    c.n.rows_used += used_r.len() as u64;
    c.n.cols_used += used_c.len() as u64;
    let xs: Vec<(RawTurn, f32)> = used_r.iter().zip(&x).filter(|k| *k.1 > 1e-9).map(|k| (ours[rows[*k.0]], *k.1 as f32)).collect();
    let ys: Vec<(RawTurn, f32)> = used_c.iter().zip(&y).filter(|k| *k.1 > 1e-9).map(|k| (theirs[cols[*k.0]], *k.1 as f32)).collect();
    keep(c, s, r, v, &xs, &ys);
    if let Some((n, wk)) = shared {
        n.worths.put(wk, Worth { v, floor: [0; 2] });
        n.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
    }
    c.memo.insert(k, Node { v, xs, ys });
    v
}

/// how often `gives_up` makes the turn be played
const SHARE: f64 = 1e-3;

/// What turn `t` gives up at `s` over `r` ticks against best play: 0 when some best way of
/// playing uses it, else the hp lost, a use, against the best answer that punishes it most (of
/// the best answers there are, all of which hold the worth). It is the game again with `t`
/// played one time in `1 / SHARE` whatever else is chosen: that game's worth is less by just as
/// much of the loss. `v`: the worth of `s` itself.
fn gives_up(c: &mut Ctx, s: &State, r: u32, t: RawTurn, v: f64) -> Option<f64> {
    // a turn of the best mix gives up nothing
    if c.memo.get(&key(s, r)).is_some_and(|n| n.xs.iter().any(|q| q.0 == t && q.1 > 1e-6)) {
        return Some(0.0);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    let set = ours.iter().position(|q| *q == t).unwrap_or_else(|| {
        ours.push(t);
        ours.len() - 1
    });
    let (nr, nc) = (ours.len(), theirs.len());
    let here = lead(s, c.x);
    let mut cell = Cells::new(nr * nc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let st = step(c, s, ours[i], theirs[j]);
                let v = (lead(&st, c.x) - here) as f64 + value(c, &st, r - 1);
                cell.put(i * nc + j, v);
            }
            cell.get(i * nc + j)
        }};
    }
    let (mut rr, mut cc) = match c.memo.get(&key(s, r)) {
        Some(n) => (n.xs.iter().filter_map(|t| ours.iter().position(|q| *q == t.0)).collect(), n.ys.iter().filter_map(|t| theirs.iter().position(|q| *q == t.0)).collect()),
        None => (Vec::new(), Vec::new()),
    };
    if rr.is_empty() {
        rr.push(0);
    }
    if cc.is_empty() {
        cc.push(0);
    }
    loop {
        let mut m = vec![0.0; rr.len() * cc.len()];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                m[a * cc.len() + b] = (1.0 - SHARE) * at!(*i, *j) + SHARE * at!(set, *j);
                if c.stop {
                    return None;
                }
            }
        }
        let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
        // our whole mix, and what `t`'s own share brings
        let mut mine: Vec<(usize, f64)> = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| (*i, w * (1.0 - SHARE))).collect();
        match mine.iter_mut().find(|k| k.0 == set) {
            Some(k) => k.1 += SHARE,
            None => mine.push((set, SHARE)),
        }
        let mut part = 0.0;
        for (j, w) in cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12) {
            part += w * at!(set, *j);
        }
        let mut best = [(None, (gv + 1e-7 - SHARE * part) / (1.0 - SHARE)), (None, -(gv - 1e-7))];
        for (z, n) in [(0, nr), (1, nc)] {
            for q in 0..n {
                if (if z == 0 { &rr } else { &cc }).contains(&q) {
                    continue;
                }
                let on: Vec<Meet> = if z == 0 {
                    cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| Meet { odds: *w, ours: ours[q], theirs: theirs[*j], at: q * nc + j }).collect()
                } else {
                    mine.iter().map(|(i, w)| Meet { odds: *w, ours: ours[*i], theirs: theirs[q], at: i * nc + q }).collect()
                };
                let u = beats(c, s, r, if z == 0 { c.x } else { 1 - c.x }, &on, &mut cell, best[z].1, false);
                if c.stop {
                    return None;
                }
                if let Some(u) = u.filter(|u| *u > best[z].1) {
                    best[z] = (Some(q), u);
                }
            }
        }
        if best[0].0.is_none() && best[1].0.is_none() {
            return Some((v - gv) / SHARE);
        }
        rr.extend(best[0].0);
        cc.extend(best[1].0);
    }
}

/// What our mix `mix` holds at `s` over `r` ticks against every turn of theirs: the least of
/// its worths against each. `None` when one of its turns cannot be played here.
fn holds(c: &mut Ctx, s: &State, r: u32, mix: &[(RawTurn, f32)]) -> Option<f64> {
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    if mix.is_empty() || mix.iter().any(|m| !ours.contains(&m.0)) {
        return None;
    }
    let here = lead(s, c.x);
    let total: f64 = mix.iter().map(|m| m.1 as f64).sum();
    let mut worst = f64::INFINITY;
    for t in &theirs {
        let mut u = 0.0;
        for (m, p) in mix {
            let st = step(c, s, *m, *t);
            u += (*p as f64 / total) * ((lead(&st, c.x) - here) as f64 + value(c, &st, r - 1));
            if c.stop {
                return None;
            }
        }
        worst = worst.min(u);
    }
    Some(worst)
}

/// A way of moving a whole position about the map: a turn or mirror about the centre
/// (`m` on the offsets from it) and then a shift.
#[derive(Clone, Copy)]
struct Move {
    m: [i32; 4],
    shift: P2,
}
type P2 = [i32; 2];

impl Move {
    fn tile(&self, c: P2, p: P2) -> P2 {
        let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
        [c[0] + self.m[0] * dx + self.m[1] * dy + self.shift[0], c[1] + self.m[2] * dx + self.m[3] * dy + self.shift[1]]
    }
    fn sub(&self, c: P2, p: P2) -> P2 {
        let k = SUB as i32;
        let (dx, dy) = (p[0] - c[0] * k, p[1] - c[1] * k);
        [c[0] * k + self.m[0] * dx + self.m[1] * dy + self.shift[0] * k, c[1] * k + self.m[2] * dx + self.m[3] * dy + self.shift[1] * k]
    }
    fn dir(&self, d: DirIn) -> DirIn {
        match d {
            DirIn::Dir(i) => {
                let v = DIR_VEC[i as usize];
                let w = [self.m[0] * v[0] + self.m[1] * v[1], self.m[2] * v[0] + self.m[3] * v[1]];
                DirIn::Dir(DIR_VEC.iter().position(|q| *q == w).unwrap_or(i as usize) as u8)
            }
            o => o,
        }
    }
    fn turn(&self, c: P2, t: RawTurn) -> RawTurn {
        let attack = match t.attack {
            AttackIn::Named { attack, target: TargetIn::Tile(p) } => AttackIn::Named { attack, target: TargetIn::Tile(self.tile(c, p)) },
            o => o,
        };
        RawTurn { mv: self.dir(t.mv), dash: self.dir(t.dash), attack, shout: t.shout }
    }
    /// The position moved; `None` when the map is not the same there (walls, pads) or a
    /// fighter would stand in a wall.
    fn state(&self, e: &Engine, s: &State) -> Option<State> {
        let c = e.map.center;
        let mut o = *s;
        if self.shift == [0, 0] {
            for y in 0..e.map.h {
                for x in 0..e.map.w {
                    if e.map.is_wall([x, y]) != e.map.is_wall(self.tile(c, [x, y])) {
                        return None;
                    }
                }
            }
            for (i, p) in e.map.pads.iter().enumerate() {
                let q = self.tile(c, p.pos);
                let j = e.map.pads.iter().position(|k| k.pos == q && k.kind == p.kind)?;
                o.pads[j] = s.pads[i];
            }
        }
        for f in o.fighters.iter_mut() {
            f.pos = self.tile(c, f.pos);
            if e.map.is_wall(f.pos) {
                return None;
            }
        }
        for i in 0..o.n_projectiles as usize {
            let p = &mut o.projectiles[i];
            p.origin = self.tile(c, p.origin);
            p.target = self.tile(c, p.target);
            p.pos = self.tile(c, p.pos);
            p.exact_pos = self.sub(c, p.exact_pos);
        }
        for i in 0..o.n_areas as usize {
            let a = &mut o.areas[i];
            a.pos = self.tile(c, a.pos);
            a.origin = self.tile(c, a.origin);
        }
        Some(o)
    }
}

fn cheb(a: P2, b: P2) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// How far the nearer fighter is from the nearest wall or map edge, the nearest pad, and the
/// zone's edge (tiles; walls looked for up to 9 away).
fn clear(e: &Engine, s: &State) -> [i32; 3] {
    let mut out = [9, 99, 99];
    for f in &s.fighters {
        for d in 1..9i32 {
            let mut hit = false;
            for y in -d..=d {
                for x in -d..=d {
                    if x.abs().max(y.abs()) == d && e.map.is_wall([f.pos[0] + x, f.pos[1] + y]) {
                        hit = true;
                    }
                }
            }
            if hit {
                out[0] = out[0].min(d);
                break;
            }
        }
        for p in &e.map.pads {
            out[1] = out[1].min(cheb(p.pos, f.pos));
        }
        out[2] = out[2].min(s.zone_radius - cheb(f.pos, e.map.center));
    }
    out
}

/// The pattern test: the position solved `d` ticks deep, then one detail changed at a time
/// and solved again. For each change: the new worth, and what the first position's answer
/// (moved along with the change) holds there; `loss` 0 means the same answer is still right.
fn vary(e: &Engine, x: usize, start: &State, d: u32, budget: f64, max_entries: usize, small: bool) -> serde_json::Value {
    let win = Window::new(e);
    let mut c = Ctx { e, win: &win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: None, kill: Default::default(), near: None, depth: 0 };
    let v0 = value(&mut c, start, d);
    if c.stop {
        return json!({ "stopped": true });
    }
    let mix: Vec<(RawTurn, f32)> = c.memo.get(&key(start, d)).map(|n| n.xs.clone()).unwrap_or_default();
    let base_secs = c.t0.elapsed().as_secs_f64();
    let same = Move { m: [1, 0, 0, 1], shift: [0, 0] };
    let mut list: Vec<(&str, String, State, Move, serde_json::Value)> = Vec::new();
    // 1. the 7 turns and mirrors of the map
    for (name, m) in [("turn 90", [0, -1, 1, 0]), ("turn 180", [-1, 0, 0, -1]), ("turn 270", [0, 1, -1, 0]), ("mirror x", [-1, 0, 0, 1]), ("mirror y", [1, 0, 0, -1]), ("diagonal", [0, 1, 1, 0]), ("other diagonal", [0, -1, -1, 0])] {
        if small && name != "turn 180" {
            continue;
        }
        let mv = Move { m, shift: [0, 0] };
        match mv.state(e, start) {
            Some(st) => list.push(("mirror", name.to_string(), st, mv, json!(null))),
            None => list.push(("mirror-none", name.to_string(), *start, same, json!(null))),
        }
    }
    // 2. the whole fight shifted
    let c0 = clear(e, start);
    for shift in [[1i32, 0], [-1, 0], [0, 1], [0, -1], [2, 0], [-2, 0], [0, 2], [0, -2], [1, 1], [-1, -1], [3, 0], [0, -3]] {
        if small && (shift[0].abs() + shift[1].abs() > 2 || shift[0] * shift[1] != 0 || shift == [2, 0] || shift == [0, 2]) {
            continue;
        }
        let mv = Move { m: [1, 0, 0, 1], shift };
        if let Some(st) = mv.state(e, start) {
            let c1 = clear(e, &st);
            list.push(("shift", format!("{},{}", shift[0], shift[1]), st, mv, json!({ "wall": c0[0].min(c1[0]), "pad": c0[1].min(c1[1]), "zone": c0[2].min(c1[2]) })));
        }
    }
    // 3. hp
    for who in 0..2 {
        for delta in [-1, -4, -8, -12, -24, -36] {
            let hp = start.fighters[who].hp;
            if hp + delta < 1 || (small && !matches!(delta, -4 | -12 | -36)) {
                continue;
            }
            let mut st = *start;
            st.fighters[who].hp = hp + delta;
            let hits = |h: i32| (h + 11) / 12;
            list.push(("hp", format!("{} {}", if who == x { "ours" } else { "theirs" }, delta), st, same, json!({ "same_hits": hits(hp) == hits(hp + delta), "hp": hp, "low": start.fighters[0].hp.min(start.fighters[1].hp) })));
        }
    }
    // 4. each shot and each frost in the air taken out
    for i in 0..start.n_projectiles as usize {
        let p = start.projectiles[i];
        let mut st = *start;
        for j in i..st.n_projectiles as usize - 1 {
            st.projectiles[j] = st.projectiles[j + 1];
        }
        st.n_projectiles -= 1;
        st.projectiles[st.n_projectiles as usize] = victris_engine::state::EMPTY_PROJECTILE;
        let victim = start.fighters[1 - p.owner as usize].pos;
        let (dir, to) = ([p.target[0] - p.origin[0], p.target[1] - p.origin[1]], [victim[0] - p.pos[0], victim[1] - p.pos[1]]);
        list.push(("shot", format!("{}", i), st, same, json!({ "ours": p.owner as usize == x, "dist": cheb(p.pos, victim), "left": p.max_travel - p.traveled, "toward": dir[0] * to[0] + dir[1] * to[1] > 0, "bounces": p.bounces_left })));
    }
    for i in 0..start.n_areas as usize {
        let a = start.areas[i];
        let mut st = *start;
        for j in i..st.n_areas as usize - 1 {
            st.areas[j] = st.areas[j + 1];
        }
        st.n_areas -= 1;
        st.areas[st.n_areas as usize] = victris_engine::state::EMPTY_AREA;
        let near = cheb(a.pos, start.fighters[0].pos).min(cheb(a.pos, start.fighters[1].pos));
        list.push(("area", format!("{}", i), st, same, json!({ "ours": a.owner as usize == x, "dist": near, "in": a.explodes_tick - start.tick, "radius": a.radius })));
    }
    let mut rows = Vec::new();
    for (kind, param, st, mv, info) in list {
        if kind == "mirror-none" {
            rows.push(json!({ "kind": kind, "param": param }));
            continue;
        }
        let v = value(&mut c, &st, d);
        if c.stop {
            rows.push(json!({ "kind": kind, "param": param, "stopped": true }));
            break;
        }
        let moved: Vec<(RawTurn, f32)> = mix.iter().map(|k| (mv.turn(e.map.center, k.0), k.1)).collect();
        let held = holds(&mut c, &st, d, &moved);
        if c.stop {
            rows.push(json!({ "kind": kind, "param": param, "stopped": true }));
            break;
        }
        rows.push(json!({ "kind": kind, "param": param, "worth": (v * 1000.0).round() / 1000.0, "legal": held.is_some(), "loss": held.map(|h| ((v - h) * 1000.0).round() / 1000.0), "info": info }));
    }
    json!({ "worth": (v0 * 1000.0).round() / 1000.0, "mix": mix.len(), "secs": base_secs, "all_secs": c.t0.elapsed().as_secs_f64(), "rows": rows, "ours": mix.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), k.1])).collect::<Vec<_>>() })
}

/// A replay's text; a `.gz` file is unpacked by `gzip -dc`.
fn replay_text(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(path).output().ok()?;
        String::from_utf8(out.stdout).ok()
    } else {
        std::fs::read_to_string(path).ok()
    }
}

/// How many different positions the listed games hold, by the store's fingerprint `d` ticks
/// deep (a position seen from either fighter is one position). Every tick with both fighters
/// alive counts. Printed for the ticks with the fighters within `close` tiles, for the rest,
/// and for all: positions, different fingerprints, how many positions stand alone, the
/// different fingerprints after the first 10 / 25 / 50 / 75 / 100% of the games (list order),
/// and of the positions in the last tenth of the games how many were already in the games
/// before.
fn count_prints(list: &str, d: u32, threads: usize, close: i32) {
    let files: Vec<String> = std::fs::read_to_string(list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    assert!(files.len() < 1 << 20, "at most a million games");
    let next = std::sync::atomic::AtomicUsize::new(0);
    // close and apart: fingerprint (top 44 bits) and game (20 bits) in one word
    let all: std::sync::Mutex<[Vec<u64>; 2]> = Default::default();
    let read = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                let mut mine: [Vec<u64>; 2] = Default::default();
                loop {
                    let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(path) = files.get(j) else { break };
                    let Some(text) = replay_text(path) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    let e = kept_engine(&r.engine);
                    let win = Window::new(e);
                    let mut s = e.new_match(r.seed);
                    for t in r.ticks.iter() {
                        if s.result.is_some() {
                            break;
                        }
                        if s.fighters[0].alive && s.fighters[1].alive {
                            let (pa, pb) = (s.fighters[0].pos, s.fighters[1].pos);
                            let far = (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs()) > close;
                            let k = win.key(&s, 0, d).0.min(win.key(&s, 1, d).0);
                            mine[far as usize].push(((k >> 84) as u64) << 20 | j as u64);
                        }
                        e.step(&mut s, &t.turns);
                    }
                    let n = read.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if n % 2000 == 0 {
                        eprintln!("{n} games read");
                    }
                }
                let mut a = all.lock().unwrap();
                for c in 0..2 {
                    a[c].append(&mut mine[c]);
                }
            });
        }
    });
    let mut every = all.into_inner().unwrap();
    let games = files.len() as u64;
    let cuts = [10u64, 25, 50, 75, 100];
    let mut sum = (0u64, 0u64, 0u64, [0u64; 5], 0u64, 0u64);
    for (c, name) in [(0usize, "close"), (1, "apart")] {
        let v = &mut every[c];
        v.sort_unstable();
        let positions = v.len() as u64;
        let (mut different, mut alone) = (0u64, 0u64);
        let mut by_cut = [0u64; 5];
        // of the positions in the last tenth of the games: all, and those whose fingerprint
        // an earlier game (before that tenth) already had
        let last = games - games / 10;
        let (mut late, mut late_known) = (0u64, 0u64);
        let mut i = 0;
        while i < v.len() {
            let mut k = i;
            while k < v.len() && v[k] >> 20 == v[i] >> 20 {
                k += 1;
            }
            different += 1;
            if k - i == 1 {
                alone += 1;
            }
            let first = v[i] & 0xFFFFF;
            for (n, cut) in cuts.iter().enumerate() {
                if first < games * *cut / 100 {
                    by_cut[n] += 1;
                }
            }
            for x in &v[i..k] {
                if x & 0xFFFFF >= last {
                    late += 1;
                    if first < last {
                        late_known += 1;
                    }
                }
            }
            i = k;
        }
        println!("{}", json!({ "what": name, "within": close, "depth": d, "games": read.load(std::sync::atomic::Ordering::Relaxed), "positions": positions, "different": different, "standing_alone": alone, "different_after_10_25_50_75_100_pct_of_games": by_cut, "last_tenth_positions": late, "last_tenth_seen_before": late_known }));
        sum.0 += positions;
        sum.1 += different;
        sum.2 += alone;
        for n in 0..5 {
            sum.3[n] += by_cut[n];
        }
        sum.4 += late;
        sum.5 += late_known;
        *v = Vec::new();
    }
    println!("{}", json!({ "what": "all", "depth": d, "games": read.load(std::sync::atomic::Ordering::Relaxed), "positions": sum.0, "different": sum.1, "standing_alone": sum.2, "different_after_10_25_50_75_100_pct_of_games": sum.3, "last_tenth_positions": sum.4, "last_tenth_seen_before": sum.5 }));
}

fn named(want: &Option<String>, name: &str) -> bool {
    match want {
        None => true,
        Some(w) => match w.strip_suffix('*') {
            Some(p) => name.starts_with(p),
            None => name == w,
        },
    }
}

#[allow(unused)]
static LISTED: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// --list-check N (one position in N): is a turn left out that does something no turn on the list does? Every move with
/// every tile of the map as a target is played with the engine against every move of the other,
/// and what comes of it is told apart by `Window::key` over the ticks left. One that is not on
/// the list is then held against the list by its worths: some turn there must do as well
/// against each turn of the other. Returns the turns played, those with an outcome of their own,
/// of them those not on the list, and those nothing on the list stands for.
fn list_check(c: &mut Ctx, s: &State, r: u32) -> ([usize; 4], Vec<String>) {
    let (mut n, mut bad) = ([0; 4], Vec::new());
    let e = c.e;
    let named = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind));
    let gun = named(|k| matches!(k, AttackKind::Projectile { .. }));
    let ice = named(|k| matches!(k, AttackKind::Area { .. }));
    let burst = named(|k| matches!(k, AttackKind::Burst { .. }));
    let moves: Vec<RawTurn> = std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)).collect();
    let bodies: Vec<RawTurn> = moves.iter().flat_map(|m| std::iter::once(*m).chain(burst.map(|b| m.with_burst(b as u8)))).collect();
    for seat in 0..2 {
        let play = |a: RawTurn, b: RawTurn| {
            let mut st = s.clone();
            e.step(&mut st, &if seat == 0 { [a, b] } else { [b, a] });
            st
        };
        let sign = |c: &Ctx, t: RawTurn| -> Vec<(i32, u128)> {
            bodies
                .iter()
                .map(|b| {
                    let st = play(t, *b);
                    (lead(&st, seat), if st.result.is_some() { 0 } else { c.win.key(&st, seat, r - 1).0 })
                })
                .collect()
        };
        let (mut list, mut other) = (Vec::new(), Vec::new());
        turns(e, s, seat, r, &mut list);
        turns(e, s, 1 - seat, r, &mut other);
        let have: std::collections::HashSet<Vec<(i32, u128)>> = list.iter().map(|t| sign(c, *t)).collect();
        let mut own = have.clone();
        let mut worths: HashMap<usize, Vec<f64>> = HashMap::new();
        let worth = |c: &mut Ctx, t: RawTurn, b: RawTurn| {
            let st = play(t, b);
            let v = if st.result.is_some() { 0.0 } else if r == 2 { one_tick(c, &st).unwrap().v } else { value(c, &st, r - 1) };
            lead(&st, seat) as f64 + if seat == c.x { v } else { -v }
        };
        for m in &bodies {
            let tiles = (0..e.map.w * e.map.h).map(|i| [i % e.map.w, i / e.map.w]);
            let shots = [gun, ice].into_iter().flatten().filter(|_| m.attack == AttackIn::None).flat_map(|g| tiles.clone().map(move |p| m.with_attack(g as u8, p)));
            for t in std::iter::once(*m).chain(shots) {
                n[0] += 1;
                if !own.insert(sign(c, t)) {
                    continue;
                }
                n[1] += 1;
                n[2] += 1;
                // (from 3 ticks on the worths take long: some of them, and against the other's
                // moves without its shots)
                if r > 2 {
                    let mut h = Hsh(n[2] as u64, 1);
                    h.add(s.tick as i64);
                    if h.out() as u64 % 16 != 0 {
                        continue;
                    }
                    other.clone_from(&bodies);
                }
                let mine: Vec<f64> = other.iter().map(|b| worth(c, t, *b)).collect();
                let (mut near, mut by) = (f64::INFINITY, None);
                // (the same move first)
                let mut order: Vec<usize> = (0..list.len()).collect();
                order.sort_by_key(|i| (list[*i].mv != t.mv || list[*i].dash != t.dash) as u8);
                for i in order {
                    let w = worths.entry(i).or_insert_with(|| other.iter().map(|b| worth(c, list[i], *b)).collect());
                    let gap = mine.iter().zip(w.iter()).map(|(a, b)| a - b).enumerate().fold((0, 0.0), |m, k| if k.1 > m.1 { k } else { m });
                    if gap.1 < near {
                        near = gap.1;
                        by = Some((list[i], other[gap.0], mine[gap.0], w[gap.0]));
                    }
                    if near <= 1e-6 {
                        break;
                    }
                }
                if near > 1e-6 {
                    n[3] += 1;
                    let tell = |t: &RawTurn| marshal::session::turn_json(s.tick, t, e);
                    let (l, o, a, b) = by.unwrap();
                    bad.push(format!("fighter {} {}: {a:.2} hp, and the nearest turn on the list, {}, {b:.2} hp against {}", seat + 1, tell(&t), tell(&l), tell(&o)));
                }
            }
        }
        n[1] += have.len();
    }
    (n, bad)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--selftest") {
        // rock, paper, scissors: worth 0, thirds; and a game with a plain answer
        let (v, x, y) = lp_game(&[0.0, -1.0, 1.0, 1.0, 0.0, -1.0, -1.0, 1.0, 0.0], 3, 3);
        println!("rps: {v:.6} {x:?} {y:?}");
        let (v, x, y) = lp_game(&[3.0, -1.0, -2.0, 4.0], 2, 2);
        println!("2x2 (worth 1.0, x .6 .4, y .5 .5): {v:.6} {x:?} {y:?}");
        let (v, x, y) = lp_game(&[1.0, 2.0, 0.0, 3.0, 1.0, 5.0], 2, 3);
        println!("2x3 (plain answer, worth 1): {v:.6} {x:?} {y:?}");
        return;
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    // --lptest FILE: lines "MATRIX {nr, nc, m}" solved again, with what the answer really holds
    if let Some(path) = opt("--lptest") {
        for l in std::fs::read_to_string(&path).expect("cannot read --lptest").lines() {
            let Some(rest) = l.strip_prefix("MATRIX ") else { continue };
            let Ok(j) = serde_json::from_str::<serde_json::Value>(rest) else { continue };
            let (nr, nc) = (j["nr"].as_u64().unwrap() as usize, j["nc"].as_u64().unwrap() as usize);
            let m: Vec<f64> = j["m"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let (v, x, y) = lp_game(&m, nr, nc);
            let (lo, hi) = holds_between(&m, nr, nc, &x, &y);
            println!("{nr} x {nc}: worth {v:.6}, our mix holds {lo:.6}, their mix gives at most {hi:.6}, turns {} {}", x.iter().filter(|p| **p > 1e-9).count(), y.iter().filter(|p| **p > 1e-9).count());
            for (bland, nudge) in [(false, false), (true, false), (false, true), (true, true)] {
                let t0 = Instant::now();
                let (v, x, y) = simplex(&m, nr, nc, bland, nudge);
                let (lo, hi) = holds_between(&m, nr, nc, &x, &y);
                println!("    bland {bland} nudge {nudge}: worth {v:.6}, gap {:.2e}, {:.1} ms", hi - lo, t0.elapsed().as_secs_f64() * 1e3);
            }
        }
        return;
    }
    let num = |name: &str, d: f64| opt(name).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    // --count-prints D --list FILES.txt [--threads T] [--maxdist 6]: no solving. Every tick of
    // every game is given the store's fingerprint D ticks deep, and the different ones are
    // counted (see `count_prints`).
    if let Some(d) = opt("--count-prints").and_then(|v| v.parse::<u32>().ok()) {
        count_prints(&opt("--list").expect("--list FILES.txt"), d, num("--threads", 1.0) as usize, num("--maxdist", 6.0) as i32);
        return;
    }
    // --lines W: how many lines `Lines` tells apart with offsets up to W, at 1 to 4 ticks
    if let Some(w) = opt("--lines").and_then(|v| v.parse::<i32>().ok()) {
        let game = std::fs::read_to_string(opt("--list").expect("--list GAME.jsonl")).unwrap();
        let g = parse_replay(&game).expect("a replay");
        let gun = g.engine.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        println!("offsets up to {w}: lines at 1 to 4 ticks {:?}", (1..=4).map(|r| Lines::new(&g.engine, gun, r, w).first.len()).collect::<Vec<_>>());
        return;
    }
    let list = opt("--list").expect("--list FILES.txt");
    let ticks_path = opt("--ticks").unwrap_or_default();
    let vs = opt("--vs");
    let out_path = opt("--out").expect("--out OUT.jsonl");
    let max = num("--max", 15.0) as u32;
    let list_checks = num("--list-check", 0.0) as u64;
    let budget = num("--budget", 100.0);
    let max_entries = num("--entries", 6_000_000.0) as usize;
    let threads = num("--threads", 1.0) as usize;
    let maxdist = num("--maxdist", 99.0) as i32;
    let limit = num("--limit", 1e9) as usize;
    let check = num("--check", 0.0) as u32;
    let full = opt("--mode").map(|m| m == "full").unwrap_or(false);
    let (merge, waste) = (num("--merge", 1.0) > 0.0, num("--waste", 1.0) > 0.0);
    let (bound, plain) = (num("--bound", 0.0) > 0.0, num("--plain", 0.0) > 0.0);
    let vary_depth = num("--vary", 0.0) as u32;
    let vary_small = opt("--vary-set").map(|v| v == "small").unwrap_or(false);
    // --store PATH: every solved situation at least --store-min ticks deep goes into the store.
    // --lookup D with --store: nothing is added; each position is looked up (deepest answer of
    // at most D ticks), solved afresh to that depth, and the stored answer is checked against it.
    let store_min = num("--store-min", 2.0) as u32;
    let lookup = num("--lookup", 0.0) as u32;
    // fingerprint -> the first situation that had it and its worth: when a different situation
    // comes with the same fingerprint, its worth is compared (same, other, sum of the gaps)
    let pairs_full = args.iter().any(|a| a == "--pairs-full");
    let first: std::sync::Mutex<HashMap<u128, (u128, f32, Digest, Option<Box<State>>)>> = std::sync::Mutex::new(HashMap::new());
    let agree = std::sync::Mutex::new((0u64, 0u64, 0f64, 0f64, 0u64, 0u64));
    // --stack 1 (default): a situation the store already has is not solved again.
    let stack = num("--stack", 1.0) > 0.0;
    // --one-tick 1 (default): the last tick of every solve is looked up in a table of one-tick
    // games all threads share (`marshal::onetick`), 1 << --one-bits games of 32 bytes. Not with
    // --mode full or --plain (they are the check), nor when one-tick answers go into the store.
    // --one-check 1: every one-tick game worked out is also played pair by pair.
    let one_on = num("--one-tick", 1.0) > 0.0 && !full && !plain && (opt("--store").is_none() || store_min > 1);
    let games = Cache::new_ones(if one_on { num("--one-bits", 22.0) as u32 } else { 0 });
    // --near-bits N: 1 << N worths and as many bounds of situations two or more ticks from the
    // end, shared by all threads, 32 bytes each (0: every solve keeps its own)
    let near_bits = if one_on { num("--near-bits", 21.0) as u32 } else { 0 };
    let (worths, bounds) = (Cache::new(near_bits), Cache::new(near_bits));
    let near = (near_bits > 0).then_some(Near { worths: &worths, bounds: &bounds });
    ONE_CHECK.store(num("--one-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // --fold 1: inside one solve too, situations with one fingerprint are solved once.
    let fold = num("--fold", 0.0) > 0.0;
    // --all-ticks STEP: no --ticks file; every STEP-th tick of each game in --list where the
    // fighters are within --maxdist is solved, the game's last tick first (so a solve finds the
    // ticks after it already in the store).
    let all_ticks = num("--all-ticks", 0.0) as i32;
    // --store-merge N: the store writes its new records to disk each time N have gathered
    // (0: all at the end, into one file). --store-cap N: the run ends once it holds N records.
    let store_merge = num("--store-merge", 0.0) as usize;
    let store_cap = num("--store-cap", 0.0) as usize;
    // --pairs 0: the table of every fingerprint's first situation is not kept in memory (it
    // grows with the store); worths are then compared with the store's own records only.
    let pairs = num("--pairs", if all_ticks > 0 { 0.0 } else { 1.0 }) > 0.0;
    let append = num("--append", 0.0) > 0.0;
    // --grade N: for one tick in N also what the turns both fighters really played give up against best play over
    // --max ticks (`gives_up`), in a row of its own.
    FOLD_CHECK.store(num("--fold-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    SLABS.store(num("--slabs", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    SLAB_CHECK.store(num("--slab-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    GROUPS.store(num("--groups", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    BEST.store(num("--best", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    EVERY.store(num("--every", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    let grade = num("--grade", 0.0) as i32;
    let fighters_spec = opt("--fighters");
    let pads_spec = opt("--pads");
    // --gpu 1 (built with --features gpu): the move-pair tables are played on the GPU, one
    // pool shared by every thread (give more --threads than cores: a thread waits while the
    // GPU plays its table). --gpu-min N: tables of fewer pairs stay on the CPU. --gpu-batch N:
    // the most pairs in one GPU batch. --gpu-check N: the first N tables are played on the
    // CPU too and compared.
    let gpu_min = num("--gpu-min", 256.0) as usize;
    GPU_CHECK.store(num("--gpu-check", 0.0) as u64, std::sync::atomic::Ordering::Relaxed);
    #[cfg(feature = "gpu")]
    let pool = if num("--gpu", 0.0) > 0.0 {
        let p = victris_gpu::pool::Pool::start_deep(num("--gpu-tg", 64.0) as u32, num("--gpu-batch", 1_000_000.0) as usize, num("--gpu-depth", 2.0) as usize).expect("cannot open the GPU");
        eprintln!("gpu: {}", p.name);
        Some(p)
    } else {
        None
    };
    #[cfg(not(feature = "gpu"))]
    let pool: Option<()> = if num("--gpu", 0.0) > 0.0 { panic!("--gpu needs grow3 built with --features gpu") } else { None };
    // --feeders N (built with --features gpu): last ticks are worked out on the GPU. Each of the
    // --threads keeps up to --solves K positions going and turns to another while one waits;
    // N more threads gather what they all ask for and feed it to the GPU (`marshal::feed`).
    // --feeder-qos and --solver-qos: macOS's class of work for each (9: the slow cores only).
    // --feed-most, --feed-least, --feed-wait US: the most last ticks in a trip, and how long a
    // feeder waits for how many. --feed-check 1: every answer is worked out here too.
    #[cfg(feature = "gpu")]
    let plan = marshal::feed::Plan {
        solvers: threads,
        solves: num("--solves", 64.0).max(1.0) as usize,
        feeders: num("--feeders", 0.0) as usize,
        solver_qos: num("--solver-qos", 0.0) as u32,
        feeder_qos: num("--feeder-qos", 9.0) as u32,
        most: num("--feed-most", 4096.0).max(1.0) as usize,
        least: num("--feed-least", 1.0) as usize,
        wait: std::time::Duration::from_micros(num("--feed-wait", 200.0) as u64),
        stack: num("--stack-kb", 2048.0) as usize * 1024,
    };
    #[cfg(feature = "gpu")]
    BENCH.store(num("--feed-bench", 0.0) as usize, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "gpu"))]
    if num("--feeders", 0.0) > 0.0 {
        panic!("--feeders needs grow3 built with --features gpu");
    }
    FEED_CHECK.store(num("--feed-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // --parts P with --all-ticks: each game's ticks are cut in P runs that are taken one by one,
    // so that a short list still gives every thread (and every waiting solve) something to do.
    let parts_of = num("--parts", 1.0).max(1.0) as i32;
    let halt = std::sync::atomic::AtomicBool::new(false);
    let held_other = std::sync::atomic::AtomicU64::new(0);
    let shelf = opt("--store").map(|p| {
        let mut st = Store::open(std::path::Path::new(&p)).expect("cannot open --store");
        st.merge_at = store_merge;
        st.cap = store_cap;
        st.gather = true;
        std::sync::RwLock::new(st)
    });
    let mut wanted: HashMap<String, Vec<i32>> = HashMap::new();
    let mut order: Vec<(String, i32)> = Vec::new();
    let ticks_text = if all_ticks > 0 { String::new() } else { std::fs::read_to_string(&ticks_path).expect("cannot read --ticks (or give --all-ticks STEP)") };
    for l in ticks_text.lines() {
        let mut it = l.split_whitespace();
        if let (Some(g), Some(t)) = (it.next(), it.next().and_then(|t| t.parse().ok())) {
            wanted.entry(g.to_string()).or_default().push(t);
            order.push((g.to_string(), t));
        }
    }
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut jobs: Vec<(String, i32)> = Vec::new();
    for f in &files {
        let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if all_ticks > 0 {
            jobs.extend((0..parts_of).map(|k| (f.clone(), -1 - k)));
        } else if let Some(ts) = wanted.get(&stem) {
            for t in ts {
                jobs.push((f.clone(), *t));
            }
        }
    }
    // --ticks-order 1: the positions in the --ticks file's own order (longest first, say)
    if num("--ticks-order", 0.0) > 0.0 && all_ticks == 0 {
        let path_of: HashMap<String, String> = files.iter().map(|f| (std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), f.clone())).collect();
        jobs = order.iter().filter_map(|(g, t)| path_of.get(g).map(|p| (p.clone(), *t))).collect();
    }
    // --positions MAP=FILE,...: positions written out one a line instead ("state" as the engine
    // writes it, "us" the seat, "game"), every one of them, or those after --skip S, one in --each N
    let mut given: Vec<(&'static Engine, serde_json::Value)> = Vec::new();
    for one in opt("--positions").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
        let (map, file) = one.split_once('=').expect("--positions MAP=FILE");
        let e = kept_engine(&Engine::shipped(map));
        let text = std::fs::read_to_string(file).expect("cannot read --positions");
        given.extend(text.lines().skip(num("--skip", 0.0) as usize).step_by(num("--each", 1.0) as usize).map(|l| (e, serde_json::from_str(l).expect("a position"))));
    }
    if !given.is_empty() {
        jobs = (0..given.len()).map(|k| (String::new(), k as i32)).collect();
    }
    jobs.truncate(limit);
    let out = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&out_path).expect("cannot write --out"));
    // Who takes which position: everyone from the front of the list, but for the solvers of
    // `--beside`, which take from its back (the easy end, where the list is sorted so) and stop
    // after `--beside-budget` seconds; the GPU's solver goes on with what they stopped at. When
    // they have tried all there is, they take back what the GPU has not begun, for four times as
    // long as the last time.
    struct Queue {
        front: usize,
        back: usize,
        /// what they stopped at, and after how many seconds
        given: Vec<(usize, f64)>,
        /// workers of the GPU's solver that have not seen the list empty yet
        gpu: usize,
        /// solvers beside it that are at work
        beside: usize,
    }
    let queue = std::sync::Mutex::new(Queue { front: 0, back: jobs.len(), given: Vec::new(), gpu: 0, beside: 0 });
    // (one solver beside it at work on a position, however it ends)
    struct AtWork<'a>(&'a std::sync::Mutex<Queue>);
    impl Drop for AtWork<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().beside -= 1;
        }
    }
    let beside_budget = num("--beside-budget", 1e9);
    let with_mills = num("--mills", 0.0) > 0.0;
    let begun = Instant::now();
    {
        #[cfg(feature = "gpu")]
        type Side<'a> = Wait<'a>;
        #[cfg(not(feature = "gpu"))]
        type Side<'a> = &'a ();
        let work = |side: Option<Side>| {
            let (of_gpu, beside) = (with_mills && side.is_some(), with_mills && side.is_none());
            if of_gpu {
                queue.lock().unwrap().gpu += 1;
            }
            loop {
                let mut tried = beside_budget;
                let j = loop {
                    let mut q = queue.lock().unwrap();
                    let by_time = |a: &(usize, &(usize, f64)), b: &(usize, &(usize, f64))| a.1 .1.total_cmp(&b.1 .1);
                    let of_given = if of_gpu {
                        q.given.iter().enumerate().max_by(by_time).map(|g| g.0)
                    } else if beside && q.front == q.back {
                        q.given.iter().enumerate().min_by(by_time).map(|g| g.0)
                    } else {
                        None
                    };
                    let j = match of_given.map(|g| q.given.swap_remove(g)) {
                        Some((j, secs)) => {
                            tried = 4.0 * secs;
                            Some(j)
                        }
                        None if q.front == q.back => None,
                        None if beside => {
                            q.back -= 1;
                            Some(q.back)
                        }
                        None => {
                            q.front += 1;
                            Some(q.front - 1)
                        }
                    };
                    if j.is_none() && beside && q.beside > 0 && q.gpu > 0 {
                        // (another of them may still stop at one)
                        drop(q);
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        continue;
                    }
                    if j.is_none() && of_gpu {
                        q.gpu -= 1;
                    }
                    if j.is_some() && beside {
                        q.beside += 1;
                    }
                    break j;
                };
                let Some((path, tick)) = j.map(|j| &jobs[j]) else { break };
                let _at_work = beside.then(|| AtWork(&queue));
                let mut found: Vec<(State, [RawTurn; 2])> = Vec::new();
                let (e, x, stem, r) = if let Some((e, j)) = given.get(*tick as usize).filter(|_| path.is_empty()) {
                    found.push((state_of(e, &j["state"]), [RawTurn::IDLE; 2]));
                    (*e, j["us"].as_u64().unwrap() as usize, j["game"].as_str().unwrap_or("").to_string(), None)
                } else {
                    let Ok(text) = std::fs::read_to_string(path) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    if r.bots.len() < 2 {
                        continue;
                    }
                    let Some(x) = (0..2).find(|&x| named(&vs, &r.bots[1 - x])) else { continue };
                    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    (kept_engine(&r.engine), x, stem, Some(r))
                };
                #[cfg(feature = "gpu")]
                let link = pool.as_ref().and_then(|p| match p.world(e) {
                    Ok(world) => Some(GpuLink { pool: p, world, min: gpu_min }),
                    Err(why) => {
                        eprintln!("gpu: {stem} stays on the CPU: {why}");
                        None
                    }
                });
                #[cfg(not(feature = "gpu"))]
                let link: Option<GpuLink> = {
                    let _ = (&pool, gpu_min);
                    None
                };
                #[cfg(feature = "gpu")]
                let aside = side.map(|pause| Aside { pause, e });
                #[cfg(not(feature = "gpu"))]
                let aside: Option<Aside> = side.and(None);
                let rules = OneTick::new(e);
                let win = Window::new(e);
                let last = one_on.then_some(Last { rules: &rules, games: &games });
                let mut s = e.new_match(r.as_ref().map_or(0, |r| r.seed));
                let apart = |s: &State| {
                    let (pa, pb) = (s.fighters[x].pos, s.fighters[1 - x].pos);
                    (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs())
                };
                for t in r.iter().flat_map(|r| r.ticks.iter()) {
                    if s.result.is_some() {
                        break;
                    }
                    if all_ticks > 0 {
                        if s.tick % all_ticks == 0 && apart(&s) <= maxdist {
                            found.push((s, t.turns));
                        }
                    } else if s.tick == *tick {
                        found.push((s, t.turns));
                        break;
                    }
                    e.step(&mut s, &t.turns);
                }
                found.reverse();
                if all_ticks > 0 && parts_of > 1 {
                    let (k, n, p) = ((-1 - *tick) as usize, found.len(), parts_of as usize);
                    found = found[n * k / p..n * (k + 1) / p].to_vec();
                }
                // --fighters "x,y,hp,cd_move,cd_dash,a0,a1,a2,a3,power;x,y,..." [| more]: for
                // looking into one situation: the position is solved once per spec with both
                // fighters set so (idle, nothing in the air; power = ticks left or -1)
                if let (Some(spec), Some((base, real))) = (&fighters_spec, found.first().copied()) {
                    found.clear();
                    for one in spec.split('|') {
                        let mut s = base;
                        s.n_projectiles = 0;
                        s.n_areas = 0;
                        // --pads "1,0,1,1": which pads are there (in the map's order)
                        if let Some(p) = &pads_spec {
                            for (i, v) in p.split(',').enumerate() {
                                if i < s.pads.len() {
                                    s.pads[i].available = v.trim() == "1";
                                    s.pads[i].respawn_tick = if v.trim() == "1" { 0 } else { s.tick + 500 };
                                }
                            }
                        }
                        for (i, f) in one.split(';').enumerate().take(2) {
                            let v: Vec<i32> = f.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                            if v.len() < 10 {
                                continue;
                            }
                            let g = &mut s.fighters[i];
                            g.pos = [v[0], v[1]];
                            g.hp = v[2];
                            g.state = victris_engine::state::FState::Idle;
                            g.state_end = 0;
                            g.cd_move = v[3];
                            g.cd_dash = v[4];
                            g.cd_attack = [v[5], v[6], v[7], v[8]];
                            g.power_until = if v[9] < 0 { victris_engine::state::NO_BUFF } else { s.tick + v[9] };
                        }
                        found.push((s, real));
                    }
                }
                for (start, both) in found {
                let real = both[x];
                if halt.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let dist = apart(&start);
                if dist > maxdist {
                    continue;
                }
                if let (Some(shelf), true) = (&shelf, lookup > 0) {
                    let hit = (1..=lookup).rev().find_map(|d| {
                        let (k, sym) = win.key(&start, x, d);
                        shelf.read().unwrap().get(k).map(|a| (a, sym))
                    });
                    let mut line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "found": 0 });
                    if let Some((a, sym)) = hit {
                        let d = a.depth as u32;
                        let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: None, kill: Default::default(), near: None, depth: 0 };
                        let v = value(&mut c, &start, d);
                        let mix = a.mix(start.fighters[x].pos, sym);
                        let held = if c.stop { None } else { holds(&mut c, &start, d, &mix) };
                        let now: Vec<(RawTurn, f32)> = c.memo.get(&key(&start, d)).map(|n| n.xs.clone()).unwrap_or_default();
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), (k.1 * 1000.0).round() / 1000.0])).collect::<Vec<_>>();
                        line["found"] = json!(d);
                        line["stopped"] = json!(c.stop);
                        line["stored_worth"] = json!(a.worth);
                        line["worth"] = json!((v * 1000.0).round() / 1000.0);
                        line["legal"] = json!(held.is_some());
                        line["loss"] = json!(held.map(|h| ((v - h) * 1000.0).round() / 1000.0));
                        line["cut"] = json!(a.cut);
                        line["stored"] = json!(show(&mix));
                        line["solved"] = json!(show(&now));
                        line["secs"] = json!(c.t0.elapsed().as_secs_f64());
                    }
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                    continue;
                }
                if vary_depth > 0 {
                    let found = vary(e, x, &start, vary_depth, budget, max_entries, vary_small);
                    let line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "shots": start.n_projectiles, "areas": start.n_areas, "vary": found });
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                    continue;
                }
                if list_checks > 0 {
                    // one position in N, the timers of every second one set ready
                    let mut h = Hsh(7, start.tick as u64);
                    stem.bytes().for_each(|b| h.add(b as i64));
                    let h = h.out() as u64;
                    if h % list_checks != 0 {
                        continue;
                    }
                    let mut s = start.clone();
                    if h >> 32 & 1 == 0 {
                        for (i, f) in s.fighters.iter_mut().enumerate() {
                            for (n, t) in std::iter::once(&mut f.cd_move).chain(std::iter::once(&mut f.cd_dash)).chain(f.cd_attack.iter_mut()).enumerate() {
                                if h >> (33 + 8 * i + n) & 1 == 0 {
                                    *t = 0;
                                }
                            }
                        }
                    }
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last, kill: Default::default(), near, depth: max };
                    let (n, bad) = list_check(&mut c, &s, max);
                    assert!(!c.stop);
                    LISTED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    for (a, b) in LISTED[1..].iter().zip(n) {
                        a.fetch_add(b as u64, std::sync::atomic::Ordering::Relaxed);
                    }
                    for b in bad {
                        eprintln!("LIST LACKS: {stem} tick {}, {max} ticks, fighters {:?} {:?}: {b}", s.tick, s.fighters[0], s.fighters[1]);
                    }
                    continue;
                }
                let limit = std::cell::Cell::new(if beside { budget.min(tried) } else { budget });
                let run = |full: bool, max: u32| -> Vec<serde_json::Value> {
                    let budget = limit.get();
                    let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: if shelf.is_some() && !full { Some(Vec::new()) } else { None }, keep_min: store_min, keep_states: pairs_full, shelf: if stack && !full { shelf.as_ref() } else { None }, store_hits: 0, fold: fold && !full, fresh: HashMap::new(), fold_hits: 0, gpu: link, aside, last, kill: Default::default(), near: if full { None } else { near }, depth: 0 };
                    let mut rows = Vec::new();
                    let ends = last;
                    let mut last = (0.0, Count::default());
                    for d in 1..=max {
                        c.depth = d;
                        let v = value(&mut c, &start, d);
                        let now = c.t0.elapsed().as_secs_f64();
                        if c.stop {
                            rows.push(json!({ "d": d, "stopped": true, "secs": now - last.0, "nodes": c.n.nodes - last.1.nodes, "steps": c.n.steps - last.1.steps }));
                            break;
                        }
                        let n = &c.n;
                        let p = &last.1;
                        let nd = (n.nodes - p.nodes).max(1) as f64;
                        let node = c.memo.get(&key(&start, d));
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), (k.1 * 1000.0).round() / 1000.0])).collect::<Vec<_>>();
                        let played = node.map(|n| n.xs.iter().find(|k| k.0 == real).map(|k| k.1).unwrap_or(0.0));
                        rows.push(json!({
                            "d": d, "worth": (v * 1000.0).round() / 1000.0, "secs": now - last.0,
                            "nodes": n.nodes - p.nodes, "hits": n.hits - p.hits, "steps": n.steps - p.steps, "kids": n.kids - p.kids, "lps": n.lps - p.lps,
                            "rows": (n.rows - p.rows) as f64 / nd, "cols": (n.cols - p.cols) as f64 / nd,
                            "rows_merged": (n.rows_merged - p.rows_merged) as f64 / nd, "cols_merged": (n.cols_merged - p.cols_merged) as f64 / nd,
                            "rows_used": (n.rows_used - p.rows_used) as f64 / nd, "cols_used": (n.cols_used - p.cols_used) as f64 / nd,
                            "put_back": n.put_back - p.put_back, "idle": n.idle - p.idle, "entries": c.memo.len(), "cut": n.cut - p.cut, "tested": n.tested - p.tested, "plain": n.plain - p.plain, "pure_nodes": n.pure_nodes - p.pure_nodes, "shared": n.shared - p.shared, "store_hits": c.store_hits, "fold_hits": c.fold_hits, "gpu": n.gpu - p.gpu, "gpu_flagged": n.gpu_flagged - p.gpu_flagged, "gpu_unfit": n.gpu_unfit - p.gpu_unfit, "ones": n.ones - p.ones, "ones_new": n.ones_new - p.ones_new, "fed": n.fed - p.fed,
                            "ours": node.map(|n| show(&n.xs)), "theirs": node.map(|n| show(&n.ys)), "real_share": played,
                        }));
                        last = (now, c.n.clone());
                        // --grade N: what the turns both really played give up, at the deepest
                        if grade > 0 && start.tick % grade == 0 && d == max && d > 1 && !full {
                            let us = gives_up(&mut c, &start, d, both[x], v);
                            let mut o = Ctx { e, win: &win, x: 1 - x, full, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: link, aside, last: ends, kill: Default::default(), near, depth: d };
                            let w = value(&mut o, &start, d);
                            let them = if o.stop { None } else { gives_up(&mut o, &start, d, both[1 - x], w) };
                            // a real turn that does better than the best one is a turn the lists lack
                            for (who, u, t) in [(x, us, both[x]), (1 - x, them, both[1 - x])] {
                                if u.is_some_and(|u| u < -0.05) {
                                    eprintln!("GRADE ALARM: {stem} tick {} fighter {}: {:?} beats the best turn by {:.3} hp", start.tick, who + 1, t, -u.unwrap() * SHARE);
                                }
                            }
                            rows.push(json!({ "grade": d, "us": us, "them": them, "their_worth": w, "sight": dist <= e.rules.sight_radius && e.map.has_line_of_sight(start.fighters[0].pos, start.fighters[1].pos), "their_turn": marshal::session::turn_json(start.tick, &both[1 - x], e) }));
                        }
                    }
                    // what was solved goes into the store (a solve cut short adds only what it finished)
                    if let (Some(shelf), Some(list)) = (&shelf, c.keep.take()) {
                        // first what the store already has (read while the other threads go
                        // on; its worth is compared), then the rest is added
                        let (mut held_same, mut held_diff) = (0u64, 0u64);
                        let lacks: Vec<bool> = {
                            let st = shelf.read().unwrap();
                            list.iter()
                                .map(|(k, a, _, dg, _)| match st.get(*k) {
                                    None => true,
                                    Some(b) => {
                                        if (b.worth - a.worth).abs() < 0.011 {
                                            held_same += 1;
                                        } else {
                                            held_diff += 1;
                                            if held_other.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
                                                eprintln!("{}", json!({ "held": format!("{k:032x}"), "worth": [b.worth, a.worth], "depth": a.depth, "g": stem, "now": digest_json(dg) }));
                                            }
                                        }
                                        false
                                    }
                                })
                                .collect()
                        };
                        let mut st = shelf.write().unwrap();
                        let (offered, mut added) = (list.len(), 0usize);
                        let (mut same, mut other) = (0u64, 0u64);
                        let mut seen = first.lock().unwrap();
                        let mut tally = agree.lock().unwrap();
                        let mut mine: HashMap<u128, f32> = HashMap::new();
                        for ((k, a, exact, dg, whole_state), lack) in list.iter().zip(&lacks) {
                            match mine.get(k) {
                                None => {
                                    mine.insert(*k, a.worth);
                                    if *lack && st.add(*k, a).expect("cannot write the store") {
                                        added += 1;
                                    }
                                }
                                Some(w) if !pairs => {
                                    if (w - a.worth).abs() < 0.011 {
                                        same += 1;
                                    } else {
                                        other += 1;
                                        tally.2 += (w - a.worth).abs() as f64;
                                        tally.3 = tally.3.max((w - a.worth).abs() as f64);
                                    }
                                }
                                _ => {}
                            }
                            if !pairs {
                                continue;
                            }
                            match seen.get(k) {
                                None => {
                                    seen.insert(*k, (*exact, a.worth, *dg, whole_state.clone()));
                                }
                                Some((e0, w0, d0, s0)) if e0 != exact => {
                                    let gap = (a.worth - w0).abs() as f64;
                                    if gap < 0.011 {
                                        same += 1;
                                    } else {
                                        other += 1;
                                        if let (Some(a0), Some(b0), true) = (s0, whole_state, tally.1 + other <= 6) {
                                            eprintln!("FIRST {:?}\nSECOND {:?}", a0, b0);
                                            for st in [&**a0, &**b0] {
                                                let x = dg[57] as usize;
                                                let (mut ours, mut theirs) = (Vec::new(), Vec::new());
                                                turns(e, st, x, 15, &mut ours);
                                                turns(e, st, 1 - x, 15, &mut theirs);
                                                let mut m = Vec::new();
                                                for o in &ours {
                                                    for t in &theirs {
                                                        let mut s1 = *st;
                                                        let mut pair = [RawTurn::IDLE; 2];
                                                        pair[x] = *o;
                                                        pair[1 - x] = *t;
                                                        e.step(&mut s1, &pair);
                                                        m.push((lead(&s1, x) - lead(st, x)) as f64);
                                                    }
                                                }
                                                let (v, _, _) = lp_game(&m, ours.len(), theirs.len());
                                                eprintln!("MATRIX {}", json!({ "nr": ours.len(), "nc": theirs.len(), "v": v, "m": m }));
                                            }
                                            // the same pair of turns played in both (carried over through the
                                            // fingerprint's mirror): where the tick's result differs
                                            let seat = dg[57] as usize;
                                            let (oa, ob) = (a0.fighters[seat].pos, b0.fighters[seat].pos);
                                            let (sa, sb) = (win.key(a0, seat, a.depth as u32).1, win.key(b0, seat, a.depth as u32).1);
                                            let over = |t: &RawTurn| store::pack(t, oa, sa).map(|w| store::unpack(w, ob, sb));
                                            let (mut l0, mut l1) = (Vec::new(), Vec::new());
                                            turns(e, a0, 0, 15, &mut l0);
                                            turns(e, a0, 1, 15, &mut l1);
                                            let (mut m0, mut m1) = (Vec::new(), Vec::new());
                                            turns(e, b0, 0, 15, &mut m0);
                                            turns(e, b0, 1, 15, &mut m1);
                                            let missing = l0.iter().filter(|t| over(t).map(|u| !m0.contains(&u)).unwrap_or(true)).count() + l1.iter().filter(|t| over(t).map(|u| !m1.contains(&u)).unwrap_or(true)).count();
                                            eprintln!("MIRROR {:?} {:?}: turns {} + {} v {} + {}, turns of the first with no twin in the second {}", sa, sb, l0.len(), l1.len(), m0.len(), m1.len(), missing);
                                            let mut shown = 0;
                                            for t0 in &l0 {
                                                for t1 in &l1 {
                                                    let (Some(u0), Some(u1)) = (over(t0), over(t1)) else { continue };
                                                    let (mut s1, mut s2) = (**a0, **b0);
                                                    e.step(&mut s1, &[*t0, *t1]);
                                                    e.step(&mut s2, &[u0, u1]);
                                                    let (ha, hb) = ([s1.fighters[0].hp, s1.fighters[1].hp], [s2.fighters[0].hp, s2.fighters[1].hp]);
                                                    if ha != hb && shown < 6 {
                                                        shown += 1;
                                                        eprintln!("DIFF {} | {} -> hp {:?} at {:?} {:?}; twin {} | {} -> hp {:?} at {:?} {:?}", marshal::session::turn_json(a0.tick, t0, e), marshal::session::turn_json(a0.tick, t1, e), ha, s1.fighters[0].pos, s1.fighters[1].pos, marshal::session::turn_json(a0.tick, &u0, e), marshal::session::turn_json(a0.tick, &u1, e), hb, s2.fighters[0].pos, s2.fighters[1].pos);
                                                    }
                                                }
                                            }
                                            // the same over two ticks when the first tick shows nothing
                                            if shown == 0 {
                                                'two: for t0 in &l0 {
                                                    for t1 in &l1 {
                                                        let (Some(u0), Some(u1)) = (over(t0), over(t1)) else { continue };
                                                        let (mut s1, mut s2) = (**a0, **b0);
                                                        e.step(&mut s1, &[*t0, *t1]);
                                                        e.step(&mut s2, &[u0, u1]);
                                                        let (mut n0, mut n1) = (Vec::new(), Vec::new());
                                                        turns(e, &s1, 0, 15, &mut n0);
                                                        turns(e, &s1, 1, 15, &mut n1);
                                                        for v0 in &n0 {
                                                            for v1 in &n1 {
                                                                let (Some(w0), Some(w1)) = (over(v0), over(v1)) else { continue };
                                                                let (mut a2, mut b2) = (s1, s2);
                                                                e.step(&mut a2, &[*v0, *v1]);
                                                                e.step(&mut b2, &[w0, w1]);
                                                                let (ha, hb) = ([a2.fighters[0].hp, a2.fighters[1].hp], [b2.fighters[0].hp, b2.fighters[1].hp]);
                                                                if ha != hb {
                                                                    shown += 1;
                                                                    let tj = |t: &RawTurn| marshal::session::turn_json(a0.tick, t, e);
                                                                    eprintln!("DIFF2 tick 1: {} | {} (twin {} | {}) -> at {:?} {:?} (twin {:?} {:?}), shots {:?} (twin {:?}); tick 2: {} | {} (twin {} | {}) -> hp {:?} at {:?} {:?}; twin hp {:?} at {:?} {:?}", tj(t0), tj(t1), tj(&u0), tj(&u1), s1.fighters[0].pos, s1.fighters[1].pos, s2.fighters[0].pos, s2.fighters[1].pos, s1.projectiles().iter().map(|p| (p.pos, p.exact_pos, p.target)).collect::<Vec<_>>(), s2.projectiles().iter().map(|p| (p.pos, p.exact_pos, p.target)).collect::<Vec<_>>(), tj(v0), tj(v1), tj(&w0), tj(&w1), ha, a2.fighters[0].pos, a2.fighters[1].pos, hb, b2.fighters[0].pos, b2.fighters[1].pos);
                                                                    if shown >= 8 {
                                                                        break 'two;
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if tally.1 + other <= 60 {
                                            eprintln!("{}", json!({ "pair": [digest_json(d0), digest_json(dg)], "worth": [w0, a.worth], "depth": a.depth, "g": stem }));
                                        }
                                        tally.2 += gap;
                                        tally.3 = tally.3.max(gap);
                                    }
                                }
                                _ => {}
                            }
                        }
                        st.log_out().expect("cannot write the store");
                        tally.0 += same;
                        tally.1 += other;
                        tally.4 += held_same;
                        tally.5 += held_diff;
                        if st.full() {
                            halt.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        rows.push(json!({ "store": { "offered": offered, "added": added, "size": st.len(), "files": st.files(), "same_worth": same, "other_worth": other, "held_same": held_same, "held_other": held_diff } }));
                    }
                    rows
                };
                let mut rows = run(full, max);
                if beside && tried < budget && rows.iter().any(|r| r["stopped"] == true) {
                    let mut q = queue.lock().unwrap();
                    if q.gpu > 0 {
                        q.given.push((j.unwrap_or(0), tried));
                        continue;
                    }
                    drop(q);
                    limit.set(budget);
                    rows = run(full, max);
                }
                let checked = if check > 0 && !full { Some(run(true, check)) } else { None };
                let line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "real_turn": marshal::session::turn_json(start.tick, &real, e), "rows": rows, "full": checked, "cpu": beside, "at": (begun.elapsed().as_secs_f64() * 10.0).round() / 10.0 });
                // the text is made before the lock is taken and written in one go: formatted
                // straight into the file, a line held up every other thread
                let mut text = line.to_string();
                text.push('\n');
                let _ = out.lock().unwrap().write_all(text.as_bytes());
                }
            }
        };
        #[cfg(feature = "gpu")]
        let feeds = plan.feeders > 0;
        #[cfg(not(feature = "gpu"))]
        let feeds = false;
        // --mills N: N threads with the GPU's own solver, and --beside M that solve on the CPU
        // next to them, all on the same tables and the same store
        let mills = num("--mills", 0.0) as usize;
        if mills > 0 {
            #[cfg(not(feature = "gpu"))]
            panic!("--mills needs grow3 built with --features gpu");
            #[cfg(feature = "gpu")]
            {
                let p = marshal::mill::Plan {
                    threads: mills,
                    qos: num("--mill-qos", 9.0) as u32,
                    prove: num("--mill-prove", 0.0) != 0.0,
                    caps: num("--mill-caps", 1.0) != 0.0,
                    listers: num("--mill-listers", 2.0) as usize,
                    solves: num("--mill-solves", 8.0) as usize,
                    nodes: num("--mill-nodes", 6000.0) as usize,
                    trips: num("--mill-trips", 5.0) as usize,
                    most: num("--mill-most", 262144.0) as usize,
                    least: num("--mill-least", 65536.0) as usize,
                    misses: num("--mill-misses", 32768.0) as usize,
                    fold: num("--mill-fold", 1.0) > 0.0,
                    rounds: num("--mill-rounds", 4.0) as usize,
                    duos: num("--mill-duos", 8192.0) as usize,
                    trios: num("--mill-trios", 2048.0) as usize,
                    twos: num("--mill-twos", 1.0) > 0.0,
                    group: num("--mill-group", 8.0) as usize,
                    trust: num("--mill-trust", 1000.0),
                    first_asks: num("--mill-asks", 16.0) as usize,
                    first_paths: num("--mill-paths", 8.0) as usize,
                    tiles: num("--mill-tiles", 4.0) as u32,
                    depth: max,
                    roots: std::env::var("MILL_CELLS").is_ok(),
                    mem: num("--mill-mem", 3000.0) as usize * 1_000_000,
                    codes: num("--mill-codes", 256.0) as usize * 1_000_000,
                    slack: num("--mill-slack", 1e-7),
                    stack: plan.stack,
                };
                let one = |e: &'static Engine, s: &State, x: usize| {
                    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
                    turns(e, s, x, 1, &mut ours);
                    turns(e, s, 1 - x, 1, &mut theirs);
                    let t = OneTick::new(e).play(s, x, &mut ours, &mut theirs);
                    let (floor, ceiling) = t.bounds();
                    let v = if floor == ceiling {
                        floor as f64
                    } else {
                        let (m, rows, cols) = distinct(&t.gains(), ours.len(), theirs.len());
                        lp_game(&m, rows.len(), cols.len()).0
                    };
                    Worth { v, floor: [floor, -ceiling] }
                };
                let whole = |e: &'static Engine, s: &State, x: usize, r: u32| {
                    let (win, rules) = (Window::new(e), OneTick::new(e));
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: Some(Last { rules: &rules, games: &games }), kill: Default::default(), near, depth: r };
                    value(&mut c, s, r)
                };
                // (the same with nothing the GPU ever wrote)
                let own_games = Cache::new_ones(if num("--mill-check", 0.0) > 1.0 { 21 } else { 0 });
                let proof = |e: &'static Engine, s: &State, x: usize, r: u32| {
                    let (win, rules) = (Window::new(e), OneTick::new(e));
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: Some(Last { rules: &rules, games: &own_games }), kill: Default::default(), near: None, depth: r };
                    value(&mut c, s, r)
                };
                let groups = |e: &Engine, s: &State, i: usize, r: u32| sooner_is_better(e, s, i, r) && pads_near(e, s, i, r, PadKind::Health) == 0;
                // (--mill-lists 0: the lists as the CPU solver makes them, which takes far longer)
                let (quick, checked) = (num("--mill-lists", 1.0) > 0.0, num("--mill-check", 0.0) > 0.0);
                let took = [const { std::sync::Mutex::new(Vec::<[u32; 2]>::new()) }; 8];
                let lists = |e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>| {
                    if !quick {
                        return turns(e, s, seat, r, out);
                    }
                    let t0 = Instant::now();
                    grow3_lists::turns(e, s, seat, r, out);
                    if checked {
                        let (t1, mut same) = (Instant::now(), Vec::new());
                        turns(e, s, seat, r, &mut same);
                        took[r.min(7) as usize].lock().unwrap().push([(t1 - t0).as_nanos() as u32, t1.elapsed().as_nanos() as u32]);
                        let code = |l: &[RawTurn]| l.iter().map(|t| t.pack()).collect::<Vec<_>>();
                        assert!(code(out) == code(&same), "a list of turns made quickly is another: {r} ticks, seat {seat}, {:?}\n{:?}\n{:?}", s.fighters, code(out), code(&same));
                    }
                };
                let hooks = marshal::mill::Hooks { turns: &lists, twos: &twos, turns_key: &turns_key, groups: &groups, shot: &shot_worth, hit: &|e, s, i, r| hit_worth(e, s, i, r, max), calm: &|e, s, i, r| hit_worth(e, s, i, r, max).is_some() || pads_near(e, s, i, r, PadKind::Health) == 0, last: &one, whole: &whole, proof: (num("--mill-check", 0.0) > 1.0).then_some(&proof), lp: lp_game, ones: &games, near: &worths, check: num("--mill-check", 0.0) > 0.0 };
                assert!(one_on && near_bits > 0, "--mills needs --one-bits and --near-bits");
                let t0 = Instant::now();
                let r = std::thread::scope(|scope| {
                    for _ in 0..num("--beside", 0.0) as usize {
                        scope.spawn(|| {
                            marshal::feed::class_of_work(num("--beside-qos", 0.0) as u32);
                            work(None)
                        });
                    }
                    marshal::mill::run(&p, &hooks, &|pause| work(Some(Wait::Mill(pause)))).expect("the GPU's solver stopped")
                });
                let wall = t0.elapsed().as_secs_f64();
                for (k, ms, runs) in victris_gpu::last::by_kernel() {
                    eprintln!("{k:>14} {ms:9.1} ms {runs:6} runs");
                }
                let deep = json!({ "grouped": r.grouped, "kids": r.kids, "wants": r.wants, "rests": r.rests, "listers_s": r.listers_ms / 1e3, "feeder_s": r.worked_ms / 1e3, "taken_back": r.taken_back, "capped": r.capped, "passes": r.passes, "put_in": r.put_in, "idle": r.idle, "dropped": r.dropped, "held_mb": r.held >> 20, "gpu_mb": r.gpu_bytes >> 20 });
                if checked {
                    for (r, l) in took.iter().enumerate() {
                        let l = l.lock().unwrap();
                        if !l.is_empty() {
                            // (the last half of them: until then tables are made that both use)
                            let of = |k: usize| {
                                let mut v: Vec<u32> = l[l.len() / 2..].iter().map(|t| t[k]).collect();
                                v.sort();
                                format!("{:.1} us each (half of them under {:.1})", v.iter().map(|t| *t as f64).sum::<f64>() / v.len() as f64 / 1e3, v[v.len() / 2] as f64 / 1e3)
                            };
                            eprintln!("{} lists of turns for {r} ticks the same both ways, {} against {}", l.len(), of(0), of(1));
                        }
                    }
                }
                eprintln!("{}", json!({ "trios": { "cleared": [r.cleared, r.lists_gone], "lists_by_gpu": [r.lists_there, r.lists_hard, r.lists_checked], "worth": r.trios[0], "bound": r.trios[1], "hard": r.trios_hard, "there": r.trios_there / r.duo_trips.max(1), "born": r.born, "asks": r.trio_asks, "told": r.trio_told[0], "joined": r.trio_told[1], "looks": r.trio_looks, "cells": r.trio_cells, "kids": r.trio_kids, "needs": r.trio_needs, "no_slot": r.trio_waits[0], "no_page": r.trio_waits[1], "odd": r.trio_odd }, "tiles": { "settled": r.settled, "paths": r.paths, "few_lines": r.few_lines, "led": [r.whys[0], r.whys[1], r.whys[2]], "trios": [r.whys[3], r.whys[4]] } }));
                eprintln!("{}", json!({ "mill": { "wall": wall, "gpu_busy": (r.lines_ms + r.ones_ms) / 1e3 / wall, "lines_ms": r.lines_ms, "ones_ms": r.ones_ms, "threads_busy": r.busy_ms / 1e3 / wall, "wait_ms": r.wait_ms, "start_ms": r.start_ms,
                    "trips": r.trips, "lines": r.lines, "cells": r.cells, "played": r.played, "left": r.left, "ones_lists": r.ones_lists, "led": r.led, "led_cells": r.led_cells, "longest": r.longest, "duos": r.duos, "duos_hard": r.duos_hard, "rounds": r.rounds, "duo_trips": r.duo_trips, "behind": r.behind, "duos_there": r.duos_there / r.duo_trips.max(1), "deep": deep, "helped": r.helped, "forgot": r.forgot, "cells_per_trip": r.cells / r.trips.max(1), "found": r.kinds[0], "no_game": r.kinds[1], "missing": r.kinds[2], "by_hand": r.kinds[3], "why": r.why, "no_room": r.kinds[4],
                    "positions": r.nodes, "games": r.games, "ones": r.ones, "ones_cpu": r.ones_cpu, "whole": r.whole, "lists": r.lists } }));
            }
        } else if feeds {
            #[cfg(feature = "gpu")]
            {
                let t0 = Instant::now();
                let r = marshal::feed::run(&plan, &|e, s, seat, l| turns(e, s, seat, 1, l), &|pause| work(Some(Wait::Feed(pause)))).expect("cannot open the GPU");
                let (t, wall) = (&r.trips, t0.elapsed().as_secs_f64());
                eprintln!("{}", json!({
                    "feed": { "wall": wall, "trips": t.trips, "games": t.games, "per_trip": t.games as f64 / t.trips.max(1) as f64, "pairs": t.pairs, "turns": t.turns, "sent_back": t.back,
                        "gpu_ms": t.gpu_ms, "gpu_busy": t.gpu_ms / 1e3 / wall, "pack_ms": t.pack_ms, "sides": t.sides, "sides_ms": t.sides_ms, "wait_ms": t.wait_ms, "feeders_idle_ms": r.feeders_idle_ms, "solvers_idle_ms": r.idle_ms, "taken_back": r.taken, "solves": r.solves }
                }));
            }
        } else {
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| work(None));
                }
            });
        }
    }
    #[cfg(feature = "gpu")]
    if BENCH.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        feed_bench();
    }
    let _ = order;
    #[cfg(feature = "gpu")]
    if let Some(p) = &pool {
        let st = p.stats();
        eprintln!("gpu: {} pairs in {} tables, {} batches ({:.0} pairs a batch), {:.2} s on the GPU, {} pairs sent back to the CPU", st.pairs, st.jobs, st.batches, st.pairs as f64 / st.batches.max(1) as f64, st.gpu_ms / 1e3, st.flagged);
    }
    if GPU_CHECKED.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        eprintln!("gpu check: {} pairs played on both, {} differ", GPU_CHECKED.load(std::sync::atomic::Ordering::Relaxed), GPU_WRONG.load(std::sync::atomic::Ordering::Relaxed));
    }
    if list_checks > 0 {
        let n: Vec<u64> = LISTED.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed)).collect();
        eprintln!("lists checked at {max} ticks: {} positions, {} turns played, {} outcomes of their own, {} of them not on the list, {} that nothing on the list stands for", n[0], n[1], n[2], n[3], n[4]);
    }
    if FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) || SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("pairs answered by a fold and played too: {} same, {} not", FOLDED[0].load(std::sync::atomic::Ordering::Relaxed), FOLDED[1].load(std::sync::atomic::Ordering::Relaxed));
    }
    if ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("one-tick tables: {} pairs differ from the engine", ONE_WRONG.load(std::sync::atomic::Ordering::Relaxed));
    }
    eprintln!("games solved by the simplex {}, needed a second way {}, not right by any way {} (largest gap left {:.6} hp)", LP_COUNT[0].load(std::sync::atomic::Ordering::Relaxed), LP_COUNT[1].load(std::sync::atomic::Ordering::Relaxed), LP_COUNT[2].load(std::sync::atomic::Ordering::Relaxed), LP_WORST.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6);
    if let Some(shelf) = &shelf {
        let mut st = shelf.write().unwrap();
        if lookup == 0 {
            if store_merge > 0 { st.flush() } else { st.merge() }.expect("cannot write the store");
        }
        eprintln!("store: {} records in {} files{}", st.len(), st.files(), if st.full() { " (at its limit: the run ended there)" } else { "" });
        let t = agree.lock().unwrap();
        eprintln!("different situations with one fingerprint: same worth {}, other worth {} (mean gap {:.2} hp, largest {:.1})", t.0, t.1, if t.1 > 0 { t.2 / t.1 as f64 } else { 0.0 }, t.3);
        eprintln!("answers the store already had: same worth {}, other worth {}", t.4, t.5);
        eprintln!("turns in an answer: {:?}", MIX_SIZES.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>());
    }
}
