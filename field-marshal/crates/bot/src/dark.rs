//! Turns out of the other's sight, on the maps in `ODDS`: what the other's shots from out of sight cost each of our moves (`victris_engine::unseen`), and what a move gives up of
//! going after the other or exploring (`victris_engine::seek`, Mike's rules). Both are in hp, and count twice: every move is that much dearer at the root of the search
//! (`HP`), and of the moves searched about as much the one that saves the most is played (`safer`).
//!
//! The price alone does little: at 800 lines the search hardly notices a hp. Whole games at 800 lines (Dec 23): against the same bot without the rule 192-142-26 on columns;
//! against one that in place of it kept clear of the setups its way left to the other 112-73-15 on columns and 103-80-17 on pillars, by more of the later power pads; with both at once 76-113-11.

use crate::tracker::Tracker;
use std::sync::OnceLock;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::RawTurn;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

/// What a hp is worth, of the network's value.
pub const HP: f32 = 0.01;
/// A move with at least this share of the lines of the most searched one can be played in its place.
const NEAR: f32 = 0.25;
/// Less hp than this is no reason to play another move.
const COUNTS: f32 = 0.05;

/// How fighters move out of sight, by map: the weights of `habits::Part::Dark`, from songbird's games (`bin/habits --hidden`).
const ODDS: [(&str, &[u8]); 2] = [
    ("columns-21", include_bytes!("../../engine/data/unseen-columns-21.f32")),
    ("pillars-21", include_bytes!("../../engine/data/unseen-pillars-21.f32")),
];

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

/// What a match begins with: the picture of both fighters. None: not a map it knows, or its tables aren't there (`work_out`).
pub fn begin(e: &Engine) -> Option<Unseen<'static>> {
    slot(&e.map.name)?.0.get().map(Unseen::new)
}

/// What each of our moves loses to their shots from out of sight on average and gives up of the plan, in hp, less the one that loses least. None: the bot plays without the
/// picture (`begin`).
pub fn risks(t: &Tracker) -> Option<[f32; GOS]> {
    let d = t.dark.as_ref()?;
    let mut hp = d.risk_hp()?;
    // (slowed or stunned: the danger alone)
    let gives = d.nudge().map_or([None; GOS], |n| n.1);
    hp.iter_mut().zip(gives).for_each(|(x, g)| if let (Some(x), Some(g)) = (x.as_mut(), g) { *x += g });
    let least = hp.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(hp.map(|x| x.map_or(1000.0, |x| x - least)))
}

/// The hp each of our moves surely loses to what they have in the air already: `risks` only knows what is not fired yet.
pub fn in_the_air(t: &Tracker, s: &State) -> [i32; GOS] {
    let air = t.dark.as_ref().map_or(Vec::new(), |d| d.t.facts.air(&t.engine, s, t.me));
    std::array::from_fn(|g| air.iter().filter(|a| a.out[g] == Some(false)).map(|a| a.hp).sum())
}

/// The turn to play of these (each with its share of the lines and its result): among the moves with `NEAR` of the lines of the most
/// searched one that by the search's own results lose less than they save, the one that saves the most, if that is enough to count;
/// with what is searched most of its attacks. What `air` surely hits it with counts beside the risk. None: the search's own.
pub fn safer(turns: &[(RawTurn, f32, f32)], risks: &[f32; GOS], air: &[i32; GOS]) -> Option<usize> {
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
    let saves = |g: usize| risks[first] + air[first] as f32 - risks[g] - air[g] as f32;
    let good = |g: &usize| lines[*g] >= NEAR * lines[first] && saves(*g) >= COUNTS && most[*g].is_some_and(|i| turns[i].2 + HP * saves(*g) >= had);
    (0..GOS).filter(good).max_by(|a, b| saves(*a).total_cmp(&saves(*b))).and_then(|g| most[g])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_risk_of_the_moves_about_as_good() {
        let (mut risks, mut air) = ([0.0; GOS], [0; GOS]);
        (risks[1], risks[2], risks[3]) = (1.0, 0.4, 0.0);
        let turn = |d: u8| RawTurn::step(d);
        let turns = [(turn(0), 0.5, 0.0), (turn(1), 0.3, 0.0), (turn(2), 0.05, 0.0), (turn(3), 0.15, 0.0)];
        // (the third step has no risk and a third of the lines of the first; with fewer than a quarter of them it doesn't count)
        assert_eq!(safer(&turns, &risks, &air), Some(3));
        let mut fewer = turns;
        fewer[3].1 = 0.12;
        assert_eq!(safer(&fewer, &risks, &air), Some(1));
        // (what it saves is less than the search says it loses)
        let mut worse = turns;
        worse[3].2 = -0.011;
        assert_eq!(safer(&worse, &risks, &air), Some(1));
        // (a shot in the air hits it there)
        air[4] = 12;
        assert_eq!(safer(&turns, &risks, &air), Some(1));
        risks[1] = 0.04;
        assert_eq!(safer(&turns, &risks, &air), None);
        // (it hits the first of the search too: out of there)
        air[1] = 12;
        assert_eq!(safer(&turns, &risks, &air), Some(1));
    }
}
