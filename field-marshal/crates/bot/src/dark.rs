//! Turns out of the other's sight: the risk of each of our moves (`victris_engine::unseen`) as a price in the search.
//!
//! Playbook: `unseen_price`: every hp a move loses on average to the other's shots from out of sight, over the next ticks,
//! costs it this much of the network's value. 0 (the default): off. On the maps in `ODDS`.

use crate::policy::Playbook;
use crate::tracker::Tracker;
use std::sync::OnceLock;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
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

/// What a match begins with: the picture of both fighters, if the playbook asks for it and the tables are there.
pub fn begin(pb: &Playbook, e: &Engine) -> Option<Unseen<'static>> {
    let (slot, _) = slot(&e.map.name).filter(|_| pb.unseen_price > 0.0)?;
    slot.get().map(Unseen::new)
}

/// What each of our moves costs in the search's value, the one of least risk nothing.
pub fn prices(t: &Tracker, pb: &Playbook) -> Option<[f32; GOS]> {
    let hp = t.dark.as_ref().filter(|_| pb.unseen_price > 0.0)?.risk_hp()?;
    let least = hp.iter().flatten().copied().fold(f32::MAX, f32::min);
    Some(hp.map(|x| x.map_or(0.0, |x| (x - least) * pb.unseen_price as f32)))
}
