//! The movement map searched deep with a worth for every position: the chance to get to an end, or that chance times
//! what the end is worth. One tick back over all positions, both fighters moving at once, as in [`super::deep`].
//!
//! The other fighter either moves as fighters do ([`Odds`]) or so that we get the least ([`Mover::Stopper`]); we make
//! the move that is worth most. The stopper sees our move of the turn before it moves, so what is said against it can be
//! relied on.

use super::deep::{Deep, NONE};
#[path = "lanes.rs"]
pub(super) mod lanes;
use super::{flip_go, kind, Wait, GOS};
use lanes::Lanes;

/// Waits by number: 0 to 10 it may step, the dash in so many ticks; 11 it has just dashed; 12 to 21 it has just stepped,
/// the dash in 0 to 9.
pub const WAITS: usize = 22;
const H: usize = 11;
const B: usize = 12;
/// The worths of one pair of tiles: by their wait, then by ours.
pub const CELL: usize = WAITS * WAITS;
/// Room before the first cell and after the last, as sixteen worths are read and written at a time.
const PAD: usize = 16;
/// So many of their tiles are worked on at a time, for what their moves leave to stay in the processor's own memory.
const BLOCK: usize = 16;

/// A wait of the map by its number here.
pub fn wait_nr(w: &Wait) -> usize {
    (w.step * 12 + w.dash) as usize
}

/// Worths are whole numbers; a chance of 1 is this much.
pub const ONE: i16 = 1 << 14;

/// What every position is worth.
#[derive(Clone, PartialEq, Eq)]
pub struct Worth(Vec<i16>);

impl Worth {
    fn new(cells: usize) -> Worth {
        Worth(vec![0; cells * CELL + 2 * PAD])
    }
    /// By pair of tiles, their wait and ours.
    pub fn cells(&self) -> impl Iterator<Item = &[i16; CELL]> {
        self.0[PAD..self.0.len() - PAD].chunks_exact(CELL).map(|c| c.try_into().unwrap())
    }
    pub fn cell(&self, k: usize) -> &[i16; CELL] {
        self.0[PAD + k * CELL..][..CELL].try_into().unwrap()
    }
    pub fn cell_mut(&mut self, k: usize) -> &mut [i16; CELL] {
        (&mut self.0[PAD + k * CELL..][..CELL]).try_into().unwrap()
    }
    fn at(&self, k: usize) -> *const i16 {
        self.0[PAD + k * CELL..].as_ptr()
    }
}

/// How a fighter moves: for every pair of tiles, ours (one of the homes) as it is after our move, the odds of its 17 moves
/// when it may only step, only dash, or both. 32767 is 1; what it may not do is 0.
pub struct Odds {
    pub of: Vec<[[i16; GOS]; 3]>,
}

pub enum Mover<'a> {
    Real(&'a Odds),
    Stopper,
}

/// What their moves leave of the pairs worked on: by our row and the place of their tile in the block, a cell and
/// apart from it, by their wait, what we have when we have just dashed.
pub struct Work {
    cells: Worth,
    dashed: Vec<[i16; 32]>,
}

/// What a pair of tiles is worth after our move, by their wait before theirs. `to`: where each of their moves leads.
/// Our waits come in two overlapping halves, 0 to 15 and 6 to 21; `LOW` and `HIGH` say which are worked out.
#[inline(always)]
unsafe fn replies<V: Lanes, const REAL: bool, const LOW: bool, const HIGH: bool>(at: impl Fn(u32) -> *const i16, to: &[u32; GOS], odds: &[[i16; GOS]; 3], out: *mut i16) {
    const UP: usize = 6;
    let halves = [(LOW, 0), (HIGH, UP)];
    let start = V::all(if REAL { 0 } else { i16::MAX });
    let with = |x: V, p: V, v: V| if REAL { x.plus(v.part(p)) } else { x.least(v) };
    let stay = at(to[0]);
    let (mut steps, mut n) = ([(stay, 0); 8], 0);
    for g in 1..9 {
        if to[g] != NONE {
            steps[n] = (at(to[g]), g);
            n += 1;
        }
    }
    let [step, dash, both] = odds;
    let mut p = [V::all(0); GOS];
    for (_, g) in &steps[..n] {
        p[*g] = V::all(step[*g]);
    }
    p[0] = V::all(step[0]);
    for (_, h) in halves.iter().filter(|h| h.0) {
        for d in 1..11 {
            let mut x = with(start, p[0], V::load(stay.add((d - 1) * WAITS + h)));
            for (c, g) in &steps[..n] {
                x = with(x, p[*g], V::load(c.add((B + d - 1) * WAITS + h)));
            }
            x.store(out.add(d * WAITS + h));
        }
        // the dash ready, with the step or without
        let v = V::load(stay.add(*h));
        let mut x = with(start, V::all(both[0]), v);
        let mut y = with(start, V::all(dash[0]), v);
        for (c, g) in &steps[..n] {
            x = with(x, V::all(both[*g]), V::load(c.add(B * WAITS + h)));
        }
        for g in 9..GOS {
            let v = V::load(at(to[g]).add(H * WAITS + h));
            x = with(x, V::all(both[g]), v);
            y = with(y, V::all(dash[g]), v);
        }
        x.store(out.add(*h));
        y.store(out.add(B * WAITS + h));
        // it can only stand
        for d in 1..10 {
            V::load(stay.add((d - 1) * WAITS + h)).store(out.add((B + d) * WAITS + h));
        }
        V::load(stay.add(10 * WAITS + h)).store(out.add(H * WAITS + h));
    }
}

/// The same for one wait of ours, the one after a dash.
#[inline(always)]
unsafe fn replies_h<const REAL: bool>(at: impl Fn(u32) -> *const i16, to: &[u32; GOS], odds: &[[i16; GOS]; 3]) -> [i16; WAITS] {
    let mut f = [if REAL { 0 } else { i16::MAX }; WAITS];
    let with = |x: i16, p: i16, v: i16| if REAL { x.wrapping_add(((p as i32 * v as i32 + 0x4000) >> 15) as i16) } else { x.min(v) };
    let get = |c: *const i16, w: usize| *c.add(w * WAITS + H);
    let [step, dash, both] = odds;
    let stay = at(to[0]);
    for d in 1..11 {
        f[d] = with(f[d], step[0], get(stay, d - 1));
    }
    (f[0], f[B]) = (with(f[0], both[0], get(stay, 0)), with(f[B], dash[0], get(stay, 0)));
    for g in (1..9).filter(|g| to[*g] != NONE) {
        let c = at(to[g]);
        for d in 1..11 {
            f[d] = with(f[d], step[g], get(c, B + d - 1));
        }
        f[0] = with(f[0], both[g], get(c, B));
    }
    for g in 9..GOS {
        let v = get(at(to[g]), H);
        (f[0], f[B]) = (with(f[0], both[g], v), with(f[B], dash[g], v));
    }
    for d in 1..10 {
        f[B + d] = get(stay, d - 1);
    }
    f[H] = get(stay, 10);
    f
}

/// Where the cells of a tick are written by several threads at once.
struct Out(*mut i16);
// SAFETY: every thread writes cells of its own
unsafe impl Sync for Out {}

impl Deep<'_> {
    pub fn nothing(&self) -> Worth {
        Worth::new(self.pairs())
    }

    /// Room to work in, for so many threads.
    pub fn work(&self, threads: usize) -> Vec<Work> {
        let n = self.ours.len() * 2 * BLOCK;
        (0..threads).map(|_| Work { cells: Worth::new(n), dashed: vec![[0; 32]; n] }).collect()
    }

    /// One tick back: what every position is worth when a turn from it ends in `then`.
    pub fn worth_back(&self, by: &Mover, then: &Worth, work: &mut [Work], out: &mut Worth) {
        assert!([then.0.len(), out.0.len()] == [self.pairs() * CELL + 2 * PAD; 2]);
        let (blocks, next, to) = (self.blocks(), std::sync::atomic::AtomicUsize::new(0), Out(out.0[PAD..].as_mut_ptr()));
        let (blocks, next, to) = (&blocks, &next, &to);
        let run = |work: &mut Work| {
            while let Some(block) = blocks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                // SAFETY: the processor has what each is made for; all cells are inside the padded lists, and no two blocks
                // write the same ones
                #[cfg(target_arch = "x86_64")]
                if is_x86_feature_detected!("avx2") {
                    unsafe { self.worth_block_avx2(by, block, then, work, to) };
                    continue;
                }
                #[cfg(target_arch = "aarch64")]
                unsafe {
                    self.worth_block_on::<lanes::Neon>(by, block, then, work, to)
                };
                #[cfg(not(target_arch = "aarch64"))]
                unsafe {
                    self.worth_block_on::<lanes::Plain>(by, block, then, work, to)
                };
            }
        };
        match work {
            [one] => run(one),
            all => std::thread::scope(|s| all.iter_mut().for_each(|w| {
                s.spawn(|| run(w));
            })),
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn worth_block_avx2(&self, by: &Mover, block: &[usize], then: &Worth, work: &mut Work, out: &Out) {
        self.worth_block_on::<lanes::Avx2>(by, block, then, work, out)
    }

    #[inline(always)]
    unsafe fn worth_block_on<V: Lanes>(&self, by: &Mover, block: &[usize], then: &Worth, work: &mut Work, out: &Out) {
        match by {
            Mover::Real(o) => self.worth_block::<V, true>(&o.of, block, then, work, out),
            Mover::Stopper => self.worth_block::<V, false>(&[], block, then, work, out),
        }
    }

    /// Their tiles in small parts, each with the mirror images of its tiles.
    fn blocks(&self) -> Vec<Vec<usize>> {
        let (mut out, mut block, mut done) = (Vec::new(), Vec::new(), vec![false; self.n]);
        for b in 0..self.n {
            if done[b] {
                continue;
            }
            for i in &self.images {
                let c = i[b] as usize;
                if !done[c] {
                    done[c] = true;
                    block.push(c);
                }
            }
            if block.len() >= BLOCK {
                out.push(std::mem::take(&mut block));
            }
        }
        out.push(block);
        out
    }

    #[inline(always)]
    unsafe fn worth_block<V: Lanes, const REAL: bool>(&self, odds: &[[[i16; GOS]; 3]], block: &[usize], then: &Worth, work: &mut Work, out: &Out) {
        let (n, none) = (self.n, [[0; GOS]; 3]);
        let size = block.len();
        let mut place = vec![usize::MAX; n];
        block.iter().enumerate().for_each(|(i, b)| place[*b] = i);
        for h in 0..self.ours.len() {
            for (i, b) in block.iter().enumerate() {
                let f = work.cells.cell_mut(h * size + i).as_mut_ptr();
                let row = then.at(h * n);
                replies::<V, REAL, true, true>(|t| row.add(t as usize * CELL), &self.theirs[*b], if REAL { &odds[h * n + b] } else { &none }, f);
                let d = &mut work.dashed[h * size + i];
                (0..WAITS).for_each(|c| d[c] = *f.add(c * WAITS + H));
            }
        }
        // our waits with the dash in 1 to 10 ticks: the ones a step alone is looked at for
        let mut can = [i16::MIN; 16];
        can[1..11].fill(i16::MAX);
        let (can, low) = (V::load(can.as_ptr()), V::all(i16::MIN));
        // room for the moves in which the two get in each other's way
        let mut own = [[0i16; CELL + 2 * PAD]; 9];
        let own = own.as_mut_ptr();
        for (hi, to) in self.ours.iter().enumerate() {
            for b in block.iter().copied() {
                let k = hi * n + b;
                let (first, which) = self.from[k];
                let at = |ga: usize| to[ga].map(|(r, mi)| (r as usize, self.images[mi as usize][b] as usize, mi as usize));
                let bumps = &self.bumps[first as usize..][..which.count_ones() as usize];
                let (mut steps, mut nr) = ([std::ptr::null::<i16>(); 8], 0);
                let mut stay = std::ptr::null::<i16>();
                let (mut y0, mut y1) = (low, low);
                for ga in 0..GOS {
                    let Some((r, c, mi)) = at(ga) else { continue };
                    if which >> ga & 1 == 0 {
                        let i = r * size + place[c];
                        match kind(ga) {
                            0 => stay = work.cells.at(i),
                            1 => {
                                steps[nr] = work.cells.at(i);
                                nr += 1;
                            }
                            _ => {
                                let d = work.dashed[i].as_ptr();
                                (y0, y1) = (y0.most(V::load(d)), y1.most(V::load(d.add(16))));
                            }
                        }
                    } else {
                        let bump = &bumps[(which & ((1 << ga) - 1)).count_ones() as usize];
                        // (seen in the mirror their moves have other numbers)
                        let turned;
                        let odds = if !REAL {
                            &none
                        } else if mi == 0 {
                            &odds[r * n + c]
                        } else {
                            turned = odds[r * n + c].map(|o| std::array::from_fn(|g| o[flip_go(g, self.m.mirrors[mi])]));
                            &turned
                        };
                        let to = |t: u32| then.at(t as usize);
                        match kind(ga) {
                            0 => {
                                let f = (*own.add(8)).as_mut_ptr().add(PAD);
                                replies::<V, REAL, true, false>(to, &bump.to, odds, f);
                                stay = f;
                            }
                            1 => {
                                let f = (*own.add(nr)).as_mut_ptr().add(PAD);
                                replies::<V, REAL, false, true>(to, &bump.to, odds, f);
                                steps[nr] = f;
                                nr += 1;
                            }
                            _ => {
                                let mut d = [i16::MIN; 32];
                                d[..WAITS].copy_from_slice(&replies_h::<REAL>(to, &bump.to, odds));
                                (y0, y1) = (y0.most(V::load(d.as_ptr())), y1.most(V::load(d.as_ptr().add(16))));
                            }
                        }
                    }
                }
                let mut y = [0i16; 32];
                y0.store(y.as_mut_ptr());
                y1.store(y.as_mut_ptr().add(16));
                let o = out.0.add(k * CELL);
                // the last row goes by way of a row of its own: sixteen at a time would run into the next cell
                let mut last = [0i16; 32];
                for c in 0..WAITS {
                    // a wait later: `s` and `x` have at place d what a dash in d ticks leads to
                    let s = V::load(stay.add(c * WAITS).sub(1));
                    let mut x = low;
                    for p in &steps[..nr] {
                        x = x.most(V::load(p.add(c * WAITS + H)));
                    }
                    let first = *stay.add(c * WAITS);
                    let step = x.second();
                    let row = if c + 1 < WAITS { o.add(c * WAITS) } else { last.as_mut_ptr() };
                    s.most(x.least(can)).store(row);
                    s.store(row.add(B));
                    *row = first.max(step).max(y[c]);
                    *row.add(B) = first.max(y[c]);
                }
                std::ptr::copy_nonoverlapping(last.as_ptr(), o.add((WAITS - 1) * WAITS), WAITS);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::MoveMap;
    use super::*;
    use crate::Engine;

    /// Three ticks back from worths drawn by lot, against every move of both tried one by one with exact fractions.
    #[test]
    fn worths_are_what_trying_every_move_gives() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |x| !x.y);
        let d = Deep::new(&m);
        let (n, mut dice) = (m.tiles.len(), 7u64);
        let mut draw = |k: u64| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (dice >> 33) % k
        };
        let mut odds = Odds { of: vec![[[0; GOS]; 3]; d.pairs()] };
        for (k, o) in odds.of.iter_mut().enumerate() {
            for (c, o) in o.iter_mut().enumerate() {
                let may = |g: usize| m.may(m.tiles[k % n], 0, g).is_some() && (g == 0 || g < 9 && c != 1 || g > 8 && c > 0);
                let w: [u64; GOS] = std::array::from_fn(|g| if may(g) { 1 + draw(9) } else { 0 });
                let all: u64 = w.iter().sum();
                (0..GOS).for_each(|g| o[g] = (w[g] * 32767 / all) as i16);
            }
        }
        let nr: Vec<usize> = m.waits.iter().map(wait_nr).collect();
        // where a pair of tiles is kept
        let cell = |a: u16, b: u16| {
            let (home, mi) = m.home_of[m.place[a as usize] as usize];
            let i = m.mirrors.iter().position(|x| *x == mi).unwrap();
            (m.home_nr[home as usize] as usize * n + d.images[i][m.place[b as usize] as usize] as usize, i)
        };
        for by in [Mover::Real(&odds), Mover::Stopper] {
            let mut then = d.nothing();
            for k in 0..d.pairs() {
                then.cell_mut(k).iter_mut().for_each(|x| *x = if draw(3) == 0 { draw(ONE as u64) as i16 } else { 0 });
            }
            for threads in [1, 3, 2] {
                let mut out = d.nothing();
                d.worth_back(&by, &then, &mut d.work(threads), &mut out);
                for _ in 0..60_000 {
                    let (a, b) = (m.homes[draw(m.homes.len() as u64) as usize], m.tiles[draw(n as u64) as usize]);
                    // (one time in two near each other, where they bump)
                    let b = if draw(2) == 0 { b } else { *m.tiles.iter().min_by_key(|t| (crate::geom::chebyshev(m.tile(**t), m.tile(b)) + 3 * crate::geom::chebyshev(m.tile(**t), m.tile(a)), **t)).filter(|t| **t != a).unwrap_or(&b) };
                    if a == b {
                        continue;
                    }
                    let (wa, wb) = (draw(22) as usize, draw(22) as usize);
                    let (x, y) = (m.waits[wa], m.waits[wb]);
                    let mut best = f64::MIN;
                    for ga in 0..GOS {
                        let Some(wa2) = m.may(a, wa, ga) else { continue };
                        let mut v = if matches!(by, Mover::Real(_)) { 0.0 } else { f64::MAX };
                        // (the odds go by where our move leads with nobody in the way)
                        let (at, mi) = cell(m.solo[m.place[a as usize] as usize][ga].unwrap(), b);
                        for gb in 0..GOS {
                            let Some(wb2) = m.may(b, wb, gb) else { continue };
                            let (a2, b2) = m.after(a, b, ga, gb);
                            let w = then.cell(cell(a2, b2).0)[nr[wb2] * WAITS + nr[wa2]] as f64;
                            let class = [None, Some(0), Some(1), Some(2)][(y.held == 0 && y.step == 0) as usize + 2 * (y.held == 0 && y.dash == 0) as usize];
                            let p = class.map_or(1.0, |c| odds.of[at][c][flip_go(gb, m.mirrors[mi])] as f64 / 32768.0);
                            v = if matches!(by, Mover::Real(_)) { v + p * w } else { v.min(w) };
                        }
                        best = best.max(v);
                    }
                    let got = out.cell(cell(a, b).0)[wait_nr(&y) * WAITS + wait_nr(&x)] as f64;
                    assert!((got - best).abs() <= 6.0, "{:?} {x:?} {:?} {y:?}: {got} for {best}", m.tile(a), m.tile(b));
                }
                then = out;
            }
        }
    }
}
