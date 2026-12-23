//! The movement map searched deep: many ticks back over every position there is, both fighters moving at once.
//!
//! A set of positions is kept by the two tiles, ours first (one of each set of mirror images); for each such pair all
//! 22 x 22 combinations of the two fighters' waits are the bits of one [`Set`]. So a move is a plain load of the pair it leads to, the
//! same for every wait, and waits running down are a shift. In one tick back their replies are brought together once for
//! every pair as it is after our move, and then our moves over those; only where the two get in each other's way is a
//! move looked at for itself.
//!
//! Waits come in three groups, by what a fighter has just done: it may step (`A`: the dash in 0 to 10), it has just
//! stepped (`B`: the dash in 0 to 9) or just dashed (`H`: it can do nothing). After standing still a fighter is in `A`, after a step in
//! `B`, after a dash in `H`, so each kind of move reads one part of a set only. The parts are strings of fields of 11
//! bits: a field for each of their waits, in it a bit for each of ours.

use super::{flip, kind, Layer, MoveMap, Wait, GOS};

pub(super) const NONE: u32 = u32::MAX;
const WAITS: usize = 22;

/// The first field, the last, the first ten and all eleven.
const C0: u128 = 0x7ff;
const C10: u128 = C0 << 110;
const TEN: u128 = (1 << 110) - 1;
const ALL: u128 = (1 << 121) - 1;
/// The first and the last bit of every field.
const R0: u128 = {
    let (mut x, mut i) = (0u128, 0);
    while i < 11 {
        x |= 1 << (11 * i);
        i += 1;
    }
    x
};
const R10: u128 = R0 << 10;

/// The positions of one pair of tiles, but for the waits of one that has just dashed: `AA`, `BA`, `AB`, `BB`, our group
/// first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(C, align(64))]
struct Most([u128; 4]);

/// The rest: `AH` from bit 0, `BH` from 11, `HH` 22, `HA` from 23, `HB` from 34.
type Rest = u64;

/// A set of positions.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Set {
    most: Vec<Most>,
    rest: Vec<Rest>,
}

/// Where a pair of waits is in a set: the part (4: the rest) and the bit.
fn bit_of(ours: &Wait, theirs: &Wait) -> (usize, usize) {
    let g = |w: &Wait| if w.dash == 11 { 2 } else { w.step as usize };
    let (r, c) = (ours.dash as usize, theirs.dash as usize);
    match (g(ours), g(theirs)) {
        (2, 2) => (4, 22),
        (2, 0) => (4, 23 + c),
        (2, _) => (4, 34 + c),
        (x, 2) => (4, 11 * x + r),
        (x, y) => (2 * y + x, 11 * c + r),
    }
}

/// What the replies leave of our groups `A` and `B` (`half`: for their waits in `A`, and in `B` with `H` as the last field)
/// and, 11 bits each, of `H`.
#[derive(Clone, Copy, Default)]
#[repr(C, align(64))]
struct After {
    most: [[u128; 2]; 2],
}

/// `s` after they stand, `x` after every step, `y` (a field) after every dash.
#[inline(always)]
fn replies(s: u128, x: u128, y: u64) -> [u128; 2] {
    let stand = s << 11 | s & C0;
    let step = x << 11 | x & C0;
    let dash = !C0 | y as u128;
    [stand & step & dash & ALL, stand & dash & TEN | s & C10]
}

/// The same for a fighter of ours that has just dashed.
#[inline(always)]
fn replies_h(s: Rest, x: Rest, y: Rest) -> u32 {
    let (s, x) = ((s >> 23) as u32 & 0x7ff, (x >> 34) as u32 & 0x3ff);
    let stand = s << 1 | s & 1;
    let dash = !1 | (y >> 22) as u32 & 1;
    stand & (x << 1 | x & 1) & dash & 0x7ff | (stand & dash & 0x3ff | s & 0x400) << 11
}

/// A bit for each field, put on the fields' first bits.
#[inline(always)]
fn spread(y: u32) -> u128 {
    const M: u64 = 1 | 1 << 10 | 1 << 20 | 1 << 30 | 1 << 40 | 1 << 50;
    let lo = (y as u64 & 63) * M & R0 as u64;
    let hi = (y as u64 >> 6 & 31) * M & R0 as u64;
    lo as u128 | (hi as u128) << 66
}

/// The other way: the fields' first bits as one word.
#[inline(always)]
fn gather(x: u128) -> u64 {
    const M: u64 = 1 << 55 | 1 << 45 | 1 << 35 | 1 << 25 | 1 << 15 | 1 << 5;
    let lo = (x as u64 & R0 as u64 & ((1 << 56) - 1)).wrapping_mul(M) >> 55 & 63;
    let hi = ((x >> 66) as u64 & R0 as u64 & ((1 << 45) - 1)).wrapping_mul(M) >> 55 & 31;
    lo | hi << 6
}

/// Our waits before the move: is there one after which it holds, `s` standing (group `A`), `x` some step (`B`), `y` some
/// dash. Gives groups `A` and `B`, and `H` as one word.
#[inline(always)]
fn moves(s: u128, x: u128, y: u32) -> (u128, u128, u64) {
    let up = |v: u128| (v & !R10) << 1 | v & R0;
    let (stand, dash) = (up(s), spread(y));
    (stand | up(x) | dash, stand & !R10 | dash, gather(s >> 10))
}

/// A move of ours in which the two may get in each other's way: where each of their replies leads.
pub(super) struct Bump {
    pub(super) go: u8,
    pub(super) to: [u32; GOS],
}

pub struct Deep<'a> {
    pub m: &'a MoveMap,
    /// tiles
    pub(super) n: usize,
    /// by home and go: the row and the mirror of where it leads
    pub(super) ours: Vec<[Option<(u32, u8)>; GOS]>,
    /// by tile and go: where it leads
    pub(super) theirs: Vec<[u32; GOS]>,
    /// by mirror and tile, its image
    pub(super) images: Vec<Vec<u32>>,
    /// by pair: from where on its bumps are in the list, and which of our moves those are
    pub(super) from: Vec<(u32, u32)>,
    pub(super) bumps: Vec<Bump>,
}

impl<'a> Deep<'a> {
    pub fn new(m: &'a MoveMap) -> Deep<'a> {
        assert!(m.waits.len() == WAITS && m.waits.iter().all(|w| w.held == (w.dash == 11) as i32 && w.step * 12 + w.dash < WAITS as i32));
        let n = m.tiles.len();
        let place = |t: u16| m.place[t as usize] as u32;
        let nr = |x| m.mirrors.iter().position(|y| *y == x).unwrap() as u8;
        let row = |t: u16| {
            let (home, mi) = m.home_of[place(t) as usize];
            (m.home_nr[home as usize] as u32, nr(mi))
        };
        let images: Vec<Vec<u32>> = m.mirrors.iter().map(|mi| m.tiles.iter().map(|t| place(flip(m.w, m.h, *t as usize, *mi) as u16)).collect()).collect();
        let ours = m.homes.iter().map(|a| m.solo[place(*a) as usize].map(|t| t.map(row))).collect();
        let theirs = m.solo.iter().map(|g| g.map(|t| t.map_or(NONE, place))).collect();
        let at = |a: u16, b: u16| {
            let (r, mi) = row(a);
            r * n as u32 + images[mi as usize][place(b) as usize]
        };
        let (mut from, mut bumps) = (Vec::new(), Vec::new());
        for (hi, a) in m.homes.iter().enumerate() {
            let mut which = vec![0u32; n];
            for ga in 0..GOS {
                for gb in 0..GOS {
                    m.clashes[(hi * GOS + ga) * GOS + gb].iter().for_each(|c| which[place(c.b) as usize] |= 1 << ga);
                }
            }
            for (b, which) in m.tiles.iter().zip(which) {
                from.push((bumps.len() as u32, which));
                for ga in (0..GOS).filter(|g| which >> g & 1 > 0) {
                    let to = std::array::from_fn(|gb| match m.solo[place(*b) as usize][gb] {
                        Some(_) => {
                            let (a2, b2) = m.after(*a, *b, ga, gb);
                            at(a2, b2)
                        }
                        None => NONE,
                    });
                    bumps.push(Bump { go: ga as u8, to });
                }
            }
        }
        Deep { m, n, ours, theirs, images, from, bumps }
    }

    pub fn pairs(&self) -> usize {
        self.from.len()
    }

    /// How many of our moves have to be looked at for themselves.
    pub fn bumps(&self) -> usize {
        self.bumps.len()
    }

    pub fn none(&self) -> Set {
        Set { most: vec![Most::default(); self.pairs()], rest: vec![0; self.pairs()] }
    }

    /// The set of a layer of the map.
    pub fn of(&self, l: &Layer) -> Set {
        let m = self.m;
        let mut out = self.none();
        for (hi, a) in m.homes.iter().enumerate() {
            for (b, t) in m.tiles.iter().enumerate().filter(|x| x.1 != a) {
                let k = hi * self.n + b;
                for (i, wa) in m.waits.iter().enumerate() {
                    for (j, wb) in m.waits.iter().enumerate() {
                        if m.has(l, *a, *t, i, j) {
                            match bit_of(wa, wb) {
                                (4, at) => out.rest[k] |= 1 << at,
                                (part, at) => out.most[k].0[part] |= 1 << at,
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Is this position in the set?
    pub fn has(&self, l: &Set, a: u16, b: u16, wa: &Wait, wb: &Wait) -> bool {
        let (home, mi) = self.m.home_of[self.m.place[a as usize] as usize];
        let i = self.m.mirrors.iter().position(|y| *y == mi).unwrap();
        let k = self.m.home_nr[home as usize] as usize * self.n + self.images[i][self.m.place[b as usize] as usize] as usize;
        match bit_of(wa, wb) {
            (4, at) => l.rest[k] >> at & 1 > 0,
            (part, at) => l.most[k].0[part] >> at & 1 > 0,
        }
    }

    /// One tick back, as [`MoveMap::back`]: the positions in `now`, and those in `keep` where we have a move after which the
    /// position is in `then` whatever they do.
    pub fn back(&self, now: Option<&Set>, keep: Option<&Set>, then: &Set, room: &mut Room, out: &mut Set) {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has it
            return unsafe { self.back_avx2(now, keep, then, room, out) };
        }
        self.back_on(now, keep, then, room, out)
    }

    pub fn room(&self) -> Room {
        Room { most: vec![After::default(); self.pairs()], h: vec![0; self.pairs()] }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn back_avx2(&self, now: Option<&Set>, keep: Option<&Set>, then: &Set, room: &mut Room, out: &mut Set) {
        self.back_on(now, keep, then, room, out)
    }

    #[inline(always)]
    fn back_on(&self, now: Option<&Set>, keep: Option<&Set>, then: &Set, room: &mut Room, out: &mut Set) {
        let n = self.n;
        assert!(then.most.len() == self.pairs() && then.rest.len() == self.pairs() && room.h.len() == self.pairs() && out.rest.len() == self.pairs());
        for hi in 0..self.ours.len() {
            let row = hi * n..(hi + 1) * n;
            let (most, rest) = (&then.most[row.clone()], &then.rest[row.clone()]);
            for ((b, f), h) in room.most[row.clone()].iter_mut().enumerate().zip(&mut room.h[row]) {
                let to = &self.theirs[b];
                let (mut x, mut xr, mut y) = ([!0u128; 2], !0, !0);
                for t in to[1..9].iter().filter(|t| **t != NONE) {
                    let s = &most[*t as usize].0;
                    x = [x[0] & s[2], x[1] & s[3]];
                    xr &= rest[*t as usize];
                }
                to[9..].iter().for_each(|t| y &= rest[*t as usize]);
                let s = &most[b].0;
                f.most = [replies(s[0], x[0], y & 0x7ff), replies(s[1], x[1], y >> 11 & 0x7ff)];
                *h = replies_h(rest[b], xr, y);
            }
        }
        for (hi, to) in self.ours.iter().enumerate() {
            for b in 0..n {
                let k = hi * n + b;
                let (first, which) = self.from[k];
                let (mut s, mut x, mut y) = ([0u128; 2], [0u128; 2], 0);
                for ga in 0..GOS {
                    if let (Some((r, mi)), 0) = (to[ga], which >> ga & 1) {
                        let at = r as usize * n + self.images[mi as usize][b] as usize;
                        match kind(ga) {
                            0 => s = room.most[at].most[0],
                            1 => x = [x[0] | room.most[at].most[1][0], x[1] | room.most[at].most[1][1]],
                            _ => y |= room.h[at],
                        }
                    }
                }
                for bump in &self.bumps[first as usize..][..which.count_ones() as usize] {
                    let kind = kind(bump.go as usize);
                    let (mut z, mut zr, mut d) = (!0u128, !0, !0);
                    for t in bump.to[1..9].iter().filter(|t| **t != NONE) {
                        if kind < 2 {
                            z &= then.most[*t as usize].0[2 + kind];
                        } else {
                            zr &= then.rest[*t as usize];
                        }
                    }
                    bump.to[9..].iter().for_each(|t| d &= then.rest[*t as usize]);
                    let at = bump.to[0] as usize;
                    if kind < 2 {
                        let f = replies(then.most[at].0[kind], z, d >> (11 * kind) & 0x7ff);
                        let into = if kind == 0 { &mut s } else { &mut x };
                        *into = [into[0] | f[0], into[1] | f[1]];
                    } else {
                        y |= replies_h(then.rest[at], zr, d);
                    }
                }
                let (a0, b0, h0) = moves(s[0], x[0], y & 0x7ff);
                let (a1, b1, h1) = moves(s[1], x[1], y >> 11);
                let mut most = [a0, b0, a1 & TEN, b1 & TEN];
                let mut rest = (a1 >> 110) as u64 | ((b1 >> 110) as u64) << 11 | (h1 >> 10) << 22 | h0 << 23 | (h1 & 0x3ff) << 34;
                if let Some(keep) = keep {
                    (0..4).for_each(|i| most[i] &= keep.most[k].0[i]);
                    rest &= keep.rest[k];
                }
                if let Some(now) = now {
                    (0..4).for_each(|i| most[i] |= now.most[k].0[i]);
                    rest |= now.rest[k];
                }
                (out.most[k], out.rest[k]) = (Most(most), rest);
            }
        }
    }
}

/// Room for what the replies leave of every pair, used by [`Deep::back`].
pub struct Room {
    most: Vec<After>,
    h: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::chebyshev;
    use crate::Engine;

    /// Ten ticks back for an end on one tile while keeping away from the other: position by position as the map's own step
    /// back, which is held against the engine.
    #[test]
    fn deep_gives_what_the_map_gives() {
        for (map, both) in [("columns-21", false), ("pillars-21", true), ("arena-21", false)] {
            let e = Engine::shipped(map);
            let m = MoveMap::new(&e, |x| both || !x.y);
            let d = Deep::new(&m);
            let end = m.layer(|a, _, _, w| a[0] == 10 && (6..9).contains(&a[1]) && w.dash > 3 && !both || both && chebyshev(a, e.map.center) == 7 && w.step == 0);
            let keep = m.layer(|a, b, x, _| chebyshev(a, b) > 1 || x.dash > 5);
            let (now, stay) = (d.of(&end), d.of(&keep));
            let (mut old, mut then, mut out, mut room) = (m.none(), d.none(), d.none(), d.room());
            for t in 0..10 {
                old = m.back(Some(&end), Some(&keep), &old);
                d.back(Some(&now), Some(&stay), &then, &mut room, &mut out);
                std::mem::swap(&mut then, &mut out);
                assert!(d.of(&old) == then, "{map}, {t} ticks");
            }
            assert!(m.count(&old) > 2 * m.count(&end));
        }
    }
}
