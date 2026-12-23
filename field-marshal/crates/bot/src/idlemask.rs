//! Doing nothing costs more with every tick in a row (Mike, Dec 23 2026: "add it as a mask").
//!
//! By hp alone a position where nobody can gain within the ticks solved is worth as much whatever is played, so two that both play
//! by hp stand and look at each other. The answers stay as they are. Like the shots (`shotmask`) the cost is laid on top when a move
//! is chosen: to stand still and use nothing gives up `step` hp more for the first tick, twice that for the second in a row, and so
//! on, and the move that gives up least is played. Any move or attack sets the count back.

use std::cell::RefCell;
use std::collections::HashMap;
use victris_engine::state::FState;
use victris_engine::turn::{AttackIn, DirIn, RawTurn};
use victris_engine::State;

/// Does this turn do nothing: no step, no dash, no attack?
pub fn nothing(t: &RawTurn) -> bool {
    t.mv == DirIn::None && t.dash == DirIn::None && t.attack == AttackIn::None
}

/// The hp that doing nothing costs after `idle` such ticks in a row.
pub fn cost(step: f64, idle: u32) -> f64 {
    step * (idle + 1) as f64
}

/// The ticks in a row that fighter `x` has done nothing at `now`, a tick after `was`, when it had been `idle` of them: by what the two
/// positions say. A fighter that could not act keeps its count.
pub fn since(was: &State, now: &State, x: usize, idle: u32) -> u32 {
    let (a, b) = (&was.fighters[x], &now.fighters[x]);
    if now.tick != was.tick + 1 {
        return 0;
    }
    if a.state != FState::Idle {
        return idle;
    }
    let rose = |a: i32, b: i32| b > (a - 1).max(0);
    let did = a.pos != b.pos || rose(a.cd_dash, b.cd_dash) || rose(a.cd_move, b.cd_move) || a.cd_attack.iter().zip(&b.cd_attack).any(|(a, b)| rose(*a, *b));
    if did { 0 } else { idle + 1 }
}

thread_local! {
    /// for each game and side: its last position as that side believed it, and the ticks in a row it has done nothing
    static COUNT: RefCell<HashMap<(i64, usize), (State, u32)>> = RefCell::new(HashMap::new());
}

/// To be called every tick, in sight or not, with what `me` believes.
pub fn note(s: &State, me: usize, seed: i64) {
    COUNT.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() > 16 {
            l.retain(|k, _| k.0 == seed);
        }
        let e = l.entry((seed, me)).or_insert((*s, 0));
        if s.tick != e.0.tick {
            *e = (*s, since(&e.0, s, me, e.1));
        }
    });
}

/// How many ticks in a row `me` has done nothing at tick `tick`.
pub fn count(me: usize, seed: i64, tick: i32) -> u32 {
    COUNT.with(|l| l.borrow().get(&(seed, me)).filter(|e| e.0.tick == tick).map_or(0, |e| e.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::Engine;

    #[test]
    fn counts_ticks_in_a_row() {
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(3);
        let gun = e.rules.attack_index("ranged").unwrap();
        let at = s.fighters[1].pos;
        let free = (0..8).find(|d| { let mut t = s; e.step(&mut t, &[RawTurn::step(*d), RawTurn::IDLE]); t.fighters[0].pos != s.fighters[0].pos }).unwrap();
        note(&s, 0, 3);
        for (turn, want) in [(RawTurn::IDLE, 1), (RawTurn::IDLE, 2), (RawTurn::IDLE.with_attack(gun, at), 0), (RawTurn::IDLE, 1), (RawTurn::step(free), 0), (RawTurn::IDLE, 1)] {
            e.step(&mut s, &[turn, RawTurn::IDLE]);
            note(&s, 0, 3);
            assert_eq!(count(0, 3, s.tick), want, "{turn:?} at {}", s.tick);
        }
        assert!((cost(0.05, 2) - 0.15).abs() < 1e-9);
    }
}
