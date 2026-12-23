//! playagain: what the bot would play in listed positions, for the solver to price.
//!
//!   playagain PLAYBOOK.json LIST.jsonl OUT.jsonl [--lines 180000] [--threads 4] [--part I/N]
//!
//! LIST: one position a line (`map`, `state`, `x`, and `key` or `g` and `t`), as the store bot's
//! misses. Both fighters are taken to be in sight. OUT, one line each as it is done:
//!   search  the learned search with this playbook at --lines lines: its turn
//!   live    the live solve (`marshal::netsolve`) in the playbook's `tree_ms`, 3 ticks at most:
//!           its turns and odds
//!   longer  the same with 5 ticks at most
//!   checked the same held against the exact solver, and what the turns asked about give up there
//! --lines 0 leaves the search out. Turns are written as in grow3's "ours". The positions are taken in a mixed order (the same each
//! time), so that the first lines are a fair sample; those already in OUT are left out.

use marshal::netsolve::{solve, Asked};
use marshal::policy::{decide, Playbook};
use marshal::session::turn_json;
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::time::{Duration, Instant};
use victris_engine::observe::View;
use victris_engine::Engine;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let lines: u64 = take("--lines").map_or(180_000, |v| v.parse().expect("--lines"));
    let threads: usize = take("--threads").map_or(4, |v| v.parse().expect("--threads"));
    let (part, parts): (usize, usize) = take("--part").map_or((0, 1), |v| v.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).expect("--part I/N"));
    let [book, list, out] = &args[..] else { panic!("playagain PLAYBOOK.json LIST.jsonl OUT.jsonl [--lines 180000] [--threads 4] [--part I/N]") };
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(book).expect("the playbook")).expect("the playbook");
    let ms = v["tree_ms"].as_u64().unwrap_or(450);
    // by the count of lines, not by the clock
    (v["tree_iters"], v["tree_ms"], v["tree_pv_threads"]) = (json!(lines), json!(600_000), json!(threads));
    let pb = Playbook::from_json("again", &v);
    let name = |v: &Value| format!("{} {} {}", v["key"], v["g"], v["x"]);
    let done: HashSet<String> = std::fs::read_to_string(out).unwrap_or_default().lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).map(|v| name(&v)).collect();
    let mut all: Vec<Value> = std::fs::read_to_string(list).expect("the list").lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let mixed = |v: &Value| name(v).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)).wrapping_mul(0x9e3779b97f4a7c15) >> 7;
    all.sort_by_key(mixed);
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(out).expect("cannot write");
    let mut engines: HashMap<String, Engine> = HashMap::new();
    for (n, v) in all.iter().enumerate().filter(|(i, v)| i % parts == part && !done.contains(&name(v))) {
        let map = v["map"].as_str().expect("a map");
        let e = engines.entry(map.to_string()).or_insert_with(|| {
            // (no clock but the count of lines)
            let mut e = Engine::shipped(map);
            (e.rules.limits.tick_ms, e.rules.limits.match_budget_ms) = (e.rules.limits.tick_ms * 100, e.rules.limits.match_budget_ms * 100);
            e
        });
        let s = marshal::situation::from_json(e, &v["state"]).expect("a situation of its map");
        let x = v["x"].as_u64().expect("a seat") as usize;
        // (a seed of its own, so that nothing is carried over from the position before)
        let mut t = Tracker::for_engine(e.clone(), x, n as i64 + 1);
        t.belief = Some(s);
        let view = View::from_state(e, &s, x);
        if view.enemy.is_none() {
            continue;
        }
        let from = Instant::now();
        // (--lines 0: only the live solve)
        let d = (lines > 0).then(|| decide(&t, &view, &pb));
        let took = from.elapsed().as_secs_f64();
        let net = marshal::policy::pv_net(&format!("{}/{map}.json", pb.tree_pv_dir)).expect("the network");
        let [live, longer] = [3, 5].map(|most| solve(e, net, &s, x, &Asked { among: None, until: Instant::now() + Duration::from_millis(ms), threads, most }));
        // the same with the exact solver beside it (`store_check_ticks` 5), at the least margin: the
        // turns asked about with what they give up say what a wider one would have played
        let check = Playbook { store_check_ticks: 5, store_check_hp: 0.5, store_live_ticks: 5, tree_pv_threads: threads as u32, ..pb.clone() };
        let k = marshal::solvedplay::checked(e, net, &s, x, &check, Instant::now(), ms, 0.5, 0);
        let gives: Vec<Value> = k.gives.iter().map(|g| json!([turn_json(s.tick, &g.0, e), g.1])).collect();
        let checked = json!([[turn_json(s.tick, &k.turn, e), 1.0]]);
        let mix = |g: &Option<marshal::netsolve::Solve>| g.as_ref().map(|g| g.mix.iter().map(|m| json!([turn_json(s.tick, &m.0, e), m.1])).collect::<Vec<_>>());
        let l = json!({
            "key": v["key"], "g": v["g"], "x": x, "note": d.as_ref().map(|d| d.note), "engine_ticks": d.as_ref().map(|d| d.sims), "secs": (took * 100.0).round() / 100.0,
            "search": d.as_ref().map(|d| json!([[turn_json(s.tick, &d.turn, e), 1.0]])),
            "live": mix(&live), "live_ticks": live.as_ref().map(|g| g.depth), "checked": checked, "checked_ticks": k.depth, "gives": gives, "longer": mix(&longer), "longer_ticks": longer.as_ref().map(|g| g.depth),
        });
        writeln!(file, "{l}").and_then(|_| file.flush()).expect("cannot write");
    }
}
