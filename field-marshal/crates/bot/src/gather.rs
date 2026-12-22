//! What a move worked out is kept (Mike, Dec 22): after the turn is sent, on a thread of its own.
//!
//! - `store_found`: the position on the board as the solver beside the search settled it, with the
//!   depths it really reached, in the lines `grow3` writes, so that `storeadd` takes them into the
//!   store. Only whole answers: worth and best mixes of both sides, never a bound for one side;
//! - `store_busy`: the positions inside the tree that most lines passed through and no exact
//!   answer covers, with their lines, for the solving list (`grow3 --situations`).

use crate::session::turn_json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// An exact answer: ticks, worth to the seat it was solved for, the best mixes (its own first).
pub type Settled = (u32, f64, [Vec<(RawTurn, f32)>; 2]);

pub struct Move {
    pub e: &'static Engine,
    pub s: State,
    pub me: usize,
    /// the match, for the log
    pub seed: i64,
    pub settled: Vec<Settled>,
    /// ticks ahead, lines, the position
    pub busy: Vec<(u32, u32, Arc<State>)>,
    pub found_to: String,
    pub busy_to: String,
}

/// Answers over fewer ticks than this are not kept: the solver has them in milliseconds.
const LEAST: u32 = 4;

/// Hands a move over to be written down.
pub fn note(m: Move) {
    static TO: OnceLock<Mutex<Sender<Move>>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Move>();
        std::thread::spawn(move || {
            let mut files: HashMap<String, Option<std::fs::File>> = HashMap::new();
            for m in from {
                write(&m, &mut files);
            }
        });
        Mutex::new(to)
    });
    let _ = to.lock().unwrap_or_else(|p| p.into_inner()).send(m);
}

fn write(m: &Move, files: &mut HashMap<String, Option<std::fs::File>>) {
    let mut put = |path: &str, line: Value| {
        if path.is_empty() {
            return;
        }
        let f = files.entry(path.to_string()).or_insert_with(|| std::fs::OpenOptions::new().create(true).append(true).open(path).ok());
        if let Some(f) = f {
            let _ = writeln!(f, "{line}");
        }
    };
    let turns = |l: &[(RawTurn, f32)]| -> Vec<Value> { l.iter().map(|t| json!([turn_json(m.s.tick, &t.0, m.e), t.1])).collect() };
    let rows: Vec<Value> = m.settled.iter().filter(|r| r.0 >= LEAST).map(|(d, worth, mix)| json!({ "d": d, "worth": worth, "ours": turns(&mix[0]), "theirs": turns(&mix[1]) })).collect();
    let g = format!("live{}", m.seed);
    if !rows.is_empty() {
        put(&m.found_to, json!({ "map": m.e.map.name, "g": g, "t": m.s.tick, "x": m.me, "kill": true, "state": crate::situation::to_json(m.e, &m.s), "rows": rows }));
    }
    for (ahead, lines, s) in &m.busy {
        put(&m.busy_to, json!({ "map": m.e.map.name, "g": g, "t": s.tick, "x": m.me, "ahead": ahead, "lines": lines, "state": crate::situation::to_json(m.e, s) }));
    }
}
