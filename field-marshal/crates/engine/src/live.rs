//! One live turn of the movement search: from the real position on, over only the places both fighters can be in, a
//! number of ticks deep, ending in worths that are known already (a table for the whole map, or an end).
//!
//! A tick is kept by their place first (tile and waits, only the ones they can and are likely to be in), then our wait, then our tile over the
//! whole board: so what their replies leave is a sum of whole rows, each times the odds of the reply by our tile, and
//! our moves are the same rows shifted by a tile. Slowed and stunned fighters move as they do: a place has the waits as they
//! are, whether the map knows them or not.

use super::chances::lanes::{self, Lanes};
use super::dangers::Dodge;
use super::{bit, kind, wait_of, Board, MoveMap, Wait, EMPTY, GOS};
use crate::geom::DIR_VEC;
use crate::state::State;

/// Worths of a row, one for each tile of the board and some to spare.
pub const ROW: usize = 448;
const PAD: usize = 80;
const NONE: u32 = u32::MAX;

/// Our move `go` from tile `from` with them on a tile: the replies by which the two get in each other's way, and where
/// both end.
struct Bump {
    from: u16,
    go: u8,
    /// one bit for each reply
    which: u32,
    first: u32,
}

/// What stays the same for a map.
pub struct Ground<'a> {
    pub m: &'a MoveMap,
    dodge: Dodge<'a>,
    /// by direction, all ones for the tiles a step can be made from
    steps: Vec<[i16; ROW]>,
    /// by direction and length, the same for a dash that runs so far
    runs: Vec<[i16; ROW]>,
    /// by their tile
    bumps: Vec<Vec<Bump>>,
    ends: Vec<(u16, u16)>,
}

/// The odds of their moves: by their tile (its place in `MoveMap::tiles`), what they may do (step, dash, both), move, then our tile
/// after our move. 32767 is 1.
pub struct Habits(Vec<i16>);

impl Habits {
    /// `p`: our tile after our move, what they may do (0 step, 1 dash, 2 both), the move, their tile; both as places.
    pub fn new(m: &MoveMap, p: impl Fn(usize, usize, usize, usize) -> f32) -> Habits {
        let mut out = vec![0; m.tiles.len() * 3 * GOS * ROW];
        for (k, row) in out.chunks_exact_mut(ROW).enumerate() {
            let (b, can, go) = (k / GOS / 3, k / GOS % 3, k % GOS);
            for (a, t) in m.tiles.iter().enumerate() {
                row[*t as usize] = (p(a, can, go, b) * 32767.0) as i16;
            }
        }
        Habits(out)
    }

    #[inline(always)]
    fn row(&self, b: usize, can: usize, go: usize) -> &[i16] {
        &self.0[((b * 3 + can) * GOS + go) * ROW..][..ROW]
    }
}

/// Our places at a tick: the waits there can be, and for each the tiles; `lo` to `hi` has them all.
struct Ours {
    waits: Vec<Wait>,
    tiles: Vec<Board>,
    lo: usize,
    hi: usize,
    /// by wait, which wait it is after standing, a step, a dash, a step out of frost
    next: Vec<[u32; 4]>,
    slowed: Board,
}

struct Theirs {
    feet: Vec<(u16, Wait)>,
    /// how likely, about
    odds: Vec<f32>,
    /// by place: what they may do (3: only stand), and which place each move leads to
    can: Vec<u8>,
    to: Vec<[u32; GOS]>,
    slowed: Board,
}

impl Theirs {
    fn find(&self, t: u16, w: Wait) -> Option<usize> {
        self.feet.iter().position(|f| *f == (t, w))
    }
}

/// How the look goes: so many ticks, and places of theirs less likely than this are left out.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub ticks: usize,
    pub least: f32,
}

/// The places both can be in, tick by tick.
pub struct Look<'a, 'b> {
    g: &'a Ground<'b>,
    ours: Vec<Ours>,
    theirs: Vec<Theirs>,
}

/// A tick's worths, laid out as said above.
pub struct Sheet {
    v: Vec<i16>,
    waits: usize,
}

impl Sheet {
    #[inline(always)]
    fn row(&self, foot: usize, wait: usize) -> *const i16 {
        self.v[PAD + (foot * self.waits + wait) * ROW..].as_ptr()
    }
    fn room(&mut self, feet: usize, waits: usize) {
        self.waits = waits;
        let n = feet * waits * ROW + 2 * PAD;
        if self.v.len() < n {
            self.v.resize(n, 0);
        }
    }
    fn row_mut(&mut self, foot: usize, wait: usize) -> &mut [i16] {
        &mut self.v[PAD + (foot * self.waits + wait) * ROW..][..ROW]
    }
}

/// What is laid on a tick: for a place of theirs and a wait of ours, by our tile. Gets the ticks from now.
pub type Lay<'a> = &'a dyn Fn(usize, u16, &Wait, &Wait, &mut [i16]);

impl<'b> Ground<'b> {
    pub fn new(e: &'b crate::Engine, m: &'b MoveMap) -> Ground<'b> {
        let on = |b: &Board| -> [i16; ROW] { std::array::from_fn(|t| if t < 441 && bit(b, t) { -1 } else { 0 }) };
        let steps = m.steps.iter().map(on).collect();
        let runs = m.runs.iter().flat_map(|r| r.iter().map(on)).collect();
        let near = 2 * e.rules.dash_distance;
        let (mut bumps, mut ends) = (Vec::new(), Vec::new());
        let alone = |t: u16, g: usize| m.solo[m.place[t as usize] as usize][g];
        for b in &m.tiles {
            let mut here = Vec::new();
            for a in m.tiles.iter().filter(|a| *a != b && crate::geom::chebyshev(m.tile(**a), m.tile(*b)) <= near) {
                for ga in 0..GOS {
                    let (mut which, first) = (0, ends.len() as u32);
                    let Some(a1) = alone(*a, ga) else { continue };
                    for gb in 0..GOS {
                        let Some(b1) = alone(*b, gb) else { continue };
                        let end = m.after(*a, *b, ga, gb);
                        if end != (a1, b1) {
                            which |= 1 << gb;
                            ends.push(end);
                        }
                    }
                    if which != 0 {
                        here.push(Bump { from: *a, go: ga as u8, which, first });
                    }
                }
            }
            bumps.push(here);
        }
        Ground { m, dodge: Dodge::without_aims(e, m), steps, runs, bumps, ends }
    }

    /// The replies there are for what they may do.
    fn replies(can: u8) -> u32 {
        [0x1ff, 0x1fe01, 0x1ffff, 1][can as usize]
    }

    /// The places both can be in from `s` on, fighter `x` being us.
    pub fn look<'a>(&'a self, s: &State, x: usize, odds: &Habits, reach: Reach) -> Look<'a, 'b> {
        let m = self.m;
        let foot = |i: usize| (m.tile_at(s.fighters[i].pos), wait_of(s, i));
        let slows = [x, 1 - x].map(|i| self.dodge.slowing(s, i).slows);
        let slowed = |k: usize, t: usize| slows[k].get(t).copied().unwrap_or(EMPTY);
        let after = |w: &Wait, k: usize, slow: bool| self.dodge.waited((w.step, w.dash, w.held), k, slow).map(|(step, dash, held)| Wait { step, dash, held });
        let start = foot(x);
        let mut ours: Vec<Ours> = Vec::new();
        let mut now = (vec![start.1], vec![EMPTY]);
        super::put(&mut now.1[0], start.0 as usize, true);
        for t in 0..=reach.ticks {
            let (waits, tiles) = now;
            let all = tiles.iter().fold(EMPTY, |a, b| std::array::from_fn(|i| a[i] | b[i]));
            let on = || (0..441).filter(|i| bit(&all, *i));
            let (lo, hi) = (on().next().unwrap(), on().last().unwrap() + 1);
            let slow = slowed(0, t);
            let (mut then, mut there, mut next) = (Vec::new(), Vec::new(), Vec::new());
            for (w, tiles) in waits.iter().zip(&tiles) {
                let mut to = [NONE; 4];
                for (k, to) in to.iter_mut().enumerate() {
                    let from: Board = std::array::from_fn(|i| if k == 3 { tiles[i] & slow[i] } else if k == 1 { tiles[i] & !slow[i] } else { tiles[i] });
                    if from == EMPTY {
                        continue;
                    }
                    let Some(w2) = after(w, if k == 3 { 1 } else { k }, k == 3) else { continue };
                    let nr = then.iter().position(|x| *x == w2).unwrap_or_else(|| {
                        then.push(w2);
                        there.push(EMPTY);
                        then.len() - 1
                    });
                    *to = nr as u32;
                    for tile in (0..441).filter(|i| bit(&from, *i)) {
                        let goes = match k {
                            0 => 0..1,
                            2 => 9..17,
                            _ => 1..9,
                        };
                        for go in goes {
                            if let Some(end) = m.solo[m.place[tile] as usize][go] {
                                super::put(&mut there[nr], end as usize, true);
                            }
                        }
                        // (it may be stopped on the way)
                        super::put(&mut there[nr], tile, true);
                        if k == 2 {
                            for (d, v) in DIR_VEC.iter().enumerate() {
                                let end = m.solo[m.place[tile] as usize][9 + d].unwrap();
                                let mut p = tile as i32;
                                while p != end as i32 {
                                    p += v[1] * m.w as i32 + v[0];
                                    super::put(&mut there[nr], p as usize, true);
                                }
                            }
                        }
                    }
                }
                next.push(to);
            }
            ours.push(Ours { waits, tiles, lo, hi, next, slowed: slow });
            now = (then, there);
        }
        let mut theirs: Vec<Theirs> = Vec::new();
        let mut feet = vec![(foot(1 - x), 1.0f32)];
        for t in 0..=reach.ticks {
            let slow = slowed(1, t);
            let mut index: std::collections::HashMap<(u16, Wait), usize> = Default::default();
            let mut then: Vec<((u16, Wait), f32)> = Vec::new();
            let mut can = Vec::new();
            let us = &ours[t];
            let here = us.tiles.iter().fold(EMPTY, |a, b| std::array::from_fn(|i| a[i] | b[i]));
            for ((tile, w), p) in &feet {
                let on = bit(&slow, *tile as usize);
                let may = [1, 2].map(|k| after(w, k, on));
                let c = match may {
                    [Some(_), None] => 0,
                    [None, Some(_)] => 1,
                    [Some(_), Some(_)] => 2,
                    _ => 3u8,
                };
                can.push(c);
                if t == reach.ticks {
                    continue;
                }
                let b = m.place[*tile as usize] as usize;
                let mut add = |to: (u16, Wait), p: f32| {
                    let nr = *index.entry(to).or_insert_with(|| {
                        then.push((to, 0.0));
                        then.len() - 1
                    });
                    then[nr].1 += p;
                };
                for go in (0..GOS).filter(|g| Ground::replies(c) >> g & 1 > 0) {
                    if let (Some(end), Some(w2)) = (m.solo[b][go], after(w, kind(go), on)) {
                        let q = if c == 3 { 1.0 } else { odds.row(b, c as usize, go)[start.0 as usize] as f32 / 32767.0 };
                        add((end, w2), p * q);
                    }
                }
                for bump in self.bumps[b].iter().filter(|x| bit(&here, x.from as usize) && x.which & Ground::replies(c) != 0) {
                    let mut at = bump.first as usize;
                    for go in (0..GOS).filter(|g| bump.which >> g & 1 > 0) {
                        if let (true, Some(w2)) = (Ground::replies(c) >> go & 1 > 0, after(w, kind(go), on)) {
                            // (kept if the move is: it is as likely as we are to be there)
                            add((self.ends[at].1, w2), p * odds.row(b, (c as usize).min(2), go)[start.0 as usize] as f32 / 32767.0 * 0.1);
                        }
                        at += 1;
                    }
                }
            }
            then.retain(|x| x.1 >= reach.least);
            let mut list: Theirs = Theirs { odds: feet.iter().map(|f| f.1).collect(), feet: feet.iter().map(|f| f.0).collect(), can, to: Vec::new(), slowed: slow };
            if t < reach.ticks {
                let index: std::collections::HashMap<(u16, Wait), usize> = then.iter().enumerate().map(|(i, x)| (x.0, i)).collect();
                for (tile, w) in &list.feet {
                    let on = bit(&slow, *tile as usize);
                    list.to.push(std::array::from_fn(|go| match (m.solo[m.place[*tile as usize] as usize][go], after(w, kind(go), on)) {
                        (Some(end), Some(w2)) => index.get(&(end, w2)).map_or(NONE, |i| *i as u32),
                        _ => NONE,
                    }));
                }
            }
            theirs.push(list);
            feet = then;
        }
        Look { g: self, ours, theirs }
    }
}

impl Look<'_, '_> {
    /// By tick: our places, our waits, theirs.
    pub fn sizes(&self) -> Vec<(usize, usize, usize)> {
        self.ours.iter().zip(&self.theirs).map(|(a, b)| (a.tiles.iter().map(|t| t.iter().map(|w| w.count_ones() as usize).sum::<usize>()).sum(), a.waits.len(), b.feet.len())).collect()
    }

    /// The worth of each of our moves now. `lay` puts on every tick what is known of it: for the last tick the worth of
    /// everything, for the others what an end or a danger makes of what the moves leave.
    pub fn worths(&self, odds: Option<&Habits>, lay: Lay, rooms: &mut [Sheet; 2]) -> [Option<i16>; GOS] {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has it
            return unsafe { self.worths_avx2(odds, lay, rooms) };
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: every such processor has it
        return unsafe { self.worths_by::<lanes::Neon>(odds, lay, rooms) };
        #[cfg(not(target_arch = "aarch64"))]
        // SAFETY: nothing is asked of the processor
        unsafe {
            self.worths_by::<lanes::Plain>(odds, lay, rooms)
        }
    }

    pub fn rooms() -> [Sheet; 2] {
        [0, 1].map(|_| Sheet { v: Vec::new(), waits: 0 })
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn worths_avx2(&self, odds: Option<&Habits>, lay: Lay, rooms: &mut [Sheet; 2]) -> [Option<i16>; GOS] {
        self.worths_by::<lanes::Avx2>(odds, lay, rooms)
    }

    #[inline(always)]
    unsafe fn worths_by<V: Lanes>(&self, odds: Option<&Habits>, lay: Lay, rooms: &mut [Sheet; 2]) -> [Option<i16>; GOS] {
        let last = self.ours.len() - 1;
        let [then, now] = rooms;
        let laid = |sheet: &mut Sheet, t: usize| {
            for (b, (tile, wb)) in self.theirs[t].feet.iter().enumerate() {
                for (w, wa) in self.ours[t].waits.iter().enumerate() {
                    lay(t, *tile, wb, wa, sheet.row_mut(b, w));
                }
            }
        };
        then.room(self.theirs[last].feet.len(), self.ours[last].waits.len());
        then.v.fill(0);
        laid(then, last);
        let (mut left, mut out) = (vec![0i16; 64 * ROW + 2 * PAD], [None; GOS]);
        for t in (0..last).rev() {
            let (a, a2, b) = (&self.ours[t], &self.ours[t + 1], &self.theirs[t]);
            now.room(b.feet.len(), a.waits.len());
            for foot in 0..b.feet.len() {
                // what their replies leave, by our wait and tile after our move
                let left = left.as_mut_ptr().add(PAD);
                self.replies::<V>(odds, a2, b, foot, then, left);
                if t == 0 {
                    out = self.firsts(odds, foot, then, left);
                    continue;
                }
                self.moves::<V>(a, foot, left, now);
                self.bumped(odds, t, foot, then, left, now);
            }
            if t > 0 {
                laid(now, t);
                std::mem::swap(then, now);
            }
        }
        out
    }

    #[inline(always)]
    unsafe fn replies<V: Lanes>(&self, odds: Option<&Habits>, a2: &Ours, b: &Theirs, foot: usize, then: &Sheet, left: *mut i16) {
        let (to, can) = (&b.to[foot], b.can[foot]);
        let place = self.g.m.place[b.feet[foot].0 as usize] as usize;
        for w in 0..a2.waits.len() {
            let out = left.add(w * ROW);
            if can == 3 {
                std::ptr::copy_nonoverlapping(if to[0] == NONE { then.row(0, 0) } else { then.row(to[0] as usize, w) }.add(a2.lo), out.add(a2.lo), a2.hi - a2.lo);
                continue;
            }
            let mut rows = [(std::ptr::null::<i16>(), std::ptr::null::<i16>()); GOS];
            let mut n = 0;
            for go in (0..GOS).filter(|g| to[*g] != NONE) {
                rows[n] = (then.row(to[go] as usize, w), odds.map_or(std::ptr::null(), |o| o.row(place, can as usize, go).as_ptr()));
                n += 1;
            }
            let mut i = a2.lo;
            while i < a2.hi {
                let mut x = V::all(if odds.is_some() { 0 } else { i16::MAX });
                for (v, p) in &rows[..n] {
                    let v = V::load(v.add(i));
                    x = if odds.is_some() { x.plus(v.part(V::load(p.add(i)))) } else { x.least(v) };
                }
                x.store(out.add(i));
                i += 16;
            }
        }
    }

    #[inline(always)]
    unsafe fn moves<V: Lanes>(&self, a: &Ours, foot: usize, left: *const i16, now: &mut Sheet) {
        let (g, wide) = (self.g, self.g.m.w as isize);
        let off = |d: usize| DIR_VEC[d][1] as isize * wide + DIR_VEC[d][0] as isize;
        let low = V::all(i16::MIN);
        for (w, next) in a.next.iter().enumerate() {
            let out = now.row_mut(foot, w).as_mut_ptr();
            let row = |k: usize| left.add(next[k] as usize * ROW);
            let mut i = a.lo;
            while i < a.hi {
                let mut x = V::load(row(0).add(i));
                for (k, slow) in [(1, false), (3, true)] {
                    if next[k] == NONE {
                        continue;
                    }
                    let mut y = low;
                    for d in 0..8 {
                        y = y.most(V::load(row(k).add(i).offset(off(d))).only(V::load(g.steps[d].as_ptr().add(i)), low));
                    }
                    if a.slowed != EMPTY {
                        let on: [i16; 16] = std::array::from_fn(|n| if (i + n < 441 && bit(&a.slowed, i + n)) == slow { -1 } else { 0 });
                        y = y.only(V::load(on.as_ptr()), low);
                    }
                    x = x.most(y);
                }
                if next[2] != NONE {
                    for (k, run) in g.runs.iter().enumerate() {
                        let (d, n) = (k / (g.runs.len() / 8), k % (g.runs.len() / 8));
                        x = x.most(V::load(row(2).add(i).offset(off(d) * n as isize)).only(V::load(run.as_ptr().add(i)), low));
                    }
                }
                x.store(out.add(i));
                i += 16;
            }
        }
    }

    /// What is left after one of our moves by which the two may get in each other's way.
    #[inline(always)]
    unsafe fn meet(&self, odds: Option<&Habits>, t: usize, foot: usize, bump: &Bump, w2: usize, then: &Sheet, left: *const i16) -> i16 {
        let (m, b) = (self.g.m, &self.theirs[t]);
        let ((tile, wb), can) = (b.feet[foot], b.can[foot]);
        let place = m.place[tile as usize] as usize;
        let to = m.solo[m.place[bump.from as usize] as usize][bump.go as usize].unwrap() as usize;
        let (mut at, mut x, mut least) = (bump.first as usize, *left.add(w2 * ROW + to) as i32, i16::MAX);
        let slow = bit(&b.slowed, tile as usize);
        for go in 0..GOS {
            let bumps = bump.which >> go & 1 > 0;
            let end = self.g.ends.get(at).copied();
            at += bumps as usize;
            if Ground::replies(can) >> go & 1 == 0 {
                continue;
            }
            let plain = b.to[foot][go];
            let was = if plain == NONE { 0 } else { *then.row(plain as usize, w2).add(to) };
            let is = if bumps {
                let (a2, b2) = end.unwrap();
                let (step, dash, held) = self.g.dodge.waited((wb.step, wb.dash, wb.held), kind(go), slow).unwrap();
                self.theirs[t + 1].find(b2, Wait { step, dash, held }).map_or(0, |i| *then.row(i, w2).add(a2 as usize))
            } else {
                was
            };
            if plain != NONE || bumps {
                least = least.min(is);
            }
            if let (Some(o), true) = (odds, bumps) {
                let p = if can == 3 { 32767 } else { o.row(place, can as usize, go)[to] } as i32;
                let part = |v: i16| if can == 3 { v as i32 } else { (v as i32 * p + 0x4000) >> 15 };
                x += part(is) - part(was);
            }
        }
        if odds.is_some() { x as i16 } else { least }
    }

    /// The tiles near them, where the two may get in each other's way, worked out move by move.
    #[inline(always)]
    unsafe fn bumped(&self, odds: Option<&Habits>, t: usize, foot: usize, then: &Sheet, left: *const i16, now: &mut Sheet) {
        let (m, a, b) = (self.g.m, &self.ours[t], &self.theirs[t]);
        let (tile, replies) = (b.feet[foot].0, Ground::replies(b.can[foot]));
        let list = &self.g.bumps[m.place[tile as usize] as usize];
        for group in list.chunk_by(|x, y| x.from == y.from) {
            let from = group[0].from as usize;
            for (w, next) in a.next.iter().enumerate().filter(|x| bit(&a.tiles[x.0], from)) {
                let slow = bit(&a.slowed, from);
                let row = |go: usize| next[if kind(go) == 1 && slow { 3 } else { kind(go) }];
                let may = |go: usize| row(go) != NONE;
                if !group.iter().any(|x| x.which & replies != 0 && may(x.go as usize)) {
                    continue;
                }
                let mut best = i16::MIN;
                for go in (0..GOS).filter(|g| may(*g)) {
                    let Some(to) = m.solo[m.place[from] as usize][go] else { continue };
                    let w2 = row(go) as usize;
                    let x = match group.iter().find(|x| x.go as usize == go && x.which & replies != 0) {
                        Some(bump) => self.meet(odds, t, foot, bump, w2, then, left),
                        None => *left.add(w2 * ROW + to as usize),
                    };
                    best = best.max(x);
                }
                now.row_mut(foot, w)[from] = best;
            }
        }
    }

    unsafe fn firsts(&self, odds: Option<&Habits>, foot: usize, then: &Sheet, left: *const i16) -> [Option<i16>; GOS] {
        let (m, a, b) = (self.g.m, &self.ours[0], &self.theirs[0]);
        let from = a.lo;
        let slow = bit(&a.slowed, from);
        std::array::from_fn(|go| {
            let to = m.solo[m.place[from] as usize][go]?;
            let w2 = a.next[0][if kind(go) == 1 && slow { 3 } else { kind(go) }];
            if w2 == NONE {
                return None;
            }
            let list = &self.g.bumps[m.place[b.feet[foot].0 as usize] as usize];
            Some(match list.iter().find(|x| x.from as usize == from && x.go as usize == go && x.which & Ground::replies(b.can[foot]) != 0) {
                Some(bump) => self.meet(odds, 0, foot, bump, w2 as usize, then, left),
                None => *left.add(w2 as usize * ROW + to as usize),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::{position, turn_of};
    use std::collections::HashMap;

    fn end(a: u16, b: u16, wa: &Wait, wb: &Wait) -> i16 {
        let x = [a as u64, b as u64, wa.step as u64, wa.dash as u64, wb.step as u64, wb.dash as u64, wb.held as u64].iter().fold(7u64, |h, x| (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23));
        (x >> 40 & 0x3fff) as i16
    }

    fn odd(a: u16, can: usize, go: usize, b: u16) -> f32 {
        let of = |g: usize| if Ground::replies(can as u8) >> g & 1 > 0 { ((a as usize * 31 + b as usize * 17 + g * g * 13) % 23) as f32 } else { 0.0 };
        of(go) / (0..GOS).map(of).sum::<f32>().max(1.0)
    }

    type Known = HashMap<(u16, Wait, u16, Wait, usize), f64>;

    /// The same by the engine itself, every move of both tried one by one.
    fn tried(e: &crate::Engine, m: &MoveMap, s: &State, real: bool, left: usize, known: &mut Known, firsts: &mut [Option<f64>; GOS]) -> f64 {
        let at = |i: usize| m.tile_at(s.fighters[i].pos);
        let key = (at(0), wait_of(s, 0), at(1), wait_of(s, 1), left);
        if left == 0 {
            return end(key.0, key.2, &key.1, &key.3) as f64;
        }
        if let Some(x) = known.get(&key) {
            return *x;
        }
        let may = |i: usize, go: usize| {
            let w = wait_of(s, i);
            go == 0 || w.held == 0 && if go < 9 { w.step == 0 && !e.map.step_blocked(s.fighters[i].pos, go as u8 - 1) } else { w.dash == 0 }
        };
        let w = wait_of(s, 1);
        let can = if w.held > 0 || w.step > 0 && w.dash > 0 { 3 } else { (w.dash == 0) as usize + (w.dash == 0 && w.step == 0) as usize };
        let mut out = [None; GOS];
        for go in (0..GOS).filter(|g| may(0, *g)) {
            let to = m.alone(at(0), go);
            let (mut sum, mut least) = (0.0, f64::MAX);
            for reply in (0..GOS).filter(|g| may(1, *g)) {
                let mut n = *s;
                e.step(&mut n, &[turn_of(go), turn_of(reply)]);
                let x = tried(e, m, &n, real, left - 1, known, &mut [None; GOS]);
                sum += x * if can == 3 { 1.0 } else { odd(to, can, reply, at(1)) as f64 };
                least = least.min(x);
            }
            out[go] = Some(if real { sum } else { least });
        }
        *firsts = out;
        let best = out.iter().flatten().copied().fold(f64::MIN, f64::max);
        known.insert(key, best);
        best
    }

    #[test]
    fn a_live_turn_is_what_trying_every_move_gives() {
        for map in ["columns-21", "pillars-21"] {
            let e = crate::Engine::shipped(map);
            let m = MoveMap::new(&e, |x| !x.x && !x.y);
            let g = Ground::new(&e, &m);
            let odds = Habits::new(&m, |a, can, go, b| odd(m.tiles[a], can, go, m.tiles[b]));
            let w = |step, dash, held| Wait { step, dash, held };
            let boards = [([[10, 10], [12, 10]], [w(0, 0, 0), w(0, 0, 0)], false), ([[4, 4], [6, 5]], [w(1, 3, 0), w(0, 1, 0)], true), ([[12, 14], [9, 13]], [w(3, 0, 0), w(0, 11, 1)], true), ([[8, 10], [10, 10]], [w(0, 2, 2), w(2, 0, 0)], false)];
            for (at, waits, frost) in boards {
                if at.iter().any(|p| !m.is_floor(*p)) {
                    continue;
                }
                let mut s = position(&e, at, waits);
                if frost {
                    let crate::rules::AttackKind::Area { radius, slow, .. } = e.rules.attacks[g.dodge.frost].kind else { unreachable!() };
                    for i in 0..2 {
                        s.areas[i] = crate::state::Area { id: 1 + i as u32, owner: i as u8, attack: g.dodge.frost as u8, pos: at[1 - i], explodes_tick: s.tick + 2 + 3 * i as i32, radius, damage: 1, slow, ..crate::state::EMPTY_AREA };
                    }
                    s.n_areas = 2;
                }
                for real in [true, false] {
                    let look = g.look(&s, 0, &odds, Reach { ticks: 4, least: 0.0 });
                    let lay = |t: usize, b: u16, wb: &Wait, wa: &Wait, row: &mut [i16]| {
                        if t == 4 {
                            m.tiles.iter().for_each(|a| row[*a as usize] = end(*a, b, wa, wb));
                        }
                    };
                    let is = look.worths(real.then_some(&odds), &lay, &mut Look::rooms());
                    let mut firsts = [None; GOS];
                    tried(&e, &m, &s, real, 4, &mut HashMap::new(), &mut firsts);
                    for go in 0..GOS {
                        assert_eq!(is[go].is_some(), firsts[go].is_some(), "{map} {at:?} {waits:?} {go}");
                        if let (Some(a), Some(b)) = (is[go], firsts[go]) {
                            assert!((a as f64 - b).abs() < 30.0, "{map} {at:?} {waits:?} real {real} go {go}: {a} is {b}");
                        }
                    }
                }
            }
        }
    }
}
