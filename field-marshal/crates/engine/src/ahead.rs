//! The ticks from the board on, small and quick: what `Crossing::look` finds, in a few thousandths of a second.
//!
//! What makes it small:
//! - A position's waits hardly change what it is worth (0.3 hp, its tiles 1.3 hp), and a fighter that has dashed cannot dash
//!   again within the ticks looked at. So for each side there are only these kinds of wait: not dashed yet (the step ready or
//!   in a tick), just dashed, and dashed at the first tick it could be or at the last (each with the step ready or in a tick);
//!   what dashed in between is worth something between those two. Eight at most, also with a step slowed by frost.
//! - The table for all the time after (`Settled`) has eight waits a side as well and a byte each: 64 bytes for two tiles.
//! - Only pairs of tiles both can be on at a tick are gone through.
//!
//! What makes it quick: the eight waits of the seeker lie side by side and are worked on at once. The other's moves come first
//! and are added up once for each place the seeker can move to; then the seeker's best move is the most of those. The few moves
//! by which the two get in each other's way are put right by themselves.

use super::eight::{self, Eight};
use super::{kind, Crossing, Target, FADE, NONE, PER_HP, REAL};
use crate::geom::chebyshev;
use crate::habits;
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{wait_of, Board, Wait, GOS};
use crate::setupbook::{waits, weapons, Waits};
use crate::state::State;
use crate::Engine;

const LANES: usize = 8;
/// The waits kept in the settled table: step, dash, held.
const KEPT: [(i32, i32, i32); LANES] = [(0, 0, 0), (0, 3, 0), (0, 6, 0), (0, 9, 0), (1, 0, 0), (1, 3, 0), (1, 8, 0), (0, 11, 1)];
/// Parts of a whole in `Settled`.
const WHOLE: i32 = 64;
/// How far apart two can be and still get in each other's way in a tick, and the square of tiles that makes.
const NEAR: i32 = 6;
const WIDE: usize = 2 * NEAR as usize + 1;
/// Odds of a pair of tiles: steps with the dash not ready, dashes with the step not ready, steps and dashes with both, then standing in
/// these three.
const ODDS: usize = 40;
/// Their tiles worked on at a time.
const BLOCK: usize = 16;

fn has(b: &Board, t: usize) -> bool {
    b[t >> 6] >> (t & 63) & 1 != 0
}

fn or(a: &mut Board, b: &Board) {
    a.iter_mut().zip(b).for_each(|(a, b)| *a |= b);
}

fn tiles(b: &Board) -> impl Iterator<Item = usize> + '_ {
    b.iter().enumerate().flat_map(|(k, w)| {
        let mut w = *w;
        std::iter::from_fn(move || {
            (w != 0).then(|| {
                let t = w.trailing_zeros() as usize;
                w &= w - 1;
                k * 64 + t
            })
        })
    })
}

/// What every position is worth once nothing runs down any more: by who has the power-up, the seeker's home tile, the other's
/// tile, the other's wait and the seeker's (`KEPT`).
pub struct Settled {
    v: Vec<u8>,
    /// how much of what the numbers count is one hp
    pub unit: f32,
}

/// Between which two kept waits this one is, and how much of the first (of `WHOLE`).
fn kept(w: &Wait) -> (usize, usize, i32) {
    if w.held > 0 {
        return (7, 7, WHOLE);
    }
    let (from, to) = if w.step > 0 { (4, 6) } else { (0, 3) };
    let hi = (from..=to).find(|k| KEPT[*k].1 >= w.dash).unwrap_or(to);
    let lo = if KEPT[hi].1 <= w.dash { hi } else { hi - 1 };
    if lo == hi {
        return (lo, hi, WHOLE);
    }
    (lo, hi, (KEPT[hi].1 - w.dash) * WHOLE / (KEPT[hi].1 - KEPT[lo].1))
}

struct Bump {
    /// the replies by which the two get in each other's way
    which: u32,
    /// where they end then, in `Ahead::ends`
    first: u32,
}

/// What stays the same for a map.
pub struct Ahead<'a> {
    c: &'a Crossing<'a>,
    e: &'a Engine,
    n: usize,
    pub settled: Settled,
    /// by place of a tile: where each move leads alone (`NONE`: there is no such move)
    to: Vec<[u16; GOS]>,
    /// by tile: everywhere a step and a dash can end, the tile too
    step: Vec<Board>,
    dash: Vec<Board>,
    /// by our tile and how far off theirs is: which of our moves theirs can change, and the first of them in `bumps`
    near: Vec<(u32, u32)>,
    bumps: Vec<Bump>,
    ends: Vec<(u16, u16)>,
    /// by the seeker's tile and the other's, laid out as `ODDS` says
    odds: Vec<[i16; ODDS]>,
    /// by place in the pack
    nets: Vec<i16>,
}

/// A side's waits at a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind {
    wait: Wait,
    /// it has dashed: which of `Side::dashed`
    dashed: Option<usize>,
}

/// Where a kind of wait leads.
#[derive(Clone, Copy, Debug, Default)]
struct Next {
    /// after standing: between which two, and the part of the first (32767 is all)
    stay: (usize, usize, i16),
    step: Option<usize>,
    dash: bool,
}

/// What a side can be at from the board on, by tick.
struct Side {
    kinds: Vec<Vec<Kind>>,
    /// by tick: from a tile that is not slowed, and from one that is
    next: Vec<[Vec<Next>; 2]>,
    slow: Vec<Board>,
    /// the place of the kind that has just dashed at each tick
    held: Vec<usize>,
    /// by tick the tiles (places) it can be on, and by place which of those it is
    tiles: Vec<Vec<u16>>,
    at: Vec<Vec<u16>>,
}

impl Side {
    /// With two of the dashes looked at if there is room for them, else with one.
    fn new(k: &Ahead, tile: u16, wait: Wait, slow: &[Board], ticks: usize) -> Side {
        Side::with(k, tile, wait, slow, ticks, 2).or_else(|| Side::with(k, tile, wait, slow, ticks, 1)).unwrap()
    }

    fn with(k: &Ahead, tile: u16, wait: Wait, slow: &[Board], ticks: usize, many: usize) -> Option<Side> {
        let (m, r) = (k.c.m, &k.e.rules);
        let more = r.attacks.iter().find_map(|a| if let crate::rules::AttackKind::Area { slow, .. } = a.kind { Some(slow) } else { None }).unwrap_or(0);
        let last = ticks as i32;
        let none = [0; std::mem::size_of::<Board>() / 8];
        let slow: Vec<Board> = (0..ticks).map(|t| slow.get(t).copied().unwrap_or(none)).collect();
        let first = wait.dash.max(wait.held);
        let dashed = match last - 2 - first {
            _ if first >= last - 1 => vec![],
            0 => vec![first],
            _ if many < 2 => vec![(first + last - 2) / 2],
            _ => vec![first, last - 2],
        };
        let stood = |w: Wait| Wait { step: (w.step - 1).max(0), dash: (w.dash - 1).max(0), held: (w.held - 1).max(0) };
        let stepped = |w: Wait, slowed: bool| Wait { step: r.move_cooldown - 1 + if slowed { more } else { 0 }, ..stood(w) };
        // (just dashed: it can do nothing for a turn; which dash it was, the tick tells)
        let just = Kind { wait: Wait { step: 0, dash: r.dash_cooldown - 1, held: r.dash_recovery }, dashed: None };
        let of = |d: usize, step: i32, t: i32| Kind { wait: Wait { step, dash: r.dash_cooldown - 1 + dashed[d] + 1 - t, held: 0 }, dashed: Some(d) };
        let mut kinds = vec![vec![Kind { wait, dashed: None }]];
        let mut next = Vec::new();
        let mut held = vec![usize::MAX];
        let mut on: Vec<Board> = vec![none];
        on[0][tile as usize >> 6] |= 1 << (tile & 63);
        let mut all = vec![on[0]];
        for t in 0..ticks {
            let (mut then, mut there): (Vec<Kind>, Vec<Board>) = (Vec::new(), Vec::new());
            let mut find = |k: Kind, from: &Board, by: Option<&Vec<Board>>| {
                let i = then.iter().position(|x| *x == k).unwrap_or_else(|| {
                    then.push(k);
                    there.push(none);
                    then.len() - 1
                });
                match by {
                    None => or(&mut there[i], from),
                    Some(by) => tiles(from).for_each(|t| or(&mut there[i], &by[t])),
                }
                i
            };
            let later = t as i32 + 1;
            let mut plans = [Vec::new(), Vec::new()];
            let mut dashes = false;
            for (x, on) in kinds[t].iter().zip(&on) {
                let (free, icy): (Board, Board) = (std::array::from_fn(|i| on[i] & !slow[t][i]), std::array::from_fn(|i| on[i] & slow[t][i]));
                let step = |k: Kind, slowed: bool| {
                    let w = stepped(k.wait, slowed);
                    // (a slowed step after a dash counts as one tick less when there is no room for it)
                    Kind { wait: Wait { step: if k.dashed.is_some() { w.step.min(2) } else { w.step }, ..w }, ..k }
                };
                let mut now = Next::default();
                let was_held = t > 0 && x.dashed.is_none() && x.wait == just.wait && t as i32 > first;
                now.stay = if was_held {
                    // between the two dashes that are looked at
                    let at = t as i32 - 1;
                    let i = find(of(0, 0, later), on, None);
                    if dashed.len() < 2 {
                        (i, i, i16::MAX)
                    } else {
                        let j = find(of(1, 0, later), on, None);
                        (i, j, ((dashed[1] - at) * 32767 / (dashed[1] - dashed[0])) as i16)
                    }
                } else {
                    let i = find(Kind { wait: stood(x.wait), ..*x }, on, None);
                    (i, i, i16::MAX)
                };
                let mut frozen = now;
                if x.wait.held == 0 && x.wait.step == 0 {
                    if free != none {
                        now.step = Some(find(step(*x, false), &free, Some(&k.step)));
                    }
                    if icy != none {
                        frozen.step = Some(find(step(*x, true), &icy, Some(&k.step)));
                    }
                }
                if x.wait.held == 0 && x.wait.dash == 0 && x.dashed.is_none() {
                    find(just, on, Some(&k.dash));
                    (now.dash, frozen.dash) = (true, true);
                    dashes = true;
                }
                plans[0].push(now);
                plans[1].push(frozen);
            }
            held.push(if dashes { then.iter().position(|x| *x == just).unwrap() } else { usize::MAX });
            if then.len() > LANES {
                return None;
            }
            all.push(there.iter().fold(none, |mut a, b| {
                or(&mut a, b);
                a
            }));
            kinds.push(then);
            next.push(plans);
            on = there;
        }
        let list: Vec<Vec<u16>> = all.iter().map(|b| tiles(b).map(|t| m.place(t as u16) as u16).collect()).collect();
        let at = list.iter().map(|l| {
            let mut at = vec![NONE; k.n];
            l.iter().enumerate().for_each(|(i, t)| at[*t as usize] = i as u16);
            at
        });
        Some(Side { at: at.collect(), kinds, next, slow, held, tiles: list })
    }
}

/// The worths of a tick: by the seeker's tile, the other's, the other's kind of wait and the seeker's.
struct Sheet {
    v: Vec<i16>,
    /// numbers for one pair of tiles, and for one of the seeker's
    cell: usize,
    row: usize,
}

/// A setup that is hot from one tick on to another.
#[derive(Clone, Copy)]
struct Hot {
    /// what it asks of the feet: the seeker's step, dash and held, then 15 less the other's
    feet: u32,
    net: i16,
    from: u8,
    to: u8,
}

/// The ticks from the board on for one seeker.
pub struct Look<'a, 'b> {
    a: &'b Ahead<'a>,
    pub seeker: usize,
    sides: [Side; 2],
    ticks: usize,
    /// by tick from 1 on
    sheets: Vec<Sheet>,
    own: Vec<[i16; ODDS]>,
    /// by place, the row and the column in `own`
    rows: [Vec<u16>; 2],
    wide: usize,
}

impl<'a> Ahead<'a> {
    pub fn new(e: &'a Engine, c: &'a Crossing<'a>) -> Ahead<'a> {
        let (m, n) = (c.m, c.m.tiles.len());
        let to: Vec<[u16; GOS]> = m.tiles.iter().map(|t| std::array::from_fn(|g| {
            let end = m.alone(*t, g);
            if (1..9).contains(&g) && end == *t { NONE } else { m.place(end) as u16 }
        })).collect();
        let reach = |from: usize, goes: std::ops::Range<usize>| {
            let mut b: Board = [0; std::mem::size_of::<Board>() / 8];
            if m.is_floor([(from % e.map.w as usize) as i32, (from / e.map.w as usize) as i32]) {
                goes.flat_map(|g| m.stops(from as u16, g)).for_each(|t| b[t as usize >> 6] |= 1 << (t & 63));
                b[from >> 6] |= 1 << (from & 63);
            }
            b
        };
        let all = (e.map.w * e.map.h) as usize;
        let (step, dash) = ((0..all).map(|t| reach(t, 1..9)).collect(), (0..all).map(|t| reach(t, 9..17)).collect());
        let (mut near, mut bumps, mut ends) = (vec![(0, 0); n * WIDE * WIDE], Vec::new(), Vec::new());
        for (a, ta) in m.tiles.iter().enumerate() {
            for (b, tb) in m.tiles.iter().enumerate().filter(|b| b.0 != a && chebyshev(m.tile(*ta), m.tile(*b.1)) <= NEAR) {
                let slot = a * WIDE * WIDE + Ahead::spot(m.tile(*ta), m.tile(*tb));
                near[slot] = (0, bumps.len() as u32);
                for ga in (0..GOS).filter(|g| to[a][*g] != NONE) {
                    let (mut which, first) = (0, ends.len() as u32);
                    for gb in (0..GOS).filter(|g| to[b][*g] != NONE) {
                        let end = m.after(*ta, *tb, ga, gb);
                        let end = (m.place(end.0) as u16, m.place(end.1) as u16);
                        if end != (to[a][ga], to[b][gb]) {
                            which |= 1 << gb;
                            ends.push(end);
                        }
                    }
                    if which != 0 {
                        near[slot].0 |= 1 << ga;
                        bumps.push(Bump { which, first });
                    }
                }
            }
        }
        let settled = Settled::new(c);
        let nets = (0..c.pack.len()).map(|k| (c.pack.at(k).net * settled.unit).round() as i16).collect();
        let mut odds = vec![[i16::MIN; ODDS]; n * n];
        for a in 0..n {
            for b in (0..n).filter(|b| *b != a) {
                odds[a * n + b] = halvings(&|can, g| c.plain[((a * 4 + can) * GOS + g) * n + b]);
            }
        }
        // (moving onto the other's tile: as from a tile beside it)
        for b in 0..n {
            let beside = (1..9).filter_map(|g| (to[b][g] != NONE).then(|| to[b][g] as usize)).collect::<Vec<_>>();
            odds[b * n + b] = std::array::from_fn(|k| (beside.iter().map(|a| odds[a * n + b][k] as i32).sum::<i32>() / beside.len().max(1) as i32) as i16);
        }
        Ahead { c, e, n, settled, to, step, dash, near, bumps, ends, odds, nets }
    }

    /// How many bytes it takes, the pack of setups left out.
    pub fn bytes(&self) -> usize {
        let of = |n: usize, one: usize| n * one;
        self.settled.v.len() + of(self.to.len(), 2 * GOS) + of(self.step.len() * 2, 56) + of(self.near.len(), 8) + of(self.bumps.len(), 8) + of(self.ends.len(), 4) + of(self.odds.len(), 2 * ODDS) + of(self.nets.len(), 2)
    }

    #[inline(always)]
    fn spot(a: crate::geom::P, b: crate::geom::P) -> usize {
        ((b[1] - a[1] + NEAR) * WIDE as i32 + b[0] - a[0] + NEAR) as usize
    }
}

/// Parts of a halving in `Ahead::odds`.
const HALF: f32 = 1024.0;

/// How often each move halves against the likeliest, in parts of `HALF`, from the sums of all moves (`f32::MIN`: there is no such
/// move), by what the fighter may do (1 to 3) and move. (Kept this way because a pad near by can make a move that was
/// hardly ever made the likeliest.)
fn halvings(sum: &dyn Fn(usize, usize) -> f32) -> [i16; ODDS] {
    let mut out = [i16::MIN; ODDS];
    for can in 1..4 {
        let x: [f32; GOS] = std::array::from_fn(|g| sum(can, g));
        let most = x.iter().copied().fold(f32::MIN, f32::max);
        for (g, x) in x.iter().enumerate().filter(|x| *x.1 > f32::MIN) {
            out[slot(can, g)] = ((x - most) * std::f32::consts::LOG2_E * HALF).round().max(-30.0 * HALF) as i16;
        }
    }
    out
}

/// The place of a move in a row of `ODDS`, by what the fighter may do.
fn slot(can: usize, go: usize) -> usize {
    [[0; 3], [32, 0, 0], [33, 0, 8], [34, 16, 24]][can][kind(go)] + if go == 0 { 0 } else { (go - 1) % 8 }
}

/// The odds from the halvings and what the pads pull, in halvings too.
#[inline(always)]
fn odds(p: &[i16; ODDS], pull: &[f32; ODDS], out: &mut [i16; ODDS]) {
    let mut x = [0.0f32; ODDS];
    for i in 0..ODDS {
        // two to the power of it: the whole part goes into the exponent, the rest by its first terms
        let y = (p[i] as f32 / HALF + pull[i]).max(-100.0) + 128.0;
        let whole = y as i32;
        let z = y - whole as f32;
        x[i] = f32::from_bits(((whole - 1) << 23) as u32) * (1.0 + z * (0.695_976_1 + z * (0.224_940_4 + z * 0.079_083_5)));
        x[i] = if p[i] == i16::MIN { 0.0 } else { x[i] };
    }
    let sum = |r: std::ops::Range<usize>| x[r].iter().sum::<f32>();
    let by = [sum(0..8) + x[32], sum(8..16) + x[33], sum(16..32) + x[34]].map(|s| 32767.0 / s.max(1e-30));
    for i in 0..8 {
        out[i] = (x[i] * by[0] + 0.5) as i16;
        out[8 + i] = (x[8 + i] * by[1] + 0.5) as i16;
        out[16 + i] = (x[16 + i] * by[2] + 0.5) as i16;
        out[24 + i] = (x[24 + i] * by[2] + 0.5) as i16;
    }
    (0..3).for_each(|i| out[32 + i] = (x[32 + i] * by[i] + 0.5) as i16);
}

impl Settled {
    fn new(c: &Crossing) -> Settled {
        let (n, w) = (c.m.tiles.len(), c.m.n_waits());
        let of = KEPT.map(|(step, dash, held)| c.m.waits.iter().position(|x| *x == Wait { step, dash, held }).unwrap());
        let most = c.still.iter().flat_map(|s| s.hp.iter()).copied().max().unwrap_or(1) as f32;
        let mut v = Vec::with_capacity(c.still.len() * c.m.homes.len() * n * LANES * LANES);
        for s in &c.still {
            for home in 0..c.m.homes.len() {
                for b in 0..n {
                    for wb in of {
                        for wa in of {
                            v.push((s.hp[((home * w + wa) * w + wb) * n + b] as f32 * 255.0 / most).round() as u8);
                        }
                    }
                }
            }
        }
        Settled { v, unit: 255.0 * WHOLE as f32 * PER_HP / most }
    }
}

/// Bytes that put number `to[i]` of eight in place `i` (`usize::MAX`: 0).
fn turning(to: [usize; LANES]) -> [i16; LANES] {
    to.map(|k| if k == usize::MAX { -1 } else { (2 * k as i16) | (2 * k as i16 + 1) << 8 })
}

/// All of a tick's moves for a side whose waits lie side by side.
struct Lanes8 {
    stay: [i16; LANES],
    other: [i16; LANES],
    part: [i16; LANES],
    rest: [i16; LANES],
    step: [i16; LANES],
    dash: [i16; LANES],
}

impl Lanes8 {
    fn new(next: &[Next]) -> Lanes8 {
        let of = |f: &dyn Fn(&Next) -> usize| turning(std::array::from_fn(|i| next.get(i).map_or(usize::MAX, f)));
        let num = |f: &dyn Fn(&Next) -> i16| std::array::from_fn(|i| next.get(i).map_or(0, f));
        Lanes8 {
            stay: of(&|x| x.stay.0),
            other: of(&|x| x.stay.1),
            part: num(&|x| x.stay.2),
            rest: num(&|x| i16::MAX - x.stay.2),
            step: of(&|x| x.step.unwrap_or(usize::MAX)),
            dash: num(&|x| -(x.dash as i16)),
        }
    }
}

impl<'a> Ahead<'a> {
    /// The ticks gone through, as `Crossing::look` has them.
    fn deep(&self, with: &[(Waits, i32); 2], pads: &[Target]) -> (usize, usize) {
        let deep = with.iter().flat_map(|w| &w.0[3..6]).fold(1, |a, b| a.max(*b as usize)).min(REAL);
        let lasts = [with[0].1 > deep as i32, with[1].1 > deep as i32];
        let deep = with.iter().zip(lasts).filter(|w| !w.1).fold(deep, |a, w| a.max(w.0 .1 as usize)).min(REAL);
        (pads.iter().fold(deep, |a, p| a.max(p.first)), lasts[0] as usize + 2 * lasts[1] as usize)
    }

    /// Goes through the ticks to come with fighter `x` of `s` looking for setups and for the pads it can have in time.
    pub fn look<'b>(&'b self, s: &State, x: usize) -> Look<'a, 'b> {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has it
            return unsafe { self.look_avx(s, x) };
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: every such processor has it
        return unsafe { self.look_by::<eight::Neon>(s, x) };
        #[cfg(not(target_arch = "aarch64"))]
        // SAFETY: nothing is asked of the processor
        unsafe {
            self.look_by::<eight::Plain>(s, x)
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn look_avx<'b>(&'b self, s: &State, x: usize) -> Look<'a, 'b> {
        self.look_by::<eight::Avx>(s, x)
    }

    #[inline(always)]
    unsafe fn look_by<'b, V: Eight>(&'b self, s: &State, x: usize) -> Look<'a, 'b> {
        let c = self.c;
        let kinds = weapons(self.e);
        let with: [(Waits, i32); 2] = [x, 1 - x].map(|i| waits(s, i, &kinds));
        let pads = c.pads(self.e, s, x, &c.feet_of(self.e, s, [x, 1 - x]));
        let (ticks, still) = self.deep(&with, &pads);
        let sides = [x, 1 - x].map(|i| Side::new(self, c.m.tile_at(s.fighters[i].pos), wait_of(s, i), &c.facts.slows(s, i), ticks));
        let mut l = Look { a: self, seeker: x, sides, ticks, sheets: Vec::new(), own: Vec::new(), rows: [Vec::new(), Vec::new()], wide: 0 };
        l.pull(s, 1 - x);
        let (from, hot) = self.hot(&l, &with, ticks);
        let mut sheets = vec![l.end::<V>(still)];
        l.lay::<V>(ticks, &from, &hot, &mut sheets[0]);
        for t in (1..ticks).rev() {
            let mut now = l.back::<V>(t, sheets.last().unwrap());
            l.lay::<V>(t, &from, &hot, &mut now);
            sheets.push(now);
        }
        if !pads.is_empty() {
            // the same again with the pads there: whoever steps on one has it, and from then on they are gone
            let gone = std::mem::take(&mut sheets);
            for (k, gone) in gone.into_iter().enumerate() {
                let t = ticks - k;
                let mut now = if k == 0 { Sheet { v: gone.v.clone(), ..gone } } else {
                    let mut now = l.back::<V>(t, sheets.last().unwrap());
                    l.lay::<V>(t, &from, &hot, &mut now);
                    now
                };
                for pad in pads.iter().filter(|p| p.clock <= t) {
                    let (i, j) = (l.sides[0].at[t][pad.tile as usize], l.sides[1].at[t][pad.tile as usize]);
                    if j != NONE {
                        for a in 0..l.sides[0].tiles[t].len() {
                            let at = a * now.row + j as usize * now.cell;
                            now.v[at..at + now.cell].copy_from_slice(&gone.v[at..at + now.cell]);
                        }
                    }
                    if i != NONE {
                        let worth = (pad.worth * self.settled.unit) as i16;
                        let at = i as usize * now.row;
                        now.v[at..at + now.row].iter_mut().zip(&gone.v[at..]).for_each(|(x, y)| *x = y.saturating_add(worth));
                    }
                }
                sheets.push(now);
            }
        }
        sheets.reverse();
        l.sheets = sheets;
        l
    }

    /// The setups that are hot at some of the ticks, where the two can be by then: by pair in the pack, from where on they lie
    /// in the list and how many there are; the most worth first.
    fn hot(&self, l: &Look, with: &[(Waits, i32); 2], ticks: usize) -> (Vec<(u32, u32)>, Vec<Hot>) {
        let (c, n) = (self.c, self.n);
        let mut from = vec![(u32::MAX, 0); c.images.len()];
        let mut out: Vec<Hot> = Vec::new();
        // (what a position is worth at the least: a setup worth less never counts)
        let least = (self.settled.unit * 4.0) as i16;
        for a in (0..n).filter(|a| l.rows[0][*a] != NONE) {
            for b in (0..n).filter(|b| l.rows[1][*b] != NONE) {
                let pair = c.pairs[a * n + b];
                if pair == u32::MAX || from[pair as usize].0 != u32::MAX {
                    continue;
                }
                let first = out.len();
                let (places, asks) = c.pack.asks(pair as usize);
                for (net, ask) in self.nets[places].iter().zip(asks) {
                    if *net < least {
                        break;
                    }
                    let (f, t) = crate::setuppack::times(*ask, &with[0], &with[1], ticks as i32);
                    if f <= t {
                        out.push(Hot { feet: (*ask & 0xfff) as u32 | ((*ask >> 24 & 0xfff) as u32) << 12, net: *net, from: f as u8, to: t as u8 });
                    }
                }
                from[pair as usize] = (first as u32, (out.len() - first) as u32);
            }
        }
        (from, out)
    }
}

impl Look<'_, '_> {
    /// The odds of the moves of fighter `i`, the pads' pull with them.
    #[inline(always)]
    fn pull(&mut self, s: &State, i: usize) {
        let (k, c) = (self.a, self.a.c);
        let n = k.n;
        // the tiles each can be on at any of the ticks
        for x in 0..2 {
            self.rows[x] = vec![NONE; n];
            let mut nr = 0;
            for t in &self.sides[x].tiles {
                for a in t {
                    if self.rows[x][*a as usize] == NONE {
                        self.rows[x][*a as usize] = nr;
                        nr += 1;
                    }
                }
            }
            self.wide = nr as usize;
        }
        let f = &s.fighters[i];
        let missing = (k.e.rules.max_hp - f.hp) as f32 / k.e.rules.max_hp as f32;
        let pads = |kind: PadKind| -> Vec<[i32; 2]> { k.e.map.pads.iter().enumerate().filter(|(p, d)| d.kind == kind && Facts::pad_clock(s, *p) < 20).map(|x| x.1.pos).collect() };
        let pull = [(pads(PadKind::Power), 1.0), (pads(PadKind::Health), missing)];
        let feet = |can: usize| c.m.waits.iter().position(|w| w.held == 0 && w.step == (can & 1 == 0) as i32 && w.dash == 5 * (can & 2 == 0) as i32).unwrap_or(0);
        let mut by = vec![[0.0f32; ODDS]; self.wide];
        for b in (0..n).filter(|b| self.rows[1][*b] != NONE) {
            let by = &mut by[self.rows[1][b] as usize];
            for can in 1..4 {
                let wait = feet(can);
                for (go, x2) in c.goes(b, wait) {
                    let to = c.m.tiles[c.to[go][b] as usize];
                    let mut sum = 0.0;
                    for (k2, (pads, part)) in pull.iter().enumerate() {
                        let near = |at: (u16, usize)| pads.iter().map(|p| c.facts.turns_to(at, *p) as f32).fold(f32::MAX, f32::min);
                        let was = near((c.m.tiles[b], wait));
                        if was < 99.0 {
                            sum += c.habits[habits::FEET + k2] * part * (was - 1.0 - near((to, x2))).clamp(-4.0, 4.0);
                            // (its own tile pulls by itself)
                            if k.e.map.pads.iter().any(|d| d.kind == [PadKind::Power, PadKind::Health][k2] && d.pos == c.m.tile(to)) {
                                sum += c.habits[habits::FEET + 2 + k2] * part;
                            }
                        }
                    }
                    by[slot(can, go)] = sum * std::f32::consts::LOG2_E;
                }
            }
        }
        self.own = vec![[0; ODDS]; self.rows[0].iter().filter(|r| **r != NONE).count() * self.wide];
        for a in (0..n).filter(|a| self.rows[0][*a] != NONE) {
            for b in (0..n).filter(|b| self.rows[1][*b] != NONE) {
                let (row, col) = (self.rows[0][a] as usize, self.rows[1][b] as usize);
                odds(&k.odds[a * n + b], &by[col], &mut self.own[row * self.wide + col]);
            }
        }
    }

    fn sheet(&self, t: usize) -> Sheet {
        let cell = self.sides[1].kinds[t].len() * LANES;
        let row = self.sides[1].tiles[t].len() * cell;
        Sheet { v: vec![0; self.sides[0].tiles[t].len() * row], cell, row }
    }

    /// The last tick, from the settled table.
    #[inline(always)]
    unsafe fn end<V: Eight>(&self, still: usize) -> Sheet {
        let (t, c, n) = (self.ticks, self.a.c, self.a.n);
        let mut out = self.sheet(t);
        let of = |x: &Kind| kept(&x.wait);
        let ours: Vec<_> = self.sides[0].kinds[t].iter().map(of).collect();
        let get = |i: usize| ours.get(i).copied().unwrap_or((8, 8, 0));
        let to: [i16; LANES] = std::array::from_fn(|i| i16::from_le_bytes([get(i).0 as u8 | (get(i).0 as u8 & 8) << 4, get(i).1 as u8 | (get(i).1 as u8 & 8) << 4]));
        let by: [i16; LANES] = std::array::from_fn(|i| i16::from_le_bytes([get(i).2 as u8, (WHOLE - get(i).2) as u8]));
        let (to, by) = (V::load(to.as_ptr()), V::load(by.as_ptr()));
        let rows: Vec<_> = self.sides[1].kinds[t].iter().map(of).map(|(i, j, p)| (i, j, V::all((p * 32767 / WHOLE) as i16), V::all(((WHOLE - p) * 32767 / WHOLE) as i16))).collect();
        let table = self.a.settled.v.as_ptr().add(still * c.m.homes.len() * n * LANES * LANES);
        let mut at = out.v.as_mut_ptr();
        for a in &self.sides[0].tiles[t] {
            let (home, mirror) = c.home[*a as usize];
            let (from, image) = (table.add(home * n * LANES * LANES), &c.mirrored[mirror]);
            for b in &self.sides[1].tiles[t] {
                let cell = from.add(image[*b as usize] as usize * LANES * LANES);
                for (i, j, p, q) in &rows {
                    let mut x = V::mixed(cell.add(i * LANES), to, by);
                    if i != j {
                        x = x.part(*p).plus(V::mixed(cell.add(j * LANES), to, by).part(*q));
                    }
                    if a == b {
                        x = V::all(0);
                    }
                    x.store(at);
                    at = at.add(LANES);
                }
            }
        }
        out
    }

    /// The setups that are hot at tick `t` laid on what the positions are worth.
    #[inline(always)]
    unsafe fn lay<V: Eight>(&self, t: usize, from: &[(u32, u32)], hot: &[Hot], sheet: &mut Sheet) {
        let (c, n) = (self.a.c, self.a.n);
        // by field and number asked for, the waits that fit
        let bits = |side: usize, f: &dyn Fn(&Wait, i32) -> bool| -> [u8; 16] { std::array::from_fn(|k| self.sides[side].kinds[t].iter().enumerate().fold(0, |b, (i, x)| b | (f(&x.wait, k as i32) as u8) << i)) };
        let ours = [bits(0, &|w, k| k == 15 || w.held <= k), bits(0, &|w, k| k == 15 || w.step <= k), bits(0, &|w, k| k == 15 || w.dash <= k)];
        let theirs = [bits(1, &|w, k| w.held >= 15 - k), bits(1, &|w, k| w.step >= 15 - k), bits(1, &|w, k| w.dash >= 15 - k)];
        let lanes: Vec<[i16; LANES]> = (0..256).map(|b| std::array::from_fn(|i| -((b >> i & 1) as i16))).collect();
        let (unused, rows) = (V::load(lanes[255 << self.sides[0].kinds[t].len() & 255].as_ptr()), self.sides[1].kinds[t].len());
        for (i, a) in self.sides[0].tiles[t].iter().enumerate() {
            for (j, b) in self.sides[1].tiles[t].iter().enumerate() {
                let pair = c.pairs[*a as usize * n + *b as usize];
                if pair == u32::MAX {
                    continue;
                }
                let (first, many) = from[pair as usize];
                if many == 0 {
                    continue;
                }
                let cell = sheet.v.as_mut_ptr().add(i * sheet.row + j * sheet.cell);
                let mut low = None;
                for h in &hot[first as usize..][..many as usize] {
                    if (h.from as usize) > t || (h.to as usize) < t {
                        continue;
                    }
                    let low = *low.get_or_insert_with(|| {
                        let all = (0..rows).fold(i16::MAX, |x, r| x.min(V::load(cell.add(r * LANES)).most(unused.and(V::all(i16::MAX))).low()));
                        all
                    });
                    if h.net <= low {
                        break;
                    }
                    let f = |k: u32| (h.feet >> (4 * k) & 15) as usize;
                    let us = ours[0][f(0)] & ours[1][f(1)] & ours[2][f(2)];
                    let them = theirs[0][f(3)] & theirs[1][f(4)] & theirs[2][f(5)];
                    if us == 0 || them == 0 {
                        continue;
                    }
                    let net = V::all(h.net).and(V::load(lanes[us as usize].as_ptr()));
                    for r in (0..rows).filter(|r| them >> r & 1 != 0) {
                        let at = cell.add(r * LANES);
                        V::load(at).most(net).store(at);
                    }
                }
            }
        }
    }

    /// One tick back.
    #[inline(always)]
    unsafe fn back<V: Eight>(&self, t: usize, then: &Sheet) -> Sheet {
        let mut out = self.sheet(t);
        let (k, [us, them]) = (self.a, &self.sides);
        let (rows, cell) = (them.kinds[t].len(), out.cell);
        let (ours, theirs) = (&us.tiles[t], &them.tiles[t]);
        let after = &us.tiles[t + 1];
        let h = us.held[t + 1];
        // where their moves lead, by their tile (a move there is not: anywhere, its odds are 0)
        let to: Vec<[u32; GOS]> = theirs.iter().map(|b| std::array::from_fn(|g| match k.to[*b as usize][g] {
            NONE => 0,
            // (nor where none of its waits lets it: there no wait at this tile is real)
            e if them.at[t + 1][e as usize] == NONE => 0,
            e => them.at[t + 1][e as usize] as u32 * then.cell as u32,
        })).collect();
        let icy = |s: &Side, a: u16| has(&s.slow[t], k.c.m.tiles[a as usize] as usize) as usize;
        let lanes = [0, 1].map(|i| Lanes8::new(&us.next[t][i]));
        let mixed = us.next[t][0].iter().any(|x| x.stay.0 != x.stay.1);
        let can_step = [0, 1].map(|i| us.next[t][i].iter().any(|x| x.step.is_some()));
        let each: [[i16; LANES]; LANES] = std::array::from_fn(|r| turning([r; LANES]));
        let fade = V::all((FADE * 32768.0) as i16);
        // what the other's moves leave, by our tile after our move and theirs before
        let mut left = vec![0i16; (after.len() + 1) * BLOCK * cell];
        let mut dashed = vec![0i16; (after.len() + 1) * BLOCK * LANES];
        let none = after.len();
        for (first, block) in theirs.chunks(BLOCK).enumerate().map(|(i, b)| (i * BLOCK, b)) {
            for (i, a) in after.iter().enumerate() {
                let from = then.v.as_ptr().add(i * then.row);
                let own = self.own.as_ptr().add(self.rows[0][*a as usize] as usize * self.wide);
                for (j, b) in block.iter().enumerate() {
                    let odds = (*own.add(self.rows[1][*b as usize] as usize)).as_ptr();
                    let out = left.as_mut_ptr().add((i * BLOCK + j) * cell);
                    replies::<V>(&them.next[t][icy(them, *b)], them.held[t + 1], &|g| from.add(*to[first + j].get_unchecked(g) as usize), odds, out);
                    if h != usize::MAX {
                        let d = dashed.as_mut_ptr().add((i * BLOCK + j) * LANES);
                        (0..rows).for_each(|r| *d.add(r) = *out.add(r * LANES + h));
                    }
                }
            }
            let mut own = [[0i16; LANES * LANES]; GOS];
            let mut own_dash = [[0i16; LANES]; GOS];
            for (i, a) in ours.iter().enumerate() {
                let goes: [usize; GOS] = std::array::from_fn(|g| match k.to[*a as usize][g] {
                    NONE => none,
                    e if us.at[t + 1][e as usize] == NONE => none,
                    e => us.at[t + 1][e as usize] as usize,
                });
                let ice = icy(us, *a);
                let l = &lanes[ice];
                let (stay, other, part, rest, step, dash) = (V::load(l.stay.as_ptr()), V::load(l.other.as_ptr()), V::load(l.part.as_ptr()), V::load(l.rest.as_ptr()), V::load(l.step.as_ptr()), V::load(l.dash.as_ptr()));
                let at = k.c.m.tile(k.c.m.tiles[*a as usize]);
                for (j, b) in block.iter().enumerate() {
                    if a == b {
                        continue;
                    }
                    let mut src: [*const i16; GOS] = std::array::from_fn(|g| left.as_ptr().add((goes[g] * BLOCK + j) * cell));
                    let mut far: [*const i16; 8] = std::array::from_fn(|d| dashed.as_ptr().add((goes[9 + d] * BLOCK + j) * LANES));
                    let there = k.c.m.tile(k.c.m.tiles[*b as usize]);
                    if chebyshev(at, there) <= NEAR {
                        let (mut which, mut bump) = k.near[*a as usize * WIDE * WIDE + Ahead::spot(at, there)];
                        while which != 0 {
                            let g = which.trailing_zeros() as usize;
                            which &= which - 1;
                            let use_it = goes[g] != none && (g == 0 || g < 9 && can_step[ice] || g >= 9 && h != usize::MAX);
                            if use_it {
                                let x = own[g].as_mut_ptr();
                                self.meet::<V>(t, then, &k.bumps[bump as usize], us.tiles[t + 1][goes[g]], *b, src[g], icy(them, *b), x);
                                src[g] = x;
                                if g >= 9 {
                                    (0..rows).for_each(|r| own_dash[g][r] = *x.add(r * LANES + h));
                                    far[g - 9] = own_dash[g].as_ptr();
                                }
                            }
                            bump += 1;
                        }
                    }
                    let z = if h != usize::MAX { (0..8).fold(V::all(0), |z, d| z.most(V::load(far[d]))) } else { V::all(0) };
                    let to = out.v.as_mut_ptr().add(i * out.row + (first + j) * cell);
                    for r in 0..rows {
                        let x = V::load(src[0].add(r * LANES));
                        let mut y = x.turned(stay);
                        if mixed {
                            y = y.part(part).plus(x.turned(other).part(rest));
                        }
                        if can_step[ice] {
                            let s = (1..9).fold(V::all(0), |s, g| s.most(V::load(src[g].add(r * LANES))));
                            y = y.most(s.turned(step));
                        }
                        if h != usize::MAX {
                            y = y.most(z.turned(V::load(each[r].as_ptr())).and(dash));
                        }
                        y.part(fade).store(to.add(r * LANES));
                    }
                }
            }
        }
        out
    }

    /// What the other's moves leave after a move of ours by which the two may get in each other's way: `plain` put right.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    unsafe fn meet<V: Eight>(&self, t: usize, then: &Sheet, bump: &Bump, to: u16, b: u16, plain: *const i16, ice: usize, out: *mut i16) {
        let (k, [us, them]) = (self.a, &self.sides);
        let odds = (*self.own.as_ptr().add(self.rows[0][to as usize] as usize * self.wide + self.rows[1][b as usize] as usize)).as_ptr();
        let cell = |a: u16, b: u16| then.v.as_ptr().add(us.at[t + 1][a as usize] as usize * then.row + them.at[t + 1][b as usize] as usize * then.cell);
        let next = &them.next[t][ice];
        let mut at = bump.first as usize;
        let mut list = [(0usize, std::ptr::null::<i16>(), std::ptr::null::<i16>()); GOS];
        let mut n = 0;
        let mut which = bump.which;
        while which != 0 {
            let g = which.trailing_zeros() as usize;
            which &= which - 1;
            let (a2, b2) = *k.ends.get_unchecked(at);
            at += 1;
            // (a move that no wait allows at this tick leads nowhere on the sheet)
            let to_b = k.to[b as usize][g];
            if us.at[t + 1][a2 as usize] == NONE || them.at[t + 1][b2 as usize] == NONE || them.at[t + 1][to_b as usize] == NONE {
                continue;
            }
            list[n] = (g, cell(a2, b2), cell(to, to_b));
            n += 1;
        }
        for (r, x) in next.iter().enumerate() {
            let mut sum = V::load(plain.add(r * LANES));
            let can = x.step.is_some() as usize + 2 * x.dash as usize;
            for (g, is, was) in &list[..n] {
                let less = |k: usize| V::load(is.add(k * LANES)).less(V::load(was.add(k * LANES)));
                match kind(*g) {
                    0 => {
                        let p = if can == 0 { i16::MAX } else { *odds.add(31 + can) };
                        let mut d = less(x.stay.0);
                        if x.stay.0 != x.stay.1 {
                            d = d.part(V::all(x.stay.2)).plus(less(x.stay.1).part(V::all(i16::MAX - x.stay.2)));
                        }
                        sum = sum.plus(d.part(V::all(p)));
                    }
                    1 => {
                        if let Some(s) = x.step {
                            sum = sum.plus(less(s).part(V::all(*odds.add([0, 0, 0, 16][can] + g - 1))));
                        }
                    }
                    _ => {
                        if x.dash {
                            sum = sum.plus(less(them.held[t + 1]).part(V::all(*odds.add([0, 0, 8, 24][can] + g - 9))));
                        }
                    }
                }
            }
            sum.store(out.add(r * LANES));
        }
    }

    /// What the seeker expects after a first move of its own and one of the other's, in hp.
    pub fn after(&self, ours: usize, theirs: usize) -> f32 {
        let (k, [us, them]) = (self.a, &self.sides);
        let [a, b] = [us, them].map(|s| k.c.m.tiles[s.tiles[0][0] as usize]);
        let (a2, b2) = k.c.m.after(a, b, ours, theirs);
        let place = |s: &Side, from: u16, to: u16, go: usize| {
            let x = &s.next[0][has(&s.slow[0], from as usize) as usize][0];
            let w = match kind(go) {
                0 => x.stay.0,
                1 => x.step?,
                _ if x.dash => s.held[1],
                _ => return None,
            };
            Some((s.at[1][k.c.m.place(to)] as usize, w))
        };
        let (Some((i, x)), Some((j, r))) = (place(us, a, a2, ours), place(them, b, b2, theirs)) else { return 0.0 };
        let sheet = &self.sheets[0];
        FADE * sheet.v[i * sheet.row + j * sheet.cell + r * LANES + x] as f32 / k.settled.unit
    }

    /// The ticks gone through.
    pub fn deep(&self) -> usize {
        self.ticks
    }

    /// By tick, the pairs of tiles and the bytes gone through.
    pub fn sizes(&self) -> (usize, usize) {
        (self.sheets.iter().map(|s| s.v.len() / s.cell).sum(), self.sheets.iter().map(|s| 2 * s.v.len()).sum::<usize>() + self.own.len() * 2 * ODDS)
    }

    /// What each first move of the seeker's is worth against the other's by its odds, in hp.
    pub fn firsts(&self) -> [Option<f32>; GOS] {
        let (k, [us, them]) = (self.a, &self.sides);
        let (a, b) = (us.tiles[0][0] as usize, them.tiles[0][0] as usize);
        let ice = |s: &Side, a: usize| has(&s.slow[0], k.c.m.tiles[a] as usize) as usize;
        let (x, y) = (&us.next[0][ice(us, a)][0], &them.next[0][ice(them, b)][0]);
        let can = y.step.is_some() as usize + 2 * y.dash as usize;
        std::array::from_fn(|go| {
            let to = k.to[a][go];
            if to == NONE || kind(go) == 1 && x.step.is_none() || kind(go) == 2 && !x.dash {
                return None;
            }
            let odds = &self.own[self.rows[0][to as usize] as usize * self.wide + self.rows[1][b] as usize];
            Some((0..GOS).map(|g| match (kind(g), can) {
                (0, 0) => self.after(go, 0),
                (0, _) => odds[31 + can] as f32 / 32767.0 * self.after(go, g),
                (1, 1 | 3) if k.to[b][g] != NONE => odds[[0, 0, 0, 16][can] + g - 1] as f32 / 32767.0 * self.after(go, g),
                (2, 2 | 3) => odds[[0, 0, 8, 24][can] + g - 9] as f32 / 32767.0 * self.after(go, g),
                _ => 0.0,
            }).sum())
        })
    }
}

/// The other's moves added up by their odds, for each of its waits.
#[inline(always)]
unsafe fn replies<V: Eight>(next: &[Next], held: usize, to: &impl Fn(usize) -> *const i16, odds: *const i16, out: *mut i16) {
    for (r, x) in next.iter().enumerate() {
        let can = x.step.is_some() as usize + 2 * x.dash as usize;
        let from = to(0);
        let mut sum = V::load(from.add(x.stay.0 * LANES));
        if x.stay.0 != x.stay.1 {
            sum = sum.part(V::all(x.stay.2)).plus(V::load(from.add(x.stay.1 * LANES)).part(V::all(i16::MAX - x.stay.2)));
        }
        if can > 0 {
            sum = sum.part(V::all(*odds.add(31 + can)));
            if let Some(s) = x.step {
                let p = odds.add([0, 0, 0, 16][can]);
                sum = (0..8).fold(sum, |x, d| x.plus(V::load(to(1 + d).add(s * LANES)).part(V::all(*p.add(d)))));
            }
            if x.dash {
                let p = odds.add([0, 0, 8, 24][can]);
                sum = (0..8).fold(sum, |x, d| x.plus(V::load(to(9 + d).add(held * LANES)).part(V::all(*p.add(d)))));
            }
        }
        sum.store(out.add(r * LANES));
    }
}

