//! What a shot or a frost brings from a position by how fighters really move: a tactic beside the setups (Mike, Dec 23 2026).
//!
//! A perfect dodger is never hit by what can be dodged; real ones are, now and then. So: in the turn it is fired the other
//! moves by its habits (`habits`), it cannot know of the shot yet. From then on it sees it and moves by its habits too, but takes a move
//! that ends in the shot only `eps` times as often. Where no move gets it out, it is hit for sure. `eps` is found from the
//! shots of real games (`bin/shots`).

use crate::crossing::{Crossing, Feet, Places};
use crate::geom::{add, chebyshev, P};
use crate::map::MapData;
use crate::movemap::{wait_of, GOS};
use crate::rules::AttackKind;
use crate::setupbook::weapons;
use crate::state::State;
use crate::step::{fired, fly_on};
use crate::Engine;

/// The ticks a shot is followed, that of the turn it is fired counted: later ones hardly ever hit.
pub const FLIGHT: usize = 6;

/// By tick, that of the turn itself first: the tiles (their places) where the other is hit if it ends its move there.
pub type Danger = Vec<Vec<u16>>;

/// The other as a shot meets it: where it is and what it does.
pub struct Target {
    feet: Feet,
    /// where it can be by tick
    places: Vec<Places>,
}

impl Crossing<'_> {
    /// Fighter `o` of `s` for the next `ticks` ticks.
    pub fn target(&self, e: &Engine, s: &State, o: usize, ticks: usize) -> Target {
        let feet = self.feet_of(e, s, [1 - o, o]);
        let wait = feet.waits.iter().position(|w| *w == wait_of(s, o)).unwrap();
        let places = self.ahead(&feet, 1, self.m.place(self.m.tile_at(s.fighters[o].pos)), wait, ticks);
        Target { feet, places }
    }

    /// The odds of the other's moves by its tile, with the shooter on `a` (a place) from now on.
    pub fn odds_from(&self, e: &Engine, s: &State, o: usize, a: usize, t: &Target) -> Vec<f32> {
        let one = [self.one(a), self.one(a)];
        self.chances(e, s, o, &t.feet, &one, &t.places).swap_remove(a)
    }

    fn one(&self, tile: usize) -> Places {
        Places::one(tile, self.m.n_waits(), self.m.tiles.len() * self.m.n_waits())
    }

    /// How likely it is hit. `first`: the odds of its move of this very turn, if known better than by `odds`.
    pub fn risk(&self, t: &Target, d: &Danger, odds: &[f32], first: Option<&[(usize, f32)]>, eps: f32) -> f32 {
        let mut then: Vec<f32> = Vec::new();
        for k in (0..d.len()).rev() {
            then = self.back_shot(&t.feet, k, &t.places[k], t.places.get(k + 1), &d[k], &then, odds, first.filter(|_| k == 0), if k == 0 { 1.0 } else { eps });
        }
        then.first().copied().unwrap_or(0.0)
    }

    /// One tick back: how likely each place of `here` is hit from there on. `then`: the same after the move, by the places of
    /// `next`; empty: past the last tick.
    #[allow(clippy::too_many_arguments)]
    fn back_shot(&self, f: &Feet, t: usize, here: &Places, next: Option<&Places>, danger: &[u16], then: &[f32], odds: &[f32], first: Option<&[(usize, f32)]>, eps: f32) -> Vec<f32> {
        let (n, w) = (self.m.tiles.len(), f.n());
        let one = |(b, wb): &(u16, u8)| {
            let (b, wb) = (*b as usize, *wb as usize);
            let can = f.can[wb];
            let (mut hit, mut all) = (0.0f32, 0.0f32);
            for (g, wb2) in self.moves(f, 1, t, b, wb) {
                let p = match (first, can) {
                    (_, 0) => 1.0,
                    (Some(p), _) => p.iter().find(|p| p.0 == g).map_or(0.0, |p| p.1),
                    _ => odds[(can * GOS + g) * n + b],
                };
                let to = self.to[g][b];
                // (nothing hits a fighter in the turn it dashes)
                let h = if danger.contains(&to) && g < 9 { 1.0 } else { next.map_or(0.0, |x| then.get(x.at[to as usize * w + wb2] as usize).copied().unwrap_or(0.0)) };
                let p = p * (eps * h + 1.0 - h);
                (hit, all) = (hit + p * h, all + p);
            }
            if all > 0.0 { hit / all } else { 1.0 }
        };
        here.list.iter().map(one).collect()
    }

    /// What a shot takes from fighter `who` of `f` that is on place `a` with wait `w` after tick `k` of its way `d`, if it gets out of it as well as it can with nobody in
    /// its way: `hp`, or what the dashes cost that it needs, `dash` each.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn flees(&self, f: &Feet, who: usize, d: &Danger, k: usize, a: usize, w: usize, hp: f32, dash: f32) -> f32 {
        if d[k..].iter().all(|t| !t.contains(&(a as u16))) {
            return 0.0;
        }
        let mut least = hp;
        // (the moves that cost nothing first)
        for (g, w2) in self.moves(f, who, k, a, w) {
            let (to, price) = (self.to[g][a], if g >= 9 { dash } else { 0.0 });
            // (nothing hits a fighter in the turn it dashes)
            if price < least && (g >= 9 || !d[k].contains(&to)) {
                least = least.min(price + if k + 1 < d.len() { self.flees(f, who, d, k + 1, to as usize, w2, hp, dash) } else { 0.0 });
            }
            if least == 0.0 {
                break;
            }
        }
        least
    }

    /// Where the other is hit by a shot of attack `attack` from `from` along `dir`.
    pub fn flies(&self, e: &Engine, attack: usize, from: P, dir: P) -> Danger {
        let (mut out, mut tiles) = (vec![Vec::new(); FLIGHT], Vec::new());
        let Some(mut p) = fired(&e.rules, attack, from, dir) else { return out };
        for out in out.iter_mut() {
            let on = fly_on(&e.map, &mut p, &mut tiles);
            *out = tiles.iter().map(|t| self.m.place(self.m.tile_at(*t)) as u16).collect();
            out.dedup();
            if !on {
                break;
            }
        }
        out
    }

    /// Where the other is hit by a frost thrown now at `to`: in the tick it goes off alone.
    pub fn bursts(&self, map: &MapData, to: P, fuse: i32, radius: i32) -> Danger {
        let mut out = vec![Vec::new(); fuse as usize + 1];
        let near = (-radius..=radius).flat_map(|y| (-radius..=radius).map(move |x| [x, y])).map(|d| add(to, d));
        out[fuse as usize] = near.filter(|t| !map.is_wall(*t) && map.in_blast(to, radius, *t)).map(|t| self.m.place(self.m.tile_at(t)) as u16).collect();
        out
    }

    /// What there is to aim at from `from` with the other near `at`: by the target the turn names, where it is hit.
    pub fn aims(&self, e: &Engine, attack: usize, from: P, t: &Target) -> Vec<(P, Danger)> {
        let mut likely: Vec<P> = t.places.iter().take(4).flat_map(|p| p.list.iter().map(|x| self.m.tile(self.m.tiles[x.0 as usize]))).filter(|t| *t != from).collect();
        likely.sort_unstable();
        likely.dedup();
        match e.rules.attacks[attack].kind {
            AttackKind::Projectile { .. } => {
                let mut dirs: Vec<P> = likely.iter().map(|t| [t[0] - from[0], t[1] - from[1]]).map(shortest).collect();
                dirs.sort_unstable();
                dirs.dedup();
                dirs.into_iter().map(|d| (add(from, d), self.flies(e, attack, from, d))).collect()
            }
            AttackKind::Area { range, fuse, radius, .. } => {
                let ok = |t: &P| chebyshev(*t, from) <= range && e.map.has_line_of_sight(from, *t);
                likely.into_iter().filter(ok).map(|t| (t, self.bursts(&e.map, t, fuse, radius))).collect()
            }
            AttackKind::Burst { .. } => Vec::new(),
        }
    }
}

/// The same direction in the smallest whole numbers.
pub fn shortest(d: P) -> P {
    let g = gcd(d[0].abs(), d[1].abs());
    [d[0] / g, d[1] / g]
}

fn gcd(a: i32, b: i32) -> i32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

/// The gun's and the frost's place in the rules.
pub fn far(e: &Engine) -> [usize; 2] {
    let [gun, _, frost] = weapons(e);
    [gun, frost]
}
