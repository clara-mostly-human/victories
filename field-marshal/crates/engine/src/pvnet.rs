//! One network read from the raw board with two outputs: how likely each fighter is to win from
//! here, and what each fighter does here. Trained on the search's own conclusions (`aztrain`):
//! the value on who went on to win, the moves on where the search put its visits. It is the
//! search's memory: a kind of position searched once is known the next time it comes up,
//! wherever on the map and whenever in the game, because the inputs describe the position as
//! the fighter stands in it (where the opponent is from here, the walls around both, shots and
//! blasts on their way, every cooldown and status), not the path that led to it.
//!
//! A trunk reads one fighter's view and gives a score `g` and one number per kind of turn.
//! Fighter 0 wins with chance sigmoid(g(0's view) - g(1's view)), so the two fighters' chances
//! add up to one by construction. Fighter x's turns are weighted by the trunk on x's view.
//!
//! A kind of turn is a movement (none, a step in one of 8 directions, a dash in one of 8) with an
//! attack (none, or one of up to three attacks by its place in the rules): 17 x 4 = 68 kinds.
//!
//! The inputs are facts of the board, mostly yes/no, laid out so that "the opponent is two tiles
//! north-east of me" is one input of its own: no input is a judgment of whether something is
//! good. Only the inputs that are not zero are passed on (`Inputs`), about 60 of 635.
//!
//! The walls are given three tiles out around both fighters: a push throws a fighter three
//! tiles, so a wall three tiles behind either is a slam. Networks made before the opponent's
//! third ring was added (611 inputs, walls two tiles out around the opponent) still load and
//! play exactly as they did; `PvNet::widened` gives such a network the new inputs with
//! weights of zero, so it starts from everything it knows and learns the ring on top.

use crate::geom::{add, chebyshev, DIR_VEC, P, SUB};
use crate::map::PadKind;
use crate::observe::can_see;
use crate::rules::AttackKind;
use crate::state::{FState, Fighter, State, NO_BUFF};
use crate::turn::{AttackIn, DirIn, RawTurn};
use crate::Engine;

/// Per fighter: hp, buff, status, every cooldown, where it stands against the zone.
const FS: usize = 27;
const R_OPP: i32 = 6;
const R_WALL: i32 = 3;
const R_WALL_T: i32 = 2;
const R_SHOT: i32 = 4;
const R_AREA: i32 = 2;
const N_OPP: usize = ((2 * R_OPP + 1) * (2 * R_OPP + 1)) as usize;
const N_WALL: usize = ((2 * R_WALL + 1) * (2 * R_WALL + 1)) as usize;
const N_WALL_T: usize = ((2 * R_WALL_T + 1) * (2 * R_WALL_T + 1)) as usize;
const N_SHOT: usize = ((2 * R_SHOT + 1) * (2 * R_SHOT + 1)) as usize;
const N_AREA: usize = ((2 * R_AREA + 1) * (2 * R_AREA + 1)) as usize;
/// What is on its way to one fighter: the other's shots around it, whether one is on course and
/// how soon, the nearest one's heading, a blast it stands in and its fuse, the nearest blast.
const TH: usize = N_SHOT + 1 + 4 + 8 + 1 + 7 + N_AREA;
const PADS: usize = 4;
const B_OPP: usize = 2 * FS;
const B_OFF: usize = B_OPP + N_OPP;
const B_DIST: usize = B_OFF + 2;
const B_SEE: usize = B_DIST + 13;
/// Which way the opponent lies at any distance: left / level / right, above / level / below,
/// and whether it is farther off sideways, the same, or farther off up and down.
const B_SIDE: usize = B_SEE + 1;
const B_WALL: usize = B_SIDE + 9;
const B_WALL_T: usize = B_WALL + N_WALL;
const B_THREAT: usize = B_WALL_T + N_WALL_T;
const B_PADS: usize = B_THREAT + 2 * TH;
const B_CTX: usize = B_PADS + 8 * PADS;
/// Number of inputs of one view in networks made before the opponent's third ring of walls.
pub const IN_OLD: usize = B_CTX + 3;
/// The walls exactly three tiles from the opponent (the outer ring of the 7 x 7 around it; the
/// inner 5 x 5 is at `B_WALL_T`). They come after every older input, so an older network's
/// weights are the first `IN_OLD` rows of a newer one's.
const B_RING_T: usize = IN_OLD;
const N_RING_T: usize = (8 * R_WALL) as usize;
/// Number of inputs of one view in networks made before the pads' last-ticks inputs.
pub const IN_RING: usize = B_RING_T + N_RING_T;
/// How soon each pad that is not out appears, sharply: two ramps a pad, over its last 10 and its
/// last 40 ticks (0 until then, 1 on the tick it appears). The older input counts the whole
/// 200 ticks, so a pad that appears in 3 ticks and one that appears in 12 look nearly alike
/// there, and who stands where in those ticks decides who gets it. They come after every older
/// input, as the ring does.
const B_SOON: usize = IN_RING;
const N_SOON: usize = 2 * PADS;
/// Number of inputs of one view.
pub const IN_SOON: usize = B_SOON + N_SOON;
// how long ago the side whose knowledge the position is (`State::since`) last saw the other fighter and each pad that may have been taken
// since: two numbers each, up to 10 and up to 40 ticks. The same for the view of that side itself and for the other fighter's; the second block
// is no longer written, but older programs and the chip's search still read it for the other's view: `PvNet::one_ages` gives it the first one's weights.
// Nobody's knowledge, or seen now: none of them.
const B_SINCE: usize = IN_SOON;
const N_SINCE: usize = 2 * (1 + PADS);
/// Inputs in all. Networks made before the ones above read the first `IN_SOON`.
pub const IN: usize = B_SINCE + 2 * N_SINCE;
/// The most inputs that can be other than zero at once.
pub const CAP: usize = 192;

/// One view's inputs: only those that are not zero.
#[derive(Clone)]
pub struct Inputs {
    pub n: usize,
    /// how many of them, the first, are inputs an `IN_OLD` network has
    pub n0: usize,
    /// how many of them, the first, are inputs an `IN_RING` network has
    pub n1: usize,
    /// how many of them, the first, are inputs an `IN_SOON` network has
    pub n2: usize,
    pub idx: [u16; CAP],
    pub val: [f32; CAP],
}

impl Default for Inputs {
    fn default() -> Inputs {
        Inputs { n: 0, n0: 0, n1: 0, n2: 0, idx: [0; CAP], val: [0.0; CAP] }
    }
}

impl Inputs {
    #[inline]
    fn put(&mut self, i: usize, v: f32) {
        if v != 0.0 && self.n < CAP {
            debug_assert!(i < IN);
            self.idx[self.n] = i as u16;
            self.val[self.n] = v;
            self.n += 1;
        }
    }
    #[inline]
    fn on(&mut self, i: usize) {
        self.put(i, 1.0);
    }
    /// `on(base + k)` for every bit `k` set in `bits`, lowest first.
    #[inline]
    fn on_each(&mut self, base: usize, mut bits: u64) {
        while bits != 0 {
            self.on(base + bits.trailing_zeros() as usize);
            bits &= bits - 1;
        }
    }
    /// All inputs, zeros included (for tests).
    pub fn dense(&self) -> Vec<f32> {
        let mut v = vec![0.0; IN];
        for k in 0..self.n {
            v[self.idx[k] as usize] += self.val[k];
        }
        v
    }
}

fn fighter_inputs(e: &Engine, s: &State, x: usize, b: usize, out: &mut Inputs) {
    let f = &s.fighters[x];
    out.put(b, f.hp.max(0) as f32 / e.rules.max_hp.max(1) as f32);
    let buff = if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick).max(0) };
    out.put(b + 1, buff as f32 / 50.0);
    out.put(b + 2, (buff > 0) as u8 as f32);
    out.put(b + 3, (f.state == FState::Idle) as u8 as f32);
    out.put(b + 4, (f.state == FState::Stunned) as u8 as f32);
    out.put(b + 5, (f.state == FState::Recovering || f.state == FState::Dashing) as u8 as f32);
    out.put(b + 6, if f.state == FState::Idle { 0.0 } else { (f.state_end - s.tick).clamp(0, 12) as f32 / 12.0 });
    out.on(b + 7 + f.cd_move.clamp(0, 4) as usize);
    out.put(b + 12, f.cd_dash.clamp(0, 12) as f32 / 12.0);
    out.put(b + 13, (f.cd_dash == 0) as u8 as f32);
    out.put(b + 14, (f.cd_dash > 0 && f.cd_dash <= 2) as u8 as f32);
    for want in 0..3usize {
        let cd = e.rules.attacks.iter().enumerate().find(|(_, a)| matches!((&a.kind, want), (AttackKind::Projectile { .. }, 0) | (AttackKind::Area { .. }, 1) | (AttackKind::Burst { .. }, 2))).map(|(i, a)| (f.cd_attack[i], a.cooldown.max(1)));
        if let Some((c, m)) = cd {
            out.put(b + 15 + want, c.min(m) as f32 / m as f32);
            out.put(b + 18 + want, (c == 0) as u8 as f32);
            out.put(b + 21 + want, (c > 0 && c <= 2) as u8 as f32);
        }
    }
    let far = chebyshev(f.pos, e.map.center);
    out.put(b + 24, far.min(15) as f32 / 15.0);
    out.put(b + 25, (far > s.zone_radius) as u8 as f32);
    out.put(b + 26, (s.zone_radius - far).clamp(-5, 10) as f32 / 10.0);
}

/// What fighter `a` has on its way to the fighter standing at `v`.
fn threat_inputs(e: &Engine, s: &State, a: usize, v: [i32; 2], b: usize, out: &mut Inputs) {
    let side = 2 * R_SHOT + 1;
    let mut soonest: Option<i32> = None;
    let mut nearest: Option<(i32, usize)> = None;
    let mut seen = [false; N_SHOT];
    for (k, p) in s.projectiles().iter().enumerate() {
        if p.owner as usize != a {
            continue;
        }
        let (dx, dy) = (p.pos[0] - v[0], p.pos[1] - v[1]);
        if dx.abs() <= R_SHOT && dy.abs() <= R_SHOT {
            let cell = ((dy + R_SHOT) * side + dx + R_SHOT) as usize;
            if !seen[cell] {
                seen[cell] = true;
                out.on(b + cell);
            }
        }
        let d = dx.abs().max(dy.abs());
        if nearest.map(|n| d < n.0).unwrap_or(true) {
            nearest = Some((d, k));
        }
        // on course: its line passes within half a tile of the fighter, ahead of it, in reach
        let (lx, ly) = ((p.target[0] - p.origin[0]) as f64, (p.target[1] - p.origin[1]) as f64);
        let len = (lx * lx + ly * ly).sqrt();
        if len > 0.0 {
            let (rx, ry) = (v[0] as f64 * SUB as f64 - p.exact_pos[0] as f64, v[1] as f64 * SUB as f64 - p.exact_pos[1] as f64);
            let along = (rx * lx + ry * ly) / len;
            let off = (rx * ly - ry * lx).abs() / len;
            let reach = (p.max_travel - p.traveled) as f64;
            if along >= 0.0 && along <= reach + 0.5 * SUB as f64 && off < 0.5 * SUB as f64 {
                let ticks = (along / (p.speed.max(1) as f64 * SUB as f64)).ceil().max(1.0) as i32;
                soonest = Some(soonest.map(|t| t.min(ticks)).unwrap_or(ticks));
            }
        }
    }
    let mut at = b + N_SHOT;
    if let Some(t) = soonest {
        out.on(at);
        out.on(at + 1 + (t.clamp(1, 4) - 1) as usize);
    }
    at += 5;
    if let Some((_, k)) = nearest {
        let p = &s.projectiles()[k];
        let (lx, ly) = ((p.target[0] - p.origin[0]) as f64, (p.target[1] - p.origin[1]) as f64);
        if lx != 0.0 || ly != 0.0 {
            let o = ((ly.atan2(lx) / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(8);
            out.on(at + o as usize);
        }
    }
    at += 8;
    let mut fuse: Option<i32> = None;
    let mut near: Option<(i32, [i32; 2])> = None;
    for ar in s.areas().iter().filter(|ar| ar.owner as usize == a) {
        if e.map.in_blast(ar.pos, ar.radius, v) {
            let t = (ar.explodes_tick - s.tick).clamp(0, 6);
            fuse = Some(fuse.map(|f| f.min(t)).unwrap_or(t));
        }
        let d = chebyshev(ar.pos, v);
        if near.map(|n| d < n.0).unwrap_or(true) {
            near = Some((d, [ar.pos[0] - v[0], ar.pos[1] - v[1]]));
        }
    }
    if let Some(t) = fuse {
        out.on(at);
        out.on(at + 1 + t as usize);
    }
    at += 8;
    if let Some((_, [dx, dy])) = near {
        if dx.abs() <= R_AREA && dy.abs() <= R_AREA {
            out.on(at + ((dy + R_AREA) * (2 * R_AREA + 1) + dx + R_AREA) as usize);
        }
    }
}

const _: () = assert!(R_WALL == crate::map::NEAR && R_WALL_T == 2);

/// The inner 5 x 5 of a tile's 7 x 7 of walls (`MapData::walls_near`), one bit a tile, row by row.
#[inline]
fn inner_walls(near: u64) -> u32 {
    let mut bits = 0u32;
    for row in 0..5 {
        bits |= ((near >> ((row + 1) * 7 + 1)) as u32 & 31) << (row * 5);
    }
    bits
}

/// The outer ring of a tile's 7 x 7 of walls, one bit a tile, row by row: the top row's seven,
/// the two ends of each of the five rows between, the bottom row's seven.
#[inline]
fn ring_walls(near: u64) -> u32 {
    let mut bits = near as u32 & 127;
    for row in 1..6 {
        let ends = (near >> (row * 7)) as u32;
        bits |= (ends & 1 | (ends >> 6 & 1) << 1) << (5 + 2 * row);
    }
    bits | ((near >> 42) as u32 & 127) << 17
}

/// What the two fighters know of each other in a position: each as it was on the last tick they
/// saw each other, and how many ticks ago that was (0: they see each other now, and `seen` is
/// the fighters as they are). Sight runs both ways, so one age serves both. Before they have met,
/// `seen` is where they started.
///
/// `believed`: `seen[i]` stands where the other fighter's search guessed `i` to be (the guesses
/// the arena saves with its lessons), and the board is read as the bot reads such a guess in
/// play without `PvConfig::known`: as a position, with nothing saying how old the belief is.
/// For lessons only (`GameLog::samples_believed`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub seen: [Fighter; 2],
    pub age: u16,
    pub believed: bool,
}

impl Known {
    /// For a position with no history: in sight, or as if sight was lost this tick.
    pub fn start(e: &Engine, s: &State) -> Known {
        let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
        Known { seen: s.fighters, age: if sees { 0 } else { 1 }, believed: false }
    }

    /// What they know one tick on, in the position `next` the game moved to.
    pub fn next(&self, e: &Engine, next: &State) -> Known {
        if can_see(&e.rules, &e.map, next.fighters[0].pos, next.fighters[1].pos) {
            Known { seen: next.fighters, age: 0, believed: self.believed }
        } else {
            Known { seen: self.seen, age: self.age.saturating_add(1), believed: self.believed }
        }
    }
}

/// The board as fighter `x` knows it (`Known`). In sight this is `encode`. Out of sight the other
/// fighter is read as it was when last seen (its cooldowns run down by the ticks since, which is
/// the least they can be), its shots and bursts that `x` does not see are left out, and the
/// in-sight input carries the ticks since instead: below zero, 1/20 a tick, down to -2. Nothing
/// of where the other really is now reaches the inputs. (The pads' state is still the true one:
/// a pad taken out of sight shows as taken.)
pub fn encode_known(e: &Engine, s: &State, x: usize, k: &Known, out: &mut Inputs) {
    if k.age == 0 {
        return encode(e, s, x, out);
    }
    let mut v = *s;
    let age = k.age as i32;
    let mut o = k.seen[1 - x];
    o.cd_move = (o.cd_move - age).max(0);
    o.cd_dash = (o.cd_dash - age).max(0);
    for cd in o.cd_attack.iter_mut() {
        *cd = (*cd - age).max(0);
    }
    v.fighters[1 - x] = o;
    let from = s.fighters[x].pos;
    let mut n = 0;
    for i in 0..s.n_projectiles as usize {
        let p = s.projectiles[i];
        if p.owner as usize == x || can_see(&e.rules, &e.map, from, p.pos) {
            v.projectiles[n] = p;
            n += 1;
        }
    }
    v.n_projectiles = n as u8;
    let mut n = 0;
    for i in 0..s.n_areas as usize {
        let a = s.areas[i];
        if a.owner as usize == x || can_see(&e.rules, &e.map, from, a.pos) {
            v.areas[n] = a;
            n += 1;
        }
    }
    v.n_areas = n as u8;
    encode_as(e, &v, x, if k.believed { None } else { Some(-(k.age.min(40) as f32) / 20.0) }, out);
}

/// The board as fighter `x` stands in it.
pub fn encode(e: &Engine, s: &State, x: usize, out: &mut Inputs) {
    encode_as(e, s, x, None, out);
}

/// `encode`, with the in-sight input given (`encode_known`) or read off the position.
fn encode_as(e: &Engine, s: &State, x: usize, see: Option<f32>, out: &mut Inputs) {
    out.n = 0;
    let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
    fighter_inputs(e, s, x, 0, out);
    fighter_inputs(e, s, 1 - x, FS, out);
    let (dx, dy) = (o.pos[0] - f.pos[0], o.pos[1] - f.pos[1]);
    if dx.abs() <= R_OPP && dy.abs() <= R_OPP {
        out.on(B_OPP + ((dy + R_OPP) * (2 * R_OPP + 1) + dx + R_OPP) as usize);
    }
    out.put(B_OFF, dx as f32 / 20.0);
    out.put(B_OFF + 1, dy as f32 / 20.0);
    let d = dx.abs().max(dy.abs());
    if d >= 1 {
        out.on(B_DIST + (d.min(13) - 1) as usize);
    }
    out.put(B_SEE, see.unwrap_or_else(|| can_see(&e.rules, &e.map, f.pos, o.pos) as u8 as f32));
    out.on(B_SIDE + (dx.signum() + 1) as usize);
    out.on(B_SIDE + 3 + (dy.signum() + 1) as usize);
    out.on(B_SIDE + 6 + ((dx.abs() - dy.abs()).signum() + 1) as usize);
    // the walls around both, from the map's table of each tile's 7 x 7 (`MapData::walls_near`):
    // the same inputs in the same order as asking tile by tile, row by row
    let around = e.map.walls_near(o.pos);
    out.on_each(B_WALL, e.map.walls_near(f.pos));
    out.on_each(B_WALL_T, inner_walls(around) as u64);
    threat_inputs(e, s, 1 - x, f.pos, B_THREAT, out);
    threat_inputs(e, s, x, o.pos, B_THREAT + TH, out);
    for i in 0..PADS {
        let Some(pd) = e.map.pads.get(i) else { continue };
        let b = B_PADS + 8 * i;
        out.put(b, (pd.pos[0] - f.pos[0]) as f32 / e.map.w.max(1) as f32);
        out.put(b + 1, (pd.pos[1] - f.pos[1]) as f32 / e.map.h.max(1) as f32);
        out.put(b + 2, if s.pads[i].available { 0.0 } else { (s.pads[i].respawn_tick - s.tick).clamp(0, 200) as f32 / 200.0 });
        out.put(b + 3, if pd.kind == PadKind::Power { 1.0 } else { -1.0 });
        out.put(b + 4, s.pads[i].available as u8 as f32);
        let (mine, theirs) = (chebyshev(pd.pos, f.pos), chebyshev(pd.pos, o.pos));
        out.put(b + 5, mine.min(20) as f32 / 20.0);
        out.put(b + 6, theirs.min(20) as f32 / 20.0);
        out.put(b + 7, (mine < theirs) as u8 as f32);
    }
    out.put(B_CTX, s.tick as f32 / 600.0);
    out.put(B_CTX + 1, s.zone_radius.clamp(0, 15) as f32 / 15.0);
    out.on(B_CTX + 2);
    out.n0 = out.n;
    // the ring three tiles from the opponent, row by row
    out.on_each(B_RING_T, ring_walls(around) as u64);
    out.n1 = out.n;
    for i in 0..PADS {
        if e.map.pads.get(i).is_none() || s.pads[i].available {
            continue;
        }
        let left = (s.pads[i].respawn_tick - s.tick).max(0);
        out.put(B_SOON + 2 * i, (10 - left).max(0) as f32 / 10.0);
        out.put(B_SOON + 2 * i + 1, (40 - left).max(0) as f32 / 40.0);
    }
    out.n2 = out.n;
    if s.since.who < 2 {
        // The first block for either view: lessons teach a fighter's moves from its own view alone, so the other's moves, asked with
        // the ages in the second block, were read from inputs no lesson had taught (until Dec 23). See `PvNet::one_ages`.
        let b = B_SINCE;
        let mut ago = |k: usize, seen: i16| {
            let n = (s.tick - seen as i32).max(0);
            out.put(b + 2 * k, n.min(10) as f32 / 10.0);
            out.put(b + 2 * k + 1, n.min(40) as f32 / 40.0);
        };
        ago(0, s.since.other);
        // (an empty pad can't be taken)
        (0..PADS.min(e.map.pads.len())).filter(|i| s.pads[*i].available).for_each(|i| ago(1 + i, s.since.pads[i]));
    }
}

pub const MOVES: usize = 17;
pub const ATTACKS: usize = 4;
pub const CLASSES: usize = MOVES * ATTACKS;
/// The widest hidden layer.
pub const MAX_H: usize = 1024;

/// The kind of a turn (`CLASSES`).
pub fn class_of(t: &RawTurn) -> usize {
    let m = match (t.dash, t.mv) {
        (DirIn::Dir(d), _) => 9 + (d as usize & 7),
        (_, DirIn::Dir(d)) => 1 + (d as usize & 7),
        _ => 0,
    };
    let a = match t.attack {
        AttackIn::Named { attack, .. } => 1 + (attack as usize).min(ATTACKS - 2),
        _ => 0,
    };
    m * ATTACKS + a
}

/// Every turn fighter `x` may consider at `s`: the flagship search's list (steps that are not
/// blocked, every dash, each ready attack at the opponent, the repulsor also after a dash from
/// farther away), without any guess at which is good.
pub fn turns(e: &Engine, s: &State, x: usize, out: &mut Vec<RawTurn>) {
    turns_with(e, s, x, &[None; 3], out)
}

/// `turns`, and with `aim` the shot and the frost burst are on offer also when the other fighter
/// is out of sight, aimed at `aim`: the tile the fighter last knew the other on (the search's
/// root), not where the other really stands, since it cannot see that. The engine takes an
/// attack at any tile, and shots fly on and bounce, so such a shot can land.
pub fn turns_with(e: &Engine, s: &State, x: usize, aim: &[Option<P>], out: &mut Vec<RawTurn>) {
    turns_full(e, s, x, aim, 0, out)
}

/// Added to `corner` of `turns_full`.
pub const REACH: u8 = 4;
/// `turns_full`'s `corner` bit for the two kinds of turn that the lists left out: a shot or a frost at a fighter out of sight that a DASH brings into view, and the step
/// onto the other fighter's own tile, with or without the repulsor.
pub const WHOLE: u8 = 8;
/// A bit beside those two for the graphics chip's lists (`forest`), `PvConfig::dodge`.
pub const DODGE: u8 = 16;
/// And with it `PvConfig::dodge_into`.
pub const INTO: u8 = 32;

/// `turns_with`, and with `corner` the shot is also on offer at a fighter that is out of sight
/// but within the sight radius of the tile the shooter fires from (its own, or the one a step
/// takes it to: the aim is set after the move), when some ray from there reaches the other's
/// tile (`MapData::shot_aim`): the centre line where the step opens it, else a ray off the
/// centre that passes the corner in between. These are shots the rules allow and sight does
/// not show; a list without them can neither take them nor know where they can land.
///
/// `corner` 2 adds the shot off one wall (`MapData::shot_aim_off_wall`) where no straight ray
/// reaches the other's tile: the same shot on offer, on more tiles.
///
/// `corner` + 4 (`REACH`): a frost burst is on offer where the rules take it, seen from the tile the turn ends on, as the engine judges it: also when a step or
/// dash brings the other within its range, and not when the turn takes it out of range or sight. Without it the range counts from the tile the turn begins on.
///
/// `corner` + 8 (`WHOLE`): two kinds of turn that real players use and the list never had. (1) A dash that brings a hidden fighter into view goes with the shot (and, with
/// `corner` 3, the frost) at it, as a step does: the aim is judged from where the dash ends. (2) The step onto the other fighter's tile, plain or with the repulsor: it
/// goes there if the other leaves this tick, and stays put if not, so the repulsor finds it beside us either way.
pub fn turns_full(e: &Engine, s: &State, x: usize, aim: &[Option<P>], corner: u8, out: &mut Vec<RawTurn>) {
    out.clear();
    let (reach, whole, corner) = (corner & REACH != 0, corner & WHOLE != 0, corner & !(REACH | WHOLE | DODGE | INTO));
    let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
    if f.state != FState::Idle || !f.alive || !o.alive {
        out.push(RawTurn::IDLE);
        return;
    }
    let in_sight = can_see(&e.rules, &e.map, f.pos, o.pos);
    // the tiles an attack may be aimed at: the other fighter when in sight, else the blind aims
    let mut targets: [Option<P>; 3] = [None; 3];
    if in_sight {
        targets[0] = Some(o.pos);
    } else {
        let mut k = 0;
        for p in aim.iter().flatten() {
            if *p != f.pos && !targets[..k].contains(&Some(*p)) && k < 3 {
                targets[k] = Some(*p);
                k += 1;
            }
        }
    }
    let seen = targets[0].is_some();
    let d = chebyshev(f.pos, o.pos);
    let area_range = e.rules.attacks.iter().find_map(|a| match a.kind { AttackKind::Area { range, .. } => Some(range), _ => None }).unwrap_or(0);
    let ready = |want: u8| {
        e.rules.attacks.iter().enumerate().find(|(i, a)| {
            f.cd_attack[*i] == 0
                && match (&a.kind, want) {
                    (AttackKind::Projectile { .. }, 0) => seen,
                    (AttackKind::Area { .. }, 1) => seen,
                    (AttackKind::Burst { .. }, 2) => d <= 3,
                    _ => false,
                }
        }).map(|(i, _)| i as u8)
    };
    let (shot, frost, burst) = (ready(0), ready(1), ready(2));
    // the gun, when it is loaded, whether or not the other is in sight
    let gun = if corner > 0 {
        e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && matches!(a.kind, AttackKind::Projectile { .. })).map(|(i, _)| i as u8)
    } else {
        None
    };
    // the shot past a corner from `from`: not when the other is in sight from the tile the
    // fighter starts the tick on (the shot at its tile is on offer then), nor a second copy
    // of a blind aim
    let past_corner = |from: P| -> Option<P> {
        if in_sight || chebyshev(from, o.pos) > e.rules.sight_radius {
            return None;
        }
        let off_wall = || {
            let speed = gun.and_then(|g| match e.rules.attacks[g as usize].kind {
                AttackKind::Projectile { speed, bounces, .. } if bounces > 0 => Some(speed),
                _ => None,
            })?;
            e.map.shot_aim_off_wall(from, o.pos, speed)
        };
        e.map.shot_aim(from, o.pos).or_else(|| if corner > 1 { off_wall() } else { None }).filter(|a| !targets.contains(&Some(*a)))
    };
    // `corner` 3: the frost burst at a fighter out of sight, one aim for each tile it is thrown from: the other's own tile when the step
    // brings it into view, else the tile beside it that is in view and whose blast holds it and the most of the tiles around it (the first
    // of equals, row by row). The rules only let a frost be aimed at a tile in view.
    let frost_dark = if corner > 2 && !in_sight {
        e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && matches!(a.kind, AttackKind::Area { .. })).map(|(i, _)| i as u8)
    } else {
        None
    };
    let frost_beside = |from: P| -> Option<P> {
        let far = area_range.min(e.rules.sight_radius);
        let open = |c: P| c != from && chebyshev(from, c) <= far && !e.map.is_wall(c) && e.map.has_line_of_sight(from, c);
        if chebyshev(from, o.pos) > far + 1 {
            return None;
        }
        if open(o.pos) {
            return Some(o.pos);
        }
        let mut best: Option<(i32, P)> = None;
        for y in -1..=1 {
            for x in -1..=1 {
                let c = [o.pos[0] + x, o.pos[1] + y];
                if c == o.pos || c[0] < 0 || c[1] < 0 || c[0] >= e.map.w || c[1] >= e.map.h || !open(c) || !e.map.in_blast(c, 1, o.pos) {
                    continue;
                }
                let mut n = 0;
                for v in -1..=1 {
                    for u in -1..=1 {
                        let p = [o.pos[0] + u, o.pos[1] + v];
                        n += (p[0] >= 0 && p[1] >= 0 && p[0] < e.map.w && p[1] < e.map.h && e.map.in_blast(c, 1, p)) as i32;
                    }
                }
                if best.is_none_or(|b| n > b.0) {
                    best = Some((n, c));
                }
            }
        }
        best.map(|b| b.1).filter(|c| !targets.contains(&Some(*c)))
    };
    let burst_far = if burst.is_none() && f.cd_dash == 0 && d <= 3 + e.rules.dash_distance {
        e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && matches!(a.kind, AttackKind::Burst { .. })).map(|(i, _)| i as u8)
    } else {
        None
    };
    // may a frost be aimed at `t` from `from`? (the engine's own rule)
    let in_reach = |from: P, t: P| t != from && chebyshev(from, t) <= area_range.min(e.rules.sight_radius) && !e.map.is_wall(t) && e.map.has_line_of_sight(from, t);
    // `end`: the tile the turn ends on
    let with_attacks = |mv: RawTurn, dash: bool, from: Option<P>, end: P, out: &mut Vec<RawTurn>| {
        out.push(mv);
        if let Some(a) = shot {
            for t in targets.iter().flatten() {
                out.push(mv.with_attack(a, *t));
            }
        }
        if let (Some(a), Some(t)) = (gun, from.and_then(|p| past_corner(p))) {
            out.push(mv.with_attack(a, t));
        }
        if let Some(a) = burst {
            out.push(mv.with_burst(a));
        } else if let (Some(a), true) = (burst_far, dash) {
            out.push(mv.with_burst(a));
        }
        if let Some(a) = frost {
            for t in targets.iter().flatten() {
                if if reach { in_reach(end, *t) } else { chebyshev(f.pos, *t) <= area_range } {
                    out.push(mv.with_attack(a, *t));
                }
            }
        }
        if let Some(a) = frost_dark {
            if let Some(t) = from.and_then(|p| frost_beside(p)) {
                out.push(mv.with_attack(a, t));
            }
        }
    };
    with_attacks(RawTurn::IDLE, false, Some(f.pos), f.pos, out);
    if f.cd_move == 0 {
        for dir in 0..8u8 {
            let dest = add(f.pos, DIR_VEC[dir as usize]);
            if e.map.step_blocked(f.pos, dir) {
                continue;
            }
            if dest == o.pos {
                if whole {
                    out.push(RawTurn::step(dir));
                    out.extend(burst.map(|a| RawTurn::step(dir).with_burst(a)));
                }
                continue;
            }
            with_attacks(RawTurn::step(dir), false, Some(dest), dest, out);
        }
    }
    if f.cd_dash == 0 {
        for dir in 0..8u8 {
            let mut end = f.pos;
            for _ in 0..if reach || whole { e.rules.dash_distance } else { 0 } {
                let next = add(end, DIR_VEC[dir as usize]);
                if e.map.step_blocked(end, dir) || next == o.pos {
                    break;
                }
                end = next;
            }
            // (only where it brings the other into view: past a corner it would aim at one that sees the dash come)
            let into_view = whole && !in_sight && end != o.pos && can_see(&e.rules, &e.map, end, o.pos);
            with_attacks(RawTurn::dash(dir), true, into_view.then_some(end), end, out);
        }
    }
}

/// The hidden units' curve: z / (1 + |z|). It flattens toward -1 and 1 but its slope never
/// reaches zero, so a unit pushed far out during training can still come back (with a curve
/// clamped flat, as `rawnet::act` is, two thirds of the second layer went dead in the first
/// epoch and stayed there).
#[inline]
pub fn act(z: f32) -> f32 {
    z / (1.0 + z.abs())
}

/// The slope of `act` at `z`.
#[inline]
pub fn act_d(z: f32) -> f32 {
    let d = 1.0 + z.abs();
    1.0 / (d * d)
}

#[inline(always)]
fn axpy(acc: &mut [f32], x: f32, w: &[f32]) {
    for (a, w) in acc.iter_mut().zip(w.iter()) {
        *a += x * *w;
    }
}

/// One block of a layer: for each of `B` units from `at`, its bias and then every input times
/// its weight to the unit, added in the order the inputs come. The running sums are a local
/// array of a fixed size, so the compiler holds them in registers for the whole block where
/// `axpy` over the layer loads and stores every unit's sum once for each input. A unit's sum is
/// built from the same numbers in the same order either way, so it comes out the same to the
/// last bit.
#[inline(always)]
fn block<'w, const B: usize>(out: &mut [f32], bias: &[f32], at: usize, n: usize, input: &impl Fn(usize) -> (f32, &'w [f32])) {
    let mut acc = [0.0f32; B];
    acc.copy_from_slice(&bias[at..at + B]);
    for k in 0..n {
        let (x, row) = input(k);
        let row: &[f32; B] = row[at..at + B].try_into().unwrap();
        for j in 0..B {
            acc[j] += x * row[j];
        }
    }
    out[at..at + B].copy_from_slice(&acc);
}

/// `block::<128>` with 512-bit registers written out: the same fused steps in the same order.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
#[inline(always)]
fn wide<'w>(out: &mut [f32], bias: &[f32], at: usize, n: usize, input: &impl Fn(usize) -> (f32, &'w [f32])) {
    use std::arch::x86_64::*;
    let (o, b) = (&mut out[at..at + 128], &bias[at..at + 128]);
    // SAFETY: every load and store is inside a slice checked to hold 128 numbers
    unsafe {
        let mut a: [__m512; 8] = std::array::from_fn(|j| _mm512_loadu_ps(b.as_ptr().add(16 * j)));
        for k in 0..n {
            let (x, row) = input(k);
            let row = &row[at..at + 128];
            let x = _mm512_set1_ps(x);
            for j in 0..8 {
                a[j] = _mm512_fmadd_ps(x, _mm512_loadu_ps(row.as_ptr().add(16 * j)), a[j]);
            }
        }
        for j in 0..8 {
            _mm512_storeu_ps(o.as_mut_ptr().add(16 * j), a[j]);
        }
    }
}

/// `wide` for 256 units: a row's weights are read in longer runs.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
#[inline(always)]
fn wider<'w>(out: &mut [f32], bias: &[f32], at: usize, n: usize, input: &impl Fn(usize) -> (f32, &'w [f32])) {
    use std::arch::x86_64::*;
    let (o, b) = (&mut out[at..at + 256], &bias[at..at + 256]);
    // SAFETY: every load and store is inside a slice checked to hold 256 numbers
    unsafe {
        let mut a: [__m512; 16] = std::array::from_fn(|j| _mm512_loadu_ps(b.as_ptr().add(16 * j)));
        for k in 0..n {
            let (x, row) = input(k);
            let row = &row[at..at + 256];
            let x = _mm512_set1_ps(x);
            for j in 0..16 {
                a[j] = _mm512_fmadd_ps(x, _mm512_loadu_ps(row.as_ptr().add(16 * j)), a[j]);
            }
        }
        for j in 0..16 {
            _mm512_storeu_ps(o.as_mut_ptr().add(16 * j), a[j]);
        }
    }
}

#[cfg(not(all(target_arch = "x86_64", target_feature = "avx512f")))]
#[inline(always)]
fn wide<'w>(out: &mut [f32], bias: &[f32], at: usize, n: usize, input: &impl Fn(usize) -> (f32, &'w [f32])) {
    block::<128>(out, bias, at, n, input);
}

/// One layer for two fighters' numbers at once: `outs[v][j] = bias[j] + the sum over the inputs of xs[v][i] times row i's weight
/// to unit j`, each sum built in the order `layer` builds it, so it comes out the same to the last bit. A weight is read from
/// memory once for both fighters: for a layer larger than the nearest cache that reading, not the sums, is what takes the time.
/// Rows are `h` weights each, one after the other. Only for 512-bit registers; false (and nothing done) without them.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
fn layer_two(outs: [&mut [f32]; 2], bias: &[f32], rows: &[f32], xs: [&[f32]; 2]) -> bool {
    use std::arch::x86_64::*;
    let h = bias.len();
    let n = xs[0].len();
    assert!(xs[1].len() == n && rows.len() == n * h && outs.iter().all(|o| o.len() == h));
    let [o0, o1] = outs;
    // blocks of 8 registers a fighter, the last one as many as are left, its last register only as wide as is left
    let mut at = 0;
    while at < h {
        let left = h - at;
        // SAFETY: every register read or written lies inside `h` numbers from `at`, by `two`'s own mask, and the lengths are checked
        unsafe {
            macro_rules! two {
                ($r:literal) => {{
                    let rest = left.min(16 * $r) - 16 * ($r - 1);
                    let m: __mmask16 = if rest >= 16 { !0 } else { (1u16 << rest) - 1 };
                    let mask = |j: usize| if j + 1 == $r { m } else { !0 };
                    let mut a: [__m512; $r] = std::array::from_fn(|j| _mm512_maskz_loadu_ps(mask(j), bias.as_ptr().add(at + 16 * j)));
                    let mut b = a;
                    let mut row = rows.as_ptr().add(at);
                    for i in 0..n {
                        let x = _mm512_set1_ps(*xs[0].get_unchecked(i));
                        let y = _mm512_set1_ps(*xs[1].get_unchecked(i));
                        for j in 0..$r {
                            let w = if j + 1 == $r { _mm512_maskz_loadu_ps(m, row.add(16 * j)) } else { _mm512_loadu_ps(row.add(16 * j)) };
                            // under 128 units `layer` multiplies and adds in two roundings: so here, for the same numbers
                            if left >= 128 {
                                a[j] = _mm512_fmadd_ps(x, w, a[j]);
                                b[j] = _mm512_fmadd_ps(y, w, b[j]);
                            } else {
                                a[j] = _mm512_add_ps(a[j], _mm512_mul_ps(x, w));
                                b[j] = _mm512_add_ps(b[j], _mm512_mul_ps(y, w));
                            }
                        }
                        row = row.wrapping_add(h);
                    }
                    for j in 0..$r {
                        _mm512_mask_storeu_ps(o0.as_mut_ptr().add(at + 16 * j), mask(j), a[j]);
                        _mm512_mask_storeu_ps(o1.as_mut_ptr().add(at + 16 * j), mask(j), b[j]);
                    }
                    at += 16 * $r;
                }};
            }
            match left.div_ceil(16) {
                1 => two!(1),
                2 => two!(2),
                3 => two!(3),
                4 => two!(4),
                5 => two!(5),
                6 => two!(6),
                7 => two!(7),
                _ => two!(8),
            }
        }
    }
    true
}

/// `layer_two` with the weights in one run of memory (`pack_rows`), for layers of whole blocks of 128 units: the same steps in the
/// same order, so the same numbers to the last bit; the nearest cache is filled ahead of the reads.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
fn layer_packed(outs: [&mut [f32]; 2], bias: &[f32], rows: &Packed, xs: [&[f32]; 2]) {
    use std::arch::x86_64::*;
    let h = bias.len();
    let n = xs[0].len();
    assert!(h % 128 == 0 && xs[1].len() == n && rows.0.len() * 16 == n * h && outs.iter().all(|o| o.len() == h));
    let [o0, o1] = outs;
    let mut row = rows.0.as_ptr() as *const f32;
    for at in (0..h).step_by(128) {
        // SAFETY: the lengths are checked above; a prefetch past the end does nothing
        unsafe {
            let mut a: [__m512; 8] = std::array::from_fn(|j| _mm512_loadu_ps(bias.as_ptr().add(at + 16 * j)));
            let mut b = a;
            for i in 0..n {
                let x = _mm512_set1_ps(*xs[0].get_unchecked(i));
                let y = _mm512_set1_ps(*xs[1].get_unchecked(i));
                for j in 0..8 {
                    _mm_prefetch::<_MM_HINT_T0>(row.wrapping_add(AHEAD + 16 * j) as *const i8);
                    let w = _mm512_load_ps(row.add(16 * j));
                    a[j] = _mm512_fmadd_ps(x, w, a[j]);
                    b[j] = _mm512_fmadd_ps(y, w, b[j]);
                }
                row = row.wrapping_add(128);
            }
            for j in 0..8 {
                _mm512_storeu_ps(o0.as_mut_ptr().add(at + 16 * j), a[j]);
                _mm512_storeu_ps(o1.as_mut_ptr().add(at + 16 * j), b[j]);
            }
        }
    }
}

/// The second layer's weights as whole numbers of 16 bits: half the memory to go through, and twice the products a step. Each unit has a scale of
/// its own, as large as keeps its sum within 32 bits whatever the inputs (which are within 1), so a weight is off by about a 10,000th of the largest.
#[derive(Clone, Debug)]
pub struct Short {
    /// blocks of 128 units; in each, for every two inputs, their two weights to each unit side by side
    w: Vec<Shorts>,
    /// by unit: what its sum is multiplied by
    back: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
#[repr(C, align(64))]
struct Shorts([i16; 32]);

/// Whether networks read from here on use `Short`.
pub static SHORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// An input of 1 as a whole number.
const ONE: f32 = 2048.0;

/// `n` rows of `h` weights for `layer_short`.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
fn pack_short(rows: &[f32], h: usize) -> Option<Short> {
    let n = rows.len() / h;
    if h % 128 != 0 || n % 2 != 0 || !std::arch::is_x86_feature_detected!("avx512vnni") {
        return None;
    }
    let scale: Vec<f32> = (0..h)
        .map(|j| {
            let (sum, top) = (0..n).fold((0.0f32, 1e-9f32), |(s, t), i| (s + rows[i * h + j].abs(), t.max(rows[i * h + j].abs())));
            (2.0e9 / ONE / (sum + 1e-6)).min(32000.0 / top)
        })
        .collect();
    let mut w = Vec::with_capacity(n * h / 32);
    for at in (0..h).step_by(128) {
        for i in (0..n).step_by(2) {
            for j in 0..8 {
                w.push(Shorts(std::array::from_fn(|k| {
                    let u = at + 16 * j + k / 2;
                    (rows[(i + k % 2) * h + u] * scale[u]).round() as i16
                })));
            }
        }
    }
    Some(Short { w, back: scale.iter().map(|s| 1.0 / (s * ONE)).collect() })
}

/// `layer_packed` with whole numbers (`Short`).
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
#[target_feature(enable = "avx512f,avx512bw,avx512vnni")]
unsafe fn layer_short(outs: [&mut [f32]; 2], bias: &[f32], rows: &Short, xs: [&[f32]; 2]) {
    use std::arch::x86_64::*;
    let h = bias.len();
    let n = xs[0].len();
    assert!(h % 128 == 0 && n % 2 == 0 && n <= 1024 && xs[1].len() == n && rows.w.len() * 32 == n * h && rows.back.len() == h && outs.iter().all(|o| o.len() == h));
    let mut whole = [[Shorts([0; 32]); 32]; 2];
    for (x, w) in xs.iter().zip(whole.iter_mut()) {
        let to = w.as_mut_ptr() as *mut i16;
        let one = _mm512_set1_ps(ONE);
        for i in (0..n / 16 * 16).step_by(16) {
            let v = _mm512_cvtps_epi32(_mm512_mul_ps(_mm512_loadu_ps(x.as_ptr().add(i)), one));
            _mm256_storeu_si256(to.add(i) as *mut __m256i, _mm512_cvtsepi32_epi16(v));
        }
        for i in n / 16 * 16..n {
            *to.add(i) = (x[i] * ONE).round() as i16;
        }
    }
    let (x, y) = (whole[0].as_ptr() as *const i32, whole[1].as_ptr() as *const i32);
    let [o0, o1] = outs;
    let mut row = rows.w.as_ptr() as *const i32;
    for at in (0..h).step_by(128) {
        let mut a = [_mm512_setzero_si512(); 8];
        let mut b = a;
        for i in 0..n / 2 {
            let (x, y) = (_mm512_set1_epi32(*x.add(i)), _mm512_set1_epi32(*y.add(i)));
            for j in 0..8 {
                _mm_prefetch::<_MM_HINT_T0>(row.wrapping_add(AHEAD + 16 * j) as *const i8);
                let w = _mm512_load_si512(row.add(16 * j) as *const __m512i);
                a[j] = _mm512_dpwssd_epi32(a[j], x, w);
                b[j] = _mm512_dpwssd_epi32(b[j], y, w);
            }
            row = row.wrapping_add(128);
        }
        for j in 0..8 {
            let (back, from) = (_mm512_loadu_ps(rows.back.as_ptr().add(at + 16 * j)), _mm512_loadu_ps(bias.as_ptr().add(at + 16 * j)));
            _mm512_storeu_ps(o0.as_mut_ptr().add(at + 16 * j), _mm512_fmadd_ps(_mm512_cvtepi32_ps(a[j]), back, from));
            _mm512_storeu_ps(o1.as_mut_ptr().add(at + 16 * j), _mm512_fmadd_ps(_mm512_cvtepi32_ps(b[j]), back, from));
        }
    }
}

/// `layer_short` for one view.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
#[target_feature(enable = "avx512f,avx512bw,avx512vnni")]
unsafe fn layer_short_one(out: &mut [f32], bias: &[f32], rows: &Short, xs: &[f32]) {
    use std::arch::x86_64::*;
    let (h, n) = (bias.len(), xs.len());
    assert!(h % 128 == 0 && n % 16 == 0 && n <= 1024 && rows.w.len() * 32 == n * h && rows.back.len() == h && out.len() == h);
    let mut whole = [Shorts([0; 32]); 32];
    let to = whole.as_mut_ptr() as *mut i16;
    let one = _mm512_set1_ps(ONE);
    for i in (0..n).step_by(16) {
        let v = _mm512_cvtps_epi32(_mm512_mul_ps(_mm512_loadu_ps(xs.as_ptr().add(i)), one));
        _mm256_storeu_si256(to.add(i) as *mut __m256i, _mm512_cvtsepi32_epi16(v));
    }
    let x = whole.as_ptr() as *const i32;
    let mut row = rows.w.as_ptr() as *const i32;
    for at in (0..h).step_by(128) {
        let mut a = [_mm512_setzero_si512(); 8];
        for i in 0..n / 2 {
            let x = _mm512_set1_epi32(*x.add(i));
            for j in 0..8 {
                _mm_prefetch::<_MM_HINT_T0>(row.wrapping_add(AHEAD + 16 * j) as *const i8);
                a[j] = _mm512_dpwssd_epi32(a[j], x, _mm512_load_si512(row.add(16 * j) as *const __m512i));
            }
            row = row.wrapping_add(128);
        }
        for j in 0..8 {
            let (back, from) = (_mm512_loadu_ps(rows.back.as_ptr().add(at + 16 * j)), _mm512_loadu_ps(bias.as_ptr().add(at + 16 * j)));
            _mm512_storeu_ps(out.as_mut_ptr().add(at + 16 * j), _mm512_fmadd_ps(_mm512_cvtepi32_ps(a[j]), back, from));
        }
    }
}

/// How far ahead `layer_packed` asks for weights.
const AHEAD: usize = 128 * 6;

/// `n` rows of `h` weights in the order `layer_packed` reads them.
fn pack_rows(rows: &[f32], h: usize) -> Packed {
    let n = rows.len() / h;
    let mut out = Vec::with_capacity(rows.len() / 16);
    for at in (0..h).step_by(128) {
        for i in 0..n {
            for j in 0..8 {
                out.push(Wide(rows[i * h + at + 16 * j..i * h + at + 16 * j + 16].try_into().unwrap()));
            }
        }
    }
    Packed(out)
}

#[cfg(not(all(target_arch = "x86_64", target_feature = "avx512f")))]
fn layer_two(_: [&mut [f32]; 2], _: &[f32], _: &[f32], _: [&[f32]; 2]) -> bool {
    false
}

/// A whole layer before its units' curve: `out[j] = bias[j] + the sum over the n inputs of
/// input k's value times its weight to unit j`, in blocks of 32 units (then 8, 4 and single
/// ones for what is left).
#[inline(always)]
fn layer<'w>(out: &mut [f32], bias: &[f32], n: usize, input: impl Fn(usize) -> (f32, &'w [f32])) {
    let h = out.len();
    let mut at = 0;
    // 128 at once with 512-bit registers, which take twice as many units a step
    #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
    while at + 256 <= h {
        wider(out, bias, at, n, &input);
        at += 256;
    }
    if cfg!(target_feature = "avx512f") {
        while at + 128 <= h {
            wide(out, bias, at, n, &input);
            at += 128;
        }
    }
    while at + 64 <= h {
        block::<64>(out, bias, at, n, &input);
        at += 64;
    }
    while at + 32 <= h {
        block::<32>(out, bias, at, n, &input);
        at += 32;
    }
    while at + 8 <= h {
        block::<8>(out, bias, at, n, &input);
        at += 8;
    }
    while at + 4 <= h {
        block::<4>(out, bias, at, n, &input);
        at += 4;
    }
    while at < h {
        block::<1>(out, bias, at, n, &input);
        at += 1;
    }
}

#[inline(always)]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    // four running sums, so the compiler can use vector instructions
    let mut s = [0.0f32; 4];
    let n = a.len().min(b.len());
    let (ca, cb) = (a[..n].chunks_exact(4), b[..n].chunks_exact(4));
    let (ra, rb) = (ca.remainder(), cb.remainder());
    for (x, y) in ca.zip(cb) {
        for k in 0..4 {
            s[k] += x[k] * y[k];
        }
    }
    let mut t = s[0] + s[1] + s[2] + s[3];
    for (x, y) in ra.iter().zip(rb.iter()) {
        t += x * y;
    }
    t
}

/// What one pass over one view leaves behind: both hidden layers before and after the units'
/// curve, the score `g` and the number for each kind of turn.
#[derive(Clone)]
pub struct Pass {
    pub z1: [f32; MAX_H],
    pub a1: [f32; MAX_H],
    pub z2: [f32; MAX_H],
    pub a2: [f32; MAX_H],
    pub g: f32,
    pub logits: [f32; CLASSES],
}

impl Default for Pass {
    fn default() -> Pass {
        Pass { z1: [0.0; MAX_H], a1: [0.0; MAX_H], z2: [0.0; MAX_H], a2: [0.0; MAX_H], g: 0.0, logits: [0.0; CLASSES] }
    }
}

/// Where each part of the weights starts. Matrices are stored by input: for each input, the
/// weights to every unit of the next layer.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub t1: usize,
    pub b1: usize,
    pub t2: usize,
    pub b2: usize,
    pub vw: usize,
    pub vb: usize,
    pub tp: usize,
    pub pb: usize,
    pub len: usize,
}

pub fn layout(n_in: usize, h1: usize, h2: usize) -> Layout {
    let t1 = 0;
    let b1 = t1 + n_in * h1;
    let t2 = b1 + h1;
    let b2 = t2 + h1 * h2;
    let vw = b2 + h2;
    let vb = vw + h2;
    let tp = vb + 1;
    let pb = tp + h2 * CLASSES;
    Layout { t1, b1, t2, b2, vw, vb, tp, pb, len: pb + CLASSES }
}

#[derive(Clone, Debug)]
pub struct PvNet {
    pub map: String,
    /// inputs of one view this network reads: `IN`, `IN_RING` for one made before the pads'
    /// last-ticks inputs, or `IN_OLD` for one made before the opponent's third ring of walls
    pub n_in: usize,
    pub h1: usize,
    pub h2: usize,
    pub w: Vec<f32>,
    /// the second layer's weights in the order `layer_packed` reads them, made from `w` at its first use (so `w` must not change after)
    pub pack: std::sync::OnceLock<Packed>,
    /// the same as whole numbers of 16 bits, for `layer_short`; None where the processor has not the step it takes
    pub short: std::sync::OnceLock<Option<Short>>,
    /// the first layer's, for `hidden_many`
    pub first: std::sync::OnceLock<Packed>,
}

/// Weights for `layer_packed`: a block of units after the other, each block row by row, at an address the registers like.
#[derive(Clone, Debug)]
pub struct Packed(Vec<Wide>);

#[derive(Clone, Copy, Debug)]
#[repr(C, align(64))]
struct Wide([f32; 16]);

/// The network's reading of a position.
pub struct Eval {
    /// fighter 0's result to come, from -1 (loses) to 1 (wins): 2 * chance to win - 1
    pub v0: f32,
    /// per fighter, the number for each kind of turn (higher: more likely the right turn)
    pub logits: [[f32; CLASSES]; 2],
}

impl PvNet {
    /// A network that knows nothing: every position even, every turn as likely as any other.
    pub fn blank(map: &str, h1: usize, h2: usize, seed: u64) -> PvNet {
        let l = layout(IN, h1, h2);
        let mut w = vec![0.0f32; l.len];
        let mut rng = seed | 1;
        let mut r = |scale: f32| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            ((rng % 20001) as f32 / 10000.0 - 1.0) * scale
        };
        for v in w[l.t1..l.b1].iter_mut() {
            *v = r(0.1);
        }
        for v in w[l.t2..l.b2].iter_mut() {
            *v = r(0.15);
        }
        // the two outputs start at zero
        PvNet { map: map.to_string(), n_in: IN, h1, h2, w, pack: Default::default(), short: Default::default(), first: Default::default() }
    }

    /// Where each part of this network's weights starts.
    pub fn layout(&self) -> Layout {
        layout(self.n_in, self.h1, self.h2)
    }

    /// How many of a view's inputs this network reads: all, or the older ones only.
    #[inline]
    fn count(&self, x: &Inputs) -> usize {
        if self.n_in == IN {
            x.n
        } else if self.n_in == IN_SOON {
            x.n2
        } else if self.n_in == IN_RING {
            x.n1
        } else {
            x.n0
        }
    }

    /// This network reading every input there is now: one made with fewer gets the new ones
    /// with weights of zero, so it reads every position exactly as before until it is trained on.
    pub fn widened(&self) -> PvNet {
        if self.n_in == IN {
            return self.clone();
        }
        let old = self.layout();
        let mut w = Vec::with_capacity(layout(IN, self.h1, self.h2).len);
        w.extend_from_slice(&self.w[..old.b1]);
        w.resize(IN * self.h1, 0.0);
        w.extend_from_slice(&self.w[old.b1..]);
        PvNet { map: self.map.clone(), n_in: IN, h1: self.h1, h2: self.h2, w, pack: Default::default(), short: Default::default(), first: Default::default() }
    }

    /// One pass over one view's inputs.
    pub fn forward(&self, x: &Inputs, p: &mut Pass) {
        self.hidden(x, p);
        self.numbers(p);
    }

    /// The first part of a pass: both hidden layers and the score `g`. A position's value needs
    /// only this much of each view.
    pub fn hidden(&self, x: &Inputs, p: &mut Pass) {
        let (h1, h2) = (self.h1, self.h2);
        let l = self.layout();
        let w = &self.w;
        layer(&mut p.z1[..h1], &w[l.b1..l.b1 + h1], self.count(x), |k| {
            let i = x.idx[k] as usize;
            (x.val[k], &w[l.t1 + i * h1..l.t1 + (i + 1) * h1])
        });
        for j in 0..h1 {
            p.a1[j] = act(p.z1[j]);
        }
        let a1 = &p.a1;
        layer(&mut p.z2[..h2], &w[l.b2..l.b2 + h2], h1, |i| (a1[i], &w[l.t2 + i * h2..l.t2 + (i + 1) * h2]));
        for j in 0..h2 {
            p.a2[j] = act(p.z2[j]);
        }
        p.g = w[l.vb] + dot(&w[l.vw..l.vw + h2], &p.a2[..h2]);
    }

    /// `hidden` for both fighters' views of one position: each view's score, with its second hidden layer left in `a2`.
    pub fn hidden_two(&self, x: &[Inputs; 2], p: &mut [Pass; 2]) {
        let (h1, h2) = (self.h1, self.h2);
        let l = self.layout();
        let w = &self.w;
        for f in 0..2 {
            let (x, p) = (&x[f], &mut p[f]);
            layer(&mut p.z1[..h1], &w[l.b1..l.b1 + h1], self.count(x), |k| {
                let i = x.idx[k] as usize;
                (x.val[k], &w[l.t1 + i * h1..l.t1 + (i + 1) * h1])
            });
            for j in 0..h1 {
                p.a1[j] = act(p.z1[j]);
            }
        }
        let [p, q] = p;
        #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
        let packed = h2 % 128 == 0 && if let Some(rows) = self.short.get_or_init(|| if SHORT.load(std::sync::atomic::Ordering::Relaxed) { pack_short(&w[l.t2..l.t2 + h1 * h2], h2) } else { None }) {
            // SAFETY: `pack_short` made the table only where the processor has the steps
            unsafe { layer_short([&mut p.z2[..h2], &mut q.z2[..h2]], &w[l.b2..l.b2 + h2], rows, [&p.a1[..h1], &q.a1[..h1]]) };
            true
        } else {
            let rows = self.pack.get_or_init(|| pack_rows(&w[l.t2..l.t2 + h1 * h2], h2));
            layer_packed([&mut p.z2[..h2], &mut q.z2[..h2]], &w[l.b2..l.b2 + h2], rows, [&p.a1[..h1], &q.a1[..h1]]);
            true
        };
        #[cfg(not(all(target_arch = "x86_64", target_feature = "avx512f")))]
        let packed = false;
        if !packed && !layer_two([&mut p.z2[..h2], &mut q.z2[..h2]], &w[l.b2..l.b2 + h2], &w[l.t2..l.t2 + h1 * h2], [&p.a1[..h1], &q.a1[..h1]]) {
            for p in [&mut *p, &mut *q] {
                let a1 = &p.a1;
                layer(&mut p.z2[..h2], &w[l.b2..l.b2 + h2], h1, |i| (a1[i], &w[l.t2 + i * h2..l.t2 + (i + 1) * h2]));
            }
        }
        for p in [p, q] {
            for j in 0..h2 {
                p.a2[j] = act(p.z2[j]);
            }
            p.g = w[l.vb] + dot(&w[l.vw..l.vw + h2], &p.a2[..h2]);
        }
    }

    /// `hidden` in whole numbers where the processor has the steps (`Short`), as `hidden_two` does it.
    pub fn hidden_one(&self, x: &Inputs, p: &mut Pass) {
        let two = [self; 2];
        Self::hidden_each(two, [x, x], [Some(p), None]);
    }

    /// `hidden_two` with a network of its own for each fighter's view.
    pub fn hidden_pair(nets: [&PvNet; 2], x: &[Inputs; 2], p: &mut [Pass; 2]) {
        if std::ptr::eq(nets[0], nets[1]) {
            return nets[0].hidden_two(x, p);
        }
        let [p, q] = p;
        Self::hidden_each(nets, [&x[0], &x[1]], [Some(p), Some(q)]);
    }

    fn hidden_each(nets: [&PvNet; 2], x: [&Inputs; 2], p: [Option<&mut Pass>; 2]) {
        for (f, p) in p.into_iter().enumerate() {
            let Some(p) = p else { continue };
            let (net, x) = (nets[f], x[f]);
            #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
            {
                let (h1, h2) = (net.h1, net.h2);
                let l = net.layout();
                let w = &net.w;
                if h2 % 128 == 0 {
                    if let Some(rows) = net.short.get_or_init(|| if SHORT.load(std::sync::atomic::Ordering::Relaxed) { pack_short(&w[l.t2..l.t2 + h1 * h2], h2) } else { None }) {
                        layer(&mut p.z1[..h1], &w[l.b1..l.b1 + h1], net.count(x), |k| {
                            let i = x.idx[k] as usize;
                            (x.val[k], &w[l.t1 + i * h1..l.t1 + (i + 1) * h1])
                        });
                        for j in 0..h1 {
                            p.a1[j] = act(p.z1[j]);
                        }
                        // SAFETY: `pack_short` made the table only where the processor has the steps
                        unsafe { layer_short_one(&mut p.z2[..h2], &w[l.b2..l.b2 + h2], rows, &p.a1[..h1]) };
                        for j in 0..h2 {
                            p.a2[j] = act(p.z2[j]);
                        }
                        p.g = w[l.vb] + dot(&w[l.vw..l.vw + h2], &p.a2[..h2]);
                        continue;
                    }
                }
            }
            net.hidden(x, p);
        }
    }

    /// `numbers_two` with a network of its own for each fighter.
    pub fn numbers_pair(nets: [&PvNet; 2], a2: [&[f32]; 2], logits: &mut [[f32; CLASSES]; 2]) {
        if std::ptr::eq(nets[0], nets[1]) {
            return nets[0].numbers_two(a2, logits);
        }
        for f in 0..2 {
            let (net, a2) = (nets[f], a2[f]);
            let (l, w) = (net.layout(), &net.w);
            layer(&mut logits[f], &w[l.pb..l.pb + CLASSES], net.h2, |j| (a2[j], &w[l.tp + j * CLASSES..l.tp + (j + 1) * CLASSES]));
        }
    }

    /// `hidden_two` for many positions together, the same numbers to the last bit. The weights are gone through once, in pieces that
    /// fit the nearest cache, and every position takes its sums from a piece before the next one is fetched: a large network's weights
    /// come from slow memory, and fetching them is then shared by all the positions.
    #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
    pub fn hidden_many(&self, x: &[&[Inputs; 2]], p: &mut [[Pass; 2]]) {
        use std::arch::x86_64::*;
        const ROWS: usize = 64;
        let (h1, h2) = (self.h1, self.h2);
        let l = self.layout();
        let w = &self.w;
        assert!(x.len() == p.len() && h1 % 128 == 0 && h2 % 128 == 0);
        let first = self.first.get_or_init(|| pack_rows(&w[l.t1..l.t1 + self.n_in * h1], h1));
        let rows = self.pack.get_or_init(|| pack_rows(&w[l.t2..l.t2 + h1 * h2], h2));
        // SAFETY: the packed weights are `n_in` by `h1` and `h1` by `h2` numbers in blocks of 128 units, every input's number is
        // checked to be under `n_in`, and a prefetch past the end does nothing
        unsafe {
            for at in (0..h1).step_by(128) {
                let table = (first.0.as_ptr() as *const f32).add(at * self.n_in);
                let bias = w.as_ptr().add(l.b1 + at);
                for (x, p) in x.iter().zip(p.iter_mut()) {
                    for (x, p) in x.iter().zip(p.iter_mut()) {
                        let n = self.count(x);
                        let (idx, val) = (&x.idx[..n], &x.val[..n]);
                        let mut a: [__m512; 8] = std::array::from_fn(|j| _mm512_loadu_ps(bias.add(16 * j)));
                        for (k, (i, v)) in idx.iter().zip(val).enumerate() {
                            assert!((*i as usize) < self.n_in);
                            if let Some(i) = idx.get(k + 6) {
                                for j in 0..8 {
                                    _mm_prefetch::<_MM_HINT_T0>(table.wrapping_add(*i as usize * 128 + 16 * j) as *const i8);
                                }
                            }
                            let row = table.add(*i as usize * 128);
                            let v = _mm512_set1_ps(*v);
                            for j in 0..8 {
                                a[j] = _mm512_fmadd_ps(v, _mm512_load_ps(row.add(16 * j)), a[j]);
                            }
                        }
                        for j in 0..8 {
                            _mm512_storeu_ps(p.z1.as_mut_ptr().add(at + 16 * j), a[j]);
                        }
                    }
                }
            }
            for p in p.iter_mut().flatten() {
                for j in 0..h1 {
                    p.a1[j] = act(p.z1[j]);
                }
                p.z2[..h2].copy_from_slice(&w[l.b2..l.b2 + h2]);
            }
            let mut piece = rows.0.as_ptr() as *const f32;
            let step = ROWS * 128 / x.len().max(1);
            for at in (0..h2).step_by(128) {
                for from in (0..h1).step_by(ROWS) {
                    for (k, p) in p.iter_mut().enumerate() {
                        // a share of the next piece, on its way while this one is worked on
                        let next = piece.wrapping_add(ROWS * 128);
                        let mut c = k * step;
                        let [p, q] = p;
                        let mut a: [__m512; 8] = std::array::from_fn(|j| _mm512_loadu_ps(p.z2.as_ptr().add(at + 16 * j)));
                        let mut b: [__m512; 8] = std::array::from_fn(|j| _mm512_loadu_ps(q.z2.as_ptr().add(at + 16 * j)));
                        for i in 0..ROWS {
                            let end = k * step + (i + 1) * step / ROWS;
                            while c < end {
                                _mm_prefetch::<_MM_HINT_T1>(next.wrapping_add(c) as *const i8);
                                c += 16;
                            }
                            let row = piece.add(128 * i);
                            let x = _mm512_set1_ps(*p.a1.get_unchecked(from + i));
                            let y = _mm512_set1_ps(*q.a1.get_unchecked(from + i));
                            for j in 0..8 {
                                let w = _mm512_load_ps(row.add(16 * j));
                                a[j] = _mm512_fmadd_ps(x, w, a[j]);
                                b[j] = _mm512_fmadd_ps(y, w, b[j]);
                            }
                        }
                        for j in 0..8 {
                            _mm512_storeu_ps(p.z2.as_mut_ptr().add(at + 16 * j), a[j]);
                            _mm512_storeu_ps(q.z2.as_mut_ptr().add(at + 16 * j), b[j]);
                        }
                    }
                    piece = piece.wrapping_add(ROWS * 128);
                }
            }
        }
        for p in p.iter_mut().flatten() {
            for j in 0..h2 {
                p.a2[j] = act(p.z2[j]);
            }
            p.g = w[l.vb] + dot(&w[l.vw..l.vw + h2], &p.a2[..h2]);
        }
    }

    #[cfg(not(all(target_arch = "x86_64", target_feature = "avx512f")))]
    pub fn hidden_many(&self, x: &[&[Inputs; 2]], p: &mut [[Pass; 2]]) {
        for (x, p) in x.iter().zip(p) {
            self.hidden_two(x, p);
        }
    }

    /// `numbers` for both fighters at once, from their second hidden layers.
    pub fn numbers_two(&self, a2: [&[f32]; 2], logits: &mut [[f32; CLASSES]; 2]) {
        let l = self.layout();
        let h2 = self.h2;
        let w = &self.w;
        let [m, n] = logits;
        if !layer_two([m, n], &w[l.pb..l.pb + CLASSES], &w[l.tp..l.tp + h2 * CLASSES], a2) {
            for (out, a2) in [m, n].into_iter().zip(a2) {
                layer(out, &w[l.pb..l.pb + CLASSES], h2, |j| (a2[j], &w[l.tp + j * CLASSES..l.tp + (j + 1) * CLASSES]));
            }
        }
    }

    /// The rest of a pass: the number for each kind of turn, from the second hidden layer that
    /// `hidden` left in `p`.
    pub fn numbers(&self, p: &mut Pass) {
        let h2 = self.h2;
        let l = self.layout();
        let w = &self.w;
        let a2 = &p.a2;
        layer(&mut p.logits, &w[l.pb..l.pb + CLASSES], h2, |j| (a2[j], &w[l.tp + j * CLASSES..l.tp + (j + 1) * CLASSES]));
    }

    /// Adds to `grad` the slope of a loss with respect to every weight, given the loss's slope
    /// with respect to this view's score (`dg`) and to its number for each kind of turn.
    pub fn backward(&self, x: &Inputs, p: &Pass, dg: f32, dlogits: &[f32; CLASSES], grad: &mut [f32]) {
        let (h1, h2) = (self.h1, self.h2);
        let l = self.layout();
        let w = &self.w;
        grad[l.vb] += dg;
        axpy(&mut grad[l.pb..l.pb + CLASSES], 1.0, dlogits);
        let any_logit = dlogits.iter().any(|d| *d != 0.0);
        let mut dz2 = [0.0f32; MAX_H];
        for j in 0..h2 {
            grad[l.vw + j] += dg * p.a2[j];
            let mut da = dg * w[l.vw + j];
            if any_logit {
                axpy(&mut grad[l.tp + j * CLASSES..l.tp + (j + 1) * CLASSES], p.a2[j], dlogits);
                da += dot(&w[l.tp + j * CLASSES..l.tp + (j + 1) * CLASSES], dlogits);
            }
            dz2[j] = da * act_d(p.z2[j]);
        }
        axpy(&mut grad[l.b2..l.b2 + h2], 1.0, &dz2[..h2]);
        let mut dz1 = [0.0f32; MAX_H];
        for i in 0..h1 {
            axpy(&mut grad[l.t2 + i * h2..l.t2 + (i + 1) * h2], p.a1[i], &dz2[..h2]);
            dz1[i] = dot(&w[l.t2 + i * h2..l.t2 + (i + 1) * h2], &dz2[..h2]) * act_d(p.z1[i]);
        }
        axpy(&mut grad[l.b1..l.b1 + h1], 1.0, &dz1[..h1]);
        for k in 0..self.count(x) {
            let i = x.idx[k] as usize;
            axpy(&mut grad[l.t1 + i * h1..l.t1 + (i + 1) * h1], x.val[k], &dz1[..h1]);
        }
    }

    /// Reads a position: fighter 0's result to come and both fighters' turn numbers.
    pub fn eval(&self, e: &Engine, s: &State) -> Eval {
        let mut x = Inputs::default();
        let mut p = Pass::default();
        encode(e, s, 0, &mut x);
        self.forward(&x, &mut p);
        let (g0, l0) = (p.g, p.logits);
        encode(e, s, 1, &mut x);
        self.forward(&x, &mut p);
        Eval { v0: ((g0 - p.g) * 0.5).tanh(), logits: [l0, p.logits] }
    }

    /// `eval` with each fighter reading only what it knows (`encode_known`).
    pub fn eval_known(&self, e: &Engine, s: &State, k: &Known) -> Eval {
        let mut x = Inputs::default();
        let mut p = Pass::default();
        encode_known(e, s, 0, k, &mut x);
        self.forward(&x, &mut p);
        let (g0, l0) = (p.g, p.logits);
        encode_known(e, s, 1, k, &mut x);
        self.forward(&x, &mut p);
        Eval { v0: ((g0 - p.g) * 0.5).tanh(), logits: [l0, p.logits] }
    }

    /// Gives the second block of ages the weights of the first, so that a program that tells the other fighter's view its ages there
    /// (all made before Dec 23, and the chip's search) reads the same as one that tells them in the first.
    pub fn one_ages(&mut self) {
        if self.n_in == IN {
            self.w.copy_within(B_SINCE * self.h1..(B_SINCE + N_SINCE) * self.h1, (B_SINCE + N_SINCE) * self.h1);
            (self.pack, self.short, self.first) = Default::default();
        }
    }

    pub fn save(&self, path: &std::path::Path, note: &serde_json::Value) -> std::io::Result<()> {
        let json = serde_json::json!({ "kind": "pvnet", "map": self.map, "h1": self.h1, "h2": self.h2, "in": self.n_in, "classes": CLASSES, "note": note, "w": self.w });
        std::fs::write(path, serde_json::to_string(&json).unwrap_or_default())
    }

    pub fn load(path: &std::path::Path) -> Option<PvNet> {
        let text = std::fs::read_to_string(path).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let h1 = v.get("h1")?.as_u64()? as usize;
        let h2 = v.get("h2")?.as_u64()? as usize;
        let n_in = v.get("in")?.as_u64()? as usize;
        if (n_in != IN && n_in != IN_SOON && n_in != IN_RING && n_in != IN_OLD) || v.get("classes")?.as_u64()? as usize != CLASSES || h1 > MAX_H || h2 > MAX_H {
            return None;
        }
        let w: Vec<f32> = v.get("w")?.as_array()?.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
        if w.len() != layout(n_in, h1, h2).len {
            return None;
        }
        Some(PvNet { map: v.get("map").and_then(|m| m.as_str()).unwrap_or("").to_string(), n_in, h1, h2, w, pack: Default::default(), short: Default::default(), first: Default::default() })
    }
}

/// One searched position of a self-play game, for the trainer: the position itself, per fighter
/// the share of the search's visits on each kind of turn (out of 255), the search's own value
/// for fighter 0 (when the search counts in wins), and who won the game.
#[derive(Clone)]
pub struct Sample {
    pub s: State,
    pub pol: [[u8; CLASSES]; 2],
    pub q: f32,
    pub has_q: bool,
    /// 1 fighter 0 won, -1 fighter 1 won, 0 a draw
    pub z: i8,
    /// What the fighters knew of each other here, when each is to be taught on that alone
    /// (`GameLog::samples_known`); None: both are taught on the position as it was.
    pub known: Option<Known>,
}

/// Working room for `loss_grad`.
#[derive(Default)]
pub struct Scratch {
    pa: Pass,
    pb: Pass,
    xa: Inputs,
    xb: Inputs,
    turns: Vec<RawTurn>,
}

/// What one saved position costs under the network, for the trainer's reports.
#[derive(Default, Clone, Copy)]
pub struct Loss {
    /// how far the chance to win is from the target (cross-entropy)
    pub value: f32,
    /// the game had a winner, and whether the network's favourite was that winner
    pub decided: bool,
    pub value_hit: bool,
    /// summed over the fighters that had a choice: cross-entropy between the search's visit
    /// shares and the network's turn shares, the visit shares' own entropy, how many fighters,
    /// and for how many the network's first choice was the search's
    pub policy: f32,
    pub policy_floor: f32,
    pub policy_n: u32,
    pub top_hit: u32,
}

/// The value target for a saved position, as fighter 0's chance to win: the game's result,
/// mixed (`lambda`) with the search's own value where the search counted in wins.
pub fn value_target(r: &Sample, lambda: f32) -> f32 {
    let z = r.z as f32;
    let mix = if r.has_q { (1.0 - lambda) * z + lambda * r.q } else { z };
    0.5 * (1.0 + mix)
}

/// The loss of one saved position, and (with `grad`) its slope added for every weight:
/// cross-entropy of the chance to win against `value_target`, plus `pw` times the cross-entropy
/// of each fighter's turn shares against the search's visit shares.
pub fn loss_grad(net: &PvNet, e: &Engine, r: &Sample, lambda: f32, pw: f32, sc: &mut Scratch, grad: Option<&mut [f32]>) -> Loss {
    match &r.known {
        Some(k) => {
            encode_known(e, &r.s, 0, k, &mut sc.xa);
            encode_known(e, &r.s, 1, k, &mut sc.xb);
        }
        None => {
            encode(e, &r.s, 0, &mut sc.xa);
            encode(e, &r.s, 1, &mut sc.xb);
        }
    }
    net.forward(&sc.xa, &mut sc.pa);
    net.forward(&sc.xb, &mut sc.pb);
    let d = sc.pa.g - sc.pb.g;
    let p = 1.0 / (1.0 + (-d).exp());
    let t = value_target(r, lambda);
    let eps = 1e-7f32;
    let mut out = Loss { value: -(t * (p + eps).ln() + (1.0 - t) * (1.0 - p + eps).ln()), decided: r.z != 0, value_hit: (d > 0.0) == (r.z > 0), ..Default::default() };
    let mut dl = [[0.0f32; CLASSES]; 2];
    for f in 0..2 {
        let logits = if f == 0 { &sc.pa.logits } else { &sc.pb.logits };
        let total: u32 = r.pol[f].iter().map(|v| *v as u32).sum();
        if total == 0 {
            continue;
        }
        // on offer: every turn the fighter may play here, and any kind the search visited
        let mut legal = [false; CLASSES];
        turns(e, &r.s, f, &mut sc.turns);
        for t in &sc.turns {
            legal[class_of(t)] = true;
        }
        for c in 0..CLASSES {
            legal[c] |= r.pol[f][c] > 0;
        }
        if legal.iter().filter(|l| **l).count() < 2 {
            continue;
        }
        let top = (0..CLASSES).filter(|c| legal[*c]).map(|c| logits[c]).fold(f32::MIN, f32::max);
        let mut sum = 0.0f32;
        let mut sm = [0.0f32; CLASSES];
        for c in 0..CLASSES {
            if legal[c] {
                sm[c] = (logits[c] - top).exp();
                sum += sm[c];
            }
        }
        let (mut best_net, mut best_pi) = ((f32::MIN, 0), (0u8, 0));
        for c in 0..CLASSES {
            if !legal[c] {
                continue;
            }
            let q = sm[c] / sum;
            let pi = r.pol[f][c] as f32 / total as f32;
            if pi > 0.0 {
                out.policy -= pi * (q + eps).ln();
                out.policy_floor -= pi * pi.ln();
            }
            dl[f][c] = pw * (q - pi);
            if logits[c] > best_net.0 {
                best_net = (logits[c], c);
            }
            if r.pol[f][c] > best_pi.0 {
                best_pi = (r.pol[f][c], c);
            }
        }
        out.policy_n += 1;
        out.top_hit += (best_net.1 == best_pi.1) as u32;
    }
    if let Some(grad) = grad {
        net.backward(&sc.xa, &sc.pa, p - t, &dl[0], grad);
        net.backward(&sc.xb, &sc.pb, t - p, &dl[1], grad);
    }
    out
}

/// The map's mirror images. A position mirrored left to right or top to bottom is the same
/// position when the walls and pads mirror onto themselves; the trainer shows the network every
/// saved position in each of these images, so what it learns in one corner it knows in all four.
pub struct Sym {
    w: i32,
    h: i32,
    /// which image: bit 0 mirrors x, bit 1 mirrors y; whether the map allows it
    pub ok: [bool; 4],
    /// for each image, the pad that lands where pad i stands
    pad: [Vec<usize>; 4],
    /// for each image, the direction each direction becomes
    dir: [[usize; 8]; 4],
}

impl Sym {
    pub fn of(e: &Engine) -> Sym {
        let (w, h) = (e.map.w, e.map.h);
        let flip = |k: usize, p: [i32; 2]| [if k & 1 != 0 { w - 1 - p[0] } else { p[0] }, if k & 2 != 0 { h - 1 - p[1] } else { p[1] }];
        let mut s = Sym { w, h, ok: [true; 4], pad: [Vec::new(), Vec::new(), Vec::new(), Vec::new()], dir: [[0; 8]; 4] };
        for k in 0..4 {
            for y in 0..h {
                for x in 0..w {
                    if e.map.is_wall([x, y]) != e.map.is_wall(flip(k, [x, y])) {
                        s.ok[k] = false;
                    }
                }
            }
            if flip(k, e.map.center) != e.map.center {
                s.ok[k] = false;
            }
            for (i, pd) in e.map.pads.iter().enumerate() {
                // the pad whose image stands on pad i
                match e.map.pads.iter().position(|q| flip(k, q.pos) == pd.pos && q.kind == pd.kind) {
                    Some(j) => s.pad[k].push(j),
                    None => {
                        s.pad[k].push(i);
                        s.ok[k] = false;
                    }
                }
            }
            for d in 0..8 {
                let v = DIR_VEC[d];
                let m = [if k & 1 != 0 { -v[0] } else { v[0] }, if k & 2 != 0 { -v[1] } else { v[1] }];
                s.dir[k][d] = DIR_VEC.iter().position(|u| *u == m).unwrap_or(d);
            }
        }
        s
    }

    /// The kind of turn that kind `c` becomes in image `k`.
    pub fn class(&self, k: usize, c: usize) -> usize {
        let (m, a) = (c / ATTACKS, c % ATTACKS);
        let m2 = match m {
            0 => 0,
            1..=8 => 1 + self.dir[k][m - 1],
            _ => 9 + self.dir[k][m - 9],
        };
        m2 * ATTACKS + a
    }

    /// The turn `t` as played in image `k`.
    pub fn turn(&self, k: usize, t: &RawTurn) -> RawTurn {
        let dir = |d: DirIn| match d {
            DirIn::Dir(d) => DirIn::Dir(self.dir[k][d as usize & 7] as u8),
            other => other,
        };
        let attack = match t.attack {
            AttackIn::Named { attack, target: crate::turn::TargetIn::Tile(p) } => AttackIn::Named { attack, target: crate::turn::TargetIn::Tile(self.tile(k, p)) },
            other => other,
        };
        RawTurn { mv: dir(t.mv), dash: dir(t.dash), attack, ..*t }
    }

    fn tile(&self, k: usize, p: [i32; 2]) -> [i32; 2] {
        [if k & 1 != 0 { self.w - 1 - p[0] } else { p[0] }, if k & 2 != 0 { self.h - 1 - p[1] } else { p[1] }]
    }

    /// The position `s` in image `k`: everything on the board mirrored, each pad's state moved
    /// to the pad its image stands on.
    pub fn state(&self, k: usize, s: &State) -> State {
        if k == 0 {
            return *s;
        }
        let sub = SUB as i32;
        let exact = |p: [i32; 2]| [if k & 1 != 0 { (self.w - 1) * sub - p[0] } else { p[0] }, if k & 2 != 0 { (self.h - 1) * sub - p[1] } else { p[1] }];
        let mut t = *s;
        for f in t.fighters.iter_mut() {
            f.pos = self.tile(k, f.pos);
        }
        for i in 0..t.n_projectiles as usize {
            let p = &mut t.projectiles[i];
            p.pos = self.tile(k, p.pos);
            p.origin = self.tile(k, p.origin);
            p.target = self.tile(k, p.target);
            p.exact_pos = exact(p.exact_pos);
        }
        for i in 0..t.n_areas as usize {
            t.areas[i].pos = self.tile(k, t.areas[i].pos);
            t.areas[i].origin = self.tile(k, t.areas[i].origin);
        }
        for (i, j) in self.pad[k].iter().enumerate() {
            t.pads[i] = s.pads[*j];
            t.since.pads[i] = s.since.pads[*j];
        }
        t
    }

    /// The saved position `r` in image `k`.
    pub fn image(&self, k: usize, r: &Sample) -> Sample {
        // the fighters as last seen are mirrored as the position is
        let known = r.known.map(|kn| {
            let mut t = r.s;
            t.fighters = kn.seen;
            Known { seen: self.state(k, &t).fighters, age: kn.age, believed: kn.believed }
        });
        let mut out = Sample { s: self.state(k, &r.s), pol: [[0; CLASSES]; 2], q: r.q, has_q: r.has_q, z: r.z, known };
        for f in 0..2 {
            for c in 0..CLASSES {
                out.pol[f][self.class(k, c)] = r.pol[f][c];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wall inputs asked tile by tile, as `encode` made them before the map kept a table.
    fn walls_tile_by_tile(e: &Engine, p: [i32; 2]) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
        let wall = |p: [i32; 2]| p[0] < 0 || p[1] < 0 || p[0] >= e.map.w || p[1] >= e.map.h || e.map.is_wall(p);
        let (mut near, mut inner, mut ring) = (Vec::new(), Vec::new(), Vec::new());
        for wy in -R_WALL..=R_WALL {
            for wx in -R_WALL..=R_WALL {
                if wall([p[0] + wx, p[1] + wy]) {
                    near.push(((wy + R_WALL) * (2 * R_WALL + 1) + wx + R_WALL) as usize);
                }
            }
        }
        for wy in -R_WALL_T..=R_WALL_T {
            for wx in -R_WALL_T..=R_WALL_T {
                if wall([p[0] + wx, p[1] + wy]) {
                    inner.push(((wy + R_WALL_T) * (2 * R_WALL_T + 1) + wx + R_WALL_T) as usize);
                }
            }
        }
        let mut k = 0;
        for wy in -R_WALL..=R_WALL {
            for wx in -R_WALL..=R_WALL {
                if wx.abs().max(wy.abs()) == R_WALL {
                    if wall([p[0] + wx, p[1] + wy]) {
                        ring.push(k);
                    }
                    k += 1;
                }
            }
        }
        (near, inner, ring)
    }

    #[test]
    fn wall_inputs_from_the_table_are_the_ones_asked_tile_by_tile() {
        let listed = |bits: u64| {
            let mut x = Inputs::default();
            x.on_each(0, bits);
            (0..x.n).map(|k| x.idx[k] as usize).collect::<Vec<_>>()
        };
        for name in crate::shipped::MAP_NAMES {
            let e = Engine::shipped(name);
            // every tile of the board, and a margin off it
            for y in -4..e.map.h + 4 {
                for x in -4..e.map.w + 4 {
                    let (near, inner, ring) = walls_tile_by_tile(&e, [x, y]);
                    let bits = e.map.walls_near([x, y]);
                    assert_eq!(listed(bits), near, "{name} {x},{y}");
                    assert_eq!(listed(inner_walls(bits) as u64), inner, "{name} {x},{y}");
                    assert_eq!(listed(ring_walls(bits) as u64), ring, "{name} {x},{y}");
                }
            }
        }
    }
}
