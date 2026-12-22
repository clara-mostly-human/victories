//! tickdump (scratch): for every replay named on stdin, one JSON line per tick with both
//! fighters' state before the tick, whether they see each other, and the tick's events.

use flate2::read::GzDecoder;
use serde_json::json;
use std::io::{BufRead, Read, Write};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn main() {
    let stdin = std::io::stdin();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for line in stdin.lock().lines() {
        let Ok(path) = line else { continue };
        let path = path.trim().to_string();
        if path.is_empty() {
            continue;
        }
        let mut text = String::new();
        if std::fs::File::open(&path).map(|f| GzDecoder::new(f).read_to_string(&mut text)).is_err() {
            continue;
        }
        let Ok(replay) = parse_replay(&text) else { continue };
        let e = &replay.engine;
        let id = std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().replace(".jsonl.gz", "")).unwrap_or_default();
        let _ = writeln!(out, "{}", json!({"g": id, "map": e.map.name, "bots": replay.bots}));
        let mut s = e.new_match(replay.seed);
        let mut events = Vec::new();
        for t in replay.ticks.iter() {
            if s.result.is_some() {
                break;
            }
            let f: Vec<serde_json::Value> = (0..2)
                .map(|x| {
                    let a = &s.fighters[x];
                    json!([a.pos[0], a.pos[1], a.hp, format!("{:?}", a.state).chars().next().unwrap().to_string(), a.cd_move, a.cd_dash, a.cd_attack[0], a.cd_attack[1], a.cd_attack[2], (a.power_until - s.tick + 1).max(0)])
                })
                .collect();
            let saw = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let pads: Vec<bool> = s.pads.iter().take(e.map.pads.len()).map(|p| p.available).collect();
            let zr = s.zone_radius;
            e.step_events(&mut s, &t.turns, &mut events);
            let ev: Vec<serde_json::Value> = events.iter().map(|x| x.to_json(e)).filter(|v| v["kind"] != "shout").collect();
            let _ = writeln!(out, "{}", json!({"t": t.tick, "f": f, "saw": saw, "pads": pads, "zr": zr, "ev": ev}));
        }
        let _ = writeln!(out, "{}", json!({"end": id, "hp": [s.fighters[0].hp, s.fighters[1].hp], "alive": [s.fighters[0].alive, s.fighters[1].alive]}));
    }
}
