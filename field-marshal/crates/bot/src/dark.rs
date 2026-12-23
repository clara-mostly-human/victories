//! Turns out of the other's sight: the risk of each of our moves (`victris_engine::unseen`) in the search's choice.
//!
//! Playbook, both 0 (off) by default, on the maps in `ODDS`:
//! - `unseen_price`: every hp a move loses on average to the other's shots from out of sight, over the next ticks, costs it this
//!   much of the network's value. A hp is worth about 0.01; at 800 lines the search hardly notices that much.
//! - `unseen_near`: the moves with at least this share of the lines of the most searched one count as about as good, and the
//!   one of least risk among them is played.
//! - `unseen_seek`: with either, what a move gives up of going after the other or exploring (`victris_engine::seek`) counts beside
//!   its risk, hp for hp times this.

use crate::policy::Playbook;
use crate::tracker::Tracker;
use std::sync::OnceLock;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::stayout::go_of;
use victris_engine::turn::RawTurn;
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

/// Whether the playbook asks for any of this.
pub fn on(pb: &Playbook) -> bool {
    pb.unseen_price > 0.0 || pb.unseen_near > 0.0
}

/// What a match begins with: the picture of both fighters, if the playbook asks for it and the tables are there.
pub fn begin(pb: &Playbook, e: &Engine) -> Option<Unseen<'static>> {
    let (slot, _) = slot(&e.map.name).filter(|_| on(pb))?;
    slot.get().map(Unseen::new)
}

/// What each of our moves loses to their shots from out of sight on average, in hp, and with `unseen_seek` what it gives up of
/// the plan, less the one that loses least.
pub fn risks(t: &Tracker, pb: &Playbook) -> Option<[f32; GOS]> {
    let d = t.dark.as_ref().filter(|_| on(pb))?;
    let mut hp = d.risk_hp()?;
    if pb.unseen_seek > 0.0 {
        let (_, gives) = d.nudge()?;
        hp.iter_mut().zip(gives).for_each(|(x, g)| if let (Some(x), Some(g)) = (x.as_mut(), g) { *x += g * pb.unseen_seek as f32 });
    }
    let least = hp.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(hp.map(|x| x.map_or(0.0, |x| x - least)))
}

/// The turn to play of these (each with its share of the lines and its result): of the moves with `near` of the lines of the most
/// searched one, that of least risk, if that saves enough to count, with what is searched most of its attacks. None: the search's own.
pub fn safer(turns: &[(RawTurn, f32, f32)], risks: &[f32; GOS], near: f32) -> Option<usize> {
    let mut lines = [0.0f32; GOS];
    turns.iter().for_each(|a| lines[go_of(&a.0)] += a.1);
    let first = (0..GOS).max_by(|a, b| lines[*a].total_cmp(&lines[*b]))?;
    let least = (0..GOS).filter(|g| lines[*g] > 0.0 && lines[*g] >= near * lines[first]).min_by(|a, b| risks[*a].total_cmp(&risks[*b]).then(lines[*b].total_cmp(&lines[*a])))?;
    if risks[first] - risks[least] < COUNTS {
        return None;
    }
    (0..turns.len()).filter(|i| go_of(&turns[*i].0) == least).max_by(|a, b| turns[*a].1.total_cmp(&turns[*b].1))
}

/// Less hp than this is no reason to play another move.
const COUNTS: f32 = 0.05;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_risk_of_the_moves_about_as_good() {
        let mut risks = [0.0; GOS];
        (risks[1], risks[2], risks[3]) = (1.0, 0.4, 0.1);
        let turn = |d: u8| RawTurn::step(d);
        let turns = [(turn(0), 0.5, 0.0), (turn(1), 0.3, 0.0), (turn(2), 0.05, 0.0), (turn(3), 0.15, 0.0)];
        // (the step with no risk at all has a third of the lines, the one with 0.1 a tenth)
        assert_eq!(safer(&turns, &risks, 0.25), Some(3));
        assert_eq!(safer(&turns, &risks, 0.5), Some(1));
        assert_eq!(safer(&turns, &risks, 0.9), None);
        risks[1] = 0.04;
        assert_eq!(safer(&turns, &risks, 0.25), None);
    }
}
