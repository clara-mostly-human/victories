//! Who is first to a pad, on the movement map: which moves make sure of it whatever the other does.
//!
//! Movement only. A pad is taken by a fighter that ends its turn on it or dashes across it; which of the two gets it in
//! a turn, the engine says. [`walks`] can also ask that every turn on the way ends in a given set, such as where no shot
//! of that turn can hit any more. [`Race`] works back from the turn in which something comes on the pad: most power
//! pads are decided before that. For one position of a match, slowed and stunned fighters too, ask `facts` instead.
//!
//! The way to one pad is not the same from another part of the map, so the map has to be made without mirrors
//! (`MoveMap::new(&e, |m| !m.x && !m.y)`); other pads are looked up as the mirror image of the one asked for.

use super::facts::Taken;
use super::{bit, Board, Layer, MoveMap, EMPTY, GOS};
use crate::geom::{add, chebyshev, DIR_VEC, P};
use crate::Engine;

/// By how many turns it takes at most, then by the wait of the other's gun: the positions from which the pad, with
/// something on it, is surely ours.
pub type Walks = Vec<Vec<Layer>>;

/// The walks to pad `pi`. `clear`: where a turn with the gun of the other ready has to end, `always`: where every turn has to; `waits`: how
/// many waits of the gun to tell apart (1 when there is no `clear`).
pub fn walks(e: &Engine, m: &MoveMap, pi: usize, clear: Option<&Layer>, always: Option<&Layer>, waits: usize, ahead: usize) -> Walks {
    walks_by(m, e.map.pads[pi].pos, &Taken::new(e, m, pi), clear, always, waits, ahead)
}

fn walks_by(m: &MoveMap, pad: P, taken: &Taken, clear: Option<&Layer>, always: Option<&Layer>, waits: usize, ahead: usize) -> Walks {
    assert!(m.mirrors.len() == 1, "one pad needs a map without mirrors");
    let within = |l: &Layer, p: usize| {
        let mut l = l.clone();
        always.into_iter().chain(clear.filter(|_| p == 0)).for_each(|c| l.meet(c));
        l
    };
    let there = m.layer(|a, _, _, _| a == pad);
    let across = across(m, pad);
    // a turn in which the other takes it is no good, wherever it ends
    let theirs: Vec<[Board; 2]> = (0..m.homes.len() * GOS * GOS).map(|i| [EMPTY, taken.at(i / GOS / GOS, i / GOS % GOS, i % GOS)[1]]).collect();
    let back = |then: &Layer| m.back_by(None, None, |hi, ga, gb| Some(&theirs[(hi * GOS + ga) * GOS + gb]), then);
    let crossing: Vec<Layer> = (0..waits.min(2)).map(|p| {
        let mut all = m.none();
        for (from, _, end) in &across {
            let mut l = back(&within(&m.layer(|a, _, _, _| a == *end), p));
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
            then.join(&there);
            let mut l = back(&within(&then, p));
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
    /// by turns: from where it is ours within so many once something is on it
    walks: Vec<Layer>,
    taken: Taken,
}

impl Race {
    /// From so many turns before something comes on the pad; surely first means there within `ahead` turns after that.
    pub fn new(e: &Engine, m: &MoveMap, pi: usize, before: usize, ahead: usize) -> Race {
        let (pad, taken) = (e.map.pads[pi].pos, Taken::new(e, m, pi));
        let walks: Vec<Layer> = walks_by(m, pad, &taken, None, None, 1, ahead).into_iter().map(|mut k| k.remove(0)).collect();
        let mut first = m.none();
        walks.iter().skip(1).for_each(|k| first.join(k));
        let back = |l: Layer| {
            let mut all = vec![l];
            (0..before).for_each(|r| all.push(m.back(None, None, &all[r])));
            all
        };
        Race { pad, hold: back(m.outside(&m.swapped(&first))), sure: back(first), walks, taken }
    }

    /// Our moves that keep us sure of being first, with so many turns left (0: it can be taken in this turn). None: we
    /// are not sure of it.
    pub fn moves(&self, m: &MoveMap, left: usize, a: u16, b: u16, wa: usize, wb: usize) -> Vec<usize> {
        if left > 0 {
            let keeps = |c: &super::Choice| c.escapes == 0;
            return if m.has(&self.sure[left], a, b, wa, wb) { m.choices(&self.sure[left - 1], a, b, wa, wb).filter(keeps).map(|c| c.go).collect() } else { Vec::new() };
        }
        let Some(k) = (1..self.walks.len()).find(|k| m.has(&self.walks[*k], a, b, wa, wb)) else { return Vec::new() };
        let good = |ga: usize, wa2: usize, gb: usize, wb2: usize| {
            let [ours, theirs] = self.taken.at(m.home_nr[a as usize] as usize, ga, gb);
            let (a2, b2) = m.after(a, b, ga, gb);
            bit(ours, b as usize) || !bit(theirs, b as usize) && k > 1 && m.has(&self.walks[k - 1], a2, b2, wa2, wb2)
        };
        let replies: Vec<(usize, usize)> = (0..GOS).filter_map(|gb| Some((gb, m.may(b, wb, gb)?))).collect();
        (0..GOS).filter(|ga| m.may(a, wa, *ga).is_some_and(|wa2| replies.iter().all(|(gb, wb2)| good(*ga, wa2, *gb, *wb2)))).collect()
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
    /// the pad, and taking it as soon as it can, by a step or a dash across it.
    #[test]
    fn who_is_sure_of_a_pad_gets_it() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |m| !m.x && !m.y);
        let n = e.map.pads.iter().position(|p| p.kind == PadKind::Power).unwrap();
        let r = Race::new(&e, &m, n, 20, 14);
        let mut dice = 7u64;
        let mut below = |n: usize| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((dice >> 33) % n as u64) as usize
        };
        let (mut seen, ready) = (0, m.wait(0, 0).unwrap());
        while seen < 3000 {
            // (both close to it and ready to dash is where it is easily said wrong)
            let near = |t: &u16| chebyshev(m.tile(*t), r.pad) <= if seen % 2 == 0 { 3 } else { 6 };
            let (a, b, left) = (m.tiles[below(m.tiles.len())], m.tiles[below(m.tiles.len())], if below(2) == 0 { 0 } else { below(21) });
            let (wa, wb) = (below(m.waits.len()), if below(2) == 0 { ready } else { below(m.waits.len()) });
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
                // (it takes the pad if it can, by a dash across it as well)
                let takes = |g: usize| {
                    let (mut n, mut events) = (s, Vec::new());
                    e.step_events(&mut n, &[turn_of(ours), turn_of(g)], &mut events);
                    events.iter().any(|x| matches!(x, Event::Pickup { fighter: 2, .. }))
                };
                let ends = |g: usize| chebyshev(m.tile(m.after(at(1), at(0), g, 0).0), r.pad);
                let theirs = may.iter().copied().find(|g| takes(*g)).unwrap_or_else(|| if straight { *may.iter().min_by_key(|g| ends(**g)).unwrap() } else { may[below(may.len())] });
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
