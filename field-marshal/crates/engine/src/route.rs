//! The way to go while the other is out of sight: every way our feet have over the next turns, each priced in hp, and the cheapest one after each of our
//! turns ([`Unseen::ways`]).
//!
//! What a way costs, turn by turn: the setups it leaves the other over where it can be by then (`openings`), its shots from out of sight that hit there
//! (`Unseen::risk`), what is in the air or lies on the ground already, and the closing zone. Looking one turn ahead made putting off look free: a turn that
//! stays outside the zone or on a frost costs nothing itself, but the way in or out still has to be paid, so it was put off until the hp were gone.

use crate::movemap::dangers::Threat;
use crate::geom::{chebyshev, P};
use crate::movemap::{bit, GOS};
use crate::openings::There;
use crate::seek::SPENT;
use crate::setupbook::{Waits, ANY};
use crate::setuppack::Pack;
use crate::state::State;
use crate::step::zone_radius_at;
use crate::unseen::{Unseen, PLAN};

/// What the other takes on average of each hp of a setup it has on us: while it sees us, while it doesn't, and while it doesn't and our step is slowed.
#[derive(Clone, Copy, Debug)]
pub struct Takes {
    pub seen: f32,
    pub hidden: f32,
    pub slowed: f32,
}

/// A way's price from a turn on, and the part of it that the first turn opens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    pub all: f32,
    pub first: f32,
}

/// How our feet stand: place, step's wait, dash's wait, turns that we can't do anything.
type Feet = (usize, i32, i32, i32);

struct Ways<'a, 'b> {
    u: &'a Unseen<'b>,
    packs: &'a [Pack],
    takes: Takes,
    there: Vec<There>,
    /// by turn, place and wait: hp of shots from out of sight that hit there on average
    blind: Vec<Vec<f32>>,
    air: Vec<(Threat, f32)>,
    slow: Threat,
    /// by turn, the zone it closes with
    radius: Vec<i32>,
    far: Vec<i32>,
    deep: usize,
    /// by turn and feet, the price from there on once it is known
    known: Vec<f32>,
}

/// Step's waits (a slowed one is the longest) and dash's waits there are.
const STEPS: usize = 4;
const DASHES: usize = 12;

impl Unseen<'_> {
    /// The cheapest way after each of `turns` (as [`crate::openings::stands`] has them, None: we can't make it) for as many turns as the picture reaches, or until
    /// all that is in the air is over. `theirs`: what their push and frost wait for now, as far as we know. `s`: for what is in the air.
    pub fn ways(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes) -> Option<Vec<Option<Way>>> {
        let (t, m) = (self.t, self.t.m);
        let blind = self.blind_by_turn()?;
        let (air, slow) = t.facts.flying(&t.e, s, me);
        let deep = air.iter().map(|a| a.0.hits.len()).max().unwrap_or(0).clamp(PLAN, PLAN + 3);
        let there = (0..PLAN).map(|k| self.there(k, theirs)).collect();
        let radius = (0..deep as i32).map(|k| zone_radius_at(&t.e.rules, &t.e.map, self.tick + k - 1)).collect();
        let far = m.tiles.iter().map(|a| chebyshev(m.tile(*a), t.e.map.center)).collect();
        let mut w = Ways { u: self, packs, takes, there, blind, air, slow, radius, far, deep, known: vec![f32::NAN; deep * t.n * STEPS * DASHES] };
        let from = m.place(m.tile_at(s.fighters[me].pos));
        Some(turns.iter().map(|x| {
            let (pos, stand) = (*x)?;
            let to = m.place(m.tile_at(pos));
            let [held, step, dash, ..] = stand.0.map(|w| w as i32);
            let feet = (to, step, dash, held);
            let dashed = to != from && held > 0;
            Some(Way { all: w.hit(0, to, dashed) + w.from(0, feet, &stand), first: w.open(0, feet, &stand) })
        }).collect())
    }
}

impl Ways<'_, '_> {
    /// What hits us on this place in that turn. (A dash gets through.)
    fn hit(&self, k: usize, at: usize, dashed: bool) -> f32 {
        let tile = self.u.t.m.tiles[at] as usize;
        self.air.iter().filter(|a| !dashed && a.0.hits.get(k).is_some_and(|b| bit(b, tile))).map(|a| a.1).sum()
    }

    /// The price without the setups of standing so after turn `k`.
    fn bare(&self, k: usize, (at, step, dash, held): Feet) -> f32 {
        let t = self.u.t;
        let wait = t.near(step.min(1), dash, held > 0);
        // (after the last turn what the zone takes from there on at the least)
        let zone = if k + 1 == self.deep { t.zone_from(self.u.tick + k as i32, at, wait) } else if self.far[at] > self.radius[k] { t.e.rules.zone.damage_base as f32 } else { 0.0 };
        zone + self.blind.get(k).map_or(0.0, |b| b[at * t.w + wait])
    }

    /// What it opens to stand so after turn `k`. `stand`: how we stood after the first one.
    fn open(&self, k: usize, (at, step, dash, held): Feet, stand: &(Waits, i32)) -> f32 {
        let left = |w: u8| w.saturating_sub(k as u8);
        let mine = ([held.min(ANY as i32 - 1) as u8, step as u8, dash as u8, left(stand.0[3]), left(stand.0[4]), left(stand.0[5])], (stand.1 - k as i32).max(0));
        // (where they are is worked out for `PLAN` turns: from then on as after the last)
        let [seen, hidden] = self.u.opens_to(self.packs, &self.there[k.min(PLAN - 1)], self.u.t.m.tiles[at], &mine);
        self.takes.seen * seen + if step > 1 { self.takes.slowed } else { self.takes.hidden } * hidden
    }

    /// The price of the cheapest way on from standing so after turn `k`, that turn's with it.
    fn from(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> f32 {
        let (at, step, dash, held) = feet;
        let place = ((k * self.u.t.n + at) * STEPS + step.min(STEPS as i32 - 1) as usize) * DASHES + dash.min(DASHES as i32 - 1) as usize;
        if !self.known[place].is_nan() {
            return self.known[place];
        }
        let mut price = self.bare(k, feet) + self.open(k, feet, stand);
        if k + 1 < self.deep {
            let (t, slowed) = (self.u.t, self.slow.slows.get(k + 1).is_some_and(|b| bit(b, self.u.t.m.tiles[at] as usize)));
            let mut on: Vec<(f32, f32, Feet)> = (0..GOS).filter_map(|g| {
                let kind = (g > 0) as usize + (g > 8) as usize;
                let to = t.to[g][at] as usize;
                if g > 0 && to == at {
                    return None;
                }
                let (step, dash, held) = t.dodge.waited((step, dash, held), kind, slowed)?;
                let feet = (to, step, dash, held);
                let sure = self.hit(k + 1, to, kind == 2) + if kind == 2 { DASH } else { 0.0 };
                Some((sure + self.bare(k + 1, feet), sure, feet))
            }).collect();
            on.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = f32::MAX;
            for (least, sure, feet) in on {
                // (nothing costs less than 0: the setups of the rest needn't be looked at)
                if least >= best {
                    break;
                }
                best = best.min(sure + self.from(k + 1, feet, stand));
            }
            price += best;
        }
        self.known[place] = price;
        price
    }
}

/// What a dash later on costs beside where it ends: being without it at the next time in sight, which comes in the ticks it takes in about half of them.
const DASH: f32 = SPENT[11] / 2.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::facts::Facts;
    use crate::movemap::turn_of;
    use crate::observe::View;
    use crate::openings::stands;
    use crate::state::{Area, EMPTY_AREA};
    use crate::unseen::Tables;
    use crate::Engine;

    /// Without setups and shots from out of sight only the zone and what lies on the ground is left.
    #[test]
    fn putting_off_costs_what_it_puts_off() {
        let e = Engine::shipped("columns-21");
        let facts = Facts::of_feet(&e);
        let t = Tables::new(&e, &facts, vec![0.0; crate::habits::WEIGHTS]);
        let none = Takes { seen: 0.0, hidden: 0.0, slowed: 0.0 };
        let ways = |s: &State| {
            let mut u = Unseen::new(&t);
            u.told(&View::from_state(&e, s, 0));
            u.fires = 0.0;
            let turns: Vec<_> = (0..GOS).map(turn_of).collect();
            let after = stands(&e, t.m, s, 0, &turns);
            (u.ways(&[], s, 0, &after, [0, 0], none).unwrap(), after)
        };
        let mut late = 0;
        for (k, tile) in t.m.tiles.iter().enumerate().step_by(11) {
            let mut s = e.new_match(1);
            s.tick = [258, 260, 318, 379, 439][k / 11 % 5];
            s.zone_radius = zone_radius_at(&e.rules, &e.map, s.tick - 1);
            (s.fighters[0].pos, s.fighters[1].pos) = (t.m.tile(*tile), t.m.tile(t.m.tiles[(k + t.n / 2) % t.n]));
            let (ways, after) = ways(&s);
            for (way, x) in ways.iter().zip(&after).filter_map(|(w, a)| Some((w.as_ref()?, a.as_ref()?))) {
                let [held, step, dash, ..] = x.1 .0.map(|w| w as i32);
                let zone = t.zone_from(s.tick, t.m.place(t.m.tile_at(x.0)), t.near(step, dash, held > 0));
                assert!(way.all >= zone && way.all <= zone + DASH, "{way:?} {zone}");
                late += (zone > 0.0) as i32;
            }
        }
        assert!(late > 20, "{late}");
        // on the middle of a frost that goes off in three turns: whoever stays has to step off it after all, and one more turn on it is slowed too long
        let frost = &e.rules.attacks[t.dodge.frost];
        let mut s = e.new_match(1);
        s.tick = 50;
        (s.fighters[0].pos, s.fighters[1].pos) = ([11, 11], [2, 19]);
        let crate::rules::AttackKind::Area { slow, .. } = frost.kind else { unreachable!() };
        s.areas[0] = Area { id: 1, owner: 1, attack: t.dodge.frost as u8, pos: [11, 11], radius: 1, damage: frost.damage, slow, launched_tick: 46, explodes_tick: 52, ..EMPTY_AREA };
        s.n_areas = 1;
        s.fighters[0].cd_dash = 9;
        let (ways, after) = ways(&s);
        let out = |g: usize| after[g].is_some_and(|a| chebyshev(a.0, [11, 11]) > 1);
        assert!((0..9).all(|g| !out(g)));
        // (a step to its edge leaves us slowed on it, so nothing gets out on foot)
        assert!((0..9).filter_map(|g| ways[g]).all(|w| w.all >= frost.damage as f32), "{ways:?}");
        s.fighters[0].cd_dash = 0;
        let mut u = Unseen::new(&t);
        u.told(&View::from_state(&e, &s, 0));
        u.fires = 0.0;
        let turns: Vec<_> = (0..GOS).map(turn_of).collect();
        let after = stands(&e, t.m, &s, 0, &turns);
        let ways = u.ways(&[], &s, 0, &after, [0, 0], none).unwrap();
        // (with the dash ready: now for nothing beside the dash itself, later for what a dash costs)
        assert_eq!(ways[0].unwrap().all, DASH);
        assert!((9..GOS).any(|g| ways[g].is_some_and(|w| w.all == 0.0)));
    }
}
