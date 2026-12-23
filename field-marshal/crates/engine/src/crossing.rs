//! The movement map crossed with all the winning setups at once, many ticks deep.
//!
//! Every setup is a target laid on the map. Going back tick by tick, a position is worth the setup that is on in it, or
//! what its best move makes of the tick after: over the other's moves by how likely each is (`habits`). So each position
//! of the map holds what of a setup the one who looks for it (the seeker) gets from there. The dash is a part of a position; gun, push,
//! frost and the power-up are not, they only run down: at each tick to come those setups are laid on that are hot by then
//! (`Pack::hot`), counted from what is ready on the board now and as long as nobody uses a weapon on the way.

use crate::geom::chebyshev;
use crate::habits::Odds;
use crate::movemap::{parallel, wait_of, MoveMap, GOS};
use crate::setupbook::{waits, weapons, Waits};
use crate::setuppack::{Hot, Pack};
use crate::state::State;
use crate::Engine;

/// What a tick more on the way leaves of a setup's worth.
pub const FADE: f32 = 0.98;
/// In place of a move: a setup is on, start it.
const START: u8 = 255;

/// What stays the same for a map.
pub struct Crossing<'a> {
    pub m: &'a MoveMap,
    pub pack: &'a Pack,
    /// by pair of tiles in the pack: where it is on the map, the seeker's tile first, mirror images too
    images: Vec<Vec<(u16, u16)>>,
    /// by our tile, the tiles near enough to bump into, and where both end by our move and theirs
    near: Vec<Vec<(u16, Box<[[(u16, u16); GOS]; GOS]>)>>,
    /// by move and tile, where it leads alone (all of these by their place in `MoveMap::tiles`)
    to: Vec<Vec<u16>>,
    /// by wait: what the fighter may do (`Odds`), and the wait after standing, a step and a dash
    can: Vec<usize>,
    next: Vec<[usize; 3]>,
}

/// What the seeker can expect after a number of ticks, and its move: by its tile, its wait, the other's wait and tile.
struct Layer {
    hp: Vec<f32>,
    go: Vec<u8>,
}

/// One of the seeker's first moves.
#[derive(Clone, Debug)]
pub struct Found {
    pub go: usize,
    /// hp to expect of it, less for every tick on the way
    pub worth: f32,
    /// how likely it gets into a setup within the ticks looked at, and then after how many ticks on average, and for
    /// how much hp
    pub odds: f32,
    pub ticks: f32,
    pub hp: f32,
    /// the setups it gets into most: their place in the pack, the tick, how likely, both tiles
    pub setups: Vec<(u32, u8, f32, [u16; 2])>,
}

fn kind(go: usize) -> usize {
    (go > 0) as usize + (go > 8) as usize
}

impl<'a> Crossing<'a> {
    pub fn new(e: &Engine, m: &'a MoveMap, pack: &'a Pack) -> Crossing<'a> {
        let place = |t: u16| m.place(t) as u16;
        let (mut images, w) = (Vec::new(), m.n_waits());
        for (a, b, pair) in pack.places() {
            if images.len() <= pair {
                images.resize(pair + 1, Vec::new());
            }
            images[pair].push((place(a as u16), place(b as u16)));
        }
        let far = 2 * e.rules.dash_distance;
        let near = parallel(m.tiles.len(), |a| {
            let a = m.tiles[a];
            let close = m.tiles.iter().filter(|b| **b != a && chebyshev(m.tile(a), m.tile(**b)) <= far);
            close
                .map(|b| {
                    let cell = |ga: usize, gb: usize| {
                        let (x, y) = m.after(a, *b, ga, gb);
                        (place(x), place(y))
                    };
                    (place(*b), Box::new(std::array::from_fn(|ga| std::array::from_fn(|gb| cell(ga, gb)))))
                })
                .collect()
        });
        let to = (0..GOS).map(|go| m.tiles.iter().map(|t| place(m.alone(*t, go))).collect()).collect();
        // (any tile with all moves open tells what a wait allows)
        let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
        let next: Vec<[usize; 3]> = (0..w).map(|x| [0, 1, 9].map(|g| m.may(open, x, g).unwrap_or(usize::MAX))).collect();
        let can = next.iter().map(|n| (n[1] != usize::MAX) as usize | ((n[2] != usize::MAX) as usize) << 1).collect();
        Crossing { m, pack, images, near, to, can, next }
    }

    fn goes(&self, a: usize, w: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..GOS).filter_map(move |g| Some((g, self.m.may(self.m.tiles[a], w, g)?)))
    }

    /// The setups that are hot at tick `t` laid on `l`.
    fn lay(&self, l: &mut Layer, hot: &[Hot], t: usize) {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let feet: Vec<[u8; 3]> = self.m.waits.iter().map(|w| [w.held as u8, w.step as u8, w.dash as u8]).collect();
        let all: Vec<_> = l.hp.chunks_mut(w * w * n).zip(l.go.chunks_mut(w * w * n)).map(std::sync::Mutex::new).collect();
        parallel(hot.len().div_ceil(4096), |k| {
            for h in hot[k * 4096..].iter().take(4096).filter(|h| (h.from as usize..=h.to as usize).contains(&t)) {
                let net = self.pack.at(h.place as usize).net;
                let on = |me: bool| (0..w).filter(|x| if me { self.pack.feet(h.place as usize, feet[*x], [255; 3]) } else { self.pack.feet(h.place as usize, [0; 3], feet[*x]) }).fold(0u32, |a, x| a | 1 << x);
                let (ours, theirs) = (on(true), on(false));
                for (a, b) in &self.images[h.pair as usize] {
                    let mut part = all[*a as usize].lock().unwrap();
                    let (hp, go) = &mut *part;
                    for wa in (0..w).filter(|x| ours >> x & 1 != 0) {
                        for wb in (0..w).filter(|x| theirs >> x & 1 != 0) {
                            let at = (wa * w + wb) * n + *b as usize;
                            if net > hp[at] {
                                (hp[at], go[at]) = (net, START);
                            }
                        }
                    }
                }
            }
        });
    }

    /// One tick back from `then`: the seeker's best move, the other's by `odds`.
    fn back(&self, then: &[f32], odds: &Odds) -> Layer {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let row = n * w * w;
        // first the other's move, by where the seeker stands and waits after its own
        let after: Vec<Vec<f32>> = parallel(n, |a| {
            let (from, mut out) = (&then[a * row..][..row], vec![0.0f32; row]);
            for wa in 0..w {
                for wb in 0..w {
                    let out = &mut out[(wa * w + wb) * n..][..n];
                    let can = self.can[wb];
                    for go in (0..GOS).filter(|g| *g == 0 || can >> (kind(*g) - 1) & 1 != 0) {
                        let src = &from[(wa * w + self.next[wb][kind(go)]) * n..][..n];
                        let (p, to) = (odds.of(a, can, go), &self.to[go]);
                        for b in 0..n {
                            out[b] += p[b] * src[to[b] as usize];
                        }
                    }
                }
            }
            out
        });
        // then the seeker's best move over that; where the two can bump into each other, move by move
        let reach = |w: usize| [0, 1, 3, 3][self.can[w]];
        let parts: Vec<(Vec<f32>, Vec<u8>)> = parallel(n, |a| {
            let (mut hp, mut best) = (vec![0.0f32; row], vec![0u8; row]);
            for wa in 0..w {
                let goes: Vec<(usize, usize)> = self.goes(a, wa).collect();
                for wb in 0..w {
                    let at = (wa * w + wb) * n;
                    let (hp, best) = (&mut hp[at..][..n], &mut best[at..][..n]);
                    for (go, wa2) in &goes {
                        let src = &after[self.to[*go][a] as usize][(wa2 * w + wb) * n..][..n];
                        for b in 0..n {
                            if src[b] > hp[b] {
                                (hp[b], best[b]) = (src[b], *go as u8);
                            }
                        }
                    }
                    let far = reach(wa) + reach(wb);
                    if far > 0 {
                        for (b, cell) in self.near[a].iter().filter(|x| chebyshev(self.m.tile(self.m.tiles[a]), self.m.tile(self.m.tiles[x.0 as usize])) <= far) {
                            let b = *b as usize;
                            (hp[b], best[b]) = (0.0, 0);
                            for (go, wa2) in &goes {
                                let x = self.meet(then, odds, a, b, *go, *wa2, wb, cell);
                                if x > hp[b] {
                                    (hp[b], best[b]) = (x, *go as u8);
                                }
                            }
                        }
                    }
                    hp[a] = 0.0;
                    hp.iter_mut().for_each(|x| *x *= FADE);
                }
            }
            (hp, best)
        });
        let mut out = Layer { hp: Vec::with_capacity(n * row), go: Vec::with_capacity(n * row) };
        for (hp, go) in parts {
            out.hp.extend(hp);
            out.go.extend(go);
        }
        out
    }

    /// One move of the seeker's with the other near, over all the other can do.
    #[allow(clippy::too_many_arguments)]
    fn meet(&self, then: &[f32], odds: &Odds, a: usize, b: usize, go: usize, wa2: usize, wb: usize, cell: &[[(u16, u16); GOS]; GOS]) -> f32 {
        let (n, w) = (self.m.tiles.len(), self.m.n_waits());
        let seen = if self.to[go][a] as usize == b { a } else { self.to[go][a] as usize };
        self.goes(b, wb)
            .map(|(gb, wb2)| {
                let (a2, b2) = cell[go][gb];
                odds.of(seen, self.can[wb], gb)[b] * then[((a2 as usize * w + wa2) * w + wb2) * n + b2 as usize]
            })
            .sum()
    }

    /// The first moves of fighter `x` of `s`, looked `ticks` ticks ahead, the best first; `odds` are the other's. None:
    /// one of the two waits for something the map does not know (it is stunned or slowed).
    pub fn seek(&self, e: &Engine, s: &State, x: usize, odds: &Odds, ticks: usize) -> Option<Vec<Found>> {
        let (n, w, kinds) = (self.m.tiles.len(), self.m.n_waits(), weapons(e));
        let with: [(Waits, i32); 2] = [x, 1 - x].map(|i| waits(s, i, &kinds));
        let hot = self.pack.hot(&with[0], &with[1], ticks);
        let at = |i: usize| Some((self.m.place(self.m.tile_at(s.fighters[i].pos)), self.m.waits.iter().position(|w| *w == wait_of(s, i))?));
        let ((a, wa), (b, wb)) = (at(x)?, at(1 - x)?);
        let row = n * w * w;
        let mut layers: Vec<Layer> = vec![Layer { hp: vec![0.0; n * row], go: vec![0; n * row] }];
        self.lay(&mut layers[0], &hot, ticks);
        let mut go = Vec::new();
        let mut then = layers.pop().unwrap();
        for t in (1..ticks).rev() {
            let mut now = self.back(&then.hp, odds);
            self.lay(&mut now, &hot, t);
            go.push(then.go);
            then = now;
        }
        go.push(then.go);
        go.reverse();
        // (`go[t - 1]`: the moves at tick t) from here on forwards, each first move by itself
        let near = self.near[a].iter().find(|x| x.0 as usize == b).map(|x| &x.1);
        let mut out: Vec<Found> = self
            .goes(a, wa)
            .map(|(first, wa2)| {
                let mut mass: Vec<((usize, usize, usize, usize), f32)> = Vec::new();
                let spread = |mass: &mut Vec<((usize, usize, usize, usize), f32)>, (a, wa2, b, wb): (usize, usize, usize, usize), ga: usize, near: Option<&[[(u16, u16); GOS]; GOS]>, p: f32| {
                    let to = self.to[ga][a] as usize;
                    let seen = if to == b { a } else { to };
                    for (gb, wb2) in self.goes(b, wb) {
                        let (a2, b2) = near.map_or((to, self.to[gb][b] as usize), |c| (c[ga][gb].0 as usize, c[ga][gb].1 as usize));
                        mass.push(((a2, wa2, b2, wb2), p * odds.of(seen, self.can[wb], gb)[b]));
                    }
                };
                spread(&mut mass, (a, wa2, b, wb), first, near.map(|n| &**n), 1.0);
                let worth = FADE * mass.iter().map(|((a, wa, b, wb), p)| p * then.hp[((a * w + wa) * w + wb) * n + b]).sum::<f32>();
                let mut found = Found { go: first, worth, odds: 0.0, ticks: 0.0, hp: 0.0, setups: Vec::new() };
                let mut ends: std::collections::HashMap<(u32, u8), (f32, [u16; 2])> = Default::default();
                for t in 1..=ticks {
                    let mut next: Vec<((usize, usize, usize, usize), f32)> = Vec::new();
                    mass.sort_unstable_by_key(|x| x.0);
                    for same in mass.chunk_by(|x, y| x.0 == y.0) {
                        let ((a, wa, b, wb), p) = (same[0].0, same.iter().map(|x| x.1).sum::<f32>());
                        if p < 1e-6 {
                            continue;
                        }
                        let ga = go[t - 1][((a * w + wa) * w + wb) * n + b];
                        if ga == START {
                            let left = |k: usize| {
                                let mut l = with[k];
                                let feet = self.m.waits[[wa, wb][k]];
                                l.0 = [feet.held as u8, feet.step as u8, feet.dash as u8, l.0[3].saturating_sub(t as u8), l.0[4].saturating_sub(t as u8), l.0[5].saturating_sub(t as u8)];
                                l.1 = (l.1 - t as i32).max(0);
                                l
                            };
                            let tiles = [self.m.tiles[a], self.m.tiles[b]];
                            let on = self.pack.best(tiles[0] as usize, tiles[1] as usize, crate::setuppack::query(&left(0), &left(1))).expect("a setup that was laid here");
                            found.odds += p;
                            found.ticks += p * t as f32;
                            found.hp += p * self.pack.win(on).net;
                            let end = ends.entry((on.place as u32, t as u8)).or_insert((0.0, tiles));
                            end.0 += p;
                        } else if t < ticks {
                            let ga = ga as usize;
                            let wa2 = self.next[wa][kind(ga)];
                            let cell = self.near[a].iter().find(|x| x.0 as usize == b).map(|x| &*x.1);
                            spread(&mut next, (a, wa2, b, wb), ga, cell, p);
                        }
                    }
                    mass = next;
                }
                found.ticks /= found.odds.max(1e-9);
                found.hp /= found.odds.max(1e-9);
                found.setups = ends.into_iter().map(|((place, t), (p, tiles))| (place, t, p, tiles)).collect();
                found.setups.sort_by(|a, b| b.2.total_cmp(&a.2));
                found.setups.truncate(5);
                found
            })
            .collect();
        out.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        Some(out)
    }
}
