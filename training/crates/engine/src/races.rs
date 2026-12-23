//! Who is first to a pad, on the movement map: which moves make sure of it whatever the other does.
//!
//! Movement only. A pad is taken by a fighter that ends its turn on it or dashes across it. [`walks`] can also ask that
//! every turn on the way ends in a given set, such as where no shot of that turn can hit any more. [`Race`] works back
//! from the turn in which something comes on the pad: most power pads are decided before that.
//!
//! The way to one pad is not the same from another part of the map, so the map has to be made without mirrors
//! (`MoveMap::new(&e, |m| !m.x && !m.y)`); other pads are looked up as the mirror image of the one asked for.

use super::{Layer, MoveMap, GOS};
use crate::geom::{add, chebyshev, DIR_VEC, P};

/// By how many turns it takes at most, then by the wait of the other's gun: the positions from which the pad, with
/// something on it, is surely ours.
pub type Walks = Vec<Vec<Layer>>;

/// `clear`: where a turn with the gun of the other ready has to end, `always`: where every turn has to; `waits`: how
/// many waits of the gun to tell apart (1 when there is no `clear`).
pub fn walks(m: &MoveMap, pad: P, clear: Option<&Layer>, always: Option<&Layer>, waits: usize, ahead: usize) -> Walks {
    assert!(m.mirrors.len() == 1, "one pad needs a map without mirrors");
    let within = |l: &Layer, p: usize| {
        let mut l = l.clone();
        always.into_iter().chain(clear.filter(|_| p == 0)).for_each(|c| l.meet(c));
        l
    };
    let there = m.layer(|a, _, _, _| a == pad);
    let not_theirs = m.layer(|_, b, _, _| b != pad);
    let across = across(m, pad);
    let crossing: Vec<Layer> = (0..waits.min(2)).map(|p| {
        let mut all = m.none();
        for (from, _, end) in &across {
            let mut l = m.back(None, None, &within(&m.layer(|a, _, _, _| a == *end), p));
            l.meet(&m.layer(|a, _, wa, _| a == *from && wa.dash == 0));
            all.join(&l);
        }
        all
    }).collect();
    let mut out: Walks = vec![vec![there.clone(); waits]];
    for k in 1..=ahead {
        let next = (0..waits).map(|p| {
            // (a gun that is ready can stay so)
            let mut then = out[k - 1][p.saturating_sub(1)].clone();
            then.meet(&not_theirs);
            then.join(&there);
            let mut l = m.back(None, None, &within(&then, p));
            l.join(&crossing[p.min(crossing.len() - 1)]);
            l
        }).collect();
        out.push(next);
    }
    out
}

/// The dashes that cross a tile: from where, which go, and where they end.
fn across(m: &MoveMap, pad: P) -> Vec<(P, usize, P)> {
    let mut out = Vec::new();
    for t in m.tiles.iter().map(|t| m.tile(*t)) {
        let far = *m.tiles.iter().max_by_key(|x| chebyshev(t, m.tile(**x))).unwrap();
        for (go, d) in (1 + DIR_VEC.len()..).zip(DIR_VEC) {
            let end = m.tile(m.after(m.tile_at(t), far, go, 0).0);
            let on_the_way = std::iter::successors(Some(add(t, d)), |p| Some(add(*p, d))).take((chebyshev(end, t) - 1).max(0) as usize);
            if on_the_way.into_iter().any(|p| p == pad) {
                out.push((t, go, end));
            }
        }
    }
    out
}

/// The race to a pad on which nothing is yet.
pub struct Race {
    pub pad: P,
    /// by the turns left until something comes on it: the positions from which we can make sure of being first,
    pub sure: Vec<Layer>,
    /// and those from which we can keep the other from being sure of it as it comes
    pub hold: Vec<Layer>,
    walks: Walks,
    /// by turns: where a turn has to end to have it in so many more
    ends: Vec<Layer>,
    across: Vec<(P, usize, P)>,
}

impl Race {
    /// From so many turns before something comes on the pad; surely first means there within `ahead` turns after that.
    pub fn new(m: &MoveMap, pad: P, before: usize, ahead: usize) -> Race {
        let walks = walks(m, pad, None, None, 1, ahead);
        let mut first = m.none();
        walks.iter().skip(1).for_each(|k| first.join(&k[0]));
        let back = |l: Layer| {
            let mut all = vec![l];
            (0..before).for_each(|r| all.push(m.back(None, None, &all[r])));
            all
        };
        let not_theirs = m.layer(|_, b, _, _| b != pad);
        let end = |k: &Vec<Layer>| {
            let mut l = k[0].clone();
            l.meet(&not_theirs);
            l.join(&walks[0][0]);
            l
        };
        Race { pad, hold: back(m.outside(&m.swapped(&first))), sure: back(first), ends: walks.iter().map(end).collect(), walks, across: across(m, pad) }
    }

    /// Our moves that keep us sure of being first, with so many turns left (0: it can be taken in this turn). None: we
    /// are not sure of it.
    pub fn moves(&self, m: &MoveMap, left: usize, a: u16, b: u16, wa: usize, wb: usize) -> Vec<usize> {
        let sure = |then: &Layer| m.choices(then, a, b, wa, wb).filter(|c| c.escapes == 0).map(|c| c.go).collect();
        if left > 0 {
            return if m.has(&self.sure[left], a, b, wa, wb) { sure(&self.sure[left - 1]) } else { Vec::new() };
        }
        let Some(k) = (1..self.walks.len()).find(|k| m.has(&self.walks[*k][0], a, b, wa, wb)) else { return Vec::new() };
        let mut goes = sure(&self.ends[k - 1]);
        if k == 1 && m.waits[wa].dash == 0 {
            // (nobody can stop it on the way)
            let gets_there = |go: usize, end: P| (0..GOS).filter(|gb| m.may(b, wb, *gb).is_some()).all(|gb| m.tile(m.after(a, b, go, gb).0) == end);
            goes.extend(self.across.iter().filter(|x| x.0 == m.tile(a) && gets_there(x.1, x.2)).map(|x| x.1));
        }
        goes
    }
}

#[cfg(test)]
mod tests {
    use super::super::{position, turn_of, wait_of};
    use super::*;
    use crate::events::Event;
    use crate::map::PadKind;
    use crate::Engine;

    /// Whoever is sure of the pad gets it when both play it out in the engine, the other with any moves or straight for
    /// the pad.
    #[test]
    fn who_is_sure_of_a_pad_gets_it() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |m| !m.x && !m.y);
        let n = e.map.pads.iter().position(|p| p.kind == PadKind::Power).unwrap();
        let r = Race::new(&m, e.map.pads[n].pos, 20, 14);
        let mut dice = 7u64;
        let mut below = |n: usize| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((dice >> 33) % n as u64) as usize
        };
        let mut seen = 0;
        while seen < 3000 {
            let near = |t: &u16| chebyshev(m.tile(*t), r.pad) <= 6;
            let (a, b, left) = (m.tiles[below(m.tiles.len())], m.tiles[below(m.tiles.len())], below(21));
            let (wa, wb) = (below(m.waits.len()), below(m.waits.len()));
            if a == b || !near(&a) || !near(&b) || !m.has(&r.sure[left], a, b, wa, wb) {
                continue;
            }
            seen += 1;
            let mut s = position(&e, [m.tile(a), m.tile(b)], [m.waits[wa], m.waits[wb]]);
            s.pads[n].available = left == 0;
            s.pads[n].respawn_tick = s.tick + left as i32;
            let (straight, mut events, mut taken) = (below(2) == 0, Vec::new(), None);
            for turn in 0..left + 14 {
                let at = |i: usize| m.tile_at(s.fighters[i].pos);
                let wait = |i: usize| m.waits.iter().position(|w| *w == wait_of(&s, i)).unwrap();
                let goes = r.moves(&m, left.saturating_sub(turn), at(0), at(1), wait(0), wait(1));
                assert!(!goes.is_empty(), "no move after {turn} of {left} turns: {s:?}");
                let ours = goes[below(goes.len())];
                let may: Vec<usize> = (0..GOS).filter(|g| m.may(at(1), wait(1), *g).is_some()).collect();
                let ends = |g: usize| chebyshev(m.tile(m.after(at(1), at(0), g, 0).0), r.pad);
                let theirs = if straight { *may.iter().min_by_key(|g| ends(**g)).unwrap() } else { may[below(may.len())] };
                e.step_events(&mut s, &[turn_of(ours), turn_of(theirs)], &mut events);
                taken = events.iter().find_map(|x| if let Event::Pickup { fighter, pad, .. } = x { (*pad as usize == n + 1).then_some(*fighter) } else { None });
                if taken.is_some() {
                    break;
                }
            }
            assert_eq!(taken, Some(1), "{} {} {left} {s:?}", m.tile(a)[0], m.tile(a)[1]);
        }
    }
}
