//! What a ready gun or push of the other's takes from us in the turn it is used, by the places and waits of both and by our move: with the move and
//! the aim that hit most by how we usually move there, and with those that hit just this move. So the ticks ahead choose their moves knowing it.

use super::OnePass;
use crate::crossing::{calm, kind};
use crate::geom::{chebyshev, P};
use crate::movemap::{parallel, wait_of, GOS};
use crate::setupbook::weapons;
use crate::state::State;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// How far a shot flies in its first tick and a push reaches, in tiles.
const REACH: i32 = 2;
/// How far apart two can be and one still hits the other in the same turn: both dash, then the shot.
const FAR: i32 = 6 + REACH;
/// The tiles within `REACH` of one, by their offset.
const AROUND: usize = 25;
/// What being held after a push into a wall costs beside the hp (what a setup of theirs brings, `Paid`).
const SLAM: f32 = 2.0;
const NONE: u32 = u32::MAX;

/// Gun and push by our move: hp the usual way, hp the best way.
type Cell = [[[u8; 2]; GOS]; 2];

pub struct Struck {
    /// by our tile and theirs: where the 16 cells of the pair begin, by what we may do and what they may (`Feet::can`)
    at: Vec<u32>,
    cells: Vec<Cell>,
    /// by cell: what gun and push take on average as we usually move
    mean: Vec<[f32; 2]>,
    n: usize,
}

fn around(from: P, to: P) -> Option<usize> {
    (chebyshev(from, to) <= REACH).then(|| ((to[0] - from[0] + REACH) * (2 * REACH + 1) + to[1] - from[1] + REACH) as usize)
}

impl Struck {
    pub fn of(e: &Engine, o: &OnePass) -> Struck {
        let c = o.c;
        let n = c.m.tiles.len();
        let tile = |k: usize| c.m.tile(c.m.tiles[k]);
        let kinds = weapons(e);
        // by their tile: for a shot at each of the tiles around it the ones it hits somebody on in its first tick, a bit each; what a push takes there
        let near: Vec<([u32; AROUND], [f32; AROUND])> = parallel(n, |b| {
            let from = tile(b);
            let close: Vec<(usize, P)> = (0..n).filter_map(|a| Some((around(from, tile(a))?, tile(a)))).filter(|x| x.1 != from).collect();
            let hit = |at: P, attack: usize, target: TargetIn| {
                let mut s: State = calm(e);
                (s.fighters[0].pos, s.fighters[1].pos) = (at, from);
                let mut n = s;
                e.step(&mut n, &[RawTurn::IDLE, RawTurn { attack: AttackIn::Named { attack: attack as u8, target }, ..RawTurn::IDLE }]);
                let hp = (s.fighters[0].hp - n.fighters[0].hp) as f32;
                hp + if attack == kinds[1] && wait_of(&n, 0).held > 0 { SLAM } else { 0.0 }
            };
            let (mut shots, mut push) = ([0; AROUND], [0.0; AROUND]);
            for (k, at) in &close {
                push[*k] = hit(*at, kinds[1], TargetIn::Missing);
                close.iter().filter(|x| hit(x.1, kinds[0], TargetIn::Tile(*at)) > 0.0).for_each(|x| shots[*k] |= 1 << x.0);
            }
            (shots, push)
        });
        let gun = e.rules.attacks[kinds[0]].damage as f32;
        let rows = parallel(n, |a| {
            let mut out: Vec<(usize, [Cell; 16], [[f32; 2]; 16])> = Vec::new();
            for b in (0..n).filter(|b| chebyshev(tile(a), tile(*b)) <= FAR) {
                let mut cells = [[[[0u8; 2]; GOS]; 2]; 16];
                let mut mean = [[0.0f32; 2]; 16];
                for (k, (cell, mean)) in cells.iter_mut().zip(&mut mean).enumerate() {
                    let (us, them) = (k / 4, k % 4);
                    // (the odds of a move are by the tile of who moves, and by whether the other's dash is ready)
                    let ours: Vec<(usize, f32, P)> = (0..GOS).map(|g| (g, o.odds[them >> 1].of(b, us, g)[a], tile(c.to[g][a] as usize))).filter(|x| x.1 > 0.0).collect();
                    let theirs = (0..GOS).filter(|h| *h == 0 || o.odds[us >> 1].of(a, them, *h)[b] > 0.0).map(|h| c.to[h][b] as usize);
                    let mut most = [0.0f32; 2];
                    for b2 in theirs {
                        // (nothing hits a fighter in the turn it dashes)
                        let at: Vec<(usize, f32, usize)> = ours.iter().filter(|x| kind(x.0) < 2).filter_map(|x| Some((x.0, x.1, around(tile(b2), x.2)?))).collect();
                        let mut usual = |k: usize, hp: &dyn Fn(usize) -> f32| {
                            let brings: f32 = at.iter().map(|x| x.1 * hp(x.2)).sum();
                            at.iter().for_each(|x| cell[k][x.0][1] = cell[k][x.0][1].max(hp(x.2) as u8));
                            if brings > most[k] {
                                (most[k], mean[k]) = (brings, brings);
                                cell[k].iter_mut().for_each(|x| x[0] = 0);
                                at.iter().for_each(|x| cell[k][x.0][0] = hp(x.2) as u8);
                            }
                        };
                        for (_, _, aim) in &at {
                            usual(0, &|k| if near[b2].0[*aim] >> k & 1 != 0 { gun } else { 0.0 });
                        }
                        usual(1, &|k| near[b2].1[k]);
                    }
                }
                if cells.iter().flatten().flatten().any(|x| x[1] > 0) {
                    out.push((b, cells, mean));
                }
            }
            out
        });
        let (mut at, mut cells, mut mean) = (vec![NONE; n * n], Vec::new(), Vec::new());
        for (a, row) in rows.into_iter().enumerate() {
            for (b, c, m) in row {
                at[a * n + b] = cells.len() as u32;
                cells.extend(c);
                mean.extend(m);
            }
        }
        Struck { at, cells, mean, n }
    }

    /// Our tile and what we may do, theirs: by weapon and move, and the average; none: nothing there can hit.
    #[inline]
    pub fn of_places(&self, (a, us): (usize, usize), (b, them): (usize, usize)) -> Option<(&Cell, &[f32; 2])> {
        let k = self.at[a * self.n + b];
        (k != NONE).then(|| { let k = k as usize + us * 4 + them; (&self.cells[k], &self.mean[k]) })
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }
}
