//! busylist: the solving list out of what the games wrote down (`store_busy`, `store_misses`).
//!
//!   busylist STORE OUT.jsonl [--count 10000] [--ticks 7] FILE[.gz]...
//!
//! FILE: a position a line, with `lines` (the lines of the search that passed it; a miss on the
//! board has none and counts as passed by all of its move's). Positions where the same can happen
//! within --ticks are one. Left out: those STORE has solved for that many ticks. The list begins
//! with the positions met in the most games, among those with the most lines first; each line is
//! ready for `grow3 --situations` and says `games` and `lines`.

use marshal::solved::Book;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use victris_engine::Engine;

struct One {
    line: Value,
    games: BTreeSet<String>,
    lines: u64,
    met: u32,
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let count: usize = take("--count").map_or(10_000, |v| v.parse().expect("--count"));
    let ticks: u32 = take("--ticks").map_or(7, |v| v.parse().expect("--ticks"));
    if args.len() < 3 {
        panic!("busylist STORE OUT.jsonl [--count 10000] [--ticks 7] FILE[.gz]...");
    }
    let book = Book::open(&args[0], ticks, ticks).expect("the store");
    let mut maps: HashMap<String, Engine> = HashMap::new();
    let mut all: HashMap<(String, u128), One> = HashMap::new();
    let (mut read, mut had) = (0u64, 0u64);
    for f in &args[2..] {
        let text = if f.ends_with(".gz") { std::process::Command::new("gzip").arg("-dc").arg(f).output().expect("gzip").stdout } else { std::fs::read(f).unwrap_or_else(|e| panic!("{f}: {e}")) };
        // (two runs can have games of the same number)
        let run = std::path::Path::new(f).file_name().unwrap_or_default().to_string_lossy().split('.').next().unwrap_or_default().trim_start_matches("busy-").trim_start_matches("misses-").to_string();
        for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let Ok(mut v) = serde_json::from_slice::<Value>(l) else { continue };
            if v.get("state").is_none() {
                continue;
            }
            let map = v["map"].as_str().expect("a map").to_string();
            let e = maps.entry(map.clone()).or_insert_with(|| Engine::shipped(&map));
            let Some(s) = marshal::situation::from_json(e, &v["state"]) else { continue };
            let x = v["x"].as_u64().expect("a seat") as usize;
            read += 1;
            let [(_, key), ..] = book.keys(e, &s, x)[..] else { continue };
            // (where one can die in time and the answer held is an old one, it is asked for again)
            if book.find(e, &s, x).is_some() {
                had += 1;
                continue;
            }
            let lines = v["lines"].as_u64().unwrap_or(0);
            let one = all.entry((map, key)).or_insert_with(|| {
                v["key"] = json!(format!("{key:032x}"));
                One { line: json!({ "map": v["map"], "g": v["g"], "t": v["t"], "x": x, "key": v["key"], "state": v["state"] }), games: BTreeSet::new(), lines: 0, met: 0 }
            });
            one.games.insert(format!("{run} {}", v["g"]));
            one.lines += lines;
            one.met += 1;
        }
    }
    let mut list: Vec<One> = all.into_values().collect();
    list.sort_by_key(|o| std::cmp::Reverse((o.games.len(), o.lines, o.met)));
    let again = list.iter().filter(|o| o.games.len() > 1).count();
    println!("{read} positions read, {had} solved for {ticks} ticks already, {} different ones left, {again} met in more than one game", list.len());
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[1]).expect("cannot write"));
    for o in list.iter_mut().take(count) {
        (o.line["games"], o.line["lines"], o.line["met"]) = (json!(o.games.len()), json!(o.lines), json!(o.met));
        writeln!(out, "{}", o.line).expect("cannot write");
    }
}
