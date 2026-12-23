//! How opponents really move: the odds of each move of a fighter in a position, counted from recorded games.
//!
//! Every move has a few numbers (`numbers`: whether it closes in, where it leads as to sight, pads, walls, the zone and the
//! other's push and gun) and a few places in a table (`marks`: this move with the other standing just there, this move
//! from this tile, this kind of move with this weapon ready). Its odds are the exponent of their weighted sum over that of
//! all moves the fighter has; the weights are the ones under which the moves of the games are the most likely (`fit`).
//! What needs no more than the tiles, the waits of the feet and the pads (`Part::Map`) can be used over the whole
//! movement map.

use crate::geom::{chebyshev, DIR_VEC, P};
use crate::map::PadKind;
use crate::movemap::facts::{Facts, Replies, Stand};
use crate::movemap::{turn_of, GOS, Mirror};
use crate::observe::can_see;
use crate::state::{FState, State};
use crate::step::zone_radius_at;
use crate::Engine;

/// Distances that count as one: 1, 2, 3, 4, 5 and 6, more.
pub(crate) const FAR: usize = 6;
pub const FEET: usize = 7 * FAR + 4;
pub const NUMBERS: usize = FEET + 20;
/// A move ends where a shot from out of sight can hit whatever the fighter then does, and the gun is ready.
pub const BLIND: usize = FEET + 4;
/// How far outside the zone a move ends, by the zone of the next tick and by that of 16 ticks on.
pub const ZONE: std::ops::Range<usize> = FEET + 5..FEET + 7;
pub type Numbers = [f32; NUMBERS];

pub(crate) fn bucket(d: i32) -> usize {
    match d {
        ..=4 => (d.max(1) - 1) as usize,
        5 | 6 => 4,
        _ => 5,
    }
}

/// May fighter `i` make this move now?
pub fn may(e: &Engine, s: &State, i: usize, go: usize) -> bool {
    let f = &s.fighters[i];
    match go {
        0 => true,
        _ if f.state != FState::Idle => false,
        1..=8 => f.cd_move == 0 && !e.map.step_blocked(f.pos, go as u8 - 1),
        _ => f.cd_dash == 0,
    }
}

/// The part that needs only where the two stand (`from`, `other`) and where the move leads.
pub fn feet(e: &Engine, from: P, to: P, other: P, go: usize, out: &mut [f32]) {
    let (d, near) = (chebyshev(from, other), chebyshev(to, other));
    let (k, closer) = (bucket(d), (d - near) as f32);
    match go {
        0 => {}
        1..=8 => {
            out[k] = 1.0;
            out[2 * FAR + k] = closer.max(0.0);
            out[3 * FAR + k] = (-closer).max(0.0);
        }
        _ => {
            out[FAR + k] = 1.0;
            out[4 * FAR + k] = closer.max(0.0);
            out[5 * FAR + k] = (-closer).max(0.0);
        }
    }
    let sees = |p: P| can_see(&e.rules, &e.map, p, other) as u8 as f32;
    out[6 * FAR + k] = sees(to) - sees(from);
    let rest = &mut out[7 * FAR..];
    rest[0] = (chebyshev(from, e.map.center) - chebyshev(to, e.map.center)) as f32;
    rest[1] = (0..8).filter(|d| e.map.step_blocked(to, *d)).count() as f32 / 8.0;
    rest[2] = (go > 0 && (go - 1) % 2 == 1) as u8 as f32;
    rest[3] = (go > 8 && chebyshev(from, to) < e.rules.dash_distance) as u8 as f32;
}

/// The moves of fighter `i` with their numbers. A fighter that can only stand has one.
///
/// `other`: the tile the other is taken to stand on.
pub fn numbers(facts: &Facts, e: &Engine, s: &State, i: usize, other: P, part: Part) -> Vec<(usize, Numbers)> {
    let (f, mut o) = (&s.fighters[i], s.fighters[1 - i]);
    o.pos = other;
    let goes: Vec<usize> = (0..GOS).filter(|g| may(e, s, i, *g)).collect();
    if goes.len() < 2 {
        return vec![(0, [0.0; NUMBERS])];
    }
    let ready = |i: usize, k: fn(&crate::rules::AttackKind) -> bool| e.rules.attacks.iter().zip(&s.fighters[i].cd_attack).any(|(a, cd)| k(&a.kind) && *cd <= 1);
    let gun = |i: usize| ready(i, |k| matches!(k, crate::rules::AttackKind::Projectile { .. }));
    let push = |i: usize| ready(i, |k| matches!(k, crate::rules::AttackKind::Burst { .. }));
    let power = [f, &o].map(|f| (f.power_until > s.tick) as u8 as f32);
    let (air, walls) = if part == Part::All { (facts.air(e, s, i), facts.push_moves(e, s, i)) } else { (Vec::new(), None) };
    let missing = (e.rules.max_hp - f.hp) as f32 / e.rules.max_hp as f32;
    let lead = (f.hp - o.hp) as f32 / 30.0;
    let from = facts.at(s, i);
    // the turns to the nearest pad of a kind that is there or soon will be
    let pad = |at: (u16, usize), kind: PadKind| e.map.pads.iter().enumerate().filter(|(n, d)| d.kind == kind && Facts::pad_clock(s, *n) < 20).map(|(_, d)| facts.turns_to(at, d.pos) as f32).fold(f32::MAX, f32::min);
    goes.into_iter()
        .map(|go| {
            let mut x = [0.0; NUMBERS];
            let mut n = *s;
            let mut both = [crate::RawTurn::IDLE; 2];
            both[i] = turn_of(go);
            e.step(&mut n, &both);
            let to = n.fighters[i].pos;
            feet(e, f.pos, to, o.pos, go, &mut x[..FEET]);
            let r = &mut x[FEET..];
            let closer = (chebyshev(f.pos, o.pos) - chebyshev(to, o.pos)) as f32;
            if let (Some(a), Some(b)) = (from, facts.at(&n, i)) {
                for (k, kind, by) in [(0, PadKind::Power, 1.0), (1, PadKind::Health, missing)] {
                    let (was, is) = (pad(a, kind), pad(b, kind));
                    if was < 99.0 {
                        r[k] = by * (was - 1.0 - is).clamp(-4.0, 4.0);
                        r[k + 2] = by * (chebyshev(to, o.pos) > 0 && e.map.pads.iter().any(|d| d.kind == kind && d.pos == to)) as u8 as f32;
                    }
                }
                let tile = facts.m.tile_at(o.pos) as usize;
                r[4] = (gun(1 - i) && facts.hit_from(b)[tile >> 6] >> (tile & 63) & 1 != 0) as u8 as f32;
            }
            r[5] = (chebyshev(to, e.map.center) - zone_radius_at(&e.rules, &e.map, s.tick + 1)).max(0) as f32;
            r[6] = (chebyshev(to, e.map.center) - zone_radius_at(&e.rules, &e.map, s.tick + 16)).max(0) as f32;
            r[7] = air.iter().filter(|a| a.out[go] == Some(false)).map(|a| a.hp as f32).sum::<f32>() / 12.0;
            match walls.and_then(|w| w[go]).map(|w: Replies| w.stand()) {
                Some(Stand::Open) => r[8] = 1.0,
                Some(Stand::Lost) => r[9] = 1.0,
                _ => {}
            }
            let near = chebyshev(to, o.pos);
            r[10] = (push(i) && near <= 1) as u8 as f32;
            r[11] = (push(1 - i) && near <= 1) as u8 as f32;
            r[12] = push(i) as u8 as f32 * closer;
            r[13] = push(1 - i) as u8 as f32 * closer;
            r[14] = gun(i) as u8 as f32 * can_see(&e.rules, &e.map, to, o.pos) as u8 as f32;
            r[15] = gun(1 - i) as u8 as f32 * can_see(&e.rules, &e.map, to, o.pos) as u8 as f32;
            r[16] = power[0] * closer;
            r[17] = power[1] * closer;
            r[18] = lead.clamp(-2.0, 2.0) * closer;
            r[19] = (o.state != FState::Idle) as u8 as f32 * closer;
            (go, x)
        })
        .collect()
}

/// What a weight is for: the tiles, the feet and the pads (`Dark`: and shots from out of sight and the zone), or the weapons, the power-up and the hp too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Map,
    Dark,
    Weapons,
    All,
}

/// The other's place seen from a fighter, turned and mirrored so that the longer side comes first and both count up.
const SPOTS: usize = 55;
const AT_SPOT: usize = NUMBERS;
const FROM: usize = AT_SPOT + 2 * SPOTS * GOS;
const SIGHT: usize = FROM + 441 * GOS;
pub(crate) const ARMED: usize = SIGHT + 12;
/// Kinds of move for the weapons: standing, a step or a dash that closes in, keeps the distance or gets away.
pub(crate) const KINDS: usize = 7;
pub(crate) const FLAGS: usize = 9;
pub const WEIGHTS: usize = ARMED + FAR * KINDS * FLAGS;

/// A move with its marks: the weights that count for it, each with how much.
pub type Marks = Vec<(u32, f32)>;

impl Part {
    pub fn has(self, weight: usize) -> bool {
        match self {
            Part::All => true,
            Part::Map => weight < FEET + 4 || (AT_SPOT..ARMED).contains(&weight),
            Part::Dark => Part::Map.has(weight) || weight == BLIND || ZONE.contains(&weight),
            Part::Weapons => !(FEET + 4..FEET + 10).contains(&weight),
        }
    }
}

/// Every way to mirror a board.
const ACROSS: [Mirror; 4] = [Mirror { x: false, y: false }, Mirror { x: true, y: false }, Mirror { x: false, y: true }, Mirror { x: true, y: true }];

/// The move `go` with the board turned so that `v` points into the first eighth, and which of `SPOTS` that is.
fn turned(v: P, go: usize) -> (usize, usize) {
    let swap = v[1].abs() > v[0].abs();
    let turn = |p: P| {
        let q = [if v[0] < 0 { -p[0] } else { p[0] }, if v[1] < 0 { -p[1] } else { p[1] }];
        if swap { [q[1], q[0]] } else { q }
    };
    let w = turn(v);
    let (x, y) = (w[0].min(9) as usize, w[1].min(9) as usize);
    let go = if go == 0 {
        0
    } else {
        let (first, d) = if go < 9 { (1, go - 1) } else { (9, go - 9) };
        first + DIR_VEC.iter().position(|q| *q == turn(DIR_VEC[d])).unwrap()
    };
    (x * (x + 1) / 2 + y, go)
}

/// The moves of fighter `i` with their marks. `other`: the tile the other is taken to stand on.
pub fn marks(facts: &Facts, e: &Engine, s: &State, i: usize, other: P, part: Part) -> Vec<(usize, Marks)> {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let v = [other[0] - f.pos[0], other[1] - f.pos[1]];
    let ready = |i: usize, k: fn(&crate::rules::AttackKind) -> bool| e.rules.attacks.iter().zip(&s.fighters[i].cd_attack).any(|(a, cd)| k(&a.kind) && *cd <= 1);
    let kinds: [fn(&crate::rules::AttackKind) -> bool; 3] = [|k| matches!(k, crate::rules::AttackKind::Projectile { .. }), |k| matches!(k, crate::rules::AttackKind::Burst { .. }), |k| matches!(k, crate::rules::AttackKind::Area { .. })];
    let mut flags = [false; FLAGS];
    (0..6).for_each(|n| flags[n] = ready(if n < 3 { i } else { 1 - i }, kinds[n % 3]));
    (flags[6], flags[7], flags[8]) = (f.power_until > s.tick, o.power_until > s.tick, o.cd_dash == 0);
    let seen = can_see(&e.rules, &e.map, f.pos, other) as usize;
    let (home, mirror) = facts.m.home_of(facts.m.tile_at(f.pos));
    let list = numbers(facts, e, s, i, other, part);
    if list.len() < 2 {
        return vec![(0, Vec::new())];
    }
    list.into_iter()
        .map(|(go, x)| {
            let mut out: Marks = x.iter().enumerate().filter(|x| *x.1 != 0.0).map(|(k, x)| (k as u32, *x)).collect();
            // (straight ahead of the other, and on the map's middle lines, a move and its mirror image are the same choice: each has half
            // of both weights, or the odds would hang on which side is called left)
            let same: Vec<usize> = ACROSS.iter().filter(|m| (!m.x || v[0] == 0) && (!m.y || v[1] == 0)).map(|m| facts.m.flip_go(go, *m)).collect();
            for go in &same {
                let (spot, g) = turned(v, *go);
                out.push(((AT_SPOT + ((f.cd_dash == 0) as usize * SPOTS + spot) * GOS + g) as u32, 1.0 / same.len() as f32));
            }
            let here = facts.m.tile_at(f.pos);
            let same: Vec<usize> = facts.m.mirrors.iter().filter(|m| facts.m.image(here, **m) == here).map(|m| facts.m.flip_go(facts.m.flip_go(go, *m), mirror)).collect();
            same.iter().for_each(|g| out.push(((FROM + home as usize * GOS + g) as u32, 1.0 / same.len() as f32)));
            let to = landing(e, f.pos, go);
            let (d, near) = (chebyshev(f.pos, other), chebyshev(to, other));
            let kind = (go > 0) as usize + (go > 8) as usize;
            out.push(((SIGHT + (seen * 2 + can_see(&e.rules, &e.map, to, other) as usize) * 3 + kind) as u32, 1.0));
            let kind = if go == 0 { 0 } else { 1 + 3 * (kind - 1) + (1 + (near - d).signum()) as usize };
            (0..FLAGS).filter(|n| flags[*n]).for_each(|n| out.push(((ARMED + (n * FAR + bucket(d)) * KINDS + kind) as u32, 1.0)));
            (go, out)
        })
        .collect()
}

/// Where a move leads with nobody in the way.
fn landing(e: &Engine, from: P, go: usize) -> P {
    let (n, d) = match go {
        0 => return from,
        1..=8 => (1, go - 1),
        _ => (e.rules.dash_distance, go - 9),
    };
    let mut p = from;
    for _ in 0..n {
        if e.map.step_blocked(p, d as u8) {
            break;
        }
        p = [p[0] + DIR_VEC[d][0], p[1] + DIR_VEC[d][1]];
    }
    p
}

/// The odds of moves with these marks.
pub fn odds(w: &[f32], moves: &[(usize, Marks)]) -> Vec<f32> {
    let mut p: Vec<f32> = moves.iter().map(|(_, x)| x.iter().map(|(k, x)| w[*k as usize] * x).sum()).collect();
    let most = p.iter().copied().fold(f32::MIN, f32::max);
    p.iter_mut().for_each(|x| *x = (*x - most).exp());
    let all: f32 = p.iter().sum();
    p.iter_mut().for_each(|x| *x /= all);
    p
}

/// The odds of the moves of a fighter over the whole map, for the pads and the zone as they are in one position: by the
/// tile the other stands on after its own move, by what the fighter may do (1: step, 2: dash, 3: both; 0 it can only
/// stand), by move, and by its tile.
pub struct Odds {
    tiles: usize,
    p: Vec<f32>,
}

/// What the weights make of every move over the whole map, before it is turned into odds, as `Odds` has them; `f32::MIN`
/// for a move there is not.
pub fn sums(facts: &Facts, e: &Engine, s: &State, i: usize, w: &[f32]) -> Vec<f32> {
    let all: Vec<usize> = (0..facts.m.tiles.len()).collect();
    sums_of(facts, e, s, i, w, Part::Map, &all)
}

/// The same for the other on some tiles only (their places in `MoveMap::tiles`), with the weights of any part.
pub fn sums_of(facts: &Facts, e: &Engine, s: &State, i: usize, w: &[f32], part: Part, others: &[usize]) -> Vec<f32> {
    let m = facts.m;
    let n = m.tiles.len();
    let rows = crate::movemap::parallel(others.len(), |k| {
        let a = others[k];
        let other = m.tile(m.tiles[a]);
        let mut out = vec![f32::MIN; 4 * GOS * n];
        for (b, tile) in m.tiles.iter().enumerate().filter(|b| b.0 != a) {
            for can in 0..4 {
                let mut s = *s;
                let f = &mut s.fighters[i];
                (f.pos, f.state, f.cd_move, f.cd_dash) = (m.tile(*tile), FState::Idle, (can & 1 == 0) as i32, 5 * (can & 2 == 0) as i32);
                s.fighters[1 - i].pos = other;
                for (go, x) in marks(facts, e, &s, i, other, part) {
                    out[(can * GOS + go) * n + b] = x.iter().map(|(k, x)| w[*k as usize] * x).sum();
                }
            }
        }
        out
    });
    rows.concat()
}

impl Odds {
    /// For fighter `i` of `s`; `w` the weights of `Part::Map`.
    pub fn new(facts: &Facts, e: &Engine, s: &State, i: usize, w: &[f32]) -> Odds {
        Odds::from_sums(facts.m.tiles.len(), &sums(facts, e, s, i, w))
    }

    pub fn from_sums(tiles: usize, sums: &[f32]) -> Odds {
        let mut p = vec![0.0; sums.len()];
        for (from, to) in sums.chunks(GOS * tiles).zip(p.chunks_mut(GOS * tiles)) {
            for b in 0..tiles {
                let of = (0..GOS).map(|g| from[g * tiles + b]);
                let most = of.clone().fold(f32::MIN, f32::max);
                let all: f32 = of.clone().filter(|x| *x > f32::MIN).map(|x| (x - most).exp()).sum();
                (0..GOS).filter(|g| from[g * tiles + b] > f32::MIN).for_each(|g| to[g * tiles + b] = (from[g * tiles + b] - most).exp() / all);
            }
        }
        Odds { tiles, p }
    }

    /// By the tile of the fighter that moves (its place in `MoveMap::tiles`).
    #[inline]
    pub fn of(&self, other: usize, can: usize, go: usize) -> &[f32] {
        &self.p[((other * 4 + can) * GOS + go) * self.tiles..][..self.tiles]
    }
}

/// One move of a game: the marks of all there were, and which was made.
#[derive(Clone)]
pub struct Seen {
    pub moves: Vec<(usize, Marks)>,
    pub made: usize,
}

/// The weights of `part` under which the moves made are the most likely, starting from `start` and held to it by `hold`
/// (Adam's way, `rounds` times over all of them, a thousand at a time).
pub fn fit(seen: &[&Seen], part: Part, start: &[f32], hold: f32, rounds: usize) -> Vec<f32> {
    const BATCH: usize = 1024;
    let mut w: Vec<f32> = (0..WEIGHTS).map(|k| if part.has(k) { start[k] } else { 0.0 }).collect();
    let start = w.clone();
    let (mut m, mut v) = (vec![0.0f32; WEIGHTS], vec![0.0f32; WEIGHTS]);
    let mut dice = 1u64;
    let mut order: Vec<u32> = (0..seen.len() as u32).collect();
    let all = (rounds * seen.len().div_ceil(BATCH)) as f32;
    let mut t = 0;
    for _ in 0..rounds {
        for k in (1..order.len()).rev() {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            order.swap(k, ((dice >> 33) % (k as u64 + 1)) as usize);
        }
        for batch in order.chunks(BATCH) {
            let mut g = vec![0.0f32; WEIGHTS];
            for s in batch.iter().map(|k| seen[*k as usize]) {
                let p = odds(&w, &s.moves);
                for (k, ((_, x), p)) in s.moves.iter().zip(&p).enumerate() {
                    let by = (k == s.made) as u8 as f32 - p;
                    x.iter().filter(|x| part.has(x.0 as usize)).for_each(|(a, x)| g[*a as usize] += by * x);
                }
            }
            t += 1;
            let rate = 0.03 * (1.0 - t as f32 / all).max(0.02);
            let fix = [1.0 - 0.9f32.powi(t), 1.0 - 0.999f32.powi(t)];
            for k in 0..WEIGHTS {
                let g = g[k] / batch.len() as f32 - hold * (w[k] - start[k]);
                m[k] = 0.9 * m[k] + 0.1 * g;
                v[k] = 0.999 * v[k] + 0.001 * g * g;
                w[k] += rate * m[k] / fix[0] / ((v[k] / fix[1]).sqrt() + 1e-5);
            }
        }
    }
    w
}
