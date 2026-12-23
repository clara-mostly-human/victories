//! Routes: the movement map worked back from the winning setups. For every position of the map, how much of a setup a
//! fighter gets into when both play for it with their feet, it to get there and the other to stay out, however many
//! ticks that takes.
//!
//! Weapon waits, the power-up, the zone and the pads are not part of a position (`movemap`), so a table is for one
//! picture of them (`Arms`) that stays as it is.

use crate::geom::chebyshev;
use crate::movemap::{MoveMap, GOS};
use crate::reach::play;
use crate::setuppack::{query, Pack};

/// What the two have besides their feet: waits of gun, push and frost, and the ticks their power-up lasts, ours first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Arms {
    pub waits: [[u8; 3]; 2],
    pub power: [i32; 2],
}

/// hp by position: our tile and theirs by their place in `MoveMap::tiles`, our waits and theirs by theirs in `waits`.
pub struct Table {
    tiles: usize,
    waits: usize,
    hp: Vec<f32>,
}

/// What a tick more on the way leaves of a setup's worth: of two ways to the same setup the shorter is better.
pub const FADE: f32 = 0.98;

impl Table {
    #[inline]
    fn at(&self, a: usize, b: usize, wa: usize, wb: usize) -> usize {
        ((a * self.waits + wa) * self.waits + wb) * self.tiles + b
    }

    /// Us on tile `a` with wait `wa`, them on `b` with `wb`.
    pub fn get(&self, m: &MoveMap, a: u16, b: u16, wa: usize, wb: usize) -> f32 {
        self.hp[self.at(m.place(a), m.place(b), wa, wb)]
    }

    /// Our home tiles, worked out by `f` (their tile, our wait, their wait), and with them their mirror images.
    fn fill(m: &MoveMap, f: impl Fn(u16, u16, &mut [f32]) + Sync) -> Table {
        let (n, w) = (m.tiles.len(), m.n_waits());
        let mut t = Table { tiles: n, waits: w, hp: vec![0.0; n * n * w * w] };
        let homes = crate::movemap::parallel(m.homes.len(), |hi| {
            let a = m.homes[hi];
            // (by their tile, our wait and theirs)
            let mut out = vec![0.0; n * w * w];
            for b in m.tiles.iter().filter(|b| **b != a) {
                f(a, *b, &mut out[m.place(*b) * w * w..][..w * w]);
            }
            out
        });
        let of: Vec<usize> = m.tiles.iter().map(|a| m.homes.binary_search(&m.home_of(*a).0).unwrap()).collect();
        let parts: Vec<std::sync::Mutex<&mut [f32]>> = t.hp.chunks_mut(n * w * w).map(std::sync::Mutex::new).collect();
        crate::movemap::parallel(n, |i| {
            let (mut to, from, mirror) = (parts[i].lock().unwrap(), &homes[of[i]], m.home_of(m.tiles[i]).1);
            for (j, b) in m.tiles.iter().enumerate() {
                let k = m.place(m.image(*b, mirror)) * w * w;
                for x in 0..w * w {
                    to[x * n + j] = from[k + x];
                }
            }
        });
        drop(parts);
        t
    }

    /// The hp of the setup that is on for us in every position.
    pub fn on(m: &MoveMap, pack: &Pack, arms: &Arms) -> Table {
        let w = m.n_waits();
        let with = |i: usize, x: usize| {
            let (f, g) = (m.waits[x], arms.waits[i]);
            ([f.held as u8, f.step as u8, f.dash as u8, g[0], g[1], g[2]], arms.power[i])
        };
        let asks: Vec<u64> = (0..w * w).map(|x| query(&with(0, x / w), &with(1, x % w))).collect();
        Table::fill(m, |a, b, out| {
            for (hp, ask) in out.iter_mut().zip(&asks) {
                *hp = pack.best(a as usize, b as usize, *ask).map_or(0.0, |on| pack.win(on).net);
            }
        })
    }

    /// A tick back: the setup that is on, or what both moving at once make of `then`.
    pub fn back(&self, m: &MoveMap, on: &Table) -> Table {
        let (w, near) = (self.waits, 2 * m.dash());
        Table::fill(m, |a, b, out| {
            let close = chebyshev(m.tile(a), m.tile(b)) <= near;
            let mut to = [[(0, 0); GOS]; GOS];
            for (ga, row) in to.iter_mut().enumerate() {
                for (gb, to) in row.iter_mut().enumerate() {
                    let (a2, b2) = if close { m.after(a, b, ga, gb) } else { (m.alone(a, ga), m.alone(b, gb)) };
                    *to = (m.place(a2), m.place(b2));
                }
            }
            let goes = |t: u16| -> Vec<Vec<(usize, usize)>> { (0..w).map(|x| (0..GOS).filter_map(|g| Some((g, m.may(t, x, g)?))).collect()).collect() };
            let (ours, theirs) = (goes(a), goes(b));
            for (x, out) in out.iter_mut().enumerate() {
                let (rows, cols) = (&ours[x / w], &theirs[x % w]);
                let mut cell = [[0.0f32; GOS]; GOS];
                let (mut least, mut most) = (f32::MAX, 0.0f32);
                for (r, (ga, wa)) in rows.iter().enumerate() {
                    for (c, (gb, wb)) in cols.iter().enumerate() {
                        let (a2, b2) = to[*ga][*gb];
                        let hp = self.hp[self.at(a2, b2, *wa, *wb)];
                        cell[r][c] = hp;
                        (least, most) = (least.min(hp), most.max(hp));
                    }
                }
                let v = if least == most { least } else { value(&cell, rows.len(), cols.len()) };
                *out = (FADE * v).max(on.hp[on.at(m.place(a), m.place(b), x / w, x % w)]);
            }
        })
    }

    /// How far the two are apart at most, how many positions, mirror images counted, are worth more than each of `than`, and the mean.
    pub fn compare(&self, other: &Table, than: &[f32]) -> (f32, Vec<f64>, f64) {
        let far = self.hp.iter().zip(&other.hp).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        let all = (self.tiles * (self.tiles - 1) * self.waits * self.waits) as f64;
        (far, than.iter().map(|t| self.hp.iter().filter(|h| *h > t).count() as f64 / all).collect(), self.hp.iter().map(|h| *h as f64).sum::<f64>() / all)
    }
}

/// What a turn is worth to the rows when both play for it.
fn value(cell: &[[f32; GOS]; GOS], rows: usize, cols: usize) -> f32 {
    let (p, q) = play(rows, cols, &|r, c| cell[r][c], ROUNDS);
    (0..rows).filter(|r| p[*r] > 0.0).map(|r| p[r] * (0..cols).map(|c| q[c] * cell[r][c]).sum::<f32>()).sum()
}

const ROUNDS: usize = 60;

// ---------------------------------------------------------------- live, with the real waits

/// How a fighter that thinks of something else moves, by where the other stands: counted from games.
pub type Habit = [f32; GOS];

/// The places (tile and waits) one fighter can be in after so many ticks.
struct Places {
    list: Vec<(u16, u8)>,
    /// by tile and wait, its place in the list
    at: Vec<u16>,
}

impl Places {
    fn find(&self, m: &MoveMap, t: u16, w: usize) -> usize {
        self.at[m.place(t) * m.n_waits() + w] as usize
    }
}

/// The feet of one fighter `ticks` ahead. `held`: the ticks it can do nothing in.
fn ahead(m: &MoveMap, tile: u16, wait: usize, held: usize, ticks: usize) -> Vec<Places> {
    let empty = || Places { list: Vec::new(), at: vec![u16::MAX; m.tiles.len() * m.n_waits()] };
    let add = |p: &mut Places, t: u16, w: usize| {
        let k = m.place(t) * m.n_waits() + w;
        if p.at[k] == u16::MAX {
            p.at[k] = p.list.len() as u16;
            p.list.push((t, w as u8));
        }
    };
    let mut out = vec![empty()];
    add(&mut out[0], tile, wait);
    for t in 0..ticks {
        let mut next = empty();
        for &(tile, w) in &out[t].list {
            for go in 0..if t < held { 1 } else { GOS } {
                if let Some(w2) = m.may(tile, w as usize, go) {
                    m.stops(tile, go).for_each(|to| add(&mut next, to, w2));
                }
            }
        }
        out.push(next);
    }
    out
}

/// Sizes and times, to see what a look costs.
pub fn probe(m: &MoveMap, pack: &Pack, e: &crate::Engine, s: &crate::State, ticks: usize) -> Vec<(usize, usize, usize, usize)> {
    use crate::setupbook::{waits, weapons};
    let w = weapons(e);
    let side = [0, 1].map(|i| waits(s, i, &w));
    let start = [0, 1].map(|i| {
        let f = &side[i].0;
        m.waits.iter().position(|x| x.step == (f[1] as i32).min(1) && x.dash == f[2] as i32).unwrap_or(0)
    });
    let p = [0, 1].map(|i| ahead(m, m.tile_at(s.fighters[i].pos), start[i], (side[i].0[0] as usize).saturating_sub(m.waits[start[i]].held as usize), ticks));
    (0..=ticks)
        .map(|t| {
            let (a, b) = (&p[0][t], &p[1][t]);
            let mut n = [0; 2];
            for (ta, wa) in &a.list {
                for (tb, wb) in b.list.iter().filter(|x| x.0 != *ta) {
                    let with = |i: usize, x: u8| {
                        let (f, g) = (m.waits[x as usize], side[i].0);
                        let left = |k: usize| g[k].saturating_sub(t as u8);
                        ([f.held as u8, f.step as u8, f.dash as u8, left(3), left(4), left(5)], (side[i].1 - t as i32).max(0))
                    };
                    let q = [with(0, *wa), with(1, *wb)];
                    n[0] += pack.best(*ta as usize, *tb as usize, query(&q[0], &q[1])).is_some() as usize;
                    n[1] += pack.best(*tb as usize, *ta as usize, query(&q[1], &q[0])).is_some() as usize;
                }
            }
            (a.list.len(), b.list.len(), n[0], n[1])
        })
        .collect()
}
