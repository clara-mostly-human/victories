//! The searcher's list: every move a fighter has in a position, each with what it is good for and what it risks, in hp
//! or as a chance, and nothing said about which of it matters now. That is the strategy's to say (`strategy::rank`).

use crate::costs::Prices;
use crate::geom::chebyshev;
use crate::map::PadKind;
use crate::movemap::{turn_of, MoveMap, GOS};
use crate::observe::can_see;
use crate::events::Event;
use crate::padrace::{PadRaces, Standing};
use crate::reach::{ways, Way};
use crate::searcher::go_name;
use crate::setupbook::Book;
use crate::state::{FState, State};
use crate::stayout::go_of;
use crate::turn::AttackIn;
use crate::{Engine, RawTurn};

/// What the searcher stands on, worked out once a map.
pub struct Searcher {
    pub m: MoveMap,
    pub book: &'static Book,
    pub power: PadRaces,
    pub health: PadRaces,
    /// shots and frost bursts (`costs`), None on a map they cannot be made for
    pub dangers: Option<&'static Prices>,
    /// how many ticks ahead ways into setups are looked for
    pub ticks: usize,
}

/// The pads of a kind after a move, for each side (ours first) the one it does best at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pads {
    /// how likely the side is to be first at it
    pub first: [f32; 2],
    /// after how many of their replies it is surely first
    pub sure: [u32; 2],
    /// turns until something is on it
    pub left: [usize; 2],
    /// steps it is away from it
    pub steps: [f32; 2],
}

/// One move and its reasons.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Proposal {
    pub go: usize,
    /// the attack that starts a setup which is on now, by its place in the rules, and the hp that setup wins
    pub starts: Option<(Option<usize>, f32)>,
    /// setups of ours it leads to, and setups on us that it leaves them
    pub into: Way,
    pub leaves: Way,
    /// hp of shots and frost in the air that it no longer gets out of the way of
    pub air: f32,
    /// hp of a shot they may fire in this turn, by how often such a one hits
    pub shot: f32,
    pub power: Option<Pads>,
    pub health: Option<Pads>,
    /// how far apart the two are after it, and how many of their replies still see us
    pub apart: f32,
    pub seen: f32,
    pub replies: u32,
}

impl Searcher {
    pub fn new(e: &Engine, book: &'static Book, ticks: usize) -> Searcher {
        Searcher {
            m: MoveMap::new(e, |_| true),
            book,
            power: PadRaces::new(e, PadKind::Power),
            health: PadRaces::new(e, PadKind::Health),
            dangers: Prices::of(e),
            ticks,
        }
    }

    /// Every move fighter `x` has. None when its feet or the other's are not on the movement map: slowed, stunned or dead.
    pub fn propose(&self, e: &Engine, s: &State, x: usize) -> Option<Vec<Proposal>> {
        let w = ways(&self.m, self.book, e, s, x, self.ticks)?;
        let on = self.book.on(s, x);
        let starts: Vec<RawTurn> = on.iter().flat_map(|t| self.book.turns(t)).map(|t| t.1).collect();
        let danger = self.dangers.map(|p| p.costs(e, s, x)).unwrap_or_default();
        let o = 1 - x;
        let replies: Vec<usize> = (0..GOS).filter(|g| may(e, s, o, *g)).collect();
        let (mut out, mut events) = (Vec::new(), Vec::new());
        for go in (0..GOS).filter(|g| may(e, s, x, *g)) {
            let (Some(into), Some(leaves)) = (w.ours[go], w.theirs[go]) else { continue };
            let mut p = Proposal { go, into, leaves, air: danger.air[go], shot: danger.shot[go], replies: replies.len() as u32, ..Default::default() };
            p.starts = on.and_then(|t| {
                let turn = starts.iter().find(|t| go_of(t) == go)?;
                let attack = if let AttackIn::Named { attack, .. } = turn.attack { Some(attack as usize) } else { None };
                Some((attack, t.entry.net))
            });
            // where each reply leaves us, and the pads taken in the turn (pad, fighter)
            let ends: Vec<(State, Vec<(usize, usize)>)> = replies
                .iter()
                .map(|r| {
                    let mut n = *s;
                    let mut both = [turn_of(*r); 2];
                    both[x] = turn_of(go);
                    e.step_events(&mut n, &both, &mut events);
                    let took = events.iter().filter_map(|v| if let Event::Pickup { fighter, pad, .. } = v { Some((*pad as usize - 1, *fighter as usize - 1)) } else { None });
                    (n, took.collect())
                })
                .collect();
            p.power = pads(&self.power, e, PadKind::Power, &ends, x);
            p.health = pads(&self.health, e, PadKind::Health, &ends, x);
            let n = ends.len() as f32;
            let ends: Vec<&State> = ends.iter().map(|e| &e.0).collect();
            p.apart = ends.iter().map(|s| chebyshev(s.fighters[0].pos, s.fighters[1].pos) as f32).sum::<f32>() / n;
            p.seen = ends.iter().filter(|s| can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos)).count() as f32 / n;
            out.push(p);
        }
        Some(out)
    }
}

fn may(e: &Engine, s: &State, i: usize, go: usize) -> bool {
    let f = &s.fighters[i];
    match go {
        0 => true,
        _ if f.state != FState::Idle => false,
        1..=8 => f.cd_move == 0 && !e.map.step_blocked(f.pos, go as u8 - 1),
        _ => f.cd_dash == 0,
    }
}

/// Over all of their replies to a move, who is first at the pads of a kind. A pad that neither is sure of goes by who has
/// the shorter way; one taken in the turn is its taker's.
fn pads(races: &PadRaces, e: &Engine, kind: PadKind, ends: &[(State, Vec<(usize, usize)>)], x: usize) -> Option<Pads> {
    let sides = [x, 1 - x];
    let mut all: Vec<(usize, Pads)> = Vec::new();
    for (s, took) in ends {
        let taken = took.iter().filter(|t| e.map.pads[t.0].kind == kind).map(|t| Standing { pad: t.0, left: 0, sure: Some(t.1) });
        // (off the map after the move, slowed by a blast: nobody is sure of anything)
        for t in races.standings(e, s).unwrap_or_default().into_iter().chain(taken) {
            let k = all.iter().position(|p| p.0 == t.pad).unwrap_or_else(|| {
                all.push((t.pad, Pads { left: [t.left; 2], ..Pads::default() }));
                all.len() - 1
            });
            let p = &mut all[k].1;
            // (a dash can end past the pad it took)
            let has = |i: usize| took.contains(&(t.pad, i));
            let steps = sides.map(|i| if has(i) { 0.0 } else { crate::strategy::path(e, e.map.pads[t.pad].pos, s.fighters[i].pos) as f32 });
            let ours = match t.sure {
                Some(f) => (f == x) as u8 as f32,
                None => (0.5 + 0.08 * (steps[1] - steps[0])).clamp(0.1, 0.9),
            };
            for (k, first) in [ours, 1.0 - ours].into_iter().enumerate() {
                p.first[k] += first / ends.len() as f32;
                p.sure[k] += (t.sure == Some(sides[k])) as u32;
                p.steps[k] += steps[k] / ends.len() as f32;
            }
        }
    }
    let best = [0, 1].map(|k| all.iter().map(|p| p.1).max_by(|a, b| a.first[k].total_cmp(&b.first[k]).then(b.steps[k].total_cmp(&a.steps[k]))));
    let [Some(a), Some(b)] = best else { return None };
    Some(Pads { first: [a.first[0], b.first[1]], sure: [a.sure[0], b.sure[1]], left: [a.left[0], b.left[1]], steps: [a.steps[0], b.steps[1]] })
}

impl std::fmt::Display for Proposal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", go_name(self.go))?;
        let mut why = Vec::new();
        if let Some((_, hp)) = self.starts {
            why.push(format!("starts a setup that wins {hp:.0} hp"));
        }
        if self.into.most > 0.0 {
            why.push(format!("reaches a {:.0} hp setup in {:.0} ticks, {} of their {} moves escape", self.into.most, self.into.ticks.max(1.0), self.into.escapes, self.into.replies));
        }
        if self.leaves.most > 0.0 {
            why.push(format!("leaves them a {:.0} hp setup with {} of their {} moves", self.leaves.most, self.leaves.replies - self.leaves.escapes, self.leaves.replies));
        }
        if self.air > 0.0 {
            why.push(format!("runs into {:.0} hp in the air", self.air));
        }
        for (name, p) in [("power", self.power), ("health", self.health)] {
            if let Some(p) = p {
                let when = |k: usize| if p.left[k] == 0 { "now".to_string() } else { format!("in {} turns", p.left[k]) };
                for (k, whose) in ["ours", "theirs"].into_iter().enumerate() {
                    if p.sure[k] == self.replies {
                        why.push(format!("{name} pad {} surely {whose}, {:.0} steps away", when(k), p.steps[k]));
                    } else if p.first[k] > 0.5 {
                        why.push(format!("{name} pad {} {whose} in {:.0}%", when(k), 100.0 * p.first[k]));
                    }
                }
            }
        }
        if why.is_empty() { write!(f, ": nothing") } else { write!(f, ": {}", why.join("; ")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::{position, Wait};
    use crate::plan::{rank, Plan};
    use crate::state::Pad;

    /// Alone with an open power pad, the plan walks to it and takes it, from anywhere near, in about as many ticks as the
    /// way needs.
    #[test]
    fn the_opening_walks_to_the_power_pad_and_takes_it() {
        let e = Engine::shipped("columns-21");
        let (book, _) = Book::read(&e, "");
        let searcher = Searcher::new(&e, Box::leak(Box::new(book)), 2);
        let ready = Wait { step: 0, dash: 0, held: 0 };
        let pads: Vec<usize> = (0..e.map.pads.len()).filter(|n| e.map.pads[*n].kind == PadKind::Power).collect();
        for (n, from) in e.map.floor_tiles().enumerate().filter(|(n, _)| n % 11 == 0) {
            let far = e.map.floor_tiles().max_by_key(|p| pads.iter().map(|q| chebyshev(*p, e.map.pads[*q].pos)).min()).unwrap();
            if from == far {
                continue;
            }
            let mut s = position(&e, [from, far], [ready; 2]);
            s.tick = 30;
            s.pads.iter_mut().for_each(|p| *p = Pad { available: false, respawn_tick: 500 });
            s.pads[pads[n % 2]] = Pad { available: true, respawn_tick: 0 };
            let way = crate::strategy::path(&e, e.map.pads[pads[n % 2]].pos, from);
            let start = s.tick;
            while s.pads[pads[n % 2]].available {
                assert!(s.tick - start <= 2 * way + 1, "{from:?} to pad {} takes more than {way} steps", pads[n % 2]);
                let list = rank(&e, &s, 0, Plan::First, &searcher.propose(&e, &s, 0).unwrap());
                e.step(&mut s, &[turn_of(list[0].proposal.go), RawTurn::IDLE]);
            }
            assert!(s.fighters[0].power_until > s.tick);
        }
    }
}
