//! One pass over the ticks to come for both sides (Mike's searcher, Dec 23 2026; the rule is in searcher/crossing/FORM.md).
//!
//! Each position keeps two numbers: what we get and what they get. One move of ours is picked for both, by their difference, and one opponent
//! answers it in both: it moves by its habits, but `guard` of the time it takes the answer that is worst for us. (With their habits in the one number and
//! their best answer in the other the two never settled.) The setup that is on first is paid and ends the other side's prize there, so a danger a tick
//! away goes before a prize ten ticks away, and no prize is counted that we could only run for by standing in that danger.

use super::{kind, Crossing, FADE, PER_HP};
use crate::habits::Odds;
use crate::movemap::{parallel, GOS};
use crate::rules::AttackKind;
use crate::shots::FLIGHT;
use crate::state::State;
use crate::step::{fired, fly_on};
use crate::Engine;

#[path = "oneturn.rs"]
pub mod oneturn;
#[path = "pushes.rs"]
pub mod pushes;
use oneturn::Kept;

/// How often a move into a shot it sees is made, as a share of what habit says (17,411 real gun shots, `bin/shots`).
pub const SEEN: f32 = 0.02;
/// `OnePass::guard`.
pub const GUARD: f32 = 0.1;
/// In place of a move of ours: a setup is on, start it.
pub const BEGIN: u8 = 255;

/// What a position is worth to both once every weapon is ready, and our move: by our home tile, our wait, theirs and their tile.
#[derive(Clone)]
pub struct Worths {
    pub ours: Vec<u16>,
    pub theirs: Vec<u16>,
    pub go: Vec<u8>,
}

pub struct OnePass<'a> {
    pub c: &'a Crossing<'a>,
    /// what gun and frost bring a tick with nobody powered, in hp, ours and theirs: by the shooter's tile, the other's, the other's wait
    pub rates: [Vec<f32>; 2],
    /// the odds of the other's moves with every weapon ready, by whether our dash is
    pub odds: [Odds; 2],
    pub(crate) kept: Kept,
    /// nobody has the power-up, we have, they have, both; or the first alone
    pub worths: Vec<Worths>,
    /// what is still to come for both once a setup is played: the game goes on
    pub after: [f32; 2],
    /// how often the other takes the answer that is worst for us in place of moving by habit (`GUARD`)
    pub guard: f32,
    /// the ticks gone through on the board at least
    pub least: usize,
}

/// `both`, over the whole map while it is worked out.
struct Now {
    ours: Vec<f32>,
    theirs: Vec<f32>,
    /// (on a tile that is not a home only `BEGIN` holds: the moves are those of its home)
    go: Vec<u8>,
}

/// What comes first in a position: `on` are our setup and theirs (0: none is on), `then` what we and they get if both go on, `after` what each
/// gets once a setup is played. What each gets, and whether ours is started.
pub fn first(on: [f32; 2], then: [f32; 2], after: [f32; 2]) -> ([f32; 2], bool) {
    let (played, go_on) = ([on[0] + after[0], on[1] + after[1]], then[0] - then[1]);
    let worth = played[0] - played[1];
    match on {
        [g, l] if g > 0.0 && l > 0.0 => (played, true),
        [_, l] if l > 0.0 && worth <= go_on => (played, false),
        [g, _] if g > 0.0 && worth >= go_on => (played, true),
        _ => (then, false),
    }
}

/// What we and they get when the other answers by habit, `guard` of the time by what is worst for us: from how likely each answer is and what
/// we and they get after it.
pub fn answered(guard: f32, answers: impl Iterator<Item = (f32, f32, f32)>) -> (f32, f32) {
    let (g, l, all, worst) = answers.fold((0.0, 0.0, 0.0, (f32::MAX, 0.0f32)), |s, (q, g, l)| (s.0 + q * g, s.1 + q * l, s.2 + q, if g - l < s.3 .0 - s.3 .1 { (g, l) } else { s.3 }));
    let all = f32::max(all, 1e-9);
    ((1.0 - guard) * g / all + guard * worst.0, (1.0 - guard) * l / all + guard * worst.1)
}

impl<'a> OnePass<'a> {
    /// `c` with the weights "weapons, now": the other's move by where we stand before ours and by the weapons that are ready. `rates`: `rates` as
    /// f32, ours first, counted in real games; none: what the best aim brings where the other moves by its odds (some seconds of work).
    pub fn new(e: &Engine, c: &'a Crossing<'a>, rates: Option<&[u8]>) -> Result<OnePass<'a>, String> {
        let size = c.m.tiles.len() * c.m.tiles.len() * c.m.n_waits();
        let rates = match rates {
            Some(b) if b.len() != 8 * size => return Err(format!("rates: {} bytes, not {}", b.len(), 8 * size)),
            Some(b) => {
                let all: Vec<f32> = b.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
                [all[..size].to_vec(), all[size..].to_vec()]
            }
            None => {
                let gun = &e.rules.attacks[crate::shots::far(e)[0]];
                let one: Vec<f32> = gun_hits(e, c, &Odds::from_sums(c.m.tiles.len(), &c.plain)).iter().map(|h| h * gun.damage as f32 / gun.cooldown as f32).collect();
                [one.clone(), one]
            }
        };
        let mut s = super::calm(e);
        s.fighters[1].cd_dash = 5;
        let n = c.m.tiles.len();
        let odds = [Odds::from_sums(n, &crate::habits::sums(c.facts, e, &s, 0, &c.habits)), Odds::from_sums(n, &c.plain)];
        Ok(OnePass { c, rates, odds, kept: Kept::new(e, c), after: [0.0; 2], worths: Vec::new(), guard: GUARD, least: 1 })
    }

    fn spread<T: Copy>(&self, homes: &[T], a: usize, stride: usize) -> Vec<T> {
        let n = self.c.m.tiles.len();
        let (home, mirror) = self.c.home[a];
        let from = &homes[home * stride * n..][..stride * n];
        (0..stride).flat_map(|k| self.c.mirrored[mirror].iter().map(move |b| from[k * n + *b as usize])).collect()
    }

    /// The setups on in every position with every weapon ready: ours by our tile, wait, their wait and tile.
    fn on(&self, power: [bool; 2]) -> Vec<f32> {
        let (n, w) = (self.c.m.tiles.len(), self.c.m.n_waits());
        let ready = |p: bool| ([0u8; 6], if p { 15 } else { 0 });
        let hot = self.c.pack.hot(&ready(power[0]), &ready(power[1]), 0);
        let mut l = super::Layer { hp: vec![0.0; n * n * w * w], go: vec![0; n * n * w * w] };
        self.c.lay(&mut l, &hot);
        l.hp
    }

    /// The table for one power-up case, begun at `from` (or nothing) and gone back until nothing changes by more than `least` hp or for `most` ticks; the ticks it took.
    pub fn work_out(&self, e: &Engine, power: [bool; 2], from: Option<&Worths>, least: f32, most: usize) -> (Worths, usize) {
        let (c, n, w) = (self.c, self.c.m.tiles.len(), self.c.m.n_waits());
        let row = n * w * w;
        let ours_on = self.on(power);
        let theirs_on = {
            // (the same pack with the sides swapped)
            let on = self.on([power[1], power[0]]);
            parallel(n, |a| {
                let mut out = vec![0.0f32; row];
                for wa in 0..w {
                    for wb in 0..w {
                        for b in 0..n {
                            out[(wa * w + wb) * n + b] = on[((b * w + wb) * w + wa) * n + a];
                        }
                    }
                }
                out
            })
            .concat()
        };
        let pay = power.map(|p| more(e, p));
        let homes: Vec<usize> = c.m.homes.iter().map(|h| c.m.place(*h)).collect();
        let mut now = Now { ours: vec![0.0; n * row], theirs: vec![0.0; n * row], go: vec![0; n * row] };
        if let Some(x) = from {
            for (to, from) in [(&mut now.ours, &x.ours), (&mut now.theirs, &x.theirs)] {
                let from: Vec<f32> = from.iter().map(|x| *x as f32 / PER_HP).collect();
                *to = parallel(n, |a| self.spread(&from, a, w * w)).concat();
            }
            now.go = parallel(n, |a| self.spread(&x.go, a, w * w)).concat();
        }
        let mut ticks = 0;
        for t in 1..=most {
            let rows: Vec<Now> = parallel(homes.len(), |h| self.row(homes[h], &now, [&ours_on, &theirs_on], pay));
            let far = rows.iter().zip(&homes).map(|(r, a)| {
                let was = [&now.ours[a * row..][..row], &now.theirs[a * row..][..row]];
                r.ours.iter().zip(was[0]).chain(r.theirs.iter().zip(was[1])).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
            }).fold(0.0, f32::max);
            let all = [0, 1].map(|k| rows.iter().flat_map(|r| [&r.ours, &r.theirs][k].iter().copied()).collect::<Vec<f32>>());
            let go: Vec<u8> = rows.iter().flat_map(|r| r.go.iter().copied()).collect();
            let full = parallel(n, |a| (self.spread(&all[0], a, w * w), self.spread(&all[1], a, w * w), self.spread(&go, a, w * w)));
            for (a, (g, l, go)) in full.into_iter().enumerate() {
                now.ours[a * row..][..row].copy_from_slice(&g);
                now.theirs[a * row..][..row].copy_from_slice(&l);
                now.go[a * row..][..row].copy_from_slice(&go);
            }
            ticks = t;
            if far < least {
                break;
            }
        }
        let words = |v: &[f32]| homes.iter().flat_map(|a| v[a * row..][..row].iter().map(|x| (x * PER_HP).round().clamp(0.0, 65535.0) as u16)).collect();
        (Worths { ours: words(&now.ours), theirs: words(&now.theirs), go: homes.iter().flat_map(|a| now.go[a * row..][..row].iter().copied()).collect() }, ticks)
    }

    /// One tick back for all positions with us on `a`.
    fn row(&self, a: usize, then: &Now, on: [&[f32]; 2], pay: [f32; 2]) -> Now {
        let (c, n, w) = (self.c, self.c.m.tiles.len(), self.c.m.n_waits());
        let row = n * w * w;
        let mut out = Now { ours: vec![0.0; row], theirs: vec![0.0; row], go: vec![0; row] };
        let (mut g, mut l, mut all) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        let (mut worst, mut gw, mut lw) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        let guard = self.guard;
        for wa in 0..w {
            let odds = &self.odds[(c.m.waits[wa].dash == 0) as usize];
            for wb in 0..w {
                let can = c.can[wb];
                let at = (wa * w + wb) * n;
                let mut best = vec![(f32::MIN, 0.0f32, 0.0f32, 0u8); n];
                let mut take = |b: usize, go: usize, g: f32, l: f32| {
                    if g - l > best[b].0 {
                        best[b] = (g - l, g, l, go as u8);
                    }
                };
                // (positions where the two can get in each other's way are done by themselves)
                let near: Vec<(usize, &super::Cell)> = c.bumps(a, wa, wb).collect();
                let mut by_hand = vec![false; n];
                near.iter().for_each(|x| by_hand[x.0] = true);
                for (go, wa2) in c.goes(a, wa) {
                    let from = (c.to[go][a] as usize * w + wa2) * w * n;
                    [&mut g, &mut l, &mut all].iter_mut().for_each(|v| v.fill(0.0));
                    worst.fill(f32::MAX);
                    for h in (0..GOS).filter(|h| *h == 0 || can >> (kind(*h) - 1) & 1 != 0) {
                        let k = from + c.next[wb][kind(h)] * n;
                        let (go2, lo2, st2) = (&then.ours[k..][..n], &then.theirs[k..][..n], &then.go[k..][..n]);
                        let (p, to) = (odds.of(a, can, h), &c.to[h]);
                        for b in 0..n {
                            let b2 = to[b] as usize;
                            let q = if can == 0 { 1.0 } else { p[b] };
                            // (a move it does not have has no odds)
                            if q > 0.0 {
                                let q = if st2[b2] == BEGIN { q * c.clear } else { q };
                                (g[b], l[b], all[b]) = (g[b] + q * go2[b2], l[b] + q * lo2[b2], all[b] + q);
                                if go2[b2] - lo2[b2] < worst[b] {
                                    (worst[b], gw[b], lw[b]) = (go2[b2] - lo2[b2], go2[b2], lo2[b2]);
                                }
                            }
                        }
                    }
                    for b in (0..n).filter(|b| !by_hand[*b] && *b != a) {
                        take(b, go, (1.0 - guard) * g[b] / all[b] + guard * gw[b], (1.0 - guard) * l[b] / all[b] + guard * lw[b]);
                    }
                    for (b, cell) in &near {
                        let answers = c.goes(*b, wb).map(|(h, wb2)| {
                            let (a2, b2) = cell[go][h];
                            let k = ((a2 as usize * w + wa2) * w + wb2) * n + b2 as usize;
                            let q = if can == 0 { 1.0 } else { odds.of(a, can, h)[*b] };
                            (if then.go[k] == BEGIN { q * c.clear } else { q }, then.ours[k], then.theirs[k])
                        });
                        let (g, l) = answered(guard, answers);
                        take(*b, go, g, l);
                    }
                }
                for b in (0..n).filter(|b| *b != a) {
                    let k = a * row + at + b;
                    let (_, g, l, go) = best[b];
                    let ([g, l], begin) = first([on[0][k], on[1][k]], [FADE * g, FADE * l], self.after);
                    out.ours[at + b] = g + pay[0] * self.rates[0][(a * n + b) * w + wb];
                    out.theirs[at + b] = l + pay[1] * self.rates[1][(b * n + a) * w + wa];
                    out.go[at + b] = if begin { BEGIN } else { go };
                }
            }
        }
        out
    }
}

/// What a power-up makes of the damage.
pub fn more(e: &Engine, power: bool) -> f32 {
    e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| power).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32)
}

/// How likely the best shot hits, by both tiles and the other's wait (0 where the two don't see each other).
pub fn gun_hits(e: &Engine, c: &Crossing, odds: &Odds) -> Vec<f32> {
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    let gun = crate::shots::far(e)[0];
    debug_assert!(matches!(e.rules.attacks[gun].kind, AttackKind::Projectile { .. }));
    let homes = parallel(c.m.homes.len(), |h| {
        let from = c.m.tile(c.m.homes[h]);
        let a = c.m.place(c.m.homes[h]);
        let mut best = vec![0.0f32; n * w];
        let sees: Vec<bool> = c.m.tiles.iter().map(|t| crate::observe::can_see(&e.rules, &e.map, from, c.m.tile(*t))).collect();
        let mut dirs: Vec<[i32; 2]> = c.m.tiles.iter().map(|t| c.m.tile(*t)).map(|t| [t[0] - from[0], t[1] - from[1]]).filter(|d| *d != [0, 0]).map(crate::shots::shortest).collect();
        dirs.sort_unstable();
        dirs.dedup();
        for d in dirs {
            let Some(mut p) = fired(&e.rules, gun, from, d) else { continue };
            let (mut paths, mut tiles) = (vec![vec![false; n]; FLIGHT], Vec::new());
            for path in paths.iter_mut() {
                let on = fly_on(&e.map, &mut p, &mut tiles);
                tiles.iter().for_each(|t| path[c.m.place(c.m.tile_at(*t))] = true);
                if !on {
                    break;
                }
            }
            // how likely each place is hit from there on, tick by tick back
            let mut then = vec![0.0f32; n * w];
            for t in (0..FLIGHT).rev() {
                let eps = if t == 0 { 1.0 } else { SEEN };
                let mut now = vec![0.0f32; n * w];
                for b in (0..n).filter(|b| *b != a) {
                    for wb in 0..w {
                        let can = c.can[wb];
                        let (mut hit, mut all) = (0.0f32, 0.0f32);
                        for (g, wb2) in c.goes(b, wb) {
                            let to = c.to[g][b] as usize;
                            // (nothing hits a fighter in the turn it dashes)
                            let h = if paths[t][to] && kind(g) < 2 { 1.0 } else { then[to * w + wb2] };
                            let q = if can == 0 { 1.0 } else { odds.of(a, can, g)[b] } * (eps * h + 1.0 - h);
                            (hit, all) = (hit + q * h, all + q);
                        }
                        now[b * w + wb] = if all > 0.0 { hit / all } else { 1.0 };
                    }
                }
                then = now;
            }
            best.iter_mut().zip(&then).for_each(|(b, x)| *b = b.max(*x));
        }
        (0..n).filter(|b| !sees[*b] || *b == a).for_each(|b| best[b * w..][..w].fill(0.0));
        best
    });
    // to all tiles by the mirrors
    parallel(n, |a| {
        let (home, mirror) = c.home[a];
        (0..n).flat_map(|b| { let b = c.mirrored[mirror][b] as usize; homes[home][b * w..][..w].iter().copied() }).collect::<Vec<f32>>()
    })
    .concat()
}

/// What `State` has to do with the settled tables: who has the power-up for good.
pub fn case(s: &State, x: usize, deep: i32) -> usize {
    [x, 1 - x].iter().enumerate().map(|(k, i)| ((s.fighters[*i].power_until - s.tick + 1 > deep) as usize) << k).sum()
}

#[cfg(test)]
mod tests {
    use super::{answered, first};

    /// The position worked by hand in FORM.md.
    #[test]
    fn as_worked_by_hand() {
        let near = |x: f32, y: f32| assert!((x - y).abs() < 1e-4, "{x} {y}");
        let m1 = answered(0.1, [(0.75, 12.0, 0.0), (0.25, 0.0, 12.0)].into_iter());
        let m2 = answered(0.1, [(0.75, 4.0, 0.0), (0.25, 4.0, 1.0)].into_iter());
        [(m1.0, 8.1), (m1.1, 3.9), (m2.0, 4.0), (m2.1, 0.325)].into_iter().for_each(|(x, y)| near(x, y));
        let then = [0.98 * m1.0, 0.98 * m1.1];
        let is = |on: [f32; 2], y: [f32; 2], b: bool| {
            let x = first(on, then, [0.0; 2]);
            (near(x.0[0], y[0]), near(x.0[1], y[1]));
            assert_eq!(x.1, b);
        };
        is([0.0, 0.0], then, false);
        is([0.0, 15.0], [0.0, 15.0], false);
        is([2.0, 0.0], then, false);
        is([13.0, 0.0], [13.0, 0.0], true);
        is([13.0, 15.0], [13.0, 15.0], true);
        assert_eq!(first([0.0, 2.0], [3.0, 6.0], [0.0; 2]).0, [3.0, 6.0]);
        // the game goes on: 5 hp now are more than 6 to come where 4 are still to come after them
        assert_eq!(first([5.0, 0.0], [6.0, 0.0], [4.0, 1.0]), ([9.0, 1.0], true));
    }
}
