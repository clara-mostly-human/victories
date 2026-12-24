//! A bot's file: where its networks are, and what works them out.
//!
//! ```json
//! { "networks": "/a/folder/with/MAP.json", "on": "gpu" }
//! ```
//!
//! `on` is "gpu", "engine" (the Neural Engine and the slow cores) or "processor". `link` may name another Mac that thinks for it (`crate::link`). How it plays is
//! not in there, and a word that isn't known stops the start.

use super::{open, Mind, On};
use crate::dark;
use serde_json::Value;
use std::path::Path;
use victris_engine::Engine;

/// Room in the tree, in positions: more than a move of 450 ms fills on an M1 Max. And in the one for when its chip gives no answer.
const POSITIONS: u32 = 800_000;
const ASIDE: u32 = 150_000;
/// Threads that make and read batches where there is no chip for it.
const THREADS: usize = 2;

/// The mind it describes, and what that is in a few words for the log. Err, in words: what is wrong with the file, or can't be had here.
pub fn read(v: &Value) -> Result<(Mind, String), String> {
    let words = v.as_object().ok_or("not a list of words")?;
    if let Some(k) = words.keys().find(|k| !["networks", "on", "link"].contains(&k.as_str())) { return Err(format!("\"{k}\" is no word for a bot's file")); }
    let word = |k: &str| words.get(k).map(|w| w.as_str().ok_or(format!("\"{k}\" is no text"))).transpose();
    let on = match word("on")? {
        Some("gpu") => On::Gpu,
        Some("engine") => On::Engine,
        Some("processor") => On::Processor(THREADS),
        Some(other) => return Err(format!("\"on\" is gpu, engine or processor, not {other}")),
        None => return Err("\"on\" is missing: gpu, engine or processor".into()),
    };
    let networks = Path::new(word("networks")?.unwrap_or_default());
    let opened = open(networks, on, POSITIONS)?;
    let aside = if on == On::Processor(THREADS) { None } else { Some(open(networks, On::Processor(THREADS), ASIDE)?) };
    for net in &opened.nets {
        let e = Engine::shipped(&net.map);
        // Some seconds a map, which the first turns on it would take else. A match can begin before: what isn't there yet is worked out when it is asked for.
        let walls = super::offers(&net.map).corner;
        std::thread::spawn(move || {
            if walls { e.map.work_out_shots(true); }
            dark::work_out(&e);
        });
    }
    let secret = std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), std::process::id());
    let plays = format!("{} on {}", networks.file_name().map_or("networks".into(), |n| n.to_string_lossy()), word("on")?.unwrap_or_default());
    Ok((Mind::new(opened, aside, secret), plays))
}
