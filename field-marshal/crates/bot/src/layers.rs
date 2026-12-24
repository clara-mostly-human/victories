//! The three layers as the bot's whole decision on a tick with the opponent in sight (`victris_exact::layers`): no
//! network and no search of ours in it.
//!
//! Playbook: `layers`: the folder with the tables of each map, MAP-5hp.pack (setups), MAP.habits.json (how the other moves),
//! MAP.hot (what gun, push and frost bring) and MAP.onepass (what every position is worth to both once every weapon is ready), and MAP.pads if there is one (what the power pads add to that), and MAP.frost.json (what a frost brings on someone who can't leave); a map without them is played as before. `layers_ms`: the time the exact solver gets, `layers_threads` its
//! cores, `layers_deep`: the ticks gone through with the real waits.

use crate::policy::Playbook;
use crate::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use victris_engine::movemap::{turn_of, GOS};
use victris_engine::route::{Ask, Route};
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::AttackIn;
use victris_engine::{Engine, RawTurn};
use victris_exact::layers::Layers;

type Slot = &'static OnceLock<Option<Layers>>;

fn slot(pb: &Playbook, e: &Engine) -> Slot {
    static ALL: OnceLock<Mutex<HashMap<(String, String), Slot>>> = OnceLock::new();
    let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    all.entry((pb.layers.clone(), e.map.name.clone())).or_insert_with(|| Box::leak(Box::default()))
}

/// The layers for the map of `e`, read now if they are not there yet (some seconds).
pub fn work_out(pb: &Playbook, e: &Engine) -> Option<&'static Layers> {
    slot(pb, e).get_or_init(|| {
        let map = e.map.name.split('-').next().unwrap_or("");
        if !std::path::Path::new(&format!("{}/{map}.habits.json", pb.layers)).exists() {
            return None;
        }
        match Layers::open(e, &pb.layers, map, pb.layers_deep) {
            Ok(l) => Some(l),
            Err(why) => {
                eprintln!("layers: {map}: {why}");
                None
            }
        }
    }).as_ref()
}

/// VICTRIS_LAYERS_RECORD=DIR: what every layer said of every move, a line a turn, a file a match and seat.
fn record() -> Option<&'static String> {
    static RECORD: OnceLock<Option<String>> = OnceLock::new();
    RECORD.get_or_init(|| std::env::var("VICTRIS_LAYERS_RECORD").ok()).as_ref()
}

fn note(dir: &str, e: &Engine, seed: i64, me: usize, line: &Value) {
    let file = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/{}-{seed}-{me}.jsonl", e.map.name));
    if let Err(why) = file.and_then(|mut f| writeln!(f, "{line}")) {
        eprintln!("layers: no record: {why}");
    }
}

/// Our turn in `s`, what the tactics and the nudge make of it, in hp, and what the other may do now with the odds. None: no tables for the map, or not read yet.
pub fn turn(pb: &Playbook, e: &Engine, s: &State, me: usize, seed: i64, ms: u32) -> Option<(RawTurn, f32, Vec<(RawTurn, f32)>)> {
    let l = slot(pb, e).get()?.as_ref()?;
    let p = l.turn(s, me, ms.min(pb.layers_ms) as f64 / 1e3, pb.layers_threads)?;
    if let Some(dir) = record() {
        note(dir, e, seed, me, &l.record(s, me, &p));
    }
    Some((p.turn, p.found.list.first()?.total(), l.odds(s, me)))
}

/// At how many of the places the other can be the end of a way is looked at.
const PLACES: usize = 160;

/// The turn in place of `had` with the other out of sight: the first move of the best way (`dark::routes`), with the attack of `had` where it can be made from there.
/// None: `layers_unseen` is off, or there are no tables or no picture of the other.
pub fn unseen(t: &Tracker, pb: &Playbook, s: &State, had: &RawTurn) -> Option<RawTurn> {
    let (e, me) = (&t.engine, t.me);
    let (l, d) = (slot(pb, e).get().filter(|_| !pb.layers_unseen.is_empty())?.as_ref()?, t.dark.as_ref()?);
    let began = std::time::Instant::now();
    let afar = l.afar(s, me, d.their_power() - s.tick);
    let turns: Vec<RawTurn> = (0..GOS).map(turn_of).collect();
    let routes = crate::dark::routes(t, s, &turns, &Ask { worth: &afar.worth(), of: PLACES })?;
    let met = l.met(s, me, &d.soon());
    let brings = |g: usize| routes[g].as_ref().map(|x: &Route| x.gain - x.danger + met[g]);
    let go = (0..GOS).filter(|g| routes[*g].is_some()).max_by(|a, b| brings(*a).unwrap().total_cmp(&brings(*b).unwrap()))?;
    if let Some(dir) = record() {
        let ways: Vec<_> = routes.iter().enumerate().filter_map(|(g, x)| x.as_ref().map(|x| json!({ "go": g, "gain": x.gain, "danger": x.danger, "met": met[g], "end": x.way.last().map(|w| w.0) }))).collect();
        note(dir, e, t.seed, me, &json!({ "tick": s.tick, "seat": me, "hidden": true, "had": go_of(had), "played": go, "ways": ways, "power": d.their_power() - s.tick, "ms": began.elapsed().as_millis() as u64 }));
    }
    let with = RawTurn { attack: had.attack, ..turns[go] };
    let AttackIn::Named { attack, .. } = had.attack else { return Some(with) };
    let (mut n, mut both) = (*s, [turn_of(0); 2]);
    both[me] = with;
    e.step(&mut n, &both);
    Some(if n.fighters[me].cd_attack[attack as usize] > 0 { with } else { turns[go] })
}
