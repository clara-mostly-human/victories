//! turnworth: what turns are worth by a long search, beyond the ticks a solver sees.
//!
//!   turnworth PLAYBOOK.json LIST.jsonl OUT.jsonl [--lines 60000] [--threads 4] [--part I/N]
//!
//! LIST: positions (`map`, `state`, `x`) with `turns`, a list of turns by name: {"cut": {turn}, ..}. The search
//! of the playbook's network, with nothing ruled out, runs three times --lines on the position; then each of the
//! turns, and the search's own best, gets --lines more against the other's turns by their shares. OUT: the mean
//! result of each (-1 lost to 1 won), and the lines it has.

use marshal::policy::Playbook;
use marshal::session::turn_json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::Engine;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let lines: u32 = take("--lines").map_or(60_000, |v| v.parse().expect("--lines"));
    let threads: usize = take("--threads").map_or(4, |v| v.parse().expect("--threads"));
    let (part, parts): (usize, usize) = take("--part").map_or((0, 1), |v| v.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).expect("--part I/N"));
    let [book, list, out] = &args[..] else { panic!("turnworth PLAYBOOK.json LIST.jsonl OUT.jsonl") };
    let v: Value = serde_json::from_str(&std::fs::read_to_string(book).expect("the playbook")).expect("the playbook");
    let pb = Playbook::from_json("turnworth", &v);
    let mut file = std::fs::File::create(out).expect("cannot write");
    let mut engines: HashMap<String, Engine> = HashMap::new();
    for (_, l) in std::fs::read_to_string(list).expect("the list").lines().enumerate().filter(|(n, _)| n % parts == part) {
        let v: Value = serde_json::from_str(l).expect("a position");
        let map = v["map"].as_str().expect("a map");
        let e = &*engines.entry(map.to_string()).or_insert_with(|| Engine::shipped(map));
        let s = marshal::situation::from_json(e, &v["state"]).expect("a situation of its map");
        let x = v["x"].as_u64().expect("a seat") as usize;
        let net = marshal::policy::pv_net(&format!("{}/{map}.json", pb.tree_pv_dir)).expect("the network");
        let mut search = Search::new(e, net, PvConfig { lead_at: pb.tree_pv_lead, max_nodes: 3_000_000, blind: pb.blind_for(x), corner: pb.corner_for(x, map), even_root: pb.wide_root(), ..Default::default() });
        search.iterate_threads(&s, lines * 3, threads, None);
        let first = search.root();
        let named = |t: &victris_engine::turn::RawTurn| turn_json(s.tick, t, e);
        let best = first[x].iter().max_by_key(|a| a.1).map(|a| a.0).expect("a turn");
        let mut worths = serde_json::Map::new();
        let mut done: Vec<(String, f32, u32)> = Vec::new();
        let asked = v["turns"].as_object().expect("turns").iter().map(|(k, t)| (k.clone(), first[x].iter().find(|a| named(&a.0) == *t).map(|a| a.0)));
        for (k, t) in asked.chain([("search".to_string(), Some(best))]) {
            let Some(t) = t else { continue };
            let name = named(&t).to_string();
            if !done.iter().any(|d| d.0 == name) {
                search.ponder_threads(&s, x, &t, lines, threads, None);
                let a = search.root()[x].iter().find(|a| a.0 == t).copied().expect("the turn");
                done.push((name.clone(), a.2, a.1));
            }
            let d = done.iter().find(|d| d.0 == name).expect("just made");
            worths.insert(k, json!([(d.1 as f64 * 1e4).round() / 1e4, d.2]));
        }
        writeln!(file, "{}", json!({ "key": v["key"], "g": v["g"], "x": x, "map": map, "worths": worths })).and_then(|_| file.flush()).expect("cannot write");
    }
}
