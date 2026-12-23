//! The searcher's list: every move a fighter has in a position, each with what it is good for and what it risks, in hp
//! or as a chance, and nothing said about which of it matters now. That is the strategy's to say (`plan::rank`). A move
//! that loses hp in the ticks looked at, against another there is, is not on the list.

use crate::events::Event;
use crate::geom::chebyshev;
use crate::map::{PadKind, MAX_PADS};
use crate::movemap::facts::{Facts, Stand, AWAY_TURNS};
use crate::movemap::{turn_of, GOS};
use crate::observe::can_see;
use crate::reach::{ways, Way};
use crate::searcher::go_name;
use crate::setupbook::Book;
use crate::state::{FState, State};
use crate::step::zone_radius_at;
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

/// Where a move of ours and one of theirs lead.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct End {
    /// hp of the setups that can still be reached from there, ours and theirs
    pub ours: f32,
    pub theirs: f32,
    /// by pad of the map, for those that are there or come within `PAD_TURNS` turns
    pub pads: [Option<Stake>; MAX_PADS],
    /// hp we lose to the zone on the shortest way back into it, and into the next one, and what they lose
    pub zone: [f32; 2],
    /// they see us
    pub seen: bool,
    /// tiles between the two
    pub apart: i32,
    /// how likely we get out of their sight and shots within `AWAY_TURNS` - 1 turns, and they out of ours
    pub away: f32,
    pub flees: f32,
}

/// A pad after a turn, ours first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stake {
    pub kind: PadKind,
    /// turns until something is on it; 0: it is there, or was taken in the turn
    pub left: usize,
    /// the side that is surely first at it whatever the other does with its feet, or has taken it in the turn
    pub sure: Option<usize>,
    /// how likely each side is to get it; 1: it has
    pub gets: [f32; 2],
    /// turns each side takes to it, nobody in its way
    pub turns: [f32; 2],
    /// tiles that it is out of the zone by the time each side can have it
    pub out: [i32; 2],
}

/// One move and its reasons.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal {
    pub go: usize,
    /// the attack that starts a setup which is on now, by its place in the rules, and the hp that setup wins
    pub starts: Option<(Option<usize>, f32)>,
    /// setups of ours it leads to, and setups on us that it leaves them
    pub into: Way,
    pub leaves: Way,
    /// hp of shots and frost in the air that it no longer gets out of the way of
    pub air: f32,
    /// by each move they can make in the same turn
    pub ends: Vec<End>,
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
        let air = facts.air(e, s, x);
        let replies: Vec<usize> = (0..GOS).filter(|g| may(e, s, o, *g)).collect();
        let (mut out, mut events) = (Vec::new(), Vec::new());
        for go in (0..GOS).filter(|g| may(e, s, x, *g)) {
            let mut p = Proposal { go, ..Default::default() };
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
            for r in &replies {
                let mut n = *s;
                let mut both = [turn_of(*r); 2];
                both[x] = turn_of(go);
                e.step_events(&mut n, &both, &mut events);
                let cells = w.as_ref().map_or([0.0; 2], |w| [0, 1].map(|k| w.cells[k][go][*r]));
                p.ends.push(self.end(e, &n, x, cells, &events));
            }
            out.push(p);
        }
        let best = out.iter().map(Proposal::tactics).fold(f32::MIN, f32::max);
        out.retain(|p| p.tactics() >= best - SOUND);
        Some(out)
    }

    /// What fighter `x` has of the position `n` after a turn, `events` what happened in it.
    fn end(&self, e: &Engine, n: &State, x: usize, setups: [f32; 2], events: &[Event]) -> End {
        let (facts, sides) = (self.facts, [x, 1 - x]);
        let at = sides.map(|i| (facts.at(n, i).unwrap_or((facts.m.tile_at(n.fighters[i].pos), 0)), (n.fighters[i].cd_move - 1).max(0) as f32));
        let took = |pad: usize| events.iter().find_map(|v| if let Event::Pickup { fighter, pad: q, .. } = v { (*q as usize == pad + 1).then(|| *fighter as usize - 1) } else { None });
        let mut out = End { ours: setups[0], theirs: setups[1], ..Default::default() };
        for (pad, d) in e.map.pads.iter().enumerate() {
            let turns = at.map(|(at, held)| facts.turns_to(at, d.pos) as f32 + held);
            let left = Facts::pad_clock(n, pad);
            let out_by = turns.map(|t| (chebyshev(d.pos, e.map.center) - zone_radius_at(&e.rules, &e.map, n.tick + (t as i32).max(left as i32))).max(0));
            // (a dash can end past the pad it took)
            out.pads[pad] = if let Some(i) = took(pad) {
                let gets = sides.map(|k| (k == i) as u8 as f32);
                Some(Stake { kind: d.kind, left: 0, sure: Some((i != x) as usize), gets, turns: std::array::from_fn(|k| turns[k] * (1.0 - gets[k])), out: [0; 2] })
            } else {
                facts.pad(n, x, pad).map(|stand| {
                    let [first, other] = TAKES[(left > 6) as usize];
                    let (sure, gets) = match stand {
                        Stand::Sure => (Some(0), [first, other]),
                        Stand::Open => (None, [EITHER; 2]),
                        Stand::Lost => (Some(1), [other, first]),
                    };
                    Stake { kind: d.kind, left, sure, gets, turns, out: out_by }
                })
            };
        }
        let (a, b) = (n.fighters[x].pos, n.fighters[1 - x].pos);
        out.zone = sides.map(|i| zone_cost(e, n, i));
        out.seen = can_see(&e.rules, &e.map, a, b);
        out.apart = chebyshev(a, b);
        [out.away, out.flees] = sides.map(|i| likely(facts.away(n, i, AWAY_TURNS - 1)));
        out
    }
}

/// The hp fighter `i` loses to the zone if it goes straight back in, a step in two turns, where it is out of it now or
/// will be when it next closes.
fn zone_cost(e: &Engine, s: &State, i: usize) -> f32 {
    let (z, f) = (&e.rules.zone, &s.fighters[i]);
    let far = chebyshev(f.pos, e.map.center);
    let a_turn = (z.damage_base + z.damage_step * f.ticks_outside.div_euclid(z.damage_step_ticks)) as f32;
    // (the turns out of it: two for every tile, less those there are until it closes)
    let turns = (0..=ZONE_AHEAD).map(|t| 2 * (far - zone_radius_at(&e.rules, &e.map, s.tick + t)) - t).max().unwrap_or(0);
    turns.max(0) as f32 * a_turn
}

/// How many turns ahead the zone is looked at.
const ZONE_AHEAD: i32 = 24;

fn likely(stand: Stand) -> f32 {
    match stand {
        Stand::Sure => 1.0,
        Stand::Open => 0.5,
        Stand::Lost => 0.0,
    }
}

/// How often the side that is surely first at a power pad really takes it, and how often the other does, up to 6 turns
/// before something is on it and earlier (28,000 games on columns: shots and pushes come between). Where neither is sure
/// it is the same for both, however far away each is.
const TAKES: [[f32; 2]; 2] = [[0.64, 0.18], [0.62, 0.30]];
const EITHER: f32 = 0.45;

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
        let n = self.ends.len();
        for pad in 0..MAX_PADS {
            let all: Vec<Stake> = self.ends.iter().filter_map(|e| e.pads[pad]).collect();
            let Some(p) = all.first() else { continue };
            let name = if p.kind == PadKind::Power { "power" } else { "health" };
            let when = if p.left == 0 { "there now".to_string() } else { format!("{} turns after this one", p.left) };
            for (k, whose) in ["ours", "theirs"].into_iter().enumerate() {
                let sure = all.iter().filter(|p| p.sure == Some(k)).count();
                if sure > 0 {
                    let turns = all.iter().map(|p| p.turns[k]).sum::<f32>() / all.len() as f32;
                    why.push(format!("the {name} pad {when} is {whose} {}, {turns:.0} turns away", if sure == n { "whatever the other does".to_string() } else { format!("after {sure} of their {n} moves") }));
                }
            }
        }
        let zone = self.ends.iter().map(|e| e.zone[0]).fold(f32::MAX, f32::min);
        if zone > 0.0 && n > 0 {
            why.push(format!("costs {zone:.0} hp to the zone"));
        }
        for (k, what) in ["gets us out of their sight", "lets them out of our sight"].into_iter().enumerate() {
            let sure = self.ends.iter().filter(|e| [e.away, e.flees][k] == 1.0).count();
            if sure > 0 {
                why.push(format!("{what} after {sure} of their {n} moves"));
            }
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
