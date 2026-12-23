//! Which side is surely first at a pad, for any position of a match: `movemap::races` for every pad of a kind,
//! looked up by where the two stand, what their feet wait for and how many turns are left until the pad fills.

use crate::geom::chebyshev;
use crate::map::PadKind;
use crate::movemap::races::walks;
use crate::movemap::{wait_of, Layer, MoveMap};
use crate::state::State;
use crate::step::zone_radius_at;
use crate::Engine;

/// The most turns before a fill that are looked at.
pub const BEFORE: usize = 20;
/// A pad counts as surely ours when we are on it within so many turns of its fill, whatever the other does.
const AHEAD: usize = 14;

/// How a pad stands in a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub pad: usize,
    /// turns until it fills; 0: something is on it
    pub left: usize,
    /// the side that can make sure of being first, if one can
    pub sure: Option<usize>,
}

pub struct PadRaces {
    m: MoveMap,
    /// by pad of this kind: its number, the race it is looked up in, and whether the map is turned top to bottom for that
    pads: Vec<(usize, usize, bool)>,
    /// by race and turns left
    sure: Vec<Vec<Layer>>,
    height: i32,
}

impl PadRaces {
    /// Works them out for the map of `e` (some seconds a pad that is no mirror image of another).
    pub fn new(e: &Engine, kind: PadKind) -> PadRaces {
        let m = MoveMap::new(e, |m| !m.x && !m.y);
        let height = e.map.h;
        let turned = |p: [i32; 2]| [p[0], height - 1 - p[1]];
        let whole = e.map.floor_tiles().all(|p| m.is_floor(turned(p)));
        let (mut at, mut sure, mut pads) = (Vec::new(), Vec::new(), Vec::new());
        for (n, p) in e.map.pads.iter().enumerate().filter(|(_, p)| p.kind == kind) {
            match at.iter().position(|q| *q == p.pos || whole && turned(*q) == p.pos) {
                Some(r) => pads.push((n, r, at[r] != p.pos)),
                None => {
                    pads.push((n, at.len(), false));
                    at.push(p.pos);
                    // (as `Race::new`, without the sets that only its own questions need)
                    let mut first = m.none();
                    walks(&m, p.pos, None, None, 1, AHEAD).iter().skip(1).for_each(|k| first.join(&k[0]));
                    let mut all = vec![first];
                    (0..BEFORE).for_each(|r| all.push(m.back(None, None, &all[r])));
                    sure.push(all);
                }
            }
        }
        PadRaces { m, pads, sure, height }
    }

    /// How each of its pads stands that has something on it or fills within `BEFORE` turns, inside the zone. None for a
    /// fighter that is stunned or slowed: its feet are not on the map.
    pub fn standings(&self, e: &Engine, s: &State) -> Option<Vec<Standing>> {
        let w = [0, 1].map(|i| self.m.waits.iter().position(|w| *w == wait_of(s, i)));
        let [Some(w0), Some(w1)] = w else { return None };
        let at = |i: usize, turned: bool| {
            let p = s.fighters[i].pos;
            self.m.tile_at(if turned { [p[0], self.height - 1 - p[1]] } else { p })
        };
        let mut out = Vec::new();
        for &(pad, race, turned) in &self.pads {
            let left = if s.pads[pad].available { 0 } else { (s.pads[pad].respawn_tick - s.tick).max(0) as usize };
            let p = e.map.pads[pad].pos;
            if left > BEFORE || chebyshev(p, e.map.center) > zone_radius_at(&e.rules, &e.map, s.tick + left as i32) {
                continue;
            }
            let l = &self.sure[race][left];
            let (a, b) = (at(0, turned), at(1, turned));
            let sure = if self.m.has(l, a, b, w0, w1) {
                Some(0)
            } else if self.m.has(l, b, a, w1, w0) {
                Some(1)
            } else {
                None
            };
            out.push(Standing { pad, left, sure });
        }
        Some(out)
    }

    /// The hp that fighter 0 is surely first to get from these pads, less what fighter 1 is: as much of a heal as it
    /// is missing now. 0 where a fighter's feet are not on the map.
    pub fn heals(&self, e: &Engine, s: &State) -> f32 {
        let Some(amount) = e.rules.pickups.as_ref().and_then(|p| p.health).map(|h| h.amount) else { return 0.0 };
        let missing = s.fighters.map(|f| (e.rules.max_hp - f.hp).clamp(0, amount) as f32);
        if missing == [0.0; 2] {
            return 0.0;
        }
        // (one heal at most for what is missing now)
        let mut hp = [0.0f32; 2];
        for f in self.standings(e, s).iter().flatten().filter_map(|t| t.sure) {
            hp[f] = missing[f];
        }
        hp[0] - hp[1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::races::Race;
    use crate::movemap::{position, Wait};

    const READY: Wait = Wait { step: 0, dash: 0, held: 0 };

    #[test]
    fn a_pad_is_sure_for_the_same_side_as_in_the_race_and_turned_with_the_map() {
        let e = Engine::shipped("columns-21");
        let r = PadRaces::new(&e, PadKind::Health);
        let pads: Vec<usize> = (0..e.map.pads.len()).filter(|n| e.map.pads[*n].kind == PadKind::Health).collect();
        let race = Race::new(&r.m, e.map.pads[pads[0]].pos, BEFORE, AHEAD);
        let ready = r.m.waits.iter().position(|w| *w == READY).unwrap();
        let turned = |p: [i32; 2]| [p[0], e.map.h - 1 - p[1]];
        let mut found = [0; 3];
        for (n, &a) in r.m.tiles.iter().enumerate() {
            for &b in r.m.tiles.iter().skip(n % 5).step_by(7).filter(|b| **b != a) {
                let left = (n + b as usize) % (BEFORE + 1);
                let (pa, pb) = (r.m.tile(a), r.m.tile(b));
                let mut s = position(&e, [pa, pb], [READY; 2]);
                let mut other = position(&e, [turned(pb), turned(pa)], [READY; 2]);
                for (s, pad) in [(&mut s, pads[0]), (&mut other, pads[1])] {
                    s.pads.iter_mut().for_each(|p| *p = crate::state::Pad { available: false, respawn_tick: s.tick + 100 });
                    s.pads[pad] = crate::state::Pad { available: left == 0, respawn_tick: s.tick + left as i32 };
                    s.fighters.iter_mut().for_each(|f| f.hp -= 50);
                }
                let sure = match (r.m.has(&race.sure[left], a, b, ready, ready), r.m.has(&race.sure[left], b, a, ready, ready)) {
                    (true, _) => Some(0),
                    (_, true) => Some(1),
                    _ => None,
                };
                assert_eq!(r.standings(&e, &s).unwrap(), [Standing { pad: pads[0], left, sure }]);
                assert_eq!(r.standings(&e, &other).unwrap(), [Standing { pad: pads[1], left, sure: sure.map(|f| 1 - f) }]);
                let heal = e.rules.pickups.as_ref().unwrap().health.unwrap().amount as f32;
                assert_eq!(r.heals(&e, &s), sure.map_or(0.0, |f| if f == 0 { heal } else { -heal }));
                found[sure.map_or(2, |f| f)] += 1;
            }
        }
        assert!(found.iter().all(|n| *n > 500), "{found:?}");
    }
}
