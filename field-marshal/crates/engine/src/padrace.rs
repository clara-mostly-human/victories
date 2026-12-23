//! Which side is surely first at a pad, for any position of a match: `movemap::races` for every pad of a kind,
//! looked up by where the two stand, what their feet wait for and how many turns are left until the pad fills.

use crate::geom::chebyshev;
use crate::map::PadKind;
use crate::movemap::races::Race;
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
                    sure.push(Race::new(&m, p.pos, BEFORE, AHEAD).sure);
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
}
