//! Turns out of the other's sight: the risk of each of our moves (`victris_engine::unseen`) in the search's choice.
//!
//! Playbook, both 0 (off) by default, on the maps in `ODDS`:
//! - `unseen_price`: every hp a move loses on average to the other's shots from out of sight, over the next ticks, costs it this
//!   much of the network's value. A hp is worth about 0.01; at 800 lines the search hardly notices that much.
//! - `unseen_near`: the moves with at least this share of the lines of the most searched one can be played in its place: the one that
//!   saves the most hp, if by the search's own results it doesn't lose more than that (`unseen_worth` of the value for a hp, 0.01).
//! - `unseen_seek`: with either, what a move gives up of going after the other or exploring (`victris_engine::seek`) counts beside
//!   its risk, hp for hp times this.
//! - `unseen_still`: with either, a file (`bin/hidworth --pack`) with what every position is worth from there on. Each move is then counted in full,
//!   in hp and without weights (`Unseen::counted`), in place of `unseen_seek`. Lost 3-11 and 0-8 to the bot without it: the tables tell good
//!   places from bad ones, but between the moves of one turn out of sight they tell nothing of what comes (`bin/hidworth --moves`).
//! - `unseen_fire`: with either, the gun is fired blind at the best aim after the move from this chance of a sure hit on, when it is
//!   ready and the turn has no other attack; and with `unseen_near` what that brings beyond the chance counts for the move. On 60
//!   games against songbird our bots fired 10.9 blind shots a game with 0.9 sure hits; from 0.06 on it is 11.4 with 1.6.

use crate::policy::Playbook;
use crate::tracker::Tracker;
use std::sync::OnceLock;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::stayout::go_of;
use victris_engine::geom::{DIR_VEC, P};
use victris_engine::rules::AttackKind;
use victris_engine::state::State;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::stillworth::Worth;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

/// How fighters move out of sight, by map: the weights of `habits::Part::Dark`, from songbird's games (`bin/habits --hidden`).
const ODDS: [(&str, &[u8]); 1] = [("columns-21", include_bytes!("../../engine/data/unseen-columns-21.f32"))];

fn slot(map: &str) -> Option<(&'static OnceLock<Tables<'static>>, &'static [u8])> {
    static ALL: [OnceLock<Tables<'static>>; ODDS.len()] = [const { OnceLock::new() }; ODDS.len()];
    ODDS.iter().zip(&ALL).find(|x| x.0 .0 == map).map(|x| (x.1, x.0 .1))
}

/// The tables for the map of `e`, worked out now if they are not there yet (some seconds). None: not a map it knows.
pub fn work_out(e: &Engine) -> Option<&'static Tables<'static>> {
    let (slot, odds) = slot(&e.map.name)?;
    Some(slot.get_or_init(|| {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let weights = odds.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        Tables::new(e, Box::leak(Box::new(Facts::of_feet(e))), weights)
    }))
}

/// What every position is worth from there on, by the file the playbook names. (One map so far.)
static STILL: OnceLock<Worth> = OnceLock::new();

/// Reads that file if there is one and it isn't read yet.
pub fn settle(pb: &Playbook, e: &Engine) {
    let Some(t) = slot(&e.map.name).filter(|_| on(pb) && !pb.unseen_still.is_empty()).and_then(|s| s.0.get()) else { return };
    STILL.get_or_init(|| std::fs::read(&pb.unseen_still).map_err(|x| x.to_string()).and_then(|b| Worth::unpacked(t.m, &b)).unwrap_or_else(|x| panic!("{}: {x}", pb.unseen_still)));
}

/// Whether the playbook asks for any of this.
pub fn on(pb: &Playbook) -> bool {
    pb.unseen_price > 0.0 || pb.unseen_near > 0.0
}

/// What a match begins with: the picture of both fighters, if the playbook asks for it and the tables are there.
pub fn begin(pb: &Playbook, e: &Engine) -> Option<Unseen<'static>> {
    let (slot, _) = slot(&e.map.name).filter(|_| on(pb))?;
    slot.get().map(Unseen::new)
}

/// Our best blind shot after each move, if the gun is ready: the aim, how likely it is a sure hit, and its damage.
pub fn shots(t: &Tracker, pb: &Playbook, s: &State) -> Option<Shots> {
    let d = t.dark.as_ref().filter(|_| on(pb) && pb.unseen_fire > 0.0)?;
    let (e, me) = (&t.engine, &s.fighters[t.me]);
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).filter(|g| me.cd_attack[*g] == 0)?;
    let more = e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| me.power_until > s.tick).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32);
    Some(Shots { gun: gun as u8, damage: e.rules.attacks[gun].damage as f32 * more, aims: d.best_shots()? })
}

pub struct Shots {
    gun: u8,
    damage: f32,
    aims: [Option<(P, f32)>; GOS],
}

impl Shots {
    /// The turn with the best shot in it, if it is likely enough. `from`: where we stand before it.
    pub fn fired(&self, turn: RawTurn, from: P, least: f32) -> Option<RawTurn> {
        let free = match turn.attack {
            AttackIn::Named { attack, .. } => attack == self.gun,
            _ => true,
        };
        let go = go_of(&turn);
        let (aim, _) = self.aims[go].filter(|a| free && a.1 >= least)?;
        let at = if go == 0 { from } else { let d = DIR_VEC[(go - 1) % 8]; [from[0] + d[0], from[1] + d[1]] };
        Some(RawTurn { attack: AttackIn::Named { attack: self.gun, target: TargetIn::Tile([at[0] + aim[0], at[1] + aim[1]]) }, ..turn })
    }
}

/// What each of our moves loses to their shots from out of sight on average, in hp, and with `unseen_seek` what it gives up of
/// the plan, less what our own best shot after it brings; and less the one that loses least.
pub fn risks(t: &Tracker, pb: &Playbook, shots: Option<&Shots>) -> Option<[f32; GOS]> {
    let d = t.dark.as_ref().filter(|_| on(pb))?;
    if let Some(worth) = STILL.get().filter(|_| !pb.unseen_still.is_empty()).and_then(|w| d.counted(w)) {
        let best = worth.iter().flatten().copied().fold(f32::MIN, f32::max);
        return Some(worth.map(|x| x.map_or(1000.0, |x| best - x)));
    }
    let mut hp = d.risk_hp()?;
    if pb.unseen_seek > 0.0 {
        // (slowed or stunned: the danger alone)
        let gives = d.nudge().map_or([None; GOS], |n| n.1);
        // (half way is no way: of the moves that don't go the plan's way none is better than another)
        let off = gives.iter().flatten().copied().filter(|g| *g > ON_WAY).fold(f32::INFINITY, f32::min);
        hp.iter_mut().zip(gives).for_each(|(x, g)| if let (Some(x), Some(g)) = (x.as_mut(), g) { *x += if g > ON_WAY { off } else { g } * pb.unseen_seek as f32 });
    }
    if let Some(b) = shots {
        hp.iter_mut().zip(&b.aims).for_each(|(x, a)| if let (Some(x), Some(a)) = (x.as_mut(), a) { *x -= b.damage * (a.1 - pb.unseen_fire as f32).max(0.0) });
    }
    let least = hp.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(hp.map(|x| x.map_or(1000.0, |x| x - least)))
}

/// The hp each of our moves surely loses to what they have in the air already: `risks` only knows what is not fired yet.
pub fn in_the_air(t: &Tracker, s: &State) -> [i32; GOS] {
    let air = t.dark.as_ref().map_or(Vec::new(), |d| d.t.facts.air(&t.engine, s, t.me));
    std::array::from_fn(|g| air.iter().filter(|a| a.out[g] == Some(false)).map(|a| a.hp).sum())
}

/// The turn to play of these (each with its share of the lines and its result): among the moves with `near` of the lines of the most
/// searched one that by the search's own results lose less than they save, the one that saves the most, if that is enough to count;
/// with what is searched most of its attacks. A move that `air` hits harder than the first is none. None: the search's own.
pub fn safer(turns: &[(RawTurn, f32, f32)], risks: &[f32; GOS], air: &[i32; GOS], near: f32, worth: f32) -> Option<usize> {
    let mut lines = [0.0f32; GOS];
    let mut most: [Option<usize>; GOS] = [None; GOS];
    for (i, a) in turns.iter().enumerate() {
        let go = go_of(&a.0);
        lines[go] += a.1;
        if most[go].map_or(true, |k| a.1 > turns[k].1) {
            most[go] = Some(i);
        }
    }
    let first = (0..GOS).max_by(|a, b| lines[*a].total_cmp(&lines[*b]))?;
    let had = turns[most[first]?].2;
    let saves = |g: usize| risks[first] - risks[g];
    let good = |g: &usize| lines[*g] >= near * lines[first] && air[*g] <= air[first] && saves(*g) >= COUNTS && most[*g].is_some_and(|i| turns[i].2 + worth * saves(*g) >= had);
    (0..GOS).filter(good).max_by(|a, b| saves(*a).total_cmp(&saves(*b))).and_then(|g| most[g])
}

/// Less hp than this is no reason to play another move.
const COUNTS: f32 = 0.05;
/// A move that gives up no more hp of the plan's than this goes the plan's way.
const ON_WAY: f32 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::movemap::turn_of;

    #[test]
    fn the_least_risk_of_the_moves_about_as_good() {
        let (mut risks, mut air) = ([0.0; GOS], [0; GOS]);
        (risks[1], risks[2], risks[3]) = (1.0, 0.4, 0.0);
        let turn = |d: u8| RawTurn::step(d);
        let turns = [(turn(0), 0.5, 0.0), (turn(1), 0.3, 0.0), (turn(2), 0.05, 0.0), (turn(3), 0.15, 0.0)];
        // (two steps have no risk: one with a third of the lines of the first, one with a tenth)
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), Some(3));
        assert_eq!(safer(&turns, &risks, &air, 0.5, 0.01), Some(1));
        assert_eq!(safer(&turns, &risks, &air, 0.9, 0.01), None);
        // (what it saves is less than the search says it loses)
        let mut worse = turns;
        worse[3].2 = -0.011;
        assert_eq!(safer(&worse, &risks, &air, 0.25, 0.01), Some(1));
        // (a shot in the air hits it there)
        air[4] = 12;
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), Some(1));
        risks[1] = 0.04;
        assert_eq!(safer(&turns, &risks, &air, 0.25, 0.01), None);
    }

    #[test]
    fn a_blind_shot_from_where_the_move_ends() {
        let mut aims = [None; GOS];
        (aims[0], aims[3]) = (Some(([2, -1], 0.05)), Some(([-3, 4], 0.2)));
        let s = Shots { gun: 1, damage: 12.0, aims };
        assert_eq!(s.fired(RawTurn::IDLE, [5, 5], 0.06), None);
        let (go, d) = (turn_of(3), DIR_VEC[2]);
        let shot = |at: P| AttackIn::Named { attack: 1, target: TargetIn::Tile(at) };
        assert_eq!(s.fired(go, [5, 5], 0.06), Some(RawTurn { attack: shot([5 + d[0] - 3, 5 + d[1] + 4]), ..go }));
        // a frost of the search's own stays, a shot of its own is aimed better
        assert_eq!(s.fired(RawTurn { attack: AttackIn::Named { attack: 0, target: TargetIn::Tile([1, 1]) }, ..go }, [5, 5], 0.06), None);
        assert!(s.fired(RawTurn { attack: shot([1, 1]), ..go }, [5, 5], 0.06).is_some());
    }
}
