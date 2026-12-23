//! What to do while neither fighter sees the other: go after it, or explore. The rules are Mike's (Dec 23):
//!
//! - Track when we are up or level, have the power-up, or it got away from close by and its dash is still cooling down. At
//!   the end of a game always. Go to where a shot, a pad taken or the last sight of it says it is; if it isn't there, to where
//!   it can have gone from there.
//! - Explore when there is no last place or that is far away, when we are down, or when we don't know whether its dash is ready.
//! - As many reasons for one as for the other: explore if a pad is full or about to be, else track.
//! - Exploring: a power pad; are both taken, a health pad; are those taken too, a tile that sees much of the map and where a
//!   shot or a dash and push from out of sight can hardly surprise us.
//!
//! The answer is a nudge: what each move gives up of the best goal, in hp ([`Unseen::nudge`]). The dangers are counted apart
//! (`Unseen::risk`). Where a hidden turn is counted in full, with what every position is worth from there on, the pads count whatever
//! the plan, and only what is left of it is the nudge ([`Unseen::counted`]).

use crate::crossing::{HEAL, POWER};
use crate::geom::chebyshev;
use crate::map::PadKind;
use crate::movemap::GOS;
use crate::step::zone_radius_at;
use crate::stillworth::Worth;
use crate::unseen::Unseen;

/// What a goal a turn further away is worth.
const FADE: f32 = 0.95;
/// Hp for finding the other one, and for the best tile to look out from.
const FIND: f32 = 4.0;
const LOOKOUT: f32 = 2.0;
/// Turns to the last place that are close by, and far; hp apart that count as level; ticks before a pad fills that count as soon.
const CLOSE: usize = 5;
const FAR: usize = 10;
const LEVEL: i32 = 5;
const SOON: i32 = 5;
/// From this radius of the zone on (looked at 20 ticks ahead) the end of the game is coming.
const END: i32 = 4;
/// The ticks ahead for which it is worked out where they can be.
const DEEP: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Track,
    Explore,
}

/// What speaks for tracking and for exploring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reasons {
    pub not_down: bool,
    pub powered: bool,
    pub got_away_close: bool,
    pub far: bool,
    pub down: bool,
    pub dash_unknown: bool,
    pub pad_soon: bool,
    pub end: bool,
}

impl Reasons {
    pub fn plan(&self) -> Plan {
        let count = |x: [bool; 3]| x.iter().filter(|x| **x).count();
        let (track, explore) = (count([self.not_down, self.powered, self.got_away_close]), count([self.far, self.down, self.dash_unknown]));
        if self.end || track > explore || track == explore && !self.pad_soon { Plan::Track } else { Plan::Explore }
    }
}

impl Unseen<'_> {
    pub fn reasons(&self) -> Option<Reasons> {
        let (t, me) = (self.t, self.me?);
        let e = t.e;
        let at = (t.m.tile_at(me.0), me.1);
        let turns = self.last.map(|(tile, _)| t.facts.turns_to(at, t.m.tile(t.m.tiles[tile])));
        let ahead = self.mine.0 - self.hp;
        let radius = zone_radius_at(&e.rules, &e.map, self.tick + 20);
        Some(Reasons {
            not_down: ahead >= -LEVEL,
            powered: self.mine.1 > self.tick,
            got_away_close: self.dash > self.tick && turns.is_some_and(|x| x <= CLOSE),
            far: turns.map_or(true, |x| x >= FAR),
            down: ahead < -LEVEL,
            dash_unknown: self.dash <= self.tick,
            pad_soon: (0..self.pads.len()).any(|p| self.pads[p] <= SOON && self.pad_worth(p) > 0.0 && chebyshev(e.map.pads[p].pos, e.map.center) <= radius),
            end: radius <= END,
        })
    }

    /// What a pad is worth to us, in hp: a health pad also for what the other doesn't get.
    fn pad_worth(&self, pad: usize) -> f32 {
        let r = &self.t.e.rules;
        match self.t.e.map.pads[pad].kind {
            PadKind::Power => POWER,
            PadKind::Health => {
                let heals = r.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
                HEAL * (heals.min(r.max_hp - self.mine.0) as f32 + 0.5 * heals.min(r.max_hp - self.hp) as f32)
            }
        }
    }

    /// The goals of the plan: a tile (its place), from which turn on it is one, and its hp. When tracking: by turn from the next one on and tile,
    /// how likely the other is seen from there.
    fn goals(&self, plan: Plan) -> (Vec<(usize, usize, f32)>, Vec<Vec<f32>>) {
        let t = self.t;
        if plan == Plan::Track {
            let now = self.past.back().unwrap();
            let odds = t.odds(now.at, &now.known);
            let mut there = self.them.clone();
            let seen = (0..DEEP).map(|_| {
                there = t.step(&there, &odds);
                let mut seen = vec![0.0f32; t.n];
                for (b, p) in there.tiles(t.w).iter().enumerate().filter(|x| *x.1 > 1e-4) {
                    // (one that stands on the tile is found too)
                    t.sees[b].iter().zip(&mut seen).for_each(|(x, s)| *s += p * *x as u8 as f32);
                }
                seen
            });
            return (Vec::new(), seen.collect());
        }
        let best = t.outlook.iter().map(|o| o.worth(t.n)).fold(1e-6, f32::max);
        let looks = t.outlook.iter().enumerate().map(|(a, o)| (a, 1, LOOKOUT * o.worth(t.n) / best));
        (self.pad_goals().into_iter().chain(looks).filter(|g| g.2 > 0.0).collect(), Vec::new())
    }

    /// What the best round of the pads left is worth from pad `at` on, there in turn `k`: one after the other, each when it is full.
    fn round(&self, pads: &[(usize, usize, f32)], had: u32, at: usize, k: usize, fades: &[f32], open: &dyn Fn(usize, usize) -> bool) -> f32 {
        let (t, from) = (self.t, self.t.m.tiles[pads[at].0]);
        pads.iter().enumerate().filter(|p| had >> p.0 & 1 == 0).map(|(p, (a, full, hp))| {
            let k = (k + t.facts.turns_to((from, 0), t.m.tile(t.m.tiles[*a]))).max(*full);
            let Some(fade) = fades.get(k).filter(|_| open(*a, k)) else { return 0.0 };
            hp * fade + self.round(pads, had | 1 << p, p, k, fades, open)
        }).fold(0.0, f32::max)
    }

    /// Track or explore, and what each of our moves gives up of the best goal that is left after the best of them, in hp.
    /// None: we are slowed or stunned.
    pub fn nudge(&self) -> Option<(Plan, [Option<f32>; GOS])> {
        let (t, me) = (self.t, self.me?);
        let (m, e) = (t.m, t.e);
        let plan = self.reasons()?.plan();
        let (goals, seen) = self.goals(plan);
        let fades: Vec<f32> = (0..64).map(|k| FADE.powi(k)).collect();
        let fade = |k: usize| fades.get(k).copied().unwrap_or(0.0);
        // (where the zone has closed by the time we are there is no goal)
        let radius: Vec<i32> = (0..64).map(|k| zone_radius_at(&e.rules, &e.map, self.tick + k + 6)).collect();
        let far: Vec<i32> = m.tiles.iter().map(|a| chebyshev(m.tile(*a), e.map.center)).collect();
        let at = m.tile_at(me.0);
        let pads: Vec<(usize, usize, f32)> = goals.iter().filter(|g| self.t.e.map.pads.iter().any(|p| m.place(m.tile_at(p.pos)) == g.0) && g.2 > LOOKOUT).copied().collect();
        let worth: [Option<f32>; GOS] = std::array::from_fn(|g| {
            let then = (m.alone(at, g), m.may(at, me.1, g)?);
            let turns = |a: usize| 1 + t.facts.turns_to(then, m.tile(m.tiles[a]));
            let open = |a: usize, k: usize| k < 64 && far[a] <= radius[k];
            Some(if plan == Plan::Track {
                (0..t.n).map(|a| {
                    let k = turns(a);
                    if open(a, k) { FIND * fade(k) * seen[k.min(DEEP) - 1][a] } else { 0.0 }
                }).fold(0.0, f32::max)
            } else {
                goals.iter().map(|(a, from, hp)| {
                    let k = turns(*a).max(*from);
                    let on = pads.iter().position(|p| p.0 == *a).map_or(0.0, |p| self.round(&pads, 1 << p, p, k, &fades, &|a, k| open(a, k)));
                    if open(*a, k) { hp * fade(k) + on } else { 0.0 }
                }).fold(0.0, f32::max)
            })
        });
        let best = worth.iter().flatten().copied().fold(0.0, f32::max);
        Some((plan, worth.map(|x| x.map(|x| best - x))))
    }

    /// What each of our moves is worth in hp, all counted once: the position after it over where they can be then (`worth`, which has the zone wide,
    /// no pads, and as many blind shots as songbird fires on average), their blind shots as far as we know them in place of that average, the
    /// best round of the pads, the zone, and as a nudge finding them or looking out, by the plan. None: we are slowed or stunned.
    pub fn counted(&self, worth: &Worth) -> Option<[Option<f32>; GOS]> {
        self.parts(worth).map(|all| all.map(|p| p.map(|p| p.iter().sum())))
    }

    /// `counted` by part: the position, their blind shots, the pads, the zone, the nudge.
    pub fn parts(&self, worth: &Worth) -> Option<[Option<[f32; 5]>; GOS]> {
        let (t, me) = (self.t, self.me?);
        let (m, e) = (t.m, t.e);
        let (settled, risk) = (self.settled(worth)?, self.risk_hp()?);
        let plan = self.reasons()?.plan();
        let (goals, seen) = self.goals(plan);
        let pads: Vec<(usize, usize, f32)> = self.pad_goals().into_iter().filter(|p| p.2 > 0.0).collect();
        let fades: Vec<f32> = (0..64).map(|k| FADE.powi(k)).collect();
        let radius: Vec<i32> = (0..64).map(|k| zone_radius_at(&e.rules, &e.map, self.tick + k + 6)).collect();
        let far: Vec<i32> = m.tiles.iter().map(|a| chebyshev(m.tile(*a), e.map.center)).collect();
        let open = |a: usize, k: usize| k < 64 && far[a] <= radius[k];
        let at = m.tile_at(me.0);
        Some(std::array::from_fn(|g| {
            let then = (m.alone(at, g), m.may(at, me.1, g)?);
            let turns = |a: usize| 1 + t.facts.turns_to(then, m.tile(m.tiles[a]));
            let fade = |k: usize| fades.get(k).copied().unwrap_or(0.0);
            let round = pads.iter().enumerate().map(|(p, (a, full, hp))| {
                let k = turns(*a).max(*full);
                if open(*a, k) { hp * fade(k) + self.round(&pads, 1 << p, p, k, &fades, &open) } else { 0.0 }
            });
            let nudge = (0..t.n).filter(|_| plan == Plan::Track).map(|a| (a, turns(a))).filter(|x| open(x.0, x.1)).map(|(a, k)| FIND * fade(k) * seen[k.min(DEEP) - 1][a]);
            let look = goals.iter().filter(|x| !pads.iter().any(|p| p.0 == x.0)).map(|(a, _, hp)| (hp, *a, turns(*a))).filter(|x| open(x.1, x.2)).map(|(hp, _, k)| hp * fade(k));
            // (a step inwards every second tick)
            let to = far[m.place(then.0)];
            let z = &e.rules.zone;
            let ticks = (1..24).filter(|k| to - k / 2 > zone_radius_at(&e.rules, &e.map, self.tick + k)).count() as i32;
            let outside: i32 = (0..ticks).map(|k| z.damage_base + z.damage_step * (k / z.damage_step_ticks)).sum();
            Some([settled[g]?, -risk[g]?, round.fold(0.0, f32::max), -outside as f32, nudge.chain(look).fold(0.0, f32::max)])
        }))
    }

    fn pad_goals(&self) -> Vec<(usize, usize, f32)> {
        let t = self.t;
        t.e.map.pads.iter().enumerate().map(|(p, d)| (t.m.place(t.m.tile_at(d.pos)), self.pads[p].max(1) as usize, self.pad_worth(p))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mikes_cases() {
        let none = Reasons { not_down: false, powered: false, got_away_close: false, far: false, down: false, dash_unknown: false, pad_soon: false, end: false };
        // up, and it just dashed away from close by
        assert_eq!(Reasons { not_down: true, got_away_close: true, ..none }.plan(), Plan::Track);
        // the beginning: level, nothing known of it
        assert_eq!(Reasons { not_down: true, far: true, dash_unknown: true, pad_soon: true, ..none }.plan(), Plan::Explore);
        // down, but it is the end of the game
        assert_eq!(Reasons { down: true, dash_unknown: true, end: true, ..none }.plan(), Plan::Track);
        // half and half: a pad about to fill decides for exploring, without one we track
        let half = Reasons { not_down: true, dash_unknown: true, ..none };
        assert_eq!(Reasons { pad_soon: true, ..half }.plan(), Plan::Explore);
        assert_eq!(half.plan(), Plan::Track);
    }

    /// A full power pad a step away comes first, a health pad further off after it.
    #[test]
    fn the_pads_one_after_the_other() {
        let e = crate::Engine::shipped("columns-21");
        let facts = crate::movemap::facts::Facts::of_feet(&e);
        let odds = include_bytes!("../data/unseen-columns-21.f32").chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let t = crate::unseen::Tables::new(&e, &facts, odds);
        let mut s = e.new_match(0);
        (s.fighters[0].pos, s.fighters[0].hp, s.fighters[1].pos) = ([11, 11], 75, [2, 19]);
        let mut u = Unseen::new(&t);
        u.told(&crate::observe::View::from_state(&e, &s, 0));
        u.pads = e.map.pads.iter().map(|p| if p.pos == [10, 8] { 150 } else { 0 }).collect();
        let (plan, gives) = u.nudge().unwrap();
        assert_eq!(plan, Plan::Explore);
        // (a step onto it, or a dash that ends there)
        assert!((0..GOS).all(|g| (gives[g] == Some(0.0)) == (t.m.tile(t.m.alone(t.m.tile_at([11, 11]), g)) == [10, 12])), "{gives:?}");
    }
}
