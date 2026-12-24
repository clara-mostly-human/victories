//! solved NETS MAP LIST LINES [--threads N] [--every K]: the bot's turns on positions that are solved exactly, five ticks deep. How many hp each gives up against
//! the best answer to it, and the mean.
//!
//! LIST: a position a line, as the solver writes them (`state`, `us`, `sight`). Only those where both see each other: out of sight the best turn for the true
//! position is not what a bot can know. To compare two programs, run both over one list and take the difference position by position: a few that cost 20 hp
//! make most of the mean, so two means say little.

use marshal::mind::{open, Mind, On, Till};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::Engine;
use victris_exact::{situation, Exact};

/// Ticks the solver looks ahead, and seconds it has for a position.
const TICKS: u32 = 5;
const SECS: f64 = 30.0;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str, or: usize| a.iter().position(|x| x == name).map_or(or, |i| a[i + 1].parse().unwrap());
    let [nets, map, list, lines] = &a[..4] else { panic!("NETS MAP LIST LINES") };
    let text = std::fs::read_to_string(list).unwrap();
    let list: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).filter(|v: &Value| v["sight"] == true).step_by(opt("--every", 1)).collect();
    let (next, gives) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| for _ in 0..opt("--threads", 1) { sc.spawn(|| {
        let e = Engine::shipped(map);
        let solver = Exact::new(&e);
        let mut mind = Mind::new(open(Path::new(nets), On::Processor(1), 40_000).unwrap(), None, 1);
        while let Some(v) = list.get(next.fetch_add(1, Relaxed)) {
            let me = v["us"].as_u64().unwrap() as usize;
            let Some(s) = situation::from_json(&e, &v["state"]) else { continue };
            let mut t = Tracker::for_engine(e.clone(), me, 0);
            mind.begin(&mut t);
            (t.belief, t.enemy_visible) = (Some(s), true);
            let turn = mind.think(&t, Till::Lines(lines.parse().unwrap()), None).unwrap().turn;
            mind.forget();
            let hp = solver.gives(&s, me, &[turn], TICKS, SECS).map(|g| g[0]);
            println!("{}", json!({ "game": v["game"], "tick": v["tick"], "us": me, "turn": marshal::session::turn_json(s.tick, &turn, &e), "gives": hp }));
            gives.lock().unwrap().extend(hp);
        }
    }); });
    let g = gives.into_inner().unwrap();
    let (n, mean) = (g.len() as f32, g.iter().sum::<f32>() / g.len().max(1) as f32);
    let spread = (g.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / (n - 1.0).max(1.0) / n.max(1.0)).sqrt();
    println!("{} of {} positions solved in time: {mean:.2} hp a turn given up, +-{:.2}; nothing (less than 0.5) in {}", g.len(), list.len(), 1.96 * spread, g.iter().filter(|x| **x < 0.5).count());
}
