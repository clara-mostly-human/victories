//! What the answers of longer games rest on.
//!
//! "One side gets no more than so much" is shown by turns of the other, tick after tick, and in all of
//! them the other stands on few tiles. With another shot of that side in the air the same turns still hold
//! it to the same, as long as the shot touches none of those tiles in their ticks. So a move's shots that
//! miss the tiles its own answer rests on come to no more than the move alone, and need not be played.
//! (`duo_why` and `why3` do this for games of two and three ticks on the GPU.)
//!
//! With the other shot in the air the side cannot fire again before its gun is ready, so only its moves
//! count here; where the other is so far ahead that one hit does not make up for it (`Deep::hit`), its
//! tiles do not.

use super::deep::Deep;
use super::*;
use crate::flight::{Shot, Tick};
use crate::store::SYMS;
use std::sync::Arc;

/// The most ticks of a solve.
pub(super) const LONG: usize = 8;
/// The key of a position where the game is over (`OVER` in `cells.metal`).
const OVER: u128 = 0x4F56_4552_4F56_4552_4F56_4552_4F56_4552;
/// Tiles by tick, from the one about to be played on: x and y by 8, a bit each. All: not known.
pub(super) type On = [u64; LONG];
type P = [i32; 2];
/// A move, where it leaves the one who fires, and the tiles each of its shots crosses.
pub(super) type Ways = HashMap<(u32, P, Far), Arc<Vec<Way>>>;
/// Where the other is, and how far from there it can be hit in each tick.
pub(super) type Far = (P, [i32; LONG]);
/// The tiles a shot crosses that the other can be on by then: by 8, and each with its tick in order (None: not known).
#[derive(Clone)]
pub(super) struct Way {
    pub(super) on: On,
    path: Option<Vec<u32>>,
    fires: bool,
}
impl Way {
    pub(super) fn known(&self) -> bool {
        self.path.is_some()
    }
    /// Is there a shot? Not when it is aimed at the tile its fighter ends the tick on (against some turns of the
    /// other only): that is the move alone, and the gun stays ready.
    pub(super) fn fires(&self) -> bool {
        self.fires
    }
    /// Those of its tiles that are in `on`.
    pub(super) fn touch<'a>(&'a self, on: &'a On) -> Option<impl Iterator<Item = u32> + 'a> {
        Some(self.path.as_ref()?.iter().copied().filter(|p| on[(p >> 16) as usize] >> ((p >> 8 & 7) << 3 | (p & 7)) & 1 != 0))
    }
}

#[inline]
fn bit(p: P) -> u64 {
    1 << ((p[1] & 7) << 3 | (p[0] & 7))
}
fn each(mut m: u64) -> impl Iterator<Item = P> {
    std::iter::from_fn(move || {
        (m != 0).then(|| {
            let k = m.trailing_zeros() as i32;
            m &= m - 1;
            [k & 7, k >> 3]
        })
    })
}
/// Tiles of the map seen from `at` in picture `pic`, and back.
fn seen_from(m: u64, at: P, pic: usize) -> u64 {
    if m == !0 { m } else { each(m).fold(0, |o, p| o | bit(SYMS[pic].v([p[0] - at[0], p[1] - at[1]]))) }
}
fn seen_at(m: u64, at: P, pic: usize) -> u64 {
    if m == !0 {
        return m;
    }
    let back = SYMS[pic].back();
    each(m).fold(0, |o, p| {
        let v = back.v(p);
        o | bit([v[0] + at[0], v[1] + at[1]])
    })
}

/// By key: the most either side gets (to itself), and the tiles that rests on, seen from the other fighter in the
/// picture of the key.
#[derive(Clone, Copy)]
struct Why {
    key: u128,
    most: [f64; 2],
    on: [[u64; LONG - 1]; 2],
}
pub(super) struct Whys(Vec<Why>);
impl Whys {
    pub(super) fn new(n: usize) -> Whys {
        Whys(vec![Why { key: 0, most: [f64::INFINITY; 2], on: [[!0; LONG - 1]; 2] }; n.next_power_of_two()])
    }
    fn get(&self, key: u128, z: usize) -> Option<(f64, &[u64; LONG - 1])> {
        let w = &self.0[key as usize & (self.0.len() - 1)];
        (w.key == key && w.most[z] < f64::INFINITY).then_some((w.most[z], &w.on[z]))
    }
    fn put(&mut self, key: u128, z: usize, most: f64, on: [u64; LONG - 1], d: usize) {
        let at = key as usize & (self.0.len() - 1);
        let w = &mut self.0[at];
        if w.key != key {
            (w.key, w.most[1 - z]) = (key, f64::INFINITY);
        } else if w.most[z] < f64::INFINITY {
            // (what is there and says more stays)
            let known = |on: &[u64]| !on[..d].contains(&!0);
            let many = |on: &[u64]| on[..d].iter().map(|m| m.count_ones()).sum::<u32>();
            let better = most < w.most[z] - 1e-9 || (most <= w.most[z] + 1e-9 && many(&on) < many(&w.on[z]));
            if known(&w.on[z]) && !(known(&on) && better) {
                return;
            }
        }
        (w.most[z], w.on[z]) = (most, on);
    }
}

/// Where a pair of turns leaves the two, and the picture the key of that position is of: in one word (0:
/// not known).
pub(super) fn spot(places: u32, pic: usize) -> u64 {
    1 << 63 | (pic as u64) << 32 | places as u64
}

/// The answer to a move against one line of the other: the most it comes to, where it leaves the one
/// who moves, and the other's tiles. `pushed`: a shot of that move flies from elsewhere than it is aimed from.
pub(super) struct Rest {
    pub(super) most: f64,
    pub(super) from: P,
    pub(super) on: On,
    pub(super) pushed: bool,
}

impl Mill<'_> {
    /// The picture of a position's key with `d` ticks to go.
    pub(super) fn picture(&self, w: u32, s: &State, x: usize, d: u32) -> usize {
        let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
        let sym = win.key_of(s, x, &win.look(s, d)).1;
        SYMS.iter().position(|t| *t == sym).unwrap()
    }

    /// Move `b` of side `z` against line `l` of the other. None: nothing is known of its answer.
    pub(super) fn rest(&self, q: &Deep, z: usize, l: usize, b: u32) -> Option<Rest> {
        let o = 1 - z;
        let c = q.cell(o, l, b as usize)?;
        let key = self.kids[c.0 as usize].key();
        let two;
        let known: Option<(f64, &[u64])> = if key == OVER {
            Some((0.0, &[0; LONG - 1]))
        } else if q.d == 3 {
            two = self.gpu.why_two(key);
            two.as_ref().map(|t| ([t.hi, -t.lo][z], &t.on[z][..]))
        } else {
            self.whys.get(key, z).map(|(v, on)| (v, &on[..]))
        };
        // (not known: it may rest on any)
        let (most, on) = known.filter(|k| k.0 <= 500.0).unwrap_or_else(|| {
            let k = &self.known[c.0 as usize];
            ([k.hi, -k.lo][z], &[!0; LONG - 1])
        });
        if most > 500.0 {
            return None;
        }
        if self.p.prove {
            let k = &self.known[c.0 as usize];
            let least = [k.lo, -k.hi][z];
            if least > most + 1e-5 {
                let s = self.after_body(q, o, l, b);
                eprintln!("WHY d {} side {z}: at most {most:.5} by its tiles, at least {least:.5} as is known ({k:?}); worked out {:.5}; key {key:032x}, by hand {:032x}; {:?}", q.d - 1, (self.h.whole)(q.e, &s, q.x, q.d - 1), {
                    let win = &self.worlds.iter().find(|p| p.w == Some(q.w)).unwrap().win;
                    win.key_of(&s, q.x, &win.look(&s, q.d - 1)).0
                }, s.fighters);
            }
        }
        // (a move has a place of its own for where it leaves the two; for a shot that is kept by its turns)
        let mine = Cell::new(0);
        let turns = (q.turn(o, l), q.info[z].codes[b as usize]);
        let at = match q.spots[o][l].get(b as usize) {
            Some(at) => at,
            None => {
                mine.set(q.shots[z].borrow().get(&turns).copied().unwrap_or(0));
                &mine
            }
        };
        if self.p.prove && at.get() != 0 && key != OVER {
            let s = self.after_body(q, o, l, b);
            let p = |z: usize| s.fighters[if z == 0 { q.x } else { 1 - q.x }].pos;
            let word = |p: P| (p[0] as u32 & 255) | (p[1] as u32 & 255) << 8;
            let win = &self.worlds.iter().find(|p| p.w == Some(q.w)).unwrap().win;
            let (k, sym) = win.key_of(&s, q.x, &win.look(&s, q.d - 1));
            let hand = spot(word(p(0)) | word(p(1)) << 16, SYMS.iter().position(|t| *t == sym).unwrap());
            if hand != at.get() || k != key {
                eprintln!("SPOT d {} x {} side {z}: {:x} by hand {hand:x}, key {key:032x} by hand {k:032x}", q.d - 1, q.x, at.get());
            }
        }
        if at.get() == 0 {
            let s = self.after_body(q, o, l, b);
            let p = |z: usize| s.fighters[if z == 0 { q.x } else { 1 - q.x }].pos;
            let word = |p: P| (p[0] as u32 & 255) | (p[1] as u32 & 255) << 8;
            at.set(spot(word(p(0)) | word(p(1)) << 16, self.picture(q.w, &s, q.x, q.d - 1)));
            if std::ptr::eq(at, &mine) {
                q.shots[z].borrow_mut().insert(turns, at.get());
            }
        }
        let (w, pic) = (at.get(), (at.get() >> 32 & 7) as usize);
        let place = |z: usize| [(w >> (16 * z) & 255) as i32, (w >> (16 * z + 8) & 255) as i32];
        let (from, it) = (place(z), place(o));
        let turn = q.turn(o, l);
        let mut all = [0; LONG];
        all[0] = if turn >> 4 & 15 >= 2 { 0 } else { bit(it) };
        for (to, m) in all[1..q.d as usize].iter_mut().zip(on) {
            *to = seen_at(*m, it, pic);
        }
        let a = turn >> 8;
        let pushed = a & 7 >= 2 && matches!(q.e.rules.attacks.get((a >> 3 & 3) as usize).map(|a| &a.kind), Some(AttackKind::Burst { .. }));
        Some(Rest { most: most + if z == 0 { c.1 as f64 } else { -c.1 as f64 }, from, on: all, pushed })
    }

    /// The tiles each shot of move `b` crosses when that leaves it at `from`.
    pub(super) fn ways(&self, q: &Deep, z: usize, b: u32, from: P) -> Arc<Vec<Way>> {
        let info = &q.info[z];
        let key = (b, from, q.far[z]);
        if let Some(w) = info.ways.borrow().get(&key) {
            return w.clone();
        }
        let (first, many) = info.shots[b as usize];
        let all: Vec<Way> = info.codes[first as usize..(first + many) as usize].iter().map(|c| self.way(q, *c >> 8, from, &q.far[z])).collect();
        let all = Arc::new(all);
        info.ways.borrow_mut().insert(key, all.clone());
        all
    }
    fn way(&self, q: &Deep, a: u32, from: P, (it, far): &Far) -> Way {
        let mut on = [0; LONG];
        let mut path = Vec::new();
        let dir = [(a >> 6 & 255) as i32 - 64 - from[0], (a >> 14 & 255) as i32 - 64 - from[1]];
        if dir == [0, 0] {
            // (it is no shot: the move alone)
            return Way { on, path: Some(path), fires: false };
        }
        let ticks = q.d as usize;
        match q.e.rules.attacks.get((a >> 3 & 7) as usize).map(|a| &a.kind) {
            Some(AttackKind::Projectile { range: None, speed, bounces, .. }) => {
                let Some(rays) = far_rays(*speed) else { return Way { on: [!0; LONG], path: None, fires: true } };
                let mut s = Shot::fired(from, dir, *bounces);
                for t in 0..ticks {
                    match s.tick(rays, &q.e.map, |p| {
                        // (the other gets no farther in that time)
                        if (p[0] - it[0]).abs().max((p[1] - it[1]).abs()) > far[t] {
                            return;
                        }
                        on[t] |= bit(p);
                        path.push((t as u32) << 16 | (p[1] as u32 & 255) << 8 | (p[0] as u32 & 255));
                    }) {
                        Tick::Flies => {}
                        Tick::Ends => break,
                        Tick::Unknown => {
                            on[t..].fill(!0);
                            return Way { on, path: None, fires: true };
                        }
                    }
                }
                Way { on, path: Some(path), fires: true }
            }
            _ => Way { on: [!0; LONG], path: None, fires: true },
        }
    }

    /// Side `z` gets no more than `most` in `q` against that mix of the other's: what that rests on is written down.
    pub(super) fn keep_why(&mut self, q: &Deep, z: usize, mix: &[(usize, f64)], most: f64, sure: f64) {
        let mut all = [0; LONG];
        let need = most - q.hit[z].unwrap_or(f64::INFINITY);
        for b in 0..q.info[z].bodies() {
            let cap = self.most_of(q, z, mix, b as usize);
            if cap <= need {
                continue;
            }
            // (what is left up to `most` covers a hit against some of the lines: first those whose tiles are not
            // known, or known for more than they come to)
            let mut left = most + sure - cap;
            let mut some: Vec<_> = mix.iter().map(|(l, w)| (*l, *w, self.rest(q, z, *l, b))).collect();
            some.sort_by_key(|r| r.2.as_ref().is_some_and(|r| !r.on[..q.d as usize].contains(&!0)));
            for (l, w, r) in some {
                let hit = w * q.hit[z].unwrap_or(f64::INFINITY);
                if hit <= left {
                    left -= hit;
                    continue;
                }
                let Some(r) = r else {
                    self.n.whys[1] += 1;
                    return;
                };
                left -= w * (r.most - self.cap_of(q, z, l, b)).max(0.0);
                if left < 0.0 {
                    self.n.whys[2] += 1;
                    return;
                }
                all.iter_mut().zip(r.on).for_each(|(a, r)| *a |= r);
            }
        }
        self.n.whys[0] += 1;
        self.tiles_of(q.key(self), z, q.w, &q.st, q.x, q.d, most, &all);
        if self.p.holds {
            let stand = self.stand(&(q.e, q.w, q.x, q.st), q.d);
            self.hold_put(&stand, z, most, &all);
        }
    }
    /// The same with the tiles as they are on the map.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tiles_of(&mut self, key: u128, z: usize, w: u32, s: &State, x: usize, d: u32, most: f64, all: &[u64]) {
        let pic = self.picture(w, s, x, d);
        let it = s.fighters[if z == 0 { 1 - x } else { x }].pos;
        let mut on = [!0; LONG - 1];
        on.iter_mut().zip(&all[..d as usize]).for_each(|(o, m)| *o = seen_from(*m, it, pic));
        self.whys.put(key, z, most, on, d as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_seen_from_a_fighter_and_back() {
        for pic in 0..8 {
            for (m, at) in [(1u64 << 9 | 1 << 63 | 1, [3, 17]), (0x8100_0000_0000_0081, [30, 2]), (0, [0, 0]), (!0, [5, 5])] {
                assert_eq!(seen_at(seen_from(m, at, pic), at, pic), m);
            }
            let at = [20, 11];
            assert_eq!(seen_from(bit([21, 9]), at, pic), bit(SYMS[pic].v([1, -2])));
        }
    }
}
