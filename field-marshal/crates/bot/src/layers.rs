//! The three layers as the bot's whole decision on a tick with the opponent in sight (`victris_exact::layers`): no
//! network and no search of ours in it.
//!
//! Playbook: `layers`: the folder with the tables of each map, MAP-12hp.pack (setups), MAP.habits.json (how the other moves),
//! MAP.still and MAP-sure.still (what every position is worth once every weapon is ready, by those habits and with both
//! at their best); a map without them is played as before. `layers_ms`: the time the exact solver gets, `layers_threads` its
//! cores, `layers_deep`: the ticks gone through with the real waits.

use crate::policy::Playbook;
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use victris_engine::state::State;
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
        let name = format!("{}/{}", pb.layers, e.map.name.split('-').next().unwrap_or(""));
        let read = |end: &str| std::fs::read(format!("{name}{end}"));
        let (pack, habits, still, sure) = (read("-12hp.pack").ok()?, read(".habits.json").ok()?, read(".still").ok()?, read("-sure.still").ok()?);
        let made = Layers::new(e, &pack, &String::from_utf8(habits).ok()?, &still, &sure);
        match made {
            Ok(mut l) => {
                l.c.real = pb.layers_deep;
                Some(l)
            }
            Err(why) => {
                eprintln!("layers: {name}: {why}");
                None
            }
        }
    }).as_ref()
}

/// Our turn in `s` and what the tactics and the nudge make of it, in hp. None: no tables for the map, or not read yet.
pub fn turn(pb: &Playbook, e: &Engine, s: &State, me: usize, seed: i64, ms: u32) -> Option<(RawTurn, f32)> {
    let l = slot(pb, e).get()?.as_ref()?;
    let p = l.turn(s, me, ms.min(pb.layers_ms) as f64 / 1e3, pb.layers_threads)?;
    // VICTRIS_LAYERS_RECORD=DIR: what every layer said of every move, a line a turn, a file a match and seat
    static RECORD: OnceLock<Option<String>> = OnceLock::new();
    if let Some(dir) = RECORD.get_or_init(|| std::env::var("VICTRIS_LAYERS_RECORD").ok()) {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/{}-{seed}-{me}.jsonl", e.map.name));
        if let Err(why) = file.and_then(|mut f| writeln!(f, "{}", l.record(s, me, &p, 0))) {
            eprintln!("layers: no record: {why}");
        }
    }
    Some((p.turn, p.found.list.first()?.total()))
}
