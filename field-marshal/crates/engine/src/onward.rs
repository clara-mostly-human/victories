//! Games played on from a position by habit: both sides move as they usually do, and use their weapons as often as they usually do there, all by the rules of the
//! game. Many of them after each of our ways say what the way brings where the look many ticks ahead has to go by averages.

use crate::crossing::onepass::{oneturn::{near_waits, taken, wait_nr}, OnePass};
use crate::geom::{chebyshev, P};
use crate::habits::may;
use crate::movemap::{turn_of, wait_of, Wait, GOS};
use crate::observe::can_see;
use crate::pvsearch::Rng;
use crate::rules::AttackKind;
use crate::setupbook::{waits, weapons};
use crate::shots::shortest;
use crate::state::State;
use crate::step::{fly_on, zone_radius_at};
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

pub struct Onward<'a> {
    pub o: &'a OnePass<'a>,
    pub e: &'a Engine,
    /// how much a move is made more often for each hp the settled tables say it brings
    pub pull: f32,
    near: Vec<u8>,
}

/// What a shot on its way is worth that hits at one of the next two ticks if the other stays: it mostly doesn't.
const ON_ITS_WAY: f32 = 0.2;
/// How often a move is still made that ends in a shot, as a share of what it is without one.
const INTO: f32 = 0.04;

impl<'a> Onward<'a> {
    pub fn new(o: &'a OnePass<'a>, e: &'a Engine, pull: f32) -> Onward<'a> {
        Onward { o, e, pull, near: near_waits(o.c.m) }
    }

    /// Our turn `first` and one drawn for the other, then `ticks` - 1 more turns of both: the hp dealt less those taken after each of `marks`, and what the settled tables
    /// say of the end, for us less for them.
    pub fn once(&self, s: &State, x: usize, first: RawTurn, ticks: usize, marks: &[usize], rng: &mut Rng) -> (Vec<f32>, f32) {
        let (mut n, mut sum, mut out) = (*s, 0, Vec::with_capacity(marks.len()));
        for t in 1..=ticks {
            if n.result.is_none() {
                let mut turns = self.turns(&n, rng);
                if t == 1 {
                    turns[x] = first;
                }
                let was = n.fighters.map(|f| f.hp);
                self.e.step(&mut n, &turns);
                let lost = [0, 1].map(|i| was[i] - n.fighters[i].hp);
                sum += lost[1 - x] - lost[x];
            }
            if marks.contains(&t) {
                out.push(sum as f32);
            }
        }
        let end = if n.result.is_none() && n.fighters.iter().all(|f| f.alive) { let [us, them] = self.o.parts_by(self.e, &n, x, &self.near).map(|p| p.iter().sum::<f32>()); us - them } else { 0.0 };
        (out, end)
    }

    fn turns(&self, s: &State, rng: &mut Rng) -> [RawTurn; 2] {
        let odds = [0, 1].map(|i| self.odds(s, i));
        [0, 1].map(|i| {
            let mut at = rng.unit() as f32;
            let go = odds[i].iter().find(|q| { at -= q.1; at < 0.0 }).unwrap_or(&odds[i][0]).0;
            RawTurn { attack: self.weapon(s, i, self.o.c.landing(go, s.fighters[i].pos), &odds[1 - i], rng), ..turn_of(go) }
        })
    }

    /// How often fighter `i` makes each of its moves: by the tiles and the dashes, and seldom into a shot, a frost or the zone.
    fn odds(&self, s: &State, i: usize) -> Vec<(usize, f32)> {
        let (e, c, f) = (self.e, self.o.c, &s.fighters[i]);
        let can = [1, 9].iter().enumerate().map(|(k, g)| (may(e, s, i, *g) as usize) << k).sum::<usize>();
        // (whether it can go one way says nothing of the others: a wall may be there)
        let wait = wait_of(s, i);
        let can = if wait.held > 0 { 0 } else { can | (wait.step == 0) as usize | ((wait.dash == 0) as usize) << 1 };
        if can == 0 {
            return vec![(0, 1.0)];
        }
        let [a, b] = [i, 1 - i].map(|k| c.m.place(c.m.tile_at(s.fighters[k].pos)));
        let odds = &self.o.odds[(wait_of(s, 1 - i).dash == 0) as usize];
        // (where a shot of the other's is this tick and the next two)
        let mut shots: Vec<[Vec<P>; 3]> = Vec::new();
        for p in s.projectiles().iter().filter(|p| p.owner as usize != i) {
            let (mut p, mut way, mut on) = (*p, [const { Vec::new() }; 3], true);
            for t in way.iter_mut() {
                if on {
                    on = fly_on(&e.map, &mut p, t);
                }
            }
            shots.push(way);
        }
        // (what the tables make of the places after it, the other where it is now)
        let kinds = weapons(e);
        let mix = (self.pull > 0.0).then(|| self.o.settled.mix([i, 1 - i].map(|k| waits(s, k, &kinds).1)));
        let theirs = wait_nr(&self.near, wait_of(s, 1 - i)) as usize;
        let worth = |g: usize, to: usize| mix.as_ref().map_or(0.0, |mix| {
            let w = Wait { step: if (1..9).contains(&g) { e.rules.move_cooldown - 1 } else { (wait.step - 1).max(0) }, dash: if g > 8 { e.rules.dash_cooldown - 1 } else { (wait.dash - 1).max(0) }, held: if g > 8 { e.rules.dash_recovery } else { 0 } };
            let (get, lose) = self.o.settled.at(c.number((to, wait_nr(&self.near, w) as usize), (b, theirs)), mix);
            get - lose
        });
        let stays = worth(0, a);
        let mut out: Vec<(usize, f32)> = (0..GOS).filter_map(|g| {
            let q = odds.of(b, can, g)[a];
            if q <= 0.0 {
                return None;
            }
            let place = c.to[g][a] as usize;
            let to = c.m.tile(c.m.tiles[place]);
            let mut q = q * if self.pull > 0.0 { (self.pull * (worth(g, place) - stays)).clamp(-6.0, 6.0).exp() } else { 1.0 };
            for way in &shots {
                // (nothing hits a fighter in the turn it dashes; after a step it can't step on the next tick)
                if g < 9 && way[0].contains(&to) || g > 0 && way[1].contains(&to) || g == 0 && way[1].contains(&to) && f.cd_move > 1 {
                    q *= INTO;
                }
            }
            for a in s.areas().iter().filter(|a| a.owner as usize != i && chebyshev(a.pos, to) <= a.radius) {
                q *= (-(a.damage as f32) / 4.0 / (a.explodes_tick - s.tick + 1).max(1) as f32).exp();
            }
            if chebyshev(to, e.map.center) > zone_radius_at(&e.rules, &e.map, s.tick + 2) {
                q *= 0.3;
            }
            Some((g, q))
        }).collect();
        let all: f32 = out.iter().map(|q| q.1).sum();
        if all <= 0.0 {
            return vec![(0, 1.0)];
        }
        out.iter_mut().for_each(|q| q.1 /= all);
        out
    }

    /// The weapon fighter `i` uses in this turn that ends on `to`, the other moving by `odds`.
    fn weapon(&self, s: &State, i: usize, to: P, odds: &[(usize, f32)], rng: &mut Rng) -> AttackIn {
        let (e, c, kinds) = (self.e, self.o.c, weapons(self.e));
        let (wait, other) = (waits(s, i, &kinds).0, s.fighters[1 - i].pos);
        if wait[0] > 0 || !can_see(&e.rules, &e.map, to, other) {
            return AttackIn::None;
        }
        let place = |p: P| c.m.place(c.m.tile_at(p));
        let w = wait_of(s, 1 - i);
        let near = c.m.waits.iter().position(|k| *k == Wait { step: w.step.min(1), dash: w.dash, held: 0 }).unwrap_or(0);
        let at = (place(to) * c.m.tiles.len() + place(other)) * c.m.n_waits() + near;
        let named = |k: usize, target: TargetIn| AttackIn::Named { attack: kinds[k] as u8, target };
        if wait[4] == 0 && chebyshev(to, other) <= 1 {
            let mut n = *s;
            n.fighters[i].pos = to;
            let mut turns = [RawTurn::IDLE; 2];
            turns[i].attack = named(1, TargetIn::Missing);
            e.step(&mut n, &turns);
            if (rng.unit() as f32) < taken((s.fighters[1 - i].hp - n.fighters[1 - i].hp) as f32) {
                return named(1, TargetIn::Missing);
            }
        }
        if wait[3] == 0 && (rng.unit() as f32) < self.o.hot.of(1, 0, at).used {
            let mut lands: Vec<(usize, f32)> = Vec::new();
            for (h, q) in odds.iter().filter(|q| q.0 < 9) {
                let b = place(c.landing(*h, other));
                match lands.iter_mut().find(|l| l.0 == b) {
                    Some(l) => l.1 += q,
                    None => lands.push((b, *q)),
                }
            }
            let mut best = (0.0, None);
            for (b, q) in &lands {
                let tile = c.m.tile(c.m.tiles[*b]);
                if *q < 0.05 || tile == to {
                    continue;
                }
                let d = shortest([tile[0] - to[0], tile[1] - to[1]]);
                let way = c.flies(e, kinds[0], to, d);
                let hits: f32 = lands.iter().map(|(b, q)| { let on = |t: &Vec<u16>| t.contains(&(*b as u16)); q * if on(&way[0]) { 1.0 } else if way[1..4].iter().any(on) { ON_ITS_WAY } else { 0.0 } }).sum();
                if hits > best.0 {
                    best = (hits, Some(d));
                }
            }
            if let Some(d) = best.1 {
                return named(0, TargetIn::Tile([to[0] + d[0], to[1] + d[1]]));
            }
        }
        if let AttackKind::Area { range, .. } = e.rules.attacks[kinds[2]].kind {
            if wait[5] == 0 && chebyshev(to, other) <= range && (rng.unit() as f32) < self.o.hot.of(1, 2, at).used {
                return named(2, TargetIn::Tile(other));
            }
        }
        AttackIn::None
    }
}
