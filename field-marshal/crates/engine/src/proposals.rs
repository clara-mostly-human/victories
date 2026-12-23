//! The searcher's list: every move a fighter has in a position, each with what it is good for and what it risks, in hp
//! or as a chance, and nothing said about which of it matters now. That is the strategy's to say (`plan::rank`). A move
//! that loses hp in the ticks looked at, against another there is, is not on the list.

use crate::events::Event;
use crate::geom::chebyshev;
use crate::map::{PadKind, MAX_PADS};
use crate::movemap::facts::{Facts, Replies, Stand, AWAY_TURNS};
use crate::movemap::{turn_of, GOS};
use crate::observe::can_see;
use crate::reach::{ways, Way};
use crate::searcher::go_name;
use crate::setupbook::Book;
use crate::state::{FState, State};
use crate::stayout::go_of;
use crate::turn::AttackIn;
use crate::{Engine, RawTurn};

/// What the searcher stands on, worked out once a map.
pub struct Searcher {
    pub facts: &'static Facts,
    pub book: &'static Book,
    /// how many ticks ahead ways into setups are looked for
    pub ticks: usize,
}

/// A pad after a move, ours first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stake {
    pub kind: PadKind,
    /// turns until something is on it before the move; 0: it is there
    pub left: usize,
    /// how likely each side is to be first at it
    pub first: [f32; 2],
    /// after how many of their replies each side is surely first
    pub sure: [u8; 2],
    /// turns each side takes to it, nobody in its way
    pub turns: [f32; 2],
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
    /// the pads that are there or come within `PAD_TURNS` turns, by their place on the map
    pub pads: [Option<Stake>; MAX_PADS],
    /// their wall pushes and the zone: do we stay out of both for good
    pub walls: Replies,
    /// do we get out of their sight and shots within `AWAY_TURNS` turns, and they out of ours
    pub away: Replies,
    pub flees: Replies,
    /// how far apart the two are after it, and how many of their replies still see us
    pub apart: f32,
    pub seen: f32,
    pub replies: u32,
}

/// A move is sound that is at most so many hp behind the best one in the ticks looked at.
const SOUND: f32 = 4.0;

impl Proposal {
    /// The hp it wins or loses in the ticks looked at, both sides playing them well.
    pub fn tactics(&self) -> f32 {
        self.starts.map_or(self.into.hp, |s| s.1.max(self.into.hp)) - self.leaves.hp - self.air
    }
}

impl Searcher {
    pub fn new(e: &Engine, book: &'static Book, ticks: usize) -> Searcher {
        Searcher { facts: Facts::of(e), book, ticks }
    }

    /// The sound moves of fighter `x`. None when one of the two is dead or `x` has no move but to stand. While either is
    /// slowed or stunned no ways into setups are looked for.
    pub fn propose(&self, e: &Engine, s: &State, x: usize) -> Option<Vec<Proposal>> {
        let (o, facts) = (1 - x, self.facts);
        if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) || (1..GOS).all(|g| !may(e, s, x, g)) {
            return None;
        }
        let w = ways(facts.m, self.book, e, s, x, self.ticks);
        let on = self.book.on(s, x);
        let starts: Vec<RawTurn> = on.iter().flat_map(|t| self.book.turns(t)).map(|t| t.1).collect();
        let (air, walls, away) = (facts.air(e, s, x), facts.push_moves(e, s, x), facts.away_moves(s, x, AWAY_TURNS));
        let races: Vec<_> = (0..e.map.pads.len()).map(|p| facts.pad_moves(s, x, p)).collect();
        let replies: Vec<usize> = (0..GOS).filter(|g| may(e, s, o, *g)).collect();
        let (mut out, mut events) = (Vec::new(), Vec::new());
        for go in (0..GOS).filter(|g| may(e, s, x, *g)) {
            let mut p = Proposal { go, replies: replies.len() as u32, ..Default::default() };
            if let Some(w) = &w {
                let (Some(into), Some(leaves)) = (w.ours[go], w.theirs[go]) else { continue };
                (p.into, p.leaves) = (into, leaves);
            }
            p.starts = on.and_then(|t| {
                let turn = starts.iter().find(|t| go_of(t) == go)?;
                let attack = if let AttackIn::Named { attack, .. } = turn.attack { Some(attack as usize) } else { None };
                Some((attack, t.entry.net))
            });
            p.air = air.iter().filter(|a| a.out[go] == Some(false)).map(|a| a.hp as f32).sum();
            p.walls = walls.and_then(|w| w[go]).unwrap_or_default();
            p.away = away[go].unwrap_or_default();
            // where each reply leaves us; a side that took a pad in the turn is no turns from it (a dash can end past it)
            let mut turns = [[0.0; 2]; MAX_PADS];
            for r in &replies {
                let mut n = *s;
                let mut both = [turn_of(*r); 2];
                both[x] = turn_of(go);
                e.step_events(&mut n, &both, &mut events);
                let took = |pad: usize, i: usize| events.iter().any(|v| matches!(v, Event::Pickup { fighter, pad: q, .. } if *fighter as usize == i + 1 && *q as usize == pad + 1));
                for (k, i) in [x, o].into_iter().enumerate() {
                    let f = &n.fighters[i];
                    let at = facts.at(&n, i).unwrap_or((facts.m.tile_at(f.pos), 0));
                    for (pad, d) in e.map.pads.iter().enumerate().filter(|(pad, _)| !took(*pad, i)) {
                        turns[pad][k] += (facts.turns_to(at, d.pos) as f32 + (f.cd_move - 1).max(0) as f32) / replies.len() as f32;
                    }
                }
                let (a, b) = (n.fighters[x].pos, n.fighters[o].pos);
                p.apart += chebyshev(a, b) as f32 / replies.len() as f32;
                p.seen += can_see(&e.rules, &e.map, a, b) as u8 as f32 / replies.len() as f32;
                let stand = facts.away(&n, o, AWAY_TURNS - 1);
                p.flees.all += 1;
                p.flees.sure += (stand == Stand::Sure) as u8;
                p.flees.lost += (stand == Stand::Lost) as u8;
            }
            for (pad, race) in races.iter().enumerate() {
                let Some(r) = race.as_ref().and_then(|r| r[go]) else { continue };
                let t = turns[pad];
                let open = (r.all - r.sure - r.lost) as f32 * chance(t);
                let ours = (r.sure as f32 + open) / r.all as f32;
                p.pads[pad] = Some(Stake { kind: e.map.pads[pad].kind, left: Facts::pad_clock(s, pad), first: [ours, 1.0 - ours], sure: [r.sure, r.lost], turns: t });
            }
            out.push(p);
        }
        let best = out.iter().map(Proposal::tactics).fold(f32::MIN, f32::max);
        out.retain(|p| p.tactics() >= best - SOUND);
        Some(out)
    }
}

/// How likely we are to be first at a pad that neither side is sure of, by the turns each takes to it.
fn chance(turns: [f32; 2]) -> f32 {
    (0.5 + 0.04 * (turns[1] - turns[0])).clamp(0.1, 0.9)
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
        for p in self.pads.iter().flatten() {
            let name = if p.kind == PadKind::Power { "power" } else { "health" };
            let when = if p.left == 0 { "now".to_string() } else { format!("in {} turns", p.left) };
            for (k, whose) in ["ours", "theirs"].into_iter().enumerate() {
                if p.sure[k] as u32 == self.replies {
                    why.push(format!("{name} pad {when} surely {whose}, {:.0} turns away", p.turns[k]));
                } else if p.first[k] > 0.5 {
                    why.push(format!("{name} pad {when} {whose} in {:.0}%", 100.0 * p.first[k]));
                }
            }
        }
        for (r, what) in [(self.walls, "lets them force us into a wall or out of the zone"), (self.flees, "keeps them in our sight")] {
            if r.lost > 0 {
                why.push(format!("{what} after {} of their {} moves", r.lost, r.all));
            }
        }
        if self.away.sure > 0 {
            why.push(format!("gets us out of their sight after {} of their {} moves", self.away.sure, self.away.all));
        }
        if why.is_empty() { write!(f, ": nothing") } else { write!(f, ": {}", why.join("; ")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::{position, Wait};
    use crate::state::Pad;
    use crate::plan::{rank, Plan};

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
                let list = rank(&e, &s, 0, &Plan::First.weights(), &searcher.propose(&e, &s, 0).unwrap());
                e.step(&mut s, &[turn_of(list[0].proposal.go), RawTurn::IDLE]);
            }
            assert!(s.fighters[0].power_until > s.tick);
        }
    }
}
