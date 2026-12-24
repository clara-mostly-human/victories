//! The way to go while the other is out of sight: every way our feet have over the next turns, each priced in hp, and the best one after each of our turns by what the asker says its
//! end is worth ([`Unseen::routes`]).
//!
//! What a way costs, turn by turn: the setups it leaves the other over where it can be by then (`openings`), its shots from out of sight that hit there
//! (`Unseen::risk`), what is in the air or lies on the ground already, and the closing zone. Looking one turn ahead made putting off look free: a turn that
//! stays outside the zone or on a frost costs nothing itself, but the way in or out still has to be paid, so it was put off until the hp were gone.

use crate::movemap::dangers::Threat;
use crate::geom::{chebyshev, P};
use crate::movemap::{bit, Wait, GOS};
use crate::openings::There;
use crate::seek::Pads;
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

impl Takes {
    /// Songbird, 473 games on columns: hp we lost in the 5 ticks after a turn out of its sight more than without a setup of its, for each hp of it
    /// (`bin/hidopen`; with our step slowed by its frost `bin/hidfrost`, 260 such steps).
    pub const SONGBIRD: Takes = Takes { seen: 1.1, hidden: 0.5, slowed: 0.2 };

    /// The share by whether it sees us and what our step waits for: more than a tick is a slowed one.
    pub fn of(&self, sees: bool, step: i32) -> f32 {
        if sees { self.seen } else if step > 1 { self.slowed } else { self.hidden }
    }
}

/// What the ways are worth where they end, by whoever asks for them.
pub struct Ask<'a> {
    /// hp from that turn on, ours less theirs, with pads, power-ups and zone in it
    pub worth: &'a (dyn Fn(&End) -> f32 + 'a),
    /// for how many of the places they can be it is asked at each end of a way (evenly spread by how likely they are)
    pub of: usize,
}

/// Where a way ends with the other at one of the places it can be.
#[derive(Clone, Copy, Debug)]
pub struct End {
    /// turns from now, 1 is the one to come
    pub after: usize,
    /// our tile, what we wait for, ticks left of the power-up we have now
    pub tile: u16,
    pub waits: Waits,
    pub power: i32,
    /// the pads of the map we have had on the way, by bit: what they brought (hp, power-up) belongs to the answer, and that they are gone
    pub had: u32,
    /// their tile and how their feet wait
    pub their: u16,
    pub their_wait: Wait,
}

/// The best way after one of our turns: what it costs until its end (setups, shots, frosts, zone), what its end is worth, the part of the cost that the first turn
/// opens, and how we stand after each of its turns, the first with it. The best way is the one with the most `gain - danger`.
#[derive(Clone, Debug)]
pub struct Route {
    pub danger: f32,
    pub gain: f32,
    pub first: f32,
    pub way: Vec<(P, Waits)>,
}

/// How we stand: place, step's wait, dash's wait, turns that we can't do anything, and which of the pads close by we have had on the way.
type Feet = (usize, i32, i32, i32, usize);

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
    /// the pads worth going to, and which of them our feet can reach in the turns looked at (by bit in `Feet`)
    pads: Pads,
    near: Vec<usize>,
    /// by turn and feet, the price from there on once it is known without the setups, which is the least it can be
    known: Vec<f32>,
    /// the same with them, and what the way brings that is taken off it
    ways: Vec<[f32; 2]>,
    /// what standing so opens, whatever pads we have had
    opens: Vec<f32>,
    /// by feet what it is worth to end so, and where they can be then
    ask: &'a Ask<'a>,
    ends: Vec<f32>,
    crowd: Vec<(u16, Wait, f32)>,
}

/// Step's waits (a slowed one is the longest) and dash's waits there are, and the pads kept apart.
const STEPS: usize = 4;
const DASHES: usize = 12;
const PADS: usize = 2;

impl Unseen<'_> {
    /// The best way after each of `turns` (as [`crate::openings::stands`] has them, None: we can't make it) for as many turns as the picture reaches, or until all that is in the air is
    /// over, by what the asker says its end is worth. `theirs`: what their push and frost wait for now, as far as we know. `s`: for what is in the air.
    #[allow(clippy::too_many_arguments)]
    pub fn routes(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, ask: &Ask) -> Option<Vec<Option<Route>>> {
        let (t, m) = (self.t, self.t.m);
        let blind = self.blind_by_turn()?;
        let (air, slow) = t.facts.flying(&t.e, s, me);
        let deep = air.iter().map(|a| a.0.hits.len()).max().unwrap_or(0).clamp(PLAN, PLAN + 3);
        let there = (0..PLAN).map(|k| self.there(k, theirs)).collect();
        let radius = (0..deep as i32).map(|k| zone_radius_at(&t.e.rules, &t.e.map, self.tick + k - 1)).collect();
        let far = m.tiles.iter().map(|a| chebyshev(m.tile(*a), t.e.map.center)).collect();
        let (pads, near) = self.pads_near(deep)?;
        let size = deep * t.n * STEPS * DASHES << near.len();
        let (known, ways, opens) = (vec![f32::NAN; size], vec![[f32::NAN; 2]; size], vec![f32::NAN; size >> near.len()]);
        let (ends, crowd) = (vec![f32::NAN; size / deep], self.crowd(PLAN - 1, ask.of));
        let mut w = Ways { u: self, packs, takes, there, blind, air, slow, radius, far, deep, pads, near, known, ways, opens, ask, ends, crowd };
        // (what is known of the ways holds for turns after which our weapons wait alike: a shot now leaves more open later)
        let loads = |x: &Option<(P, (Waits, i32))>| x.map(|(_, (w, power))| ([w[3], w[4], w[5]], power));
        let mut kinds: Vec<_> = Vec::new();
        turns.iter().filter_map(loads).for_each(|x| if !kinds.contains(&x) { kinds.push(x) });
        let from = m.place(m.tile_at(s.fighters[me].pos));
        let mut all: Vec<_> = turns.iter().map(|_| None).collect();
        for (n, kind) in kinds.into_iter().enumerate() {
            if n > 0 {
                w.ways.fill([f32::NAN; 2]);
                [&mut w.opens, &mut w.known, &mut w.ends].into_iter().for_each(|x| x.fill(f32::NAN));
            }
            for (route, x) in all.iter_mut().zip(turns).filter(|x| loads(x.1) == Some(kind)) {
                let (pos, stand) = (*x)?;
                let to = m.place(m.tile_at(pos));
                let [held, step, dash, ..] = stand.0.map(|w| w as i32);
                let (gain, had) = w.gain(0, (to, step, dash, held, 0));
                let feet = (to, step, dash, held, had);
                let [on, brings] = w.from(0, feet, &stand);
                *route = Some(Route { danger: w.hit(0, to, to != from && held > 0) + on + brings, gain: gain + brings, first: w.open(0, feet, &stand), way: w.way(feet, &stand) });
            }
        }
        Some(all)
    }

    /// `n` places with waits where they can be after turn `k` from now, evenly spread by how likely they are: some of them stand for several.
    fn crowd(&self, k: usize, n: usize) -> Vec<(u16, Wait, f32)> {
        let (m, odds) = (self.t.m, self.after(k));
        let each = odds.iter().sum::<f32>() / n as f32;
        let (mut sum, mut next) = (0.0, 0.5 * each);
        odds.iter().enumerate().filter(|x| *x.1 > 0.0).filter_map(|(x, p)| {
            sum += p;
            let some = ((sum - next) / each).ceil().max(0.0);
            next += some * each;
            (some > 0.0).then_some((m.tiles[x / self.t.w], m.waits[x % self.t.w], some / n as f32))
        }).collect()
    }

    /// The pads worth going to, and which of them our feet can reach in so many turns, the nearest first.
    fn pads_near(&self, deep: usize) -> Option<(Pads, Vec<usize>)> {
        let (t, at) = (self.t, self.nearly()?);
        let pads = self.pad_goals();
        let turns = |p: usize| t.facts.turns_to((t.m.tile_at(at.0), at.1), t.m.tile(t.m.tiles[pads.list[p].place])).max(pads.list[p].full);
        let mut near: Vec<usize> = (0..pads.list.len()).filter(|p| turns(*p) <= deep).collect();
        near.sort_by_key(|p| turns(*p));
        near.truncate(PADS);
        Some((pads, near))
    }
}

impl Ways<'_, '_> {
    /// What hits us on this place in that turn. (A dash gets through.)
    fn hit(&self, k: usize, at: usize, dashed: bool) -> f32 {
        let tile = self.u.t.m.tiles[at] as usize;
        self.air.iter().filter(|a| !dashed && a.0.hits.get(k).is_some_and(|b| bit(b, tile))).map(|a| a.1).sum()
    }

    /// What turn `k` brings that ends so, and the pads had with it. (The end of a way pays for a pad: here only what it loses by being had later than could be.)
    fn gain(&self, k: usize, (at, _, _, _, mut had): Feet) -> (f32, usize) {
        let mut sum = 0.0;
        for (b, p) in self.near.iter().enumerate() {
            let pad = &self.pads.list[*p];
            if pad.place == at && pad.full <= k + 1 && had >> b & 1 == 0 {
                (sum, had) = (sum + pad.brings[k + 1] - pad.brings[self.soonest(*p)], had | 1 << b);
            }
        }
        (sum, had)
    }

    /// The turn in which our feet can have this pad at the soonest.
    fn soonest(&self, p: usize) -> usize {
        let (t, pad, at) = (self.u.t, &self.pads.list[p], self.u.nearly().unwrap());
        t.facts.turns_to((t.m.tile_at(at.0), at.1), t.m.tile(t.m.tiles[pad.place])).max(pad.full).min(pad.still.len() - 1)
    }

    /// What the asker says it is worth to end so, over where they can be. A pad had on the way counts for as much as it is likely to have been there still.
    fn end(&mut self, feet: Feet, stand: &(Waits, i32)) -> f32 {
        let place = self.place(0, feet);
        if self.ends[place].is_nan() {
            let (near, (waits, power)) = (&self.near, self.mine(self.deep - 1, feet, stand));
            self.ends[place] = (0..1usize << near.len()).filter(|got| got & !feet.4 == 0).map(|got| {
                let (mut chance, mut had) = (1.0, 0);
                for (b, p) in near.iter().enumerate().filter(|x| feet.4 >> x.0 & 1 != 0) {
                    let (pad, there) = (&self.pads.list[*p], got >> b & 1 != 0);
                    let still = pad.still[self.soonest(*p)];
                    chance *= if there { still } else { 1.0 - still };
                    had |= (there as u32) << pad.pad;
                }
                if chance < 0.01 {
                    return 0.0;
                }
                let end = |their, their_wait| End { after: self.deep, tile: self.u.t.m.tiles[feet.0], waits, power, had, their, their_wait };
                chance * self.crowd.iter().map(|(b, w, p)| p * (self.ask.worth)(&end(*b, *w))).sum::<f32>()
            }).sum();
        }
        self.ends[place]
    }

    /// The price without the setups of standing so after turn `k`, and what the way's end is worth, which is off it.
    fn bare(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> (f32, f32) {
        let (t, (at, step, dash, held, _)) = (self.u.t, feet);
        let end = if k + 1 == self.deep { self.end(feet, stand) } else { 0.0 };
        let zone = if self.far[at] > self.radius[k] { t.e.rules.zone.damage_base as f32 } else { 0.0 };
        (zone + self.blind.get(k).map_or(0.0, |b| b[at * t.w + t.near(step.min(1), dash, held > 0)]) - end, end)
    }

    /// All we wait for when we stand so after turn `k`, and what is left of our power-up. `stand`: how we stood after the first one.
    fn mine(&self, k: usize, (_, step, dash, held, _): Feet, stand: &(Waits, i32)) -> (Waits, i32) {
        let left = |w: u8| w.saturating_sub(k as u8);
        ([held.min(ANY as i32 - 1) as u8, step as u8, dash as u8, left(stand.0[3]), left(stand.0[4]), left(stand.0[5])], (stand.1 - k as i32).max(0))
    }

    /// What it opens to stand so after turn `k`.
    fn open(&self, k: usize, feet: Feet, stand: &(Waits, i32)) -> f32 {
        let (at, step, mine) = (feet.0, feet.1, self.mine(k, feet, stand));
        // (where they are is worked out for `PLAN` turns: from then on as after the last)
        let [seen, hidden] = self.u.opens_to(self.packs, &self.there[k.min(PLAN - 1)], self.u.t.m.tiles[at], &mine);
        self.takes.of(true, step) * seen + self.takes.of(false, step) * hidden
    }

    fn place(&self, k: usize, (at, step, dash, _, had): Feet) -> usize {
        ((((k * self.u.t.n + at) * STEPS + step.min(STEPS as i32 - 1) as usize) * DASHES + dash.min(DASHES as i32 - 1) as usize) << self.near.len()) + had
    }

    /// Every turn on from standing so after turn `k - 1`: what it surely costs less what it brings, that by itself, and how we stand then.
    fn goes(&self, k: usize, (at, step, dash, held, had): Feet) -> Vec<(f32, f32, Feet)> {
        let (t, slowed) = (self.u.t, self.slow.slows.get(k).is_some_and(|b| bit(b, self.u.t.m.tiles[at] as usize)));
        (0..GOS).filter_map(|g| {
            let kind = (g > 0) as usize + (g > 8) as usize;
            let to = t.to[g][at] as usize;
            if g > 0 && to == at {
                return None;
            }
            let (step, dash, held) = t.dodge.waited((step, dash, held), kind, slowed)?;
            let (gain, had) = self.gain(k, (to, step, dash, held, had));
            Some((self.hit(k, to, kind == 2) - gain, gain, (to, step, dash, held, had)))
        }).collect()
    }

    /// The least the way on from standing so after turn `k` can cost, that turn's price with it: as if nothing was open.
    fn least(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> f32 {
        let place = self.place(k, feet);
        if self.known[place].is_nan() {
            let on = if k + 1 == self.deep { Vec::new() } else { self.goes(k + 1, feet) };
            let best = on.into_iter().map(|(sure, _, feet)| sure + self.least(k + 1, feet, stand)).reduce(f32::min).unwrap_or(0.0);
            self.known[place] = self.bare(k, feet, stand).0 + best;
        }
        self.known[place]
    }

    /// The price of the cheapest way on from standing so after turn `k`, that turn's with it, and what that way brings.
    fn from(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> [f32; 2] {
        let place = self.place(k, feet);
        if !self.ways[place][0].is_nan() {
            return self.ways[place];
        }
        let (bare, mut brings) = self.bare(k, feet, stand);
        let stands = place >> self.near.len();
        if self.opens[stands].is_nan() {
            self.opens[stands] = self.open(k, feet, stand);
        }
        let mut price = bare + self.opens[stands];
        if let Some((on, gain, _)) = self.next(k, feet, stand) {
            (price, brings) = (price + on, brings + gain);
        }
        self.ways[place] = [price, brings];
        self.ways[place]
    }

    /// The cheapest turn after standing so after turn `k`: the price from it on, what that brings, and how we stand after it. None: that was the last one.
    fn next(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> Option<(f32, f32, Feet)> {
        if k + 1 == self.deep {
            return None;
        }
        let mut on: Vec<(f32, f32, f32, Feet)> = self.goes(k + 1, feet).into_iter().map(|(sure, gain, feet)| (sure + self.least(k + 1, feet, stand), sure, gain, feet)).collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f32, f32, Feet)> = None;
        for (least, sure, gain, feet) in on {
            // (setups only add to it: the rest needn't be looked at)
            if best.is_some_and(|b| least >= b.0) {
                break;
            }
            let [on, brings] = self.from(k + 1, feet, stand);
            if best.is_none_or(|b| sure + on < b.0) {
                best = Some((sure + on, gain + brings, feet));
            }
        }
        best
    }

    /// How we stand after each turn of the best way that begins with standing so after the first.
    fn way(&mut self, first: Feet, stand: &(Waits, i32)) -> Vec<(P, Waits)> {
        let (mut way, mut feet) = (Vec::new(), first);
        loop {
            way.push((self.u.t.m.tile(self.u.t.m.tiles[feet.0]), self.mine(way.len(), feet, stand).0));
            let Some((_, _, on)) = self.next(way.len() - 1, feet, stand) else { return way };
            feet = on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Event;
    use crate::movemap::facts::Facts;
    use crate::movemap::turn_of;
    use crate::observe::View;
    use crate::openings::stands;
    use crate::state::{Area, EMPTY_AREA};
    use crate::unseen::Tables;
    use crate::{Engine, RawTurn};

    /// Without setups and shots from out of sight a way costs just what the zone and what lies on the ground take from a fighter that goes it. (Looking one turn ahead made
    /// putting off the way out of them look free.)
    #[test]
    fn a_way_costs_what_the_game_takes() {
        let e = Engine::shipped("columns-21");
        let facts = Facts::of_feet(&e);
        let t = Tables::new(&e, &facts, vec![0.0; crate::habits::WEIGHTS]);
        let none = Takes { seen: 0.0, hidden: 0.0, slowed: 0.0 };
        let frost = &e.rules.attacks[t.dodge.frost];
        let crate::rules::AttackKind::Area { slow, .. } = frost.kind else { unreachable!() };
        let turns: Vec<_> = (0..GOS).map(turn_of).collect();
        let (mut zones, mut frosts, mut free) = (0, 0, 0);
        for (k, tile) in t.m.tiles.iter().enumerate().step_by(5) {
            let at = t.m.tile(*tile);
            let mut s = e.new_match(1);
            s.tick = [50, 258, 260, 318, 379, 439][k / 5 % 6];
            s.zone_radius = zone_radius_at(&e.rules, &e.map, s.tick - 1);
            (s.fighters[0].pos, s.fighters[1].pos) = (at, t.m.tile(t.m.tiles[(k + t.n / 2) % t.n]));
            s.fighters[0].cd_dash = [0, 9][k / 5 % 2];
            s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 9999));
            // (on the ground beneath us, about to go off)
            s.areas[0] = Area { id: 1, owner: 1, attack: t.dodge.frost as u8, pos: at, radius: 1, damage: frost.damage, slow, launched_tick: s.tick - 4, explodes_tick: s.tick + 2, ..EMPTY_AREA };
            s.n_areas = 1;
            let mut u = Unseen::new(&t);
            u.told(&View::from_state(&e, &s, 0));
            (u.fires, u.pads) = (0.0, vec![9999; e.map.pads.len()]);
            let after = stands(&e, t.m, &s, 0, &turns);
            let routes = u.routes(&[], &s, 0, &after, [0, 0], none, &Ask { worth: &|_| 0.0, of: 1 }).unwrap();
            for route in routes.iter().flatten() {
                let (mut n, mut zone, mut blast, mut events) = (s, 0, 0, Vec::new());
                n.fighters[1].pos = t.m.tiles.iter().map(|a| t.m.tile(*a)).max_by_key(|a| chebyshev(*a, at)).unwrap();
                for (to, waits) in &route.way {
                    let from = t.m.tile_at(n.fighters[0].pos);
                    // (only a dash moves us and then holds us)
                    let goes = if t.m.tile_at(*to) == from { 0..1 } else if waits[0] > 0 { 9..GOS } else { 1..9 };
                    let g = goes.into_iter().find(|g| t.m.alone(from, *g) == t.m.tile_at(*to)).unwrap();
                    e.step_events(&mut n, &[turn_of(g), RawTurn::IDLE], &mut events);
                    assert_eq!(n.fighters[0].pos, *to, "{at:?} {route:?}");
                    for x in &events {
                        match x {
                            Event::ZoneDamage { fighter: 1, damage } => zone += damage,
                            Event::Hit { target: 1, damage, .. } => blast += damage,
                            _ => {}
                        }
                    }
                }
                assert_eq!(route.danger, (zone + blast) as f32, "{at:?} at {}: {route:?}", s.tick);
                (zones, frosts, free) = (zones + (zone > 0) as i32, frosts + (blast > 0) as i32, free + (zone + blast == 0) as i32);
            }
        }
        assert!(zones > 50 && frosts > 50 && free > 50, "{zones} {frosts} {free}");
    }

    /// A way ends where the asker says it is worth most, and a pad had on it is told to it.
    #[test]
    fn it_goes_where_it_is_asked_to() {
        let e = Engine::shipped("columns-21");
        let facts = Facts::of_feet(&e);
        let t = Tables::new(&e, &facts, vec![0.0; crate::habits::WEIGHTS]);
        let none = Takes { seen: 0.0, hidden: 0.0, slowed: 0.0 };
        let routes = |s: &State, pads: Vec<i32>, worth: &dyn Fn(&End) -> f32| {
            let mut u = Unseen::new(&t);
            u.told(&View::from_state(&e, s, 0));
            (u.fires, u.pads) = (0.0, pads);
            let turns: Vec<_> = (0..GOS).map(turn_of).collect();
            u.routes(&[], s, 0, &stands(&e, t.m, s, 0, &turns), [0, 0], none, &Ask { worth, of: 40 }).unwrap()
        };
        let best = |r: Vec<Option<Route>>| r.into_iter().flatten().max_by(|a, b| (a.gain - a.danger).total_cmp(&(b.gain - b.danger))).unwrap();
        let (mut there, mut short) = (0, 0);
        for (k, tile) in t.m.tiles.iter().enumerate().step_by(9) {
            let mut s = e.new_match(1);
            (s.tick, s.fighters[0].cd_dash) = (50, [0, 4, 11][k / 9 % 3]);
            (s.fighters[0].pos, s.fighters[1].pos) = (t.m.tile(*tile), t.m.tile(t.m.tiles[(k + t.n / 2) % t.n]));
            let goal = t.m.tile(t.m.tiles[(k + 40) % t.n]);
            let far = |a: P| facts.turns_to((t.m.tile_at(a), t.near(0, 12, false)), goal) as f32;
            let nones = vec![9999; e.map.pads.len()];
            let route = best(routes(&s, nones, &|x: &End| {
                assert_eq!((x.after, x.had), (PLAN, 0));
                -far(t.m.tile(x.tile))
            }));
            assert_eq!((route.danger, route.way.len()), (0.0, PLAN));
            assert!((route.gain + far(route.way[PLAN - 1].0)).abs() < 1e-3, "{route:?}");
            let turns = facts.turns_to((*tile, t.near(0, s.fighters[0].cd_dash, false)), goal);
            assert_eq!(turns <= PLAN, route.way[PLAN - 1].0 == goal, "{turns} {route:?}");
            (there, short) = if turns <= PLAN { (there + 1, short) } else { (there, short + 1) };
        }
        assert!(there > 3 && short > 3, "{there} {short}");
        // a full pad two steps off, the other far away: it is had as soon as can be, and the asker hears of it
        let p = e.map.pads.iter().position(|p| p.kind == crate::map::PadKind::Power).unwrap();
        let pad = e.map.pads[p].pos;
        let mut s = e.new_match(1);
        s.tick = 50;
        (s.fighters[0].pos, s.fighters[1].pos) = ([pad[0] - 2, pad[1]], [20, 20]);
        let mut pads = vec![9999; e.map.pads.len()];
        pads[p] = 0;
        let route = best(routes(&s, pads, &|x: &End| if x.had == 1 << p { 10.0 } else { assert_eq!(x.had, 0); 0.0 }));
        let on = route.way.iter().position(|x| x.0 == pad).unwrap();
        assert_eq!(on + 1, facts.turns_to((t.m.tile_at(s.fighters[0].pos), t.near(0, 0, false)), pad));
        assert!(route.gain > 9.0 && route.gain <= 10.0, "{route:?}");
    }
}
