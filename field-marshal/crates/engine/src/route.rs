//! The way to go while the other is out of sight: every way our feet have over the next turns, each priced in hp, and the cheapest one after each of our
//! turns ([`Unseen::ways`]).
//!
//! What a way costs, turn by turn: the setups it leaves the other over where it can be by then (`openings`), its shots from out of sight that hit there
//! (`Unseen::risk`), what is in the air or lies on the ground already, and the closing zone. Looking one turn ahead made putting off look free: a turn that
//! stays outside the zone or on a frost costs nothing itself, but the way in or out still has to be paid, so it was put off until the hp were gone.

use crate::movemap::dangers::Threat;
use crate::geom::{chebyshev, P};
use crate::movemap::{bit, Wait, GOS};
use crate::openings::There;
use crate::seek::{Pads, Plan, FADE, FIND, SPENT};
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

/// A way's price from a turn on less what it brings, what it brings, and the part of the price that the first turn opens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    pub all: f32,
    pub brings: f32,
    pub first: f32,
}

/// What a way's price is made of, turn by turn added up: hp of setups open to them where they see us, where they don't, of shots from out of sight, of what is in the
/// air, of the zone, of dashes, and what it brings on the way and what is still to come at its end (both are taken off).
pub type Parts = [f32; 8];

/// A question to the route search from outside: what the ways are worth where they end, in place of our own pads, goals and zone from there on.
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

/// What a way is to bring beside keeping clear of all that: the pads, and where asked for finding the other or looking out by the plan, and meeting it with the better
/// dash. All in hp, as `seek` has them, a turn later worth `FADE` of it.
struct Goals {
    /// by turn from the one to come on and place: how likely the other is seen from there, and that times what the wait of its dash costs it then. Empty: only the pads
    found: Vec<Vec<[f32; 2]>>,
    /// what finding it is worth by itself
    find: f32,
    /// the pads worth going to, and which of them our feet can reach in the turns looked at (by bit in `Feet`)
    pads: Pads,
    near: Vec<usize>,
    /// by place, what looking out from there is worth
    looks: Vec<f32>,
    fades: Vec<f32>,
    /// by turn, the zone a goal has to be in
    within: Vec<i32>,
}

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
    goals: Goals,
    /// by turn and feet, the price from there on once it is known without the setups, which is the least it can be
    known: Vec<f32>,
    /// the same with them, and what the way brings that is taken off it
    ways: Vec<[f32; 2]>,
    /// what standing so opens, whatever pads we have had
    opens: Vec<f32>,
    /// asked from outside: by feet what it is worth to end so, and where they can be then
    ask: Option<&'a Ask<'a>>,
    ends: Vec<f32>,
    crowd: Vec<(u16, Wait, f32)>,
}

/// Step's waits (a slowed one is the longest) and dash's waits there are, and the pads kept apart.
const STEPS: usize = 4;
const DASHES: usize = 12;
const PADS: usize = 2;

impl Unseen<'_> {
    /// The cheapest way after each of `turns` (as [`crate::openings::stands`] has them, None: we can't make it) for as many turns as the picture reaches, or until
    /// all that is in the air is over. `theirs`: what their push and frost wait for now, as far as we know. `s`: for what is in the air. What a way brings is taken
    /// off its price: the pads, with `goals` all that the plan is after (`seek`).
    pub fn ways(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, goals: bool) -> Option<Vec<Option<Way>>> {
        let all = self.search(packs, s, me, turns, theirs, takes, |deep| self.to_reach(deep, goals), None, false, |_, _| true)?;
        Some(all.into_iter().map(|x| x.map(|x| x.0)).collect())
    }

    /// The same, each way told with the number of its turn as soon as it is there: first all those after which our weapons wait as after the first turn, then as after
    /// the next one that differs, and so on. It ends when `tell` says that nobody asks any more.
    #[allow(clippy::too_many_arguments)]
    pub fn ways_told(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, goals: bool, tell: impl FnMut(usize, Way) -> bool) {
        self.search(packs, s, me, turns, theirs, takes, |deep| self.to_reach(deep, goals), None, false, tell);
    }

    /// What the prices of [`Unseen::ways`] are made of: to be read, no bot chooses by it.
    pub fn priced(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, goals: bool) -> Option<Vec<Option<(Way, Parts)>>> {
        let all = self.search(packs, s, me, turns, theirs, takes, |deep| self.to_reach(deep, goals), None, true, |_, _| true)?;
        let sum = |on: Vec<(P, Waits, Parts)>| on.iter().fold([0.0; 8], |a: Parts, b| std::array::from_fn(|i| a[i] + b.2[i]));
        Some(all.into_iter().map(|x| x.map(|(way, on)| (way, sum(on)))).collect())
    }

    /// The best way after each of `turns` by what the asker says its end is worth. The rest as for [`Unseen::ways`].
    pub fn routes(&self, packs: &[Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, ask: &Ask) -> Option<Vec<Option<Route>>> {
        let all = self.search(packs, s, me, turns, theirs, takes, |deep| self.pads_only(deep), Some(ask), true, |_, _| true)?;
        let feet = |on: Vec<(P, Waits, Parts)>| on.into_iter().map(|x| (x.0, x.1)).collect();
        Some(all.into_iter().map(|x| x.map(|(w, on)| Route { danger: w.all + w.brings, gain: w.brings, first: w.first, way: feet(on) })).collect())
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn search<'a>(&'a self, packs: &'a [Pack], s: &State, me: usize, turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2], takes: Takes, goals: impl Fn(usize) -> Option<Goals>, ask: Option<&'a Ask<'a>>, whole: bool, mut tell: impl FnMut(usize, Way) -> bool) -> Option<Vec<Option<(Way, Vec<(P, Waits, Parts)>)>>> {
        let (t, m) = (self.t, self.t.m);
        let blind = self.blind_by_turn()?;
        let (air, slow) = t.facts.flying(&t.e, s, me);
        let deep = air.iter().map(|a| a.0.hits.len()).max().unwrap_or(0).clamp(PLAN, PLAN + 3);
        let there = (0..PLAN).map(|k| self.there(k, theirs)).collect();
        let radius = (0..deep as i32).map(|k| zone_radius_at(&t.e.rules, &t.e.map, self.tick + k - 1)).collect();
        let far = m.tiles.iter().map(|a| chebyshev(m.tile(*a), t.e.map.center)).collect();
        let goals = goals(deep)?;
        let size = deep * t.n * STEPS * DASHES << goals.near.len();
        let (known, ways, opens) = (vec![f32::NAN; size], vec![[f32::NAN; 2]; size], vec![f32::NAN; size >> goals.near.len()]);
        let ends = if ask.is_some() { vec![f32::NAN; size / deep] } else { Vec::new() };
        let crowd = ask.map_or(Vec::new(), |a| self.crowd(PLAN - 1, a.of));
        let mut w = Ways { u: self, packs, takes, there, blind, air, slow, radius, far, deep, goals, known, ways, opens, ask, ends, crowd };
        let from = m.place(m.tile_at(s.fighters[me].pos));
        // (what is known of the ways holds for turns after which our weapons wait alike: a shot now leaves more open later)
        let loads = |x: &Option<(P, (Waits, i32))>| x.map(|(_, (w, power))| ([w[3], w[4], w[5]], power));
        let mut kinds: Vec<_> = Vec::new();
        turns.iter().filter_map(loads).for_each(|x| if !kinds.contains(&x) { kinds.push(x) });
        let mut all: Vec<_> = turns.iter().map(|_| None).collect();
        for (n, kind) in kinds.into_iter().enumerate() {
            if n > 0 {
                w.ways.fill([f32::NAN; 2]);
                w.opens.fill(f32::NAN);
                if ask.is_some() {
                    w.known.fill(f32::NAN);
                    w.ends.fill(f32::NAN);
                }
            }
            for (i, (way, x)) in all.iter_mut().zip(turns).enumerate().filter(|x| loads(x.1 .1) == Some(kind)) {
                let (pos, stand) = (*x)?;
                let to = m.place(m.tile_at(pos));
                let [held, step, dash, ..] = stand.0.map(|w| w as i32);
                let (gain, had) = w.gain(0, None, (to, step, dash, held, 0));
                let feet = (to, step, dash, held, had);
                let sure = w.hit(0, to, to != from && held > 0) - gain;
                let [on, brings] = w.from(0, feet, &stand);
                let price = Way { all: sure + on, brings: gain + brings, first: w.open(0, feet, &stand) };
                if !tell(i, price) {
                    return None;
                }
                *way = Some((price, if whole { w.way(from, feet, &stand) } else { Vec::new() }));
            }
        }
        Some(all)
    }

    fn to_reach(&self, deep: usize, all: bool) -> Option<Goals> {
        let plan = if all { Some(self.reasons()?.plan()) } else { None };
        let looks = if plan == Some(Plan::Explore) { self.lookouts() } else { Vec::new() };
        Some(Goals { found: if all { self.found() } else { Vec::new() }, find: if plan == Some(Plan::Track) { FIND } else { 0.0 }, looks, ..self.pads_only(deep)? })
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

    fn pads_only(&self, deep: usize) -> Option<Goals> {
        let (t, at) = (self.t, self.nearly()?);
        let pads = self.pad_goals();
        let turns = |p: usize| t.facts.turns_to((t.m.tile_at(at.0), at.1), t.m.tile(t.m.tiles[pads.list[p].place])).max(pads.list[p].full);
        let mut near: Vec<usize> = (0..pads.list.len()).filter(|p| turns(*p) <= deep).collect();
        near.sort_by_key(|p| turns(*p));
        near.truncate(PADS);
        let within = (0..64).map(|k| zone_radius_at(&t.e.rules, &t.e.map, self.tick + k + 6)).collect();
        Some(Goals { found: Vec::new(), find: 0.0, pads, near, looks: Vec::new(), fades: (0..64).map(|k| FADE.powi(k)).collect(), within })
    }
}

impl Ways<'_, '_> {
    /// What hits us on this place in that turn. (A dash gets through.)
    fn hit(&self, k: usize, at: usize, dashed: bool) -> f32 {
        let tile = self.u.t.m.tiles[at] as usize;
        self.air.iter().filter(|a| !dashed && a.0.hits.get(k).is_some_and(|b| bit(b, tile))).map(|a| a.1).sum()
    }

    /// What turn `k` brings that ends so, from place `before` (None: from where we are, out of its sight), and the pads had with it: a pad that is full by then, and
    /// what of the places it can be comes into our sight.
    fn gain(&self, k: usize, before: Option<usize>, (at, _, dash, _, had): Feet) -> (f32, usize) {
        let g = &self.goals;
        let seen = before.and_then(|b| g.found.get(k - 1).map(|f| f[b][0])).unwrap_or(0.0);
        let (mut sum, mut had) = (self.met(k, seen, at, dash), had);
        for (b, p) in g.near.iter().enumerate() {
            let pad = &g.pads.list[*p];
            if pad.place == at && pad.full <= k + 1 && had >> b & 1 == 0 {
                // (asked from outside its end pays for the pad: here only what it loses by being had later than could be)
                (sum, had) = (sum + pad.brings[k + 1] - if self.ask.is_some() { pad.brings[self.soonest(*p)] } else { 0.0 }, had | 1 << b);
            }
        }
        (sum, had)
    }

    /// What it brings to come into its sight in turn `k` on this place, `before` of it seen the turn before already.
    fn met(&self, k: usize, before: f32, at: usize, dash: i32) -> f32 {
        let g = &self.goals;
        let Some([seen, costs]) = g.found.get(k).or(g.found.last()).map(|f| f[at]) else { return 0.0 };
        if seen <= before { 0.0 } else { (seen - before) * g.fades[k + 1] * (g.find + costs / seen - SPENT[dash.clamp(0, 12) as usize]) }
    }

    /// What is still to come of the goals from standing so after the last turn looked at.
    fn left(&self, (at, step, dash, held, had): Feet) -> f32 {
        let (g, t, last) = (&self.goals, self.u.t, self.deep - 1);
        // (as `Unseen::plans`: it comes into sight where we stay, or if that is worth more where we go; a dash is only worth its wait)
        let sees = g.found.get(last).map_or(0.0, |f| f[at][0]);
        let (mut stays, mut before) = (0.0, sees);
        for k in self.deep..g.found.len() {
            stays += self.met(k, before, at, (dash - (k - last) as i32).max(0));
            before = before.max(g.found[k][at][0]);
        }
        let then = (t.m.tiles[at], t.near(step.min(1), if held > 0 { dash } else { 12 }, held > 0));
        let turns = |a: usize| last + 1 + t.facts.turns_to(then, t.m.tile(t.m.tiles[a]));
        let open = |a: usize, k: usize| k < 64 && self.far[a] <= g.within[k];
        let goes = (0..t.n).filter(|a| g.find > 0.0 && g.found.last().is_some_and(|f| f[*a][0] > sees)).filter_map(|a| {
            let k = turns(a);
            open(a, k).then(|| self.met((k - 1).min(62), sees, a, dash - (k - 1 - last) as i32))
        }).fold(stays, f32::max);
        let had: usize = g.near.iter().enumerate().filter(|x| had >> x.0 & 1 != 0).map(|x| 1 << x.1).sum();
        let look = g.looks.iter().enumerate().map(|(a, hp)| (a, hp, turns(a))).filter(|x| open(x.0, x.2)).map(|(_, hp, k)| hp * g.fades[k]);
        goes + look.fold(g.pads.rounds(had, |p| turns(g.pads.list[p].place)), f32::max)
    }

    /// The turn in which our feet can have this pad at the soonest.
    fn soonest(&self, p: usize) -> usize {
        let (t, pad, at) = (self.u.t, &self.goals.pads.list[p], self.u.nearly().unwrap());
        t.facts.turns_to((t.m.tile_at(at.0), at.1), t.m.tile(t.m.tiles[pad.place])).max(pad.full).min(pad.still.len() - 1)
    }

    /// What the asker says it is worth to end so, over where they can be. A pad had on the way counts for as much as it is likely to have been there still.
    fn end(&mut self, ask: &Ask, feet: Feet, stand: &(Waits, i32)) -> f32 {
        let place = self.place(0, feet);
        if self.ends[place].is_nan() {
            let (near, (waits, power)) = (&self.goals.near, self.mine(self.deep - 1, feet, stand));
            self.ends[place] = (0..1usize << near.len()).filter(|got| got & !feet.4 == 0).map(|got| {
                let (mut chance, mut had) = (1.0, 0);
                for (b, p) in near.iter().enumerate().filter(|x| feet.4 >> x.0 & 1 != 0) {
                    let (pad, there) = (&self.goals.pads.list[*p], got >> b & 1 != 0);
                    let still = pad.still[self.soonest(*p)];
                    chance *= if there { still } else { 1.0 - still };
                    had |= (there as u32) << pad.pad;
                }
                if chance < 0.01 {
                    return 0.0;
                }
                let end = |their, their_wait| End { after: self.deep, tile: self.u.t.m.tiles[feet.0], waits, power, had, their, their_wait };
                chance * self.crowd.iter().map(|(b, w, p)| p * (ask.worth)(&end(*b, *w))).sum::<f32>()
            }).sum();
        }
        self.ends[place]
    }

    /// The price without the setups of standing so after turn `k`, and what is still to come of the goals, which is off it.
    fn bare(&mut self, k: usize, feet: Feet, stand: &(Waits, i32)) -> (f32, f32) {
        let (t, (at, step, dash, held, _)) = (self.u.t, feet);
        let wait = t.near(step.min(1), dash, held > 0);
        // (after the last turn what the zone takes from there on at the least, and what is left of the goals)
        let left = match self.ask.filter(|_| k + 1 == self.deep) {
            Some(ask) => self.end(ask, feet, stand),
            None if k + 1 == self.deep => self.left(feet),
            None => 0.0,
        };
        let zone = if k + 1 == self.deep && self.ask.is_none() { t.zone_from(self.u.tick + k as i32, at, wait) } else if self.far[at] > self.radius[k] { t.e.rules.zone.damage_base as f32 } else { 0.0 };
        (zone + self.blind.get(k).map_or(0.0, |b| b[at * t.w + wait]) - left, left)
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
        ((((k * self.u.t.n + at) * STEPS + step.min(STEPS as i32 - 1) as usize) * DASHES + dash.min(DASHES as i32 - 1) as usize) << self.goals.near.len()) + had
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
            let (gain, had) = self.gain(k, Some(at), (to, step, dash, held, had));
            let dashes = if kind == 2 && self.goals.found.is_empty() && self.ask.is_none() { DASH } else { 0.0 };
            Some((self.hit(k, to, kind == 2) + dashes - gain, gain, (to, step, dash, held, had)))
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
        let stands = place >> self.goals.near.len();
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

    /// How we stand after each turn of the cheapest way that begins with standing so after the first, from place `from`, and what each turn's price is made of.
    fn way(&mut self, from: usize, first: Feet, stand: &(Waits, i32)) -> Vec<(P, Waits, Parts)> {
        let (m, mut way, mut feet) = (self.u.t.m, Vec::new(), first);
        let (mut before, mut gain) = (from, self.gain(0, None, (first.0, first.1, first.2, first.3, 0)).0);
        loop {
            let (k, (at, step, dash, held, _)) = (way.len(), feet);
            // (only a dash moves us and then holds us)
            let dashed = at != before && held > 0;
            let mine = self.mine(k, feet, stand);
            let open = self.u.opens_to(self.packs, &self.there[k.min(PLAN - 1)], m.tiles[at], &mine);
            let blind = self.blind.get(k).map_or(0.0, |b| b[at * self.u.t.w + self.u.t.near(step.min(1), dash, held > 0)]);
            let (bare, left) = self.bare(k, feet, stand);
            let dashes = if k > 0 && dashed && self.goals.found.is_empty() && self.ask.is_none() { DASH } else { 0.0 };
            way.push((m.tile(m.tiles[at]), mine.0, [self.takes.of(true, step) * open[0], self.takes.of(false, step) * open[1], blind, self.hit(k, at, dashed), bare + left - blind, dashes, gain, left]));
            let Some((_, _, on)) = self.next(k, feet, stand) else { return way };
            gain = self.gain(k + 1, Some(at), (on.0, on.1, on.2, on.3, feet.4)).0;
            (before, feet) = (at, on);
        }
    }
}

/// What a dash later on costs beside where it ends, where that is not counted with the goals: being without it at the next time in sight, which comes in the ticks
/// it takes in about half of them.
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
            (u.fires, u.pads) = (0.0, vec![9999; e.map.pads.len()]);
            let turns: Vec<_> = (0..GOS).map(turn_of).collect();
            let after = stands(&e, t.m, s, 0, &turns);
            (u.ways(&[], s, 0, &after, [0, 0], none, false).unwrap(), after)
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
        (u.fires, u.pads) = (0.0, vec![9999; e.map.pads.len()]);
        let turns: Vec<_> = (0..GOS).map(turn_of).collect();
        let after = stands(&e, t.m, &s, 0, &turns);
        let ways = u.ways(&[], &s, 0, &after, [0, 0], none, false).unwrap();
        // (with the dash ready: now for nothing beside the dash itself, later for what a dash costs)
        assert_eq!(ways[0].unwrap().all, DASH);
        assert!((9..GOS).any(|g| ways[g].is_some_and(|w| w.all == 0.0)));
    }

    /// A full pad under our step is taken now, not a turn later, however often we look; and with hp low a health pad just outside the zone is still worth the way.
    #[test]
    fn pads_are_on_the_way() {
        let e = Engine::shipped("columns-21");
        let facts = Facts::of_feet(&e);
        let t = Tables::new(&e, &facts, vec![0.0; crate::habits::WEIGHTS]);
        let none = Takes { seen: 0.0, hidden: 0.0, slowed: 0.0 };
        let mut looked = 0;
        for (p, pad) in e.map.pads.iter().enumerate() {
            for g in 1..9 {
                let mut s = e.new_match(1);
                s.tick = 50;
                // (where we come from: the tile from which this step ends on the pad)
                let Some(from) = t.m.tiles.iter().find(|a| t.m.alone(**a, g) == t.m.tile_at(pad.pos) && **a != t.m.tile_at(pad.pos)) else { continue };
                (s.fighters[0].pos, s.fighters[0].hp) = (t.m.tile(*from), 60);
                s.fighters[1].pos = t.m.tile(*t.m.tiles.iter().max_by_key(|a| chebyshev(t.m.tile(**a), pad.pos)).unwrap());
                let mut u = Unseen::new(&t);
                u.told(&View::from_state(&e, &s, 0));
                (u.fires, u.pads) = (0.0, vec![9999; e.map.pads.len()]);
                u.pads[p] = 0;
                let turns: Vec<_> = (0..GOS).map(turn_of).collect();
                let ways = u.ways(&[], &s, 0, &stands(&e, t.m, &s, 0, &turns), [0, 0], none, false).unwrap();
                let (on, stay) = (ways[g].unwrap().all, ways[0].unwrap().all);
                assert!(on < 0.0 && on < stay, "{p} {g}: {on} {stay}");
                // (nothing is open: all there is to the price is what the pad brings)
                assert!((on + ways[g].unwrap().brings).abs() < 1e-3, "{:?}", ways[g]);
                looked += 1;
            }
        }
        assert!(looked > 8, "{looked}");
        // (the closing zone: with two rings to go outside it the way costs more than half of what a health pad brings, inside nothing)
        let p = e.map.pads.iter().position(|p| p.kind == crate::map::PadKind::Health).unwrap();
        let rings = |tick: i32| chebyshev(e.map.pads[p].pos, e.map.center) - zone_radius_at(&e.rules, &e.map, tick);
        let mut s = e.new_match(1);
        let worth = |s: &mut State, tick: i32| {
            s.tick = tick;
            (s.fighters[0].pos, s.fighters[0].hp) = (e.map.spawns[0], 30);
            let mut u = Unseen::new(&t);
            u.told(&View::from_state(&e, s, 0));
            u.pads = vec![9999; e.map.pads.len()];
            u.pads[p] = 0;
            let pads = u.pad_goals();
            (pads.list[0].brings[1], pads.list[0].worth[1])
        };
        for tick in [(200..500).find(|k| rings(*k + 10) == 0), (200..500).find(|k| rings(*k) == 1), (200..500).find(|k| rings(*k) == 2)].into_iter().flatten() {
            let (brings, net) = worth(&mut s, tick);
            println!("tick {tick}, {} rings outside: brings {brings:.1}, worth {net:.1}", rings(tick));
            assert!(if rings(tick) <= 0 && rings(tick + 10) <= 0 { net == brings } else { net < brings });
        }
    }

    /// Asked from outside, a way ends where the asker says it is worth most, and a pad had on it is told to it.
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
