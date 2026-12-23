//! The strategy: what we want above the tactics, as a nudge.
//!
//! It never orders a move. In each mode moves nearer to what we want get a small bonus and moves away a small minus, by the
//! ticks it takes to get there by steps (the dash is worth more kept: a dash counts as one step nearer at most), added to what the tactics say a move is worth in hp; a bad position stays bad. The tactics
//! know that a pad is worth taking, the nudge only brings us near enough for them to pick it up (Mike, Dec 23 2026).
//!
//! Not in it: what to do behind with no heal up (his plan of Nov 20: back off and wait out their power-up).

use crate::map::PadKind;
use crate::movemap::facts::{Facts, Stand};
use crate::movemap::{turn_of, GOS};
use crate::geom::chebyshev;
use crate::state::State;
use crate::step::zone_radius_at;
use crate::{Engine, RawTurn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// a power pad is there or fills soon, and it is time to go to be in its area `SPARE` ticks before: this pad
    Pad(usize),
    /// the power pads are gone, a heal is up and we are behind in hp: this pad
    Heal(usize),
    /// we are ahead: don't let them get away
    Press,
    None,
}

/// hp for every tick nearer.
pub const NUDGE: f32 = 0.5;
/// How many ticks before a pad fills we want to be there.
pub const SPARE: usize = 5;

impl Mode {
    /// `walk`: the way to a pad is counted in steps; else with the dash, once it is ready, too.
    pub fn of(facts: &Facts, e: &Engine, s: &State, x: usize, walk: bool) -> Mode {
        let lead = s.fighters[x].hp - s.fighters[1 - x].hp;
        let Some(at) = facts.at(s, x) else { return if lead > 0 { Mode::Press } else { Mode::None } };
        // the pads of a kind it is time to go to, the one we can have first, and of two alike the one we are surely first at
        let pad = |kind: PadKind| {
            let all = e.map.pads.iter().enumerate().filter(|p| p.1.kind == kind).map(|(k, d)| (k, Facts::pad_clock(s, k), if walk { facts.steps_to(at, d.pos) } else { facts.turns_to(at, d.pos) }));
            let stand = |k: usize| match facts.pad(s, x, k) {
                Some(Stand::Sure) => 0,
                Some(Stand::Lost) => 2,
                _ => 1,
            };
            // (none that lies outside the zone by the time we are there)
            let in_zone = |k: usize, ahead: usize| chebyshev(e.map.pads[k].pos, e.map.center) <= zone_radius_at(&e.rules, &e.map, s.tick + ahead as i32);
            all.filter(|(k, clock, turns)| *clock <= turns + SPARE && *turns < 99 && in_zone(*k, *clock.max(turns))).min_by_key(|(k, clock, turns)| (stand(*k), *clock.max(turns), *turns)).map(|p| p.0)
        };
        if let Some(k) = pad(PadKind::Power) {
            return Mode::Pad(k);
        }
        match pad(PadKind::Health) {
            Some(k) if lead < 0 => Mode::Heal(k),
            _ if lead > 0 => Mode::Press,
            _ => Mode::None,
        }
    }

    /// The nudge of each move of fighter `x`, 0 for one it does not have.
    pub fn nudges(self, facts: &Facts, e: &Engine, s: &State, x: usize, walk: bool) -> [f32; GOS] {
        let to = match self {
            Mode::Pad(k) | Mode::Heal(k) => e.map.pads[k].pos,
            Mode::Press => s.fighters[1 - x].pos,
            Mode::None => return [0.0; GOS],
        };
        let Some(at) = facts.at(s, x) else { return [0.0; GOS] };
        let was = facts.turns_to(at, to) as f32;
        let walk = walk && !matches!(self, Mode::Press);
        let steps = |s: &State| facts.steps(s.fighters[x].pos, to) as i32;
        std::array::from_fn(|go| {
            if !crate::habits::may(e, s, x, go) {
                return 0.0;
            }
            let mut n = *s;
            let mut both = [RawTurn::IDLE; 2];
            both[x] = turn_of(go);
            e.step(&mut n, &both);
            if walk {
                // (what it took to step is the same for every step)
                return NUDGE * (e.rules.move_cooldown * (steps(s) - steps(&n)).min(1)) as f32;
            }
            facts.at(&n, x).map_or(0.0, |at| NUDGE * (was - facts.turns_to(at, to) as f32))
        })
    }
}
