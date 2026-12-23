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
use crate::proposals::{End, Proposal, Stake};
use crate::reach::play;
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
/// Ahead or behind by so much hp, a quarter of a hp for every tick of power-up counted with it.
pub const LEAD: f32 = 15.0;

/// What a move is good for and what it risks, each as a number of its own; a plan is a weight for each (`Plan::weights`).
pub const TERMS: usize = 13;
pub const NAMES: [&str; TERMS] = ["setups of ours", "setups on us", "power-up ours", "power-up theirs", "healing", "their healing", "in sight", "apart", "we get away", "they get away", "hit in the air", "the zone", "the zone for them"];
pub type Terms = [f32; TERMS];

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

    /// What each of `NAMES` is worth in hp.
    pub fn weights(self) -> Terms {
        // Our setups and theirs (feet alone get into fewer of them than shots and pushes would, and out of more: an hp of
        // them on the list is a third of one 20 turns later), a power-up taken and one kept from them, an hp healed and
        // one kept from them, staying in sight and keeping them from getting away (less than nothing: getting away
        // ourselves, and far). On columns the side that takes a power-up is 10 hp further ahead 60 turns later than if
        // the other takes it, the one that takes a health pad 25 (28,000 games): 5 for each half, and more where the plan
        // of the phase is to get one.
        let (mut ours, mut theirs, mut take, mut deny, mut heal, mut starve, mut press) = (0.3, 0.3, 5.0, 5.0, 0.8, 0.8, 0.0);
        match self {
            Plan::First => (take, deny) = (10.0, 10.0),
            Plan::Second => (ours, take, deny, press) = (0.4, 7.0, 10.0, 1.0),
            Plan::Other => (theirs, take, deny) = (0.4, 12.0, 7.0),
            Plan::Press | Plan::Finish => (ours, starve, press) = (0.4, 1.0, 2.0),
            Plan::Engage | Plan::EndEven => press = 1.0,
            Plan::Disengage => (ours, theirs, heal, press) = (0.2, 0.5, 1.0, -2.0),
            Plan::Kite => (ours, theirs, take, heal, press) = (0.2, 0.5, 8.0, 1.0, -2.0),
        }
        let away = f32::max(-press, 0.0);
        [ours, -theirs, take, -deny, heal, -starve, press, 0.5 * away, away, -f32::max(press, 0.0), -1.0, -1.0, 1.0]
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

/// The hp lead of fighter `x`, a quarter of a hp for every tick of power-up it has more counted with it.
pub fn edge(s: &State, x: usize) -> f32 {
    (s.fighters[x].hp - s.fighters[1 - x].hp) as f32 + 0.25 * (power(s, x) - power(s, 1 - x)) as f32
}

/// A proposal and what it does for the plan.
#[derive(Clone, Debug)]
pub struct Ranked {
    pub proposal: Proposal,
    /// in hp, more is better; without what its attack starts
    pub worth: f32,
    /// what starting the setup that is on now adds with its attack
    pub start: f32,
    pub terms: Terms,
}

impl Ranked {
    pub fn all(&self) -> f32 {
        self.worth + self.start
    }

    /// Where its worth comes from: every term that counts, in hp.
    pub fn parts(&self, w: &Terms) -> String {
        let all = (0..TERMS).map(|k| (NAMES[k], w[k] * self.terms[k])).chain([("starts a setup", self.start)]);
        all.filter(|p| p.1.abs() > 0.05).map(|p| format!("{} {:+.1}", p.0, p.1)).collect::<Vec<_>>().join(", ")
    }
}

/// What is left of a pad's worth a turn further away.
const TURN: f32 = 0.975;

/// The terms of a proposal of fighter `x` where one of the other's moves leads.
pub fn terms(e: &Engine, s: &State, x: usize, p: &Proposal, end: &End) -> Terms {
    let heals = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
    // Every turn still to go takes something off, or a pad that is ours would never be walked to. A second health pad
    // heals what the first leaves. Out of the zone a way there and back costs four turns a tile.
    let near = |kind: PadKind| end.pads.iter().flatten().filter(move |q| q.kind == kind);
    let turns = |q: &Stake, k: usize| TURN.powf(q.turns[k].max(q.left as f32));
    let power = |k: usize| near(PadKind::Power).filter(|q| q.out[k] == 0).map(|q| q.gets[k] * turns(q, k)).sum::<f32>();
    let heal = |k: usize, i: usize| {
        let mut all: Vec<(f32, i32)> = near(PadKind::Health).map(|q| (q.gets[k] * turns(q, k), heals - 4 * q.out[k] * e.rules.zone.damage_base)).collect();
        all.sort_by(|a, b| (b.0 * b.1 as f32).total_cmp(&(a.0 * a.1 as f32)));
        let mut missing = e.rules.max_hp - s.fighters[i].hp;
        all.iter().map(|(gets, most)| {
            let now = missing.clamp(0, (*most).max(0));
            missing -= now;
            gets * now as f32
        }).sum::<f32>()
    };
    [
        end.ours,
        end.theirs,
        power(0),
        power(1),
        heal(0, x),
        heal(1, 1 - x),
        end.seen as u8 as f32,
        (end.apart as f32 - 5.0).max(0.0),
        end.away,
        end.flees,
        p.air,
        end.zone[0],
        end.zone[1],
    ]
}

/// The searcher's proposals for fighter `x` in the order of a plan's weights, the best first. Both move at once: a move
/// is worth what it is against the moves the other side would make if it wanted the opposite.
pub fn rank(e: &Engine, s: &State, x: usize, w: &Terms, list: &[Proposal]) -> Vec<Ranked> {
    let Some(first) = list.first() else { return Vec::new() };
    let all: Vec<Vec<Terms>> = list.iter().map(|p| p.ends.iter().map(|end| terms(e, s, x, p, end)).collect()).collect();
    let worth: Vec<Vec<f32>> = all.iter().map(|row| row.iter().map(|t| (0..TERMS).map(|k| w[k] * t[k]).sum()).collect()).collect();
    let (_, theirs) = play(list.len(), first.ends.len(), &|r, c| worth[r][c], ROUNDS);
    let mean = |by: &dyn Fn(usize) -> f32| theirs.iter().enumerate().filter(|q| *q.1 > 0.0).map(|(c, q)| q * by(c)).sum::<f32>();
    let mut out: Vec<Ranked> = list
        .iter()
        .enumerate()
        .map(|(r, p)| {
            let terms: Terms = std::array::from_fn(|k| mean(&|c| all[r][c][k]));
            // (started, a setup is worth its hp in full)
            let start = p.starts.map_or(0.0, |(_, hp)| (hp - w[0] * terms[0]).max(0.0));
            Ranked { proposal: p.clone(), worth: mean(&|c| worth[r][c]), start, terms }
        })
        .collect();
    out.sort_by(|a, b| b.all().total_cmp(&a.all()).then(a.proposal.go.cmp(&b.proposal.go)));
    out
}

const ROUNDS: usize = 200;
