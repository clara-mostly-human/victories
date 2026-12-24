//! What a solved position says about a turn, as a limit to the search's choice and not in its place.
//!
//! An answer counts hp over 6 to 8 ticks and nothing else. Where hp is level, standing still and doing nothing gives up as little as
//! anything, and a shot that only pays later looks like no gain. So the answer says which moves (a step, a dash, standing still) give up
//! next to nothing, with what the shots in the air cost each of them, and the search chooses among those, its attack included. Only where
//! one move is left is that played outright.
//!
//! A relative's answer counts where the fighter itself has the very same at hand and the other less (`FamilyBook::find_theirs`): what it
//! could do with something it has more, a relative does not know.

use crate::family::FamilyBook;
use crate::laidon::{without, GivesBook, Give, Kin, Of};
use crate::shotmask::{costs, costs_with_frost, slot};
use crate::solved::{Book, Found};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// A move that gives up no more than this many hp above the least stays in the choice.
pub const LEVEL: f32 = 0.5;

/// Moves a record of `Gives` has room for: with fewer in it, a move that is missing was not worked out; else it is the worst.
const ROOM: usize = 16;

#[derive(Clone, Debug)]
pub enum Says {
    /// the moves that stay, each with its best turn and the hp it gives up in all
    Among(Vec<Give>),
    /// nobody worked out what the other moves give up, but this turn gains hp for sure
    Gain(RawTurn),
    /// nobody worked it out and no hp is gained: the search is free
    Noted(RawTurn),
}

#[derive(Clone, Debug)]
pub struct Narrow {
    pub says: Says,
    /// the moves that were worked out, by slot
    pub known: Vec<usize>,
    pub of: Of,
    pub kin: Kin,
    pub depth: u32,
    pub worth: f32,
}

impl Narrow {
    /// Only one move is left (or a sure gain is to be had).
    pub fn settles(&self) -> bool {
        match &self.says {
            Says::Among(l) => l.len() == 1 && self.known.len() > 1,
            Says::Gain(_) => true,
            Says::Noted(_) => false,
        }
    }

    /// Some moves are out, more than one is left.
    pub fn narrows(&self) -> bool {
        matches!(&self.says, Says::Among(l) if l.len() > 1 && l.len() < self.known.len())
    }

    /// Whether `t` stays in the choice.
    pub fn allows(&self, t: &RawTurn) -> bool {
        match &self.says {
            Says::Noted(_) => true,
            Says::Gain(g) => g == t,
            Says::Among(l) => match l.iter().find(|g| slot(&g.turn) == slot(t)) {
                // (a move that does without an attack takes any; one that needs its attack takes that weapon, and where hp is to be had by
                // it that very shot)
                Some(g) => g.turn.attack == RawTurn::IDLE.attack || g.turn == *t || self.worth <= LEVEL && weapon(&g.turn) == weapon(t),
                None => !self.known.contains(&slot(t)) && self.known.len() < ROOM,
            },
        }
    }

    /// The turn to play for a search that has `own` as its turn and gave its turns these visits (turn, visits, value). None: its own.
    pub fn play(&self, own: &RawTurn, acts: &[(RawTurn, u32, f64)]) -> Option<RawTurn> {
        if self.allows(own) {
            return None;
        }
        match &self.says {
            Says::Noted(_) => None,
            Says::Gain(t) => Some(*t),
            Says::Among(l) if l.len() == 1 => Some(l[0].turn),
            Says::Among(l) => {
                if let Some(a) = acts.iter().filter(|a| a.1 > 0 && self.allows(&a.0)).max_by_key(|a| a.1) {
                    return Some(a.0);
                }
                // (the search looked at none of them: the move it looked at most, of the same the one that gives up least, a step before a dash)
                let looks = |g: &Give| acts.iter().filter(|a| slot(&a.0) == slot(&g.turn)).map(|a| a.1).sum::<u32>();
                l.iter().min_by(|a, b| looks(b).cmp(&looks(a)).then(a.hp.total_cmp(&b.hp)).then((slot(&a.turn) > 8).cmp(&(slot(&b.turn) > 8)))).map(|g| g.turn)
            }
        }
    }
}

fn weapon(t: &RawTurn) -> Option<u8> {
    match t.attack {
        victris_engine::turn::AttackIn::Named { attack, .. } => Some(attack as u8),
        _ => None,
    }
}

/// What the solved positions say about fighter `x`'s turn in `s`: the position as it is, without its shots, without shots and frost (each
/// laid on top, `laidon`), and then the same of its relatives. The first that knows what the moves give up; else the first there is.
pub fn ask(e: &Engine, s: &State, x: usize, book: &Book, gives: Option<&GivesBook>, kin: Option<&FamilyBook>, u: f64) -> Option<Narrow> {
    let air = [(Of::Whole, true), (Of::WithoutShots, s.n_projectiles > 0), (Of::WithoutShotsAndFrost, s.n_areas > 0)];
    let bare = |s: &State, of: Of| if of == Of::Whole { *s } else { without(s, of == Of::WithoutShotsAndFrost) };
    let mut first = None;
    for whose in [Kin::Same, Kin::Theirs] {
        for (of, _) in air.iter().filter(|a| a.1) {
            // the position answered, without what is laid on it
            let there = bare(s, *of);
            let got: Option<(State, Found)> = match whose {
                Kin::Same => book.find(e, &there, x).map(|f| (there, f)),
                _ => kin.and_then(|k| k.find_theirs(e, &there, x, book)).map(|r| (r.state, r.found)),
            };
            let Some((there, f)) = got else { continue };
            let n = says(e, s, &there, x, *of, whose, &f, gives, u);
            if matches!(n.says, Says::Among(_)) {
                return Some(n);
            }
            first = first.or(Some(n));
        }
    }
    first
}

#[allow(clippy::too_many_arguments)]
fn says(e: &Engine, s: &State, there: &State, x: usize, of: Of, kin: Kin, f: &Found, gives: Option<&GivesBook>, u: f64) -> Narrow {
    // (a relative can lack less hp than there is lacking here, and what a shot takes hangs on that)
    let mut full = *there;
    (full.projectiles, full.n_projectiles) = (s.projectiles, s.n_projectiles);
    for (f, real) in full.fighters.iter_mut().zip(&s.fighters) {
        (f.hp, f.power_until) = (real.hp, real.power_until);
    }
    let shots = match of {
        Of::Whole => [0; 17],
        Of::WithoutShots => costs(e, &full, x, f.depth),
        Of::WithoutShotsAndFrost => {
            (full.areas, full.n_areas) = (s.areas, s.n_areas);
            costs_with_frost(e, &full, x, f.depth)
        }
    };
    let n = |says, known| Narrow { says, known, of, kin, depth: f.depth, worth: f.worth };
    match gives.and_then(|g| g.find(e, there, x, f.depth)).filter(|g| !g.all.is_empty()) {
        Some(g) => {
            let mut all: Vec<Give> = g.all.iter().map(|g| Give { hp: g.hp + shots[slot(&g.turn)] as f32, ..*g }).collect();
            // (the solved turns give up nothing, where there are several only as a mix: alone each would)
            for m in f.mix.iter().filter(|m| m.1 > 0.02) {
                let (k, hp) = (slot(&m.0), shots[slot(&m.0)] as f32);
                match all.iter_mut().find(|g| slot(&g.turn) == k) {
                    Some(g) if g.hp <= hp => {}
                    Some(g) => *g = Give { turn: m.0, hp, fewer: 0 },
                    None => all.push(Give { turn: m.0, hp, fewer: 0 }),
                }
            }
            let least = all.iter().map(|g| g.hp).fold(f32::INFINITY, f32::min);
            n(Says::Among(all.iter().filter(|g| g.hp <= least + LEVEL).copied().collect()), all.iter().map(|g| slot(&g.turn)).collect())
        }
        None => {
            let t = f.draw(u);
            n(if f.worth > LEVEL && shots[slot(&t)] == 0 { Says::Gain(t) } else { Says::Noted(t) }, Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::geom::P;

    fn give(turn: RawTurn, hp: f32) -> Give {
        Give { turn, hp, fewer: 0 }
    }

    fn of(l: Vec<Give>, known: Vec<usize>, worth: f32) -> Narrow {
        Narrow { says: Says::Among(l), known, of: Of::Whole, kin: Kin::Same, depth: 7, worth }
    }

    /// Where standing still is as good as anything, the search keeps its shot; a move that is out is not played, and the search's next
    /// choice takes its place, not the first turn of the answer.
    #[test]
    fn the_search_chooses_among_what_is_left() {
        let at: P = [3, 4];
        let shot = |d: Option<u8>| d.map_or(RawTurn::IDLE, RawTurn::step).with_attack(0, at);
        let n = of(vec![give(RawTurn::IDLE, 0.0), give(RawTurn::step(2), 0.3)], vec![0, 1, 2, 3], 0.0);
        assert!(n.narrows() && !n.settles());
        assert_eq!(n.play(&shot(None), &[]), None);
        assert_eq!(n.play(&shot(Some(2)), &[]), None);
        let acts = [(RawTurn::step(1), 50, 0.1), (shot(Some(2)), 30, 0.1), (RawTurn::IDLE, 20, 0.2)];
        assert_eq!(n.play(&RawTurn::step(1), &acts), Some(shot(Some(2))));
        // (the search looked at nothing that is left)
        assert_eq!(n.play(&RawTurn::step(1), &acts[..1]), Some(RawTurn::IDLE));
        // a move nobody worked out is not out
        assert_eq!(n.play(&RawTurn::dash(5), &acts), None);
    }

    /// One move left: played outright, with its shot where hp is to be had by that.
    #[test]
    fn one_move_left_is_played() {
        let hit = RawTurn::step(4).with_attack(0, [7, 7]);
        let n = of(vec![give(hit, 0.0)], vec![0, 5, 6], 6.0);
        assert!(n.settles());
        assert_eq!(n.play(&RawTurn::IDLE, &[(RawTurn::IDLE, 9, 0.0)]), Some(hit));
        assert_eq!(n.play(&RawTurn::step(4), &[]), Some(hit));
        assert_eq!(n.play(&hit, &[]), None);
        // without a gain any shot of that weapon does
        let level = of(vec![give(hit, 0.0)], vec![0, 5, 6], 0.0);
        assert_eq!(level.play(&RawTurn::step(4).with_attack(0, [1, 1]), &[]), None);
    }
}
