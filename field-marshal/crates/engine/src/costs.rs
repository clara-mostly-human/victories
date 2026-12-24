//! What each move of a fighter costs in hits to come, in hp: the one scale on which a search weighs
//! wall pushes, shots and frost against each other and against what its own attack gains.
//!
//! The geometry is exact (`stayout`, `movemap::dangers`): which moves surely stay out, which leave a
//! way out of what is in the air. How often what is left open is then punished is counted from ladder
//! games on columns-21, 4,187 of them against everybody and 473 against songbird.

use crate::movemap::dangers::{Dodge, Threat, Ways};
use crate::movemap::GOS;
use crate::state::{State, NO_BUFF};
use crate::stayout::{between, StayOut};
use crate::Engine;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// How often a shot fired in the same turn hit, by how open the move left the fighter to one
/// (`Dodge::open`), where the two saw each other: 355,000 turns with the other's gun ready.
const HIT_SEEN: [(f32, f32); 12] =
    [(0.0, 0.0), (0.024, 0.024), (0.049, 0.05), (0.069, 0.072), (0.116, 0.13), (0.149, 0.19), (0.25, 0.25), (0.35, 0.29), (0.46, 0.32), (0.65, 0.47), (0.855, 0.74), (1.0, 0.84)];
/// The same where they did not, against songbird, which fires in 46% of those turns (the others in 11%).
const HIT_HIDDEN: [(f32, f32); 8] = [(0.0, 0.0), (0.02, 0.014), (0.048, 0.017), (0.09, 0.045), (0.15, 0.068), (0.25, 0.11), (0.47, 0.14), (1.0, 0.28)];
/// How often what was in the air hit after a move that gave up the last way out of it (10,350 of them).
const NO_WAY_OUT: f32 = 0.96;

/// By move (`movemap::GOS`), in hp.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Costs {
    /// wall pushes that can be forced or guessed from where it leads
    pub push: [f32; GOS],
    /// shots the other may fire in this turn
    pub shot: [f32; GOS],
    /// shots and blasts in the air that it no longer gets out of the way of
    pub air: [f32; GOS],
}

pub struct Prices {
    stay: &'static StayOut,
    dodge: Dodge<'static>,
    shots: Ways,
}

impl Prices {
    fn new(e: &Engine) -> Option<Prices> {
        let stay = StayOut::of(e)?;
        let dodge = Dodge::new(Box::leak(Box::new(e.clone())), &stay.m);
        let shots = dodge.shots();
        Some(Prices { stay, dodge, shots })
    }

    /// The ones for this engine's map and rules, worked out once (some seconds) and kept.
    pub fn of(e: &Engine) -> Option<&'static Prices> {
        Prices::slot(e).get_or_init(|| Prices::new(e)).as_ref()
    }

    /// The same if they are there already: a bot does not wait for them in a match.
    pub fn ready(e: &Engine) -> Option<&'static Prices> {
        Prices::slot(e).get()?.as_ref()
    }

    fn slot(e: &Engine) -> &'static OnceLock<Option<Prices>> {
        static ALL: OnceLock<Mutex<HashMap<(String, String), &'static OnceLock<Option<Prices>>>>> = OnceLock::new();
        let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
        *all.entry((e.map.name.clone(), e.rules.hash.clone())).or_insert_with(|| Box::leak(Box::default()))
    }

    /// What the moves of fighter `i` cost in the turn of `s`; 0 for one it does not have.
    pub fn costs(&self, e: &Engine, s: &State, i: usize) -> Costs {
        // (where no sure move keeps up with the zone there is nothing to weigh the others against)
        let push = if self.stay.keeps(e, s, i) != 0 { self.stay.price(s, i) } else { [0.0; GOS] };
        Costs { push, shot: self.shot(e, s, i), air: self.air(e, s, i) }
    }

    /// A hit of the other's for `hp` as it would be taken now: more with the power-up.
    fn hp(e: &Engine, s: &State, other: usize, hp: i32) -> f32 {
        let power = e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| s.fighters[other].power_until != NO_BUFF);
        hp as f32 * power.map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32)
    }

    fn shot(&self, e: &Engine, s: &State, i: usize) -> [f32; GOS] {
        let o = 1 - i;
        if s.fighters[o].cd_attack[self.dodge.gun] > 0 {
            return [0.0; GOS];
        }
        let sees = crate::observe::can_see(&e.rules, &e.map, s.fighters[i].pos, s.fighters[o].pos);
        let table: &[(f32, f32)] = if sees { &HIT_SEEN } else { &HIT_HIDDEN };
        let hp = Prices::hp(e, s, o, e.rules.attacks[self.dodge.gun].damage);
        self.dodge.open(&self.shots, s, i).map(|x| x.map_or(0.0, |x| hp * between(table, x)))
    }

    fn air(&self, e: &Engine, s: &State, i: usize) -> [f32; GOS] {
        let (d, o) = (&self.dodge, 1 - i);
        let shots = s.projectiles().iter().filter(|p| p.owner as usize == o).map(|p| (d.shot(p), p.damage));
        let blasts = s.areas().iter().filter(|a| a.owner as usize == o).map(|a| (d.blast(a, s.tick), a.damage));
        let threats: Vec<(Threat, i32)> = shots.chain(blasts).collect();
        let mut out = [0.0f32; GOS];
        if threats.is_empty() {
            return out;
        }
        // each alone, but slowed by every blast there is
        let slow = d.slowing(s, i);
        for (t, hp) in &threats {
            let clear = d.gets_out_after(s, i, &t.clone().with(&slow));
            (0..GOS).filter(|g| clear[*g] == Some(false)).for_each(|g| out[g] += NO_WAY_OUT * Prices::hp(e, s, o, *hp));
        }
        // out of the way of each, but not of all together: the least of them
        if threats.len() > 1 {
            let least = threats.iter().map(|t| t.1).min().unwrap();
            let clear = d.gets_out_after(s, i, &d.in_the_air(s, i));
            for (hp, _) in out.iter_mut().zip(&clear).filter(|(hp, c)| **c == Some(false) && **hp == 0.0) {
                *hp = NO_WAY_OUT * Prices::hp(e, s, o, least);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::position;
    use crate::state::{Projectile, FState};
    use crate::step::fired;

    #[test]
    fn a_shot_about_to_hit_costs_its_hp_where_a_move_stays_in_its_way() {
        let e = Engine::shipped("columns-21");
        let p = Prices::of(&e).unwrap();
        let ready = p.stay.m.waits[0];
        let gun = p.dodge.gun;
        let (mut some, mut open) = (0, 0);
        for (n, &a) in p.stay.m.tiles.iter().enumerate().step_by(3) {
            for &b in p.stay.m.tiles.iter().skip(n % 7).step_by(13).filter(|b| **b != a) {
                let (a, b) = (p.stay.m.tile(a), p.stay.m.tile(b));
                let mut s = position(&e, [a, b], [ready, ready]);
                let c = p.costs(&e, &s, 0);
                // nothing in the air; a gun that is ready costs something somewhere or nowhere, one that is not nothing
                assert_eq!(c.air, [0.0; GOS]);
                assert!(c.shot.iter().all(|x| (0.0..=0.84 * 12.0).contains(x)), "{c:?}");
                open += c.shot.iter().any(|x| *x > 0.0) as i32;
                s.fighters[1].cd_attack[gun] = 3;
                assert_eq!(p.costs(&e, &s, 0).shot, [0.0; GOS]);
                let aim = [a[0] - b[0], a[1] - b[1]];
                if crate::geom::chebyshev(a, b) > 4 || !e.map.has_line_of_sight(a, b) {
                    continue;
                }
                (s.projectiles[0], s.n_projectiles) = (Projectile { id: 5, owner: 1, attack: gun as u8, damage: 12, ..fired(&e.rules, gun, b, aim).unwrap() }, 1);
                let c = p.costs(&e, &s, 0);
                // a dash can't be hit in its tick, standing still in its line can
                assert!((c.air[0] - 0.96 * 12.0).abs() < 1e-3 || c.air[0] == 0.0, "{c:?}");
                some += (c.air[0] > 0.0 && c.air.iter().any(|x| *x == 0.0)) as i32;
                // twice the shot, half as much again with the power-up
                s.fighters[1].power_until = 99;
                assert!(p.costs(&e, &s, 0).air.iter().zip(&c.air).all(|(x, y)| (x - 1.5 * y).abs() < 1e-3));
                // whoever cannot act cannot give up a way out either: all it has is standing still
                (s.fighters[0].state, s.fighters[0].state_end) = (FState::Stunned, s.tick + 2);
                assert!(p.costs(&e, &s, 0).air[1..].iter().all(|x| *x == 0.0));
            }
        }
        assert!(some > 50 && open > 500, "{some} {open}");
    }
}
