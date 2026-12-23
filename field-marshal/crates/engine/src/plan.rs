//! The strategy layer: ranks the searcher's proposals by how much each does for the plan of the phase we are in.
//!
//! The plan is Mike's (Nov 20 2026):
//! - Opening: get the first power-up, and the second if possible. With the first: deal damage, build a lead, take or
//!   deny the second. Without it: make sure of the other one; trade to win or stay level.
//! - Middle: ahead in hp or power: press, deny heals, deny escapes, trade until they are dead. Even: engage. Behind:
//!   disengage, avoid, heal, wait out their power-up.
//! - End: ahead: engage and trade until they are dead. Even: engage. Behind: keep away, take the other health pad or go
//!   for the next power-up.
//!
//! A slam is a way to win hp in any of them, not a plan. The layer only picks between moves the searcher proposed, and
//! every one of those carries what it risks, so a plan does not talk the bot into a hit: hp that a move surely loses
//! counts in full in every phase.

use crate::map::PadKind;
use crate::proposals::{Pads, Proposal};
use crate::state::{State, NO_BUFF};
use crate::Engine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// opening, nobody has had a power-up: get the first
    First,
    /// opening, we had the first: damage, and take or deny the second
    Second,
    /// opening, they had the first: make sure of the other
    Other,
    /// middle, ahead: press, deny heals and escapes
    Press,
    /// middle, even
    Engage,
    /// middle, behind: get away, heal, wait out their power-up
    Disengage,
    /// end, ahead: trade until they are dead
    Finish,
    /// end, even
    EndEven,
    /// end, behind: keep away, heal, next power-up
    Kite,
}

/// From this tick on it is the end.
pub const END: i32 = 400;
/// Ahead or behind by so much hp, half a hp for every tick of power-up counted with it.
pub const LEAD: f32 = 15.0;

/// How much an hp or a chance counts for the plan.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// an hp our setups win, and one theirs win
    pub ours: f32,
    pub theirs: f32,
    /// a power-up of ours, and one kept from them, in hp
    pub take: f32,
    pub deny: f32,
    /// an hp we can heal, and one kept from them
    pub heal: f32,
    pub starve: f32,
    /// staying in their sight and near them; less than nothing: out of it and away
    pub press: f32,
}

impl Plan {
    pub fn of(e: &Engine, s: &State, x: usize, had: [bool; 2]) -> Plan {
        let edge = edge(s, x);
        if s.tick >= END.min(e.rules.max_ticks * 2 / 3) {
            return if edge >= LEAD { Plan::Finish } else if edge <= -LEAD { Plan::Kite } else { Plan::EndEven };
        }
        // the opening lasts until both first power-ups are gone or out of reach
        let to_come = e.map.pads.iter().zip(&s.pads).any(|(d, p)| d.kind == PadKind::Power && (p.available || s.tick < first_spawn(e)));
        if to_come && s.tick < OPENING {
            return match had {
                [false, false] => Plan::First,
                h if h[x] => Plan::Second,
                _ => Plan::Other,
            };
        }
        if edge >= LEAD { Plan::Press } else if edge <= -LEAD { Plan::Disengage } else { Plan::Engage }
    }

    pub fn name(self) -> &'static str {
        match self {
            Plan::First => "opening: get the first power-up",
            Plan::Second => "opening, first power-up ours: damage, take or deny the second",
            Plan::Other => "opening, first power-up theirs: make sure of the other",
            Plan::Press => "middle, ahead: press, deny heals and escapes",
            Plan::Engage => "middle, even: engage",
            Plan::Disengage => "middle, behind: get away, heal, wait out their power-up",
            Plan::Finish => "end, ahead: trade until they are dead",
            Plan::EndEven => "end, even: engage",
            Plan::Kite => "end, behind: keep away, heal, next power-up",
        }
    }

    pub fn weights(self) -> Weights {
        let w = Weights { ours: 1.0, theirs: 1.0, take: 19.0, deny: 19.0, heal: 0.5, starve: 0.5, press: 0.0 };
        match self {
            Plan::First => Weights { take: 25.0, deny: 25.0, ..w },
            Plan::Second => Weights { ours: 1.25, press: 1.0, ..w },
            Plan::Other => Weights { theirs: 1.25, take: 30.0, ..w },
            Plan::Press => Weights { ours: 1.25, starve: 1.0, press: 2.0, ..w },
            Plan::Engage | Plan::EndEven => Weights { press: 1.0, ..w },
            Plan::Disengage => Weights { ours: 0.75, theirs: 1.5, heal: 1.0, press: -2.0, ..w },
            Plan::Finish => Weights { ours: 1.25, starve: 1.0, press: 2.0, ..w },
            Plan::Kite => Weights { ours: 0.75, theirs: 1.5, take: 25.0, heal: 1.0, press: -2.0, ..w },
        }
    }
}

/// The opening is over by this tick at the latest.
const OPENING: i32 = 150;

fn first_spawn(e: &Engine) -> i32 {
    e.rules.pickups.as_ref().map_or(0, |p| p.first_spawn)
}

fn power(s: &State, x: usize) -> i32 {
    let until = s.fighters[x].power_until;
    if until == NO_BUFF { 0 } else { (until - s.tick + 1).max(0) }
}

/// The hp lead of fighter `x`, half a hp for every tick of power-up it has more counted with it.
pub fn edge(s: &State, x: usize) -> f32 {
    (s.fighters[x].hp - s.fighters[1 - x].hp) as f32 + 0.5 * (power(s, x) - power(s, 1 - x)) as f32
}

/// A proposal and what it does for the plan.
#[derive(Clone, Copy, Debug)]
pub struct Ranked {
    pub proposal: Proposal,
    /// in hp, more is better; without what its attack starts
    pub worth: f32,
    /// what starting the setup that is on now adds with its attack
    pub start: f32,
    /// the parts of `worth`: our setups, theirs, power pad, health pad, near or away, shots
    pub parts: [f32; 6],
}

/// What is left of a pad's worth a step further away from it.
const STEP: f32 = 0.95;

/// How much of a way in or out counts where the other plays it well, the rest being for a reply like any other.
const EXACT: f32 = 0.7;

/// The searcher's proposals for fighter `x` in the order of the plan, the best first.
pub fn rank(e: &Engine, s: &State, x: usize, plan: Plan, list: &[Proposal]) -> Vec<Ranked> {
    let w = plan.weights();
    let heals = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
    let missing = [x, 1 - x].map(|i| (e.rules.max_hp - s.fighters[i].hp).clamp(0, heals) as f32);
    let (power_left, theirs_on) = (power(s, 1 - x), power(s, 1 - x) > 0);
    let way = |w: &crate::reach::Way| EXACT * w.hp + (1.0 - EXACT) * w.mean;
    let mut out: Vec<Ranked> = list
        .iter()
        .map(|p| {
            // being surely first is worth it in full only on the pad: every step still to go takes something off,
            // or a pad that is ours would never be walked to
            let chance = |q: Option<Pads>, k: usize| q.map_or(0.0, |q| q.first[k] * if q.left[k] == 0 { STEP.powf(q.steps[k]) } else { 1.0 });
            // near and in sight, up to 5 tiles; away counts double while their power-up runs
            let near = p.seen - 0.2 * (p.apart - 5.0).max(0.0);
            let press = if w.press < 0.0 && theirs_on && power_left > 0 { 2.0 * w.press } else { w.press };
            let parts = [
                w.ours * way(&p.into),
                -w.theirs * way(&p.leaves),
                w.take * chance(p.power, 0) - w.deny * chance(p.power, 1),
                w.heal * missing[0] * chance(p.health, 0) - w.starve * missing[1] * chance(p.health, 1),
                press * near,
                -p.air - p.shot,
            ];
            let start = p.starts.map_or(0.0, |(_, hp)| (w.ours * hp - parts[0]).max(0.0));
            Ranked { proposal: *p, worth: parts.iter().sum(), start, parts }
        })
        .collect();
    out.sort_by(|a, b| (b.worth + b.start).total_cmp(&(a.worth + a.start)).then(a.proposal.go.cmp(&b.proposal.go)));
    out
}
