//! Staying out of wall pushes: which moves of a fighter surely keep it where no wall push can be
//! forced on it, whatever the other does with its feet.
//!
//! From the movement map (`movemap`): the positions the pushed side surely stays out from for
//! [`AHEAD`] ticks, worked backwards with both fighters moving at once, for every wait the other's
//! push can have. A move is *sure* when every reply of the other leads to such a position again.
//! Weapons, hp, pads and the zone are not looked at: this is laid over a search, which weighs those.

use crate::geom::{add, chebyshev, octant, DIR_VEC};
use crate::movemap::{wait_of, Layer, MoveMap, GOS};
use crate::rules::AttackKind;
use crate::state::State;
use crate::Engine;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// How many ticks ahead of the push coming ready the set is worked out. It stops changing on the
/// shipped maps well before.
pub const AHEAD: usize = 40;

/// How many ticks ahead the zone is looked at: about as long as a step out of its first ring to the next takes.
const ZONE_AHEAD: i32 = 24;

/// Moves as bits: 0 standing still, 1 to 8 the steps, 9 to 16 the dashes (`movemap::GOS`).
pub type Gos = u32;

/// What a turn does with its feet, as `movemap` numbers it.
pub fn go_of(t: &crate::RawTurn) -> usize {
    use crate::turn::DirIn;
    match (t.mv, t.dash) {
        (DirIn::Dir(d), DirIn::None) => 1 + d as usize,
        (DirIn::None, DirIn::Dir(d)) => 9 + d as usize,
        _ => 0,
    }
}

/// How much more often than after a sure move a wall push landed within 5 ticks after one that was not
/// sure, by the share of the other's replies that leave the mover lost: 2.3 million turns of 4,187
/// ladder games on columns-21 (Nov 25 to Dec 22 2026), both sides.
const CAUGHT: [(f32, f32); 7] = [(0.0, 0.07), (0.08, 0.14), (0.12, 0.23), (0.17, 0.30), (0.25, 0.34), (0.37, 0.36), (1.0, 0.36)];
/// What a wall push took in those games, in hp: 5 and 10, half as much again with the power-up.
const TAKES: f32 = 17.0;

pub struct StayOut {
    m: MoveMap,
    /// which attack the push is
    burst: usize,
    /// by the push's wait at the start of a turn, the positions that turn has to end in (the
    /// pushed side first)
    after: Vec<Layer>,
    /// the same for the positions in which the other can force the push (the pusher first)
    caught: Vec<Layer>,
}

impl StayOut {
    /// None for rules without a push.
    pub fn new(e: &Engine) -> Option<StayOut> {
        let (burst, tiles, cooldown) = e.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind {
            AttackKind::Burst { push } => Some((i, push, a.cooldown)),
            _ => None,
        })?;
        let m = MoveMap::new(e, |_| true);
        // a tick ends with the other beside it, a wall or the edge within the push's reach behind it.
        // (one that dashed in the tick cannot be hit in it; the other may dash and push in one turn)
        let hit = m.layer(|a, b, wa, _| {
            let (d, mut p) = (octant(b, a).unwrap(), a);
            chebyshev(a, b) == 1 && wa.held == 0 && (0..tiles).any(|_| {
                let wall = e.map.step_blocked(p, d);
                p = add(p, DIR_VEC[d as usize]);
                wall
            })
        });
        let clear = m.outside(&hit);
        let lands = m.swapped(&hit);
        let (mut out, mut force) = (clear.clone(), lands.clone());
        for _ in 0..AHEAD {
            out = m.back(None, Some(&clear), &out);
            force = m.back(Some(&lands), None, &force);
        }
        // a turn that starts with the push ready ends in `out`, one that starts with it p ticks away
        // in what leads there in p - 1 turns in which nothing can happen
        let mut after = vec![out.clone(), m.back(None, None, &out)];
        let mut caught = vec![force.clone(), m.back(None, None, &force)];
        for p in 2..=cooldown as usize {
            after.push(m.back(None, None, &after[p - 1]));
            caught.push(m.back(None, None, &caught[p - 1]));
        }
        Some(StayOut { m, burst, after, caught })
    }

    /// The one for this engine's map and rules, worked out once (about a second) and kept.
    pub fn of(e: &Engine) -> Option<&'static StayOut> {
        StayOut::slot(e).get_or_init(|| StayOut::new(e)).as_ref()
    }

    /// The same if it is there already: a bot does not wait for it in a match.
    pub fn ready(e: &Engine) -> Option<&'static StayOut> {
        StayOut::slot(e).get()?.as_ref()
    }

    fn slot(e: &Engine) -> &'static OnceLock<Option<StayOut>> {
        static ALL: OnceLock<Mutex<HashMap<(String, String), &'static OnceLock<Option<StayOut>>>>> = OnceLock::new();
        let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
        *all.entry((e.map.name.clone(), e.rules.hash.clone())).or_insert_with(|| Box::leak(Box::default()))
    }

    /// The position as the map has it: both tiles, both waits, and the wait of the other's push. None:
    /// fighter `i` is slowed or cannot act.
    ///
    /// The other may be slowed or stunned: it is taken as if it were not, which only makes it
    /// quicker than it is, so what is sure stays sure.
    fn at(&self, s: &State, i: usize) -> Option<(u16, u16, usize, usize, usize)> {
        let (me, them) = (&s.fighters[i], &s.fighters[1 - i]);
        let (mine, theirs) = (wait_of(s, i), wait_of(s, 1 - i));
        if mine.held > 0 || me.pos == them.pos {
            return None;
        }
        let wa = self.m.wait(mine.step, mine.dash)?;
        let wb = self.m.waits.iter().position(|w| *w == theirs).or_else(|| self.m.wait(theirs.step.clamp(0, 1), theirs.dash))?;
        Some((self.m.tile_at(me.pos), self.m.tile_at(them.pos), wa, wb, (them.cd_attack[self.burst].max(0) as usize).min(self.after.len() - 1)))
    }

    /// The moves of fighter `i` in `s` that surely stay out. None: it is not to be said (`at`). No
    /// bits: no move is sure, it can be caught or already is.
    pub fn sure(&self, s: &State, i: usize) -> Option<Gos> {
        let (a, b, wa, wb, p) = self.at(s, i)?;
        Some(self.m.choices(&self.after[p], a, b, wa, wb).filter(|c| c.escapes == 0).fold(0, |l, c| l | 1 << c.go))
    }

    /// The sure moves that also leave time to walk along with the zone: at every tick from this one to
    /// `ZONE_AHEAD` on, no farther out than the zone then reaches and the steps there is time for until
    /// then. No bits: none does both, or it is not to be said.
    ///
    /// Late in a match the zone is so small that nobody in it surely stays out of a push. A fighter held
    /// to the sure moves alone walks out of it.
    pub fn keeps(&self, e: &Engine, s: &State, i: usize) -> Gos {
        let Some((a, b, ..)) = self.at(s, i) else { return 0 };
        let sure = self.sure(s, i).unwrap_or(0);
        let reach = (0..ZONE_AHEAD)
            .map(|k| if k == 0 { s.zone_radius } else { crate::step::zone_radius_at(&e.rules, &e.map, s.tick + k - 1) } + k / e.rules.move_cooldown.max(1))
            .min()
            .unwrap();
        (0..GOS).filter(|g| sure >> g & 1 != 0 && chebyshev(self.m.tile(self.m.after(a, b, *g, 0).0), e.map.center) <= reach).fold(0, |l, g| l | 1 << g)
    }

    /// What each move of fighter `i` in `s` costs in wall pushes to come, in hp, as they came on the
    /// ladder (`CAUGHT`): nothing for a sure one, else the more the more of the other's replies leave
    /// it where the push can be forced.
    pub fn price(&self, s: &State, i: usize) -> [f32; GOS] {
        let mut out = [0.0; GOS];
        let Some((a, b, wa, wb, p)) = self.at(s, i) else { return out };
        for c in self.m.choices(&self.after[p], a, b, wa, wb).filter(|c| c.escapes > 0) {
            let wa2 = self.m.may(a, wa, c.go).unwrap();
            let lost = (0..GOS).filter(|&r| self.m.may(b, wb, r).is_some_and(|wb2| {
                let (a2, b2) = self.m.after(a, b, c.go, r);
                self.m.has(&self.caught[p], b2, a2, wb2, wa2)
            })).count();
            let x = lost as f32 / c.replies as f32;
            let k = CAUGHT.iter().position(|q| q.0 >= x).unwrap().max(1);
            let ((x0, y0), (x1, y1)) = (CAUGHT[k - 1], CAUGHT[k]);
            out[c.go] = TAKES * (y0 + (y1 - y0) * (x - x0) / (x1 - x0));
        }
        out
    }

    /// The moves fighter `i` has at all, blocked steps left out. None as in `sure`.
    pub fn may(&self, s: &State, i: usize) -> Option<Gos> {
        let w = wait_of(s, i);
        let wa = self.m.wait(w.step, w.dash).filter(|_| w.held == 0)?;
        let a = self.m.tile_at(s.fighters[i].pos);
        Some((0..GOS).filter(|g| self.m.may(a, wa, *g).is_some()).fold(0, |l, g| l | 1 << g))
    }
}

/// Who can force a wall push and who surely stays out of one, by the wait of the push: all the sets,
/// for looking at games and for searching towards a push. (27 sets of 11 MB; a bot that only stays out
/// has `StayOut`.)
pub struct Labels {
    pub m: MoveMap,
    /// the push lands and drives the other into a wall (the pusher first), at the end of a turn's moves
    pub slam: Layer,
    /// by the wait of the push: the positions the pusher can force one from (pusher first), and
    /// those the other surely stays out from (the pushed one first), before the turn
    pub lost: Vec<Layer>,
    pub safe: Vec<Layer>,
    /// the safe ones a turn that starts with the push ready has to end in, and the lost ones it can
    pub safe_after: Layer,
    pub lost_after: Layer,
}

impl Labels {
    pub fn new(e: &Engine, ahead: usize) -> Labels {
        let m = MoveMap::new(e, |_| true);
        let (tiles, cooldown) = e.rules.attacks.iter().find_map(|a| match a.kind {
            AttackKind::Burst { push } => Some((push, a.cooldown)),
            _ => None,
        }).unwrap();
        let slam = m.layer(|a, b, _, wb| {
            let (d, mut p) = (octant(a, b).unwrap(), b);
            chebyshev(a, b) == 1 && wb.held == 0 && (0..tiles).any(|_| {
                let hit = e.map.step_blocked(p, d);
                p = add(p, DIR_VEC[d as usize]);
                hit
            })
        });
        let clear = m.outside(&m.swapped(&slam));
        let (mut force, mut out) = (slam.clone(), clear.clone());
        for _ in 0..ahead {
            force = m.back(Some(&slam), None, &force);
            out = m.back(None, Some(&clear), &out);
        }
        let (mut lost, mut safe) = (vec![m.back(None, None, &force)], vec![m.back(None, None, &out)]);
        for p in 0..cooldown as usize {
            lost.push(m.back(None, None, &lost[p]));
            safe.push(m.back(None, None, &safe[p]));
        }
        Labels { m, slam, lost, safe, safe_after: out, lost_after: force }
    }

    /// Of the other's replies to the pushed side's go, how many there are, how many lead to where it is
    /// lost and how many to where it is neither lost nor safe. `p`: the push's wait before the turn.
    pub fn replies(&self, p: usize, (a, wa): (u16, usize), (b, wb): (u16, usize), go: usize) -> Option<[u32; 3]> {
        let (lost, safe) = if p == 0 { (&self.lost_after, &self.safe_after) } else { (&self.lost[p - 1], &self.safe[p - 1]) };
        let wa2 = self.m.may(a, wa, go)?;
        let mut n = [0; 3];
        for reply in 0..GOS {
            let Some(wb2) = self.m.may(b, wb, reply) else { continue };
            let (a2, b2) = self.m.after(a, b, go, reply);
            n[0] += 1;
            if self.m.has(lost, b2, a2, wb2, wa2) {
                n[1] += 1;
            } else if !self.m.has(safe, a2, b2, wa2, wb2) {
                n[2] += 1;
            }
        }
        Some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RawTurn;
    use crate::movemap::{position, turn_of};
    use crate::pvsearch::{hold_root, Act};

    /// On columns: a move is sure exactly where every reply leads to a position of the set again,
    /// and a slower other never makes a sure move unsure.
    #[test]
    fn sure_moves_stay_sure() {
        let e = Engine::shipped("columns-21");
        let o = StayOut::new(&e).unwrap();
        let ready = o.m.waits[0];
        let (mut some, mut none) = (0, 0);
        for (i, &a) in o.m.tiles.iter().enumerate().step_by(7) {
            for &b in o.m.tiles.iter().skip(i % 5).step_by(11).filter(|b| **b != a) {
                let mut s = position(&e, [o.m.tile(a), o.m.tile(b)], [ready, ready]);
                let sure = o.sure(&s, 0).unwrap();
                *if sure == 0 { &mut none } else { &mut some } += 1;
                for go in (0..GOS).filter(|g| sure >> g & 1 != 0) {
                    for reply in 0..GOS {
                        let mut n = s;
                        e.step(&mut n, &[turn_of(go), turn_of(reply)]);
                        // (after a dash of its own it can do nothing for a tick)
                        assert!(o.sure(&n, 0).is_none_or(|l| l != 0), "{:?} {:?} go {go} reply {reply}", s.fighters[0].pos, s.fighters[1].pos);
                    }
                }
                // the sure ones cost nothing, all the others something
                let price = o.price(&s, 0);
                for go in (0..GOS).filter(|g| o.may(&s, 0).unwrap() >> g & 1 != 0) {
                    assert_eq!(price[go] > 0.0, sure >> go & 1 == 0, "{price:?} {sure:b}");
                    assert!(price[go] < 6.2);
                }
                s.fighters[1].cd_move = 3;
                assert_eq!(o.sure(&s, 0).unwrap() & sure, sure);
            }
        }
        assert!(some > 100 && none > 0, "{some} {none}");
    }

    /// A small zone: whoever stands in it is not held to moves that lead out of it.
    #[test]
    fn nobody_is_sent_out_of_the_zone() {
        let e = Engine::shipped("columns-21");
        let o = StayOut::new(&e).unwrap();
        let ready = o.m.waits[0];
        let c = e.map.center;
        let mut held = 0;
        for tick in [0, e.rules.zone.start_tick - 6, e.rules.zone.start_tick + 3 * e.rules.zone.interval, 5000] {
            for (dx, dy) in [(0, 0), (3, 1), (-4, 2), (6, -6), (9, 0)] {
                let (p, q) = ([c[0] + dx, c[1] + dy], [c[0] - 1, c[1] - 1]);
                if [p, q].iter().any(|t| e.map.is_wall(*t)) || p == q {
                    continue;
                }
                let mut s = position(&e, [p, q], [ready, ready]);
                s.tick = tick;
                s.zone_radius = crate::step::zone_radius_at(&e.rules, &e.map, tick);
                let keeps = o.keeps(&e, &s, 0);
                assert_eq!(keeps & !o.sure(&s, 0).unwrap(), 0);
                held += (keeps != 0) as i32;
                for go in (0..GOS).filter(|g| keeps >> g & 1 != 0) {
                    let mut n = s;
                    e.step(&mut n, &[turn_of(go), RawTurn::IDLE]);
                    assert!(chebyshev(n.fighters[0].pos, c) <= s.zone_radius, "tick {tick} {p:?} go {go}");
                }
            }
        }
        assert!(held > 3);
    }

    #[test]
    fn a_held_root_keeps_its_share() {
        let list = |l: &[(usize, f32)]| l.iter().map(|(g, p)| Act::of(turn_of(*g).pack().unwrap(), *p, 0, 0.0)).collect::<Vec<_>>();
        let mut acts = [list(&[(0, 0.5), (3, 0.3), (9, 0.2)]), list(&[(0, 1.0)])];
        for _ in 0..2 {
            hold_root(&mut acts, &[1 | 1 << 9, 0]);
            assert!((acts[0][0].prior - 0.5 / 0.7).abs() < 1e-6 && (acts[0][2].prior - 0.2 / 0.7).abs() < 1e-6 && acts[0][1].prior < -1e6);
        }
        // no turn left: nothing is ruled out
        let mut acts = [list(&[(0, 0.6), (3, 0.4)]), list(&[(0, 1.0)])];
        hold_root(&mut acts, &[1 << 5, 0]);
        assert_eq!((acts[0][0].prior, acts[0][1].prior), (0.6, 0.4));
    }
}
