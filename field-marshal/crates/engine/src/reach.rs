//! Ways into setups, and out of the other's: both fighters' feet played forward over the movement map from the position
//! on the board, and back again from every winning setup found there.
//!
//! Forward: the tiles and waits each fighter can have after 1, 2, ... `ticks` ticks. Every pair of them is looked up in
//! the setups (`setupbook`), with what the weapons and power-ups will still wait for by then. Back: a pair is worth the
//! hp of the setup that is on in it, or what the next tick is worth when both move at once and play for it, the one to
//! get in and the other to stay out. So a way in that they can always leave is worth little, and one that they cannot
//! leave is worth the setup in full. Only feet: no shot is fired on the way.

use crate::geom::{chebyshev, P};
use crate::movemap::{wait_of, MoveMap, GOS};
use crate::setupbook::{waits, Book, Entry, Waits};
use crate::state::State;
use crate::Engine;

/// What one of our moves does for a setup, ours or theirs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    /// hp of the setups it leads to, against the best the other side can do about it
    pub hp: f32,
    /// ticks until such a setup is on, 0: now
    pub ticks: f32,
    /// of the moves the other has, how many leave less than half of `most`
    pub escapes: u32,
    pub replies: u32,
    /// the most a reply leaves
    pub most: f32,
    /// what the replies leave on average, all of them as likely
    pub mean: f32,
}

/// By our move (`movemap::GOS`), None for one we don't have.
#[derive(Clone, Debug, PartialEq)]
pub struct Ways {
    /// setups of ours that it leads to
    pub ours: [Option<Way>; GOS],
    /// setups of theirs on us that it leaves them
    pub theirs: [Option<Way>; GOS],
    /// the same hp by our move and their reply, ours first
    pub cells: [[[f32; GOS]; GOS]; 2],
}

/// What a fighter can stand on and wait for after so many ticks.
struct Places {
    list: Vec<(u16, u8)>,
    /// by tile and wait, its place in the list
    at: Vec<u16>,
}

const NONE: u16 = u16::MAX;

impl Places {
    fn new(m: &MoveMap) -> Places {
        Places { list: Vec::new(), at: vec![NONE; m.tiles.len() * m.n_waits()] }
    }
    fn add(&mut self, m: &MoveMap, t: u16, w: usize) {
        let k = m.place(t) * m.n_waits() + w;
        if self.at[k] == NONE {
            self.at[k] = self.list.len() as u16;
            self.list.push((t, w as u8));
        }
    }
    fn find(&self, m: &MoveMap, t: u16, w: usize) -> usize {
        self.at[m.place(t) * m.n_waits() + w] as usize
    }
}

/// hp and ticks of every pair of places, ours in rows.
#[derive(Clone, Copy, Default)]
struct Worth {
    hp: f32,
    ticks: f32,
}

/// Where fighter `x`'s moves lead, looked `ticks` ticks ahead. None where a fighter's feet are not on the map (slowed
/// or stunned), or nobody can move.
pub fn ways(m: &MoveMap, book: &Book, e: &Engine, s: &State, x: usize, ticks: usize) -> Option<Ways> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return None;
    }
    let sides = [x, 1 - x];
    let start: Vec<usize> = sides.iter().filter_map(|i| m.waits.iter().position(|w| *w == wait_of(s, *i))).collect();
    let [w0, w1] = start[..] else { return None };
    let pos = sides.map(|i| s.fighters[i].pos);
    let mut places: Vec<[Places; 2]> = Vec::with_capacity(ticks + 1);
    let mut first = [Places::new(m), Places::new(m)];
    first[0].add(m, m.tile_at(pos[0]), w0);
    first[1].add(m, m.tile_at(pos[1]), w1);
    places.push(first);
    for t in 0..ticks {
        let mut next = [Places::new(m), Places::new(m)];
        for f in 0..2 {
            for &(tile, w) in &places[t][f].list {
                for go in 0..GOS {
                    let Some(w2) = m.may(tile, w as usize, go) else { continue };
                    m.stops(tile, go).for_each(|to| next[f].add(m, to, w2));
                }
            }
        }
        places.push(next);
    }
    let now = sides.map(|i| waits(s, i, book.weapons()));
    // the setups that are on by tick `t`, by both tiles: only feet are left to check
    let after = |f: usize, t: usize| -> (Waits, i32) {
        let (mut w, power) = now[f];
        w[3..].iter_mut().for_each(|w| *w = w.saturating_sub(t as u8));
        (w, (power - t as i32).max(0))
    };
    let far = 2 * e.rules.dash_distance;
    let mut later: [Vec<Worth>; 2] = [Vec::new(), Vec::new()];
    let mut out = None;
    for t in (0..=ticks).rev() {
        let [a, b] = &places[t];
        let (na, nb) = (a.list.len(), b.list.len());
        let armed = [after(0, t), after(1, t)];
        let mut here = [vec![Worth::default(); na * nb], vec![Worth::default(); na * nb]];
        // setups on in each pair, looked up a pair of tiles at a time
        let mut order: Vec<usize> = (0..nb).collect();
        order.sort_by_key(|j| b.list[*j].0);
        let mut rows: Vec<usize> = (0..na).collect();
        rows.sort_by_key(|i| a.list[*i].0);
        for ours in rows.chunk_by(|i, k| a.list[*i].0 == a.list[*k].0) {
            let ta = a.list[ours[0]].0;
            for theirs in order.chunk_by(|j, k| b.list[*j].0 == b.list[*k].0) {
                let tb = b.list[theirs[0]].0;
                if ta == tb {
                    continue;
                }
                for side in 0..2 {
                    let (at, to): (P, P) = if side == 0 { (m.tile(ta), m.tile(tb)) } else { (m.tile(tb), m.tile(ta)) };
                    let (me, them) = (&armed[side], &armed[1 - side]);
                    let ready: Vec<&Entry> = book.all(at, to).filter(|n| n.armed(me, them)).collect();
                    if ready.is_empty() {
                        continue;
                    }
                    for &i in ours {
                        for &j in theirs {
                            let feet = [a.list[i].1, b.list[j].1].map(|w| m.waits[w as usize]).map(|w| [w.held as u8, w.step as u8, w.dash as u8]);
                            let (me, them) = (&feet[side], &feet[1 - side]);
                            let hp = ready.iter().filter(|n| n.feet(me, them)).map(|n| n.net).fold(0.0, f32::max);
                            here[side][i * nb + j].hp = hp;
                        }
                    }
                }
            }
        }
        if t < ticks {
            let [a2, b2] = &places[t + 1];
            let wide = b2.list.len();
            for i in 0..na {
                let (ta, wa) = a.list[i];
                let mine: Vec<(usize, usize)> = (0..GOS).filter_map(|g| m.may(ta, wa as usize, g).map(|w| (g, w))).collect();
                for j in 0..nb {
                    let (tb, wb) = b.list[j];
                    if ta == tb {
                        continue;
                    }
                    let near = chebyshev(m.tile(ta), m.tile(tb)) <= far;
                    let (mut cells, mut n) = ([[0u32; GOS]; GOS], 0);
                    let mut some = [false; 2];
                    for (r, &(ga, wa2)) in mine.iter().enumerate() {
                        n = 0;
                        for gb in 0..GOS {
                            let Some(wb2) = m.may(tb, wb as usize, gb) else { continue };
                            let (a3, b3) = if near { m.after(ta, tb, ga, gb) } else { (m.alone(ta, ga), m.alone(tb, gb)) };
                            let k = a2.find(m, a3, wa2) * wide + b2.find(m, b3, wb2);
                            cells[r][n] = k as u32;
                            some[0] |= later[0][k].hp > 0.0;
                            some[1] |= later[1][k].hp > 0.0;
                            n += 1;
                        }
                    }
                    for side in 0..2 {
                        let table = Table { rows: mine.len(), cols: n, cell: std::array::from_fn(|r| std::array::from_fn(|c| if some[side] && r < mine.len() && c < n { later[side][cells[r][c] as usize] } else { Worth::default() })) };
                        if t == 0 {
                            out.get_or_insert_with(|| Ways { ours: [None; GOS], theirs: [None; GOS], cells: [[[0.0; GOS]; GOS]; 2] });
                            let out = out.as_mut().unwrap();
                            let answers = (0..GOS).filter(|g| m.may(tb, wb as usize, *g).is_some());
                            for (c, gb) in answers.enumerate() {
                                mine.iter().enumerate().for_each(|(r, (ga, _))| out.cells[side][*ga][gb] = table.cell[r][c].hp);
                            }
                            let to = if side == 0 { &mut out.ours } else { &mut out.theirs };
                            table.by_row(side == 0, &mine, to);
                        } else if some[side] {
                            let on = here[side][i * nb + j].hp;
                            let v = table.value(side == 0);
                            if v.hp > on {
                                here[side][i * nb + j] = Worth { hp: v.hp, ticks: v.ticks + 1.0 };
                            }
                        }
                    }
                }
            }
        }
        later = here;
    }
    out
}

/// One tick from a pair of places: our moves in rows, theirs in columns.
struct Table {
    rows: usize,
    cols: usize,
    cell: [[Worth; GOS]; GOS],
}

impl Table {
    /// How both play for it: the shares of the rows and of the columns. `up`: the rows want the hp, else the columns.
    fn play(&self, up: bool) -> ([f32; GOS], [f32; GOS]) {
        let hp = |r: usize, c: usize| if up { self.cell[r][c].hp } else { -self.cell[r][c].hp };
        play(self.rows, self.cols, &hp, ROUNDS)
    }

    /// What it is worth when both play for it, and in how many ticks, by hp.
    fn value(&self, up: bool) -> Worth {
        let (p, q) = self.play(up);
        let mut v = Worth::default();
        for r in 0..self.rows {
            for c in 0..self.cols {
                let hp = p[r] * q[c] * self.cell[r][c].hp;
                v.hp += hp;
                v.ticks += hp * self.cell[r][c].ticks;
            }
        }
        v.ticks /= v.hp.max(1e-6);
        v
    }

    /// Each of our moves on its own against how they play.
    fn by_row(&self, up: bool, mine: &[(usize, usize)], out: &mut [Option<Way>; GOS]) {
        let (_, q) = self.play(up);
        for (r, (go, _)) in mine.iter().enumerate() {
            let row = &self.cell[r][..self.cols];
            let most = row.iter().map(|c| c.hp).fold(0.0, f32::max);
            let hp: f32 = row.iter().zip(&q).map(|(c, q)| c.hp * q).sum();
            // (of a way in that they can always leave: until the best of it)
            let ticks = if hp > 0.01 { row.iter().zip(&q).map(|(c, q)| c.hp * q * (c.ticks + 1.0)).sum::<f32>() / hp } else { row.iter().find(|c| c.hp == most && most > 0.0).map_or(0.0, |c| c.ticks + 1.0) };
            let less = row.iter().filter(|c| c.hp < 0.5 * most).count() as u32;
            out[*go] = Some(Way { hp, ticks, escapes: less, replies: self.cols as u32, most, mean: row.iter().map(|c| c.hp).sum::<f32>() / self.cols as f32 });
        }
    }
}

const ROUNDS: usize = 60;

/// How both play one turn in which each moves without knowing the other's move: the shares of the rows, who want `worth`
/// (row, column), and of the columns, who want it low.
pub fn play(rows: usize, cols: usize, worth: &dyn Fn(usize, usize) -> f32, rounds: usize) -> ([f32; GOS], [f32; GOS]) {
    // a move of each that neither wants to leave, if there is one
    let worst = |r: usize| (0..cols).map(|c| worth(r, c)).fold(f32::MAX, f32::min);
    let best = |c: usize| (0..rows).map(|r| worth(r, c)).fold(f32::MIN, f32::max);
    let r = (0..rows).max_by(|a, b| worst(*a).total_cmp(&worst(*b))).unwrap();
    let c = (0..cols).min_by(|a, b| best(*a).total_cmp(&best(*b))).unwrap();
    let (mut p, mut q) = ([0.0; GOS], [0.0; GOS]);
    if worst(r) >= best(c) {
        (p[r], q[c]) = (1.0, 1.0);
        return (p, q);
    }
    // else regret matching, later rounds counting more
    let (mut a, mut b) = ([0.0f32; GOS], [0.0f32; GOS]);
    let share = |r: &[f32; GOS], n: usize| -> [f32; GOS] {
        let all: f32 = r[..n].iter().sum();
        std::array::from_fn(|k| if k >= n { 0.0 } else if all > 0.0 { r[k] / all } else { 1.0 / n as f32 })
    };
    for round in 1..=rounds {
        let (x, y) = (share(&a, rows), share(&b, cols));
        let mine: [f32; GOS] = std::array::from_fn(|r| if r < rows { (0..cols).map(|c| worth(r, c) * y[c]).sum() } else { 0.0 });
        let cost: [f32; GOS] = std::array::from_fn(|c| if c < cols { (0..rows).map(|r| worth(r, c) * x[r]).sum() } else { 0.0 });
        let value: f32 = (0..rows).map(|r| mine[r] * x[r]).sum();
        (0..rows).for_each(|r| a[r] = (a[r] + mine[r] - value).max(0.0));
        (0..cols).for_each(|c| b[c] = (b[c] + value - cost[c]).max(0.0));
        (0..rows).for_each(|r| p[r] += x[r] * round as f32);
        (0..cols).for_each(|c| q[c] += y[c] * round as f32);
    }
    (share(&p, rows), share(&q, cols))
}
