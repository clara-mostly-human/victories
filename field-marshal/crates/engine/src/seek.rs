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
pub(crate) const FADE: f32 = 0.95;
/// Hp for finding the other one, and for the best tile to look out from.
pub(crate) const FIND: f32 = 4.0;
const LOOKOUT: f32 = 2.0;
/// What a dash that still waits costs when both come into each other's sight again, by the ticks it waits, in hp: the hp less won in the next 10 to 20
/// ticks than with it ready, on 34,000 such moments of the ladder and 12,000 against songbird (`bin/hidmeet`). 11 and 12: it dashes into their sight.
pub(crate) const SPENT: [f32; 13] = [0.0, 0.4, 0.8, 1.5, 2.1, 2.8, 3.4, 4.0, 4.4, 4.7, 4.9, 6.5, 7.0];
/// Turns to the last place that are close by, and far; hp apart that count as level; ticks before a pad fills that count as soon.
const CLOSE: usize = 5;
const FAR: usize = 10;
const LEVEL: i32 = 5;
const SOON: i32 = 5;
/// From this radius of the zone on (looked at 20 ticks ahead) the end of the game is coming.
const END: i32 = 4;
/// How likely the other goes for a pad it can have first, a power pad and a health pad: on 200 games it took the power pad in as many of a hundred as the picture had it nearer
/// (44: 63, 56: 71, 78: 85), a health pad in 0.4 of them (44: 19, 77: 33, 98: 35). Moving it by its habits instead had a fifth of that (`bin/padrace`).
const GOES: [f32; 2] = [1.0, 0.4];
/// The turns ahead for which pads count.
const TURNS: usize = 64;
/// The ticks ahead for which it is worked out where they can be.
const DEEP: usize = 12;

/// A pad as a goal: its place, from which turn on something is on it, and by the turn we are there what that is worth: the hp, a turn later worth `FADE` of it, times
/// how likely the other hasn't been there before. `worth`: that less what the zone takes on the way there and back, where it has closed by then. `pad`: which of the
/// map's it is, `still`: how likely it is still there by then.
pub(crate) struct Pad {
    pub pad: usize,
    pub still: [f32; TURNS],
    pub place: usize,
    pub full: usize,
    pub brings: Vec<f32>,
    pub worth: Vec<f32>,
}

/// The pads worth going to, and what the best round of those left is worth from each on: one after the other, each when it is full. By the pads had (bits), the pad we are on
/// and the turn we are there.
pub(crate) struct Pads {
    pub list: Vec<Pad>,
    after: Vec<f32>,
}

impl Pads {
    /// `apart`: turns from one of them to another.
    fn new(list: Vec<Pad>, apart: impl Fn(usize, usize) -> usize) -> Self {
        let n = list.len();
        let far: Vec<usize> = (0..n * n).map(|x| apart(x / n, x % n)).collect();
        let mut pads = Pads { after: vec![0.0; (n << n) * TURNS], list };
        for had in (0..1usize << n).rev() {
            for p in (0..n).filter(|p| had >> p & 1 != 0) {
                for k in 0..TURNS {
                    pads.after[(had * n + p) * TURNS + k] = pads.rounds(had, |q| k + far[p * n + q]);
                }
            }
        }
        pads
    }

    /// What the best round of those we haven't had is worth, `turns` from where we stand to each of them.
    pub fn rounds(&self, had: usize, turns: impl Fn(usize) -> usize) -> f32 {
        let n = self.list.len();
        self.list.iter().enumerate().filter(|p| had >> p.0 & 1 == 0).map(|(p, pad)| {
            let k = turns(p).max(pad.full);
            if k < TURNS { pad.worth[k] + self.after[((had | 1 << p) * n + p) * TURNS + k] } else { 0.0 }
        }).fold(0.0, f32::max)
    }
}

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
    /// they have the power-up
    pub pressed: bool,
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
        // (songbird keeps out of sight while only we have the power-up, and comes after us while only it has: 115 ladder games)
        if self.end || self.powered && !self.pressed {
            return Plan::Track;
        }
        if self.pressed && !self.powered { Plan::Explore } else if track > explore || track == explore && !self.pad_soon { Plan::Track } else { Plan::Explore }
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
            pressed: self.their_power() > self.tick,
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

    /// By place, what looking out from there is worth.
    pub(crate) fn lookouts(&self) -> Vec<f32> {
        let t = self.t;
        let best = t.outlook.iter().map(|o| o.worth(t.n)).fold(1e-6, f32::max);
        t.outlook.iter().map(|o| LOOKOUT * o.worth(t.n) / best).collect()
    }

    /// By turn from the next one on and tile, how likely the other is seen from there, and that times what the wait of its dash costs it then.
    pub(crate) fn found(&self) -> Vec<Vec<[f32; 2]>> {
        let t = self.t;
        let odds = self.their_odds();
        let spent: Vec<f32> = t.m.waits.iter().map(|w| SPENT[(w.dash as usize).min(12)]).collect();
        let mut there = self.them.clone();
        (0..DEEP).map(|_| {
            there = t.step(&there, &odds);
            let mut seen = vec![[0.0f32; 2]; t.n];
            for (b, row) in there.0.chunks(t.w).enumerate() {
                let p: f32 = row.iter().sum();
                if p > 1e-4 {
                    let costs: f32 = row.iter().zip(&spent).map(|x| x.0 * x.1).sum();
                    // (one that stands on the tile is found too)
                    t.sees[b].iter().zip(&mut seen).filter(|x| *x.0).for_each(|(_, s)| *s = [s[0] + p, s[1] + costs]);
                }
            }
            seen
        }).collect()
    }

    /// What the next time in each other's sight brings us with our feet on tile `to` and the dash waiting `dash` ticks, if we stay there: what
    /// the wait of their dash costs them then less what that of ours costs us.
    fn met(&self, found: &[Vec<[f32; 2]>], to: usize, dash: usize) -> f32 {
        let (mut before, mut sum) = (0.0, 0.0);
        for (k, found) in found.iter().enumerate() {
            let [seen, costs] = found[to];
            // (whoever has been in sight once is not met again)
            if seen > before {
                sum += (seen - before) * FADE.powi(k as i32 + 1) * (costs / seen - SPENT[dash.saturating_sub(k).min(12)]);
                before = seen;
            }
        }
        sum
    }

    /// Track or explore, and what each of our moves gives up of the best goal that is left after the best of them, in hp; and with it of the
    /// next time in each other's sight, by whose dash waits then. None: we are slowed or stunned.
    pub fn nudge(&self) -> Option<(Plan, [Option<f32>; GOS])> {
        let (plan, worth) = self.plans()?;
        let best = worth.iter().flatten().map(|x| x[0] + x[1]).fold(f32::MIN, f32::max);
        Some((plan, worth.map(|x| x.map(|x| best - x[0] - x[1]))))
    }

    /// The plan, and by move its goal and the next time in sight, in hp.
    pub fn plans(&self) -> Option<(Plan, [Option<[f32; 2]>; GOS])> {
        let (t, me) = (self.t, self.me?);
        let (m, e) = (t.m, t.e);
        let plan = self.reasons()?.plan();
        let (looks, found) = (if plan == Plan::Track { Vec::new() } else { self.lookouts() }, self.found());
        let fades: Vec<f32> = (0..64).map(|k| FADE.powi(k)).collect();
        let fade = |k: usize| fades.get(k).copied().unwrap_or(0.0);
        // (where the zone has closed by the time we are there is no goal)
        let radius: Vec<i32> = (0..64).map(|k| zone_radius_at(&e.rules, &e.map, self.tick + k + 6)).collect();
        let far: Vec<i32> = m.tiles.iter().map(|a| chebyshev(m.tile(*a), e.map.center)).collect();
        let at = m.tile_at(me.0);
        let pads = if plan == Plan::Track { Pads::new(Vec::new(), |_, _| 0) } else { self.pad_goals() };
        Some((plan, std::array::from_fn(|g| {
            let (to, wait) = (m.alone(at, g), m.may(at, me.1, g)?);
            let after = &m.waits[wait];
            let dash = after.dash as usize;
            // (on foot from there: a dash is only worth its wait now or not at all)
            let then = (to, t.near(after.step, if after.held > 0 { after.dash } else { 12 }, after.held > 0));
            let turns = |a: usize| 1 + t.facts.turns_to(then, m.tile(m.tiles[a]));
            let open = |a: usize, k: usize| k < 64 && far[a] <= radius[k];
            let met = self.met(&found, m.place(to), dash);
            Some(if plan == Plan::Track {
                // (it is met where we go, or if that is worth less where we stay)
                let goal = (0..t.n).map(|a| {
                    let k = turns(a);
                    let [seen, costs] = found[k.min(DEEP) - 1][a];
                    if open(a, k) { fade(k) * (seen * (FIND - SPENT[(dash + 1).saturating_sub(k).min(12)]) + costs) } else { 0.0 }
                }).fold(f32::MIN, f32::max);
                [(goal - met).max(0.0), met]
            } else {
                let looks = looks.iter().enumerate().map(|(a, hp)| (a, hp, turns(a))).filter(|x| open(x.0, x.2)).map(|(_, hp, k)| hp * fade(k));
                let goal = looks.fold(pads.rounds(0, |p| turns(pads.list[p].place)), f32::max);
                [goal, met]
            })
        })))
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
        let (settled, risk, map) = (self.settled(worth)?, self.risk_hp()?, self.pads_and_zone()?);
        let plan = self.reasons()?.plan();
        let (looks, found) = if plan == Plan::Track { (Vec::new(), self.found()) } else { (self.lookouts(), Vec::new()) };
        let fades: Vec<f32> = (0..64).map(|k| FADE.powi(k)).collect();
        let radius: Vec<i32> = (0..64).map(|k| zone_radius_at(&e.rules, &e.map, self.tick + k + 6)).collect();
        let far: Vec<i32> = m.tiles.iter().map(|a| chebyshev(m.tile(*a), e.map.center)).collect();
        let open = |a: usize, k: usize| k < 64 && far[a] <= radius[k];
        let at = m.tile_at(me.0);
        Some(std::array::from_fn(|g| {
            let then = (m.alone(at, g), m.may(at, me.1, g)?);
            let turns = |a: usize| 1 + t.facts.turns_to(then, m.tile(m.tiles[a]));
            let fade = |k: usize| fades.get(k).copied().unwrap_or(0.0);
            let nudge = (0..t.n).filter(|_| plan == Plan::Track).map(|a| (a, turns(a))).filter(|x| open(x.0, x.1)).map(|(a, k)| FIND * fade(k) * found[k.min(DEEP) - 1][a][0]);
            let look = looks.iter().enumerate().map(|(a, hp)| (hp, a, turns(a))).filter(|x| open(x.1, x.2)).map(|(hp, _, k)| hp * fade(k));
            let [round, outside] = map[g]?;
            Some([settled[g]?, -risk[g]?, round, -outside, nudge.chain(look).fold(0.0, f32::max)])
        }))
    }

    /// By our move, what the best round of the pads is worth to us from there, and what the closing zone takes from us at the least from there on, in hp.
    /// None: we can't make it.
    pub fn pads_and_zone(&self) -> Option<[Option<[f32; 2]>; GOS]> {
        let (t, me) = (self.t, self.nearly()?);
        let (m, pads) = (t.m, self.pad_goals());
        let at = m.tile_at(me.0);
        Some(std::array::from_fn(|g| {
            let then = (m.alone(at, g), m.may(at, me.1, g)?);
            let round = pads.rounds(0, |p| 1 + t.facts.turns_to(then, m.tile(m.tiles[pads.list[p].place])));
            Some([round, t.zone_from(self.tick, m.place(then.0), then.1)])
        }))
    }

    /// The race to each pad as the picture has it: the turns we need to have it from where we stand, how likely the other needs less and as many, each going straight
    /// there, and how likely it is still there for us as `pad_goals` has it. (For checks: `bin/padrace`.)
    pub fn races(&self) -> Option<Vec<[f32; 4]>> {
        let (t, me) = (self.t, self.nearly()?);
        let goals = self.pad_goals();
        Some(t.e.map.pads.iter().enumerate().map(|(p, pad)| {
            let full = self.pads[p].max(0) as usize;
            let ours = t.facts.turns_to((t.m.tile_at(me.0), me.1), pad.pos).max(full);
            let (mut less, mut same) = (0.0, 0.0);
            for (x, odds) in self.them.0.iter().enumerate().filter(|x| *x.1 > 0.0) {
                match (t.turns[p][x] as usize).max(full).cmp(&ours) {
                    std::cmp::Ordering::Less => less += odds,
                    std::cmp::Ordering::Equal => same += odds,
                    _ => {}
                }
            }
            let place = t.m.place(t.m.tile_at(pad.pos));
            let left = goals.list.iter().find(|g| g.place == place).and_then(|g| Some(g.brings.get(ours)? / g.brings[0])).map_or(-1.0, |x| x / FADE.powi(ours as i32));
            [ours as f32, less, same, left]
        }).collect())
    }

    /// The pads worth going to.
    pub(crate) fn pad_goals(&self) -> Pads {
        let t = self.t;
        let all: Vec<(usize, usize, f32)> = t.e.map.pads.iter().enumerate().map(|(p, d)| (t.m.place(t.m.tile_at(d.pos)), self.pads[p].max(1) as usize, self.pad_worth(p))).collect();
        let list: Vec<Pad> = all.into_iter().enumerate().filter(|p| p.1 .2 > 0.0).map(|(p, (place, full, hp))| {
            // (how likely they need so many turns to have it, straight there from where they can be)
            let mut need = [0.0f32; TURNS];
            for (turns, odds) in t.turns[p].iter().zip(&self.them.0).filter(|x| *x.1 > 0.0) {
                need[(*turns as usize).max(full).min(TURNS - 1)] += odds;
            }
            let goes = GOES[(t.e.map.pads[p].kind == PadKind::Health) as usize];
            let mut before = 0.0;
            // (as many turns as we: as often they as we)
            let left = need.map(|n| {
                before += n;
                1.0 - goes * (before - 0.5 * n).min(1.0)
            });
            let brings: Vec<f32> = (0..TURNS).map(|k| hp * FADE.powi(k as i32) * left[k]).collect();
            // (the way in takes about as much as the way out)
            let zone = |k: usize| 2.0 * t.zone_from(self.tick + k as i32, place, t.near(1, 12, false));
            Pad { pad: p, still: left, place, full, worth: brings.iter().enumerate().map(|(k, hp)| (hp - zone(k)).max(0.0)).collect(), brings }
        }).collect();
        let places: Vec<usize> = list.iter().map(|p| p.place).collect();
        Pads::new(list, |a, b| t.facts.turns_to((t.m.tiles[places[a]], 0), t.m.tile(t.m.tiles[places[b]])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mikes_cases() {
        let none = Reasons { not_down: false, powered: false, pressed: false, got_away_close: false, far: false, down: false, dash_unknown: false, pad_soon: false, end: false };
        // up, and it just dashed away from close by
        assert_eq!(Reasons { not_down: true, got_away_close: true, ..none }.plan(), Plan::Track);
        // the beginning: level, nothing known of it
        assert_eq!(Reasons { not_down: true, far: true, dash_unknown: true, pad_soon: true, ..none }.plan(), Plan::Explore);
        // down, but it is the end of the game
        assert_eq!(Reasons { down: true, dash_unknown: true, end: true, ..none }.plan(), Plan::Track);
        // only we have the power-up, only they have it
        assert_eq!(Reasons { powered: true, far: true, down: true, dash_unknown: true, ..none }.plan(), Plan::Track);
        assert_eq!(Reasons { pressed: true, not_down: true, got_away_close: true, ..none }.plan(), Plan::Explore);
        // half and half: a pad about to fill decides for exploring, without one we track
        let half = Reasons { not_down: true, dash_unknown: true, ..none };
        assert_eq!(Reasons { pad_soon: true, ..half }.plan(), Plan::Explore);
        assert_eq!(half.plan(), Plan::Track);
    }

    /// A full power pad a step away comes first, a health pad further off after it.
    #[test]
    fn the_zone_takes_what_it_says() {
        use crate::unseen::Tables;
        use crate::Engine;
        for map in ["columns-21", "pillars-21"] {
            let e = Engine::shipped(map);
            let facts = crate::movemap::facts::Facts::of_feet(&e);
            let t = Tables::new(&e, &facts, vec![0.0; crate::habits::WEIGHTS]);
            let m = t.m;
            let mut late = 0;
            for (k, tile) in m.tiles.iter().enumerate().step_by(7) {
                let start = [255, 262, 316, 377, 438, 497, 499, 500][k / 7 % 8];
                let mut s = e.new_match(1);
                (s.tick, s.zone_radius) = (start, zone_radius_at(&e.rules, &e.map, start - 1));
                s.fighters[0].pos = m.tile(*tile);
                (s.fighters[1].pos, s.fighters[1].hp) = (m.tile(m.tiles[(k + m.tiles.len() / 2) % m.tiles.len()]), 5000);
                // (the other far out of the way)
                if chebyshev(s.fighters[0].pos, s.fighters[1].pos) < 6 {
                    continue;
                }
                let (mut at, mut wait, mut said, mut lost) = (*tile, m.waits.iter().position(|w| (w.step, w.dash, w.held) == (0, 0, 0)).unwrap(), None, 0);
                while s.tick < start + 80 && s.tick < e.rules.max_ticks {
                    let goes = (0..GOS).filter_map(|g| m.may(at, wait, g).map(|x| (g, m.alone(at, g), x)));
                    let (g, to, x) = goes.min_by_key(|(_, to, x)| t.zone_from(s.tick, m.place(*to), *x) as i32).unwrap();
                    said.get_or_insert(t.zone_from(s.tick, m.place(to), x));
                    let tick = s.tick;
                    s.fighters.iter_mut().for_each(|f| f.hp = 100);
                    e.step(&mut s, &[crate::movemap::turn_of(g), Default::default()]);
                    // (a health pad on the way gives more)
                    lost += (100 - s.fighters[0].hp).max(0);
                    assert_eq!((s.tick, s.fighters[0].pos), (tick + 1, m.tile(to)));
                    (at, wait) = (to, x);
                }
                let rest = if s.tick < e.rules.max_ticks { (0..GOS).filter_map(|g| m.may(at, wait, g).map(|x| t.zone_from(s.tick, m.place(m.alone(at, g)), x))).fold(f32::MAX, f32::min) } else { 0.0 };
                assert_eq!(said.unwrap() - rest, lost as f32, "{map} {:?} at {start}", m.tile(*tile));
                late += (said.unwrap() > 0.0) as i32;
            }
            assert!(late > 5, "{map}: {late}");
        }
    }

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
        // (a step onto it: a dash that ends there leaves us without one for the next time in sight)
        assert!((0..GOS).all(|g| gives[g].is_some_and(|x| x < 1e-3) == ((1..=8).contains(&g) && t.m.tile(t.m.alone(t.m.tile_at([11, 11]), g)) == [10, 12])), "{gives:?}");
    }
}
