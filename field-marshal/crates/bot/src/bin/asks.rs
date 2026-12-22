//! asks: puts the turns a network likes best into a list of positions, for the solver to say what
//! each of them gives up (`ask`, see grow3 --situations).
//!
//!   asks NETS_DIR LIST.jsonl[.gz] OUT.jsonl [--turns 8]
//!
//! NETS_DIR/MAP.json: the networks the bot plays with. LIST: one position a line (`map`, `state`,
//! `x`). A shot at each other tile is a turn of its own; of one kind only the best aim, at the
//! other fighter, is asked about.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use victris_engine::pvnet::{class_of, turns_full, PvNet};
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let turns: usize = args.iter().position(|a| a == "--turns").map_or(8, |i| {
        args.remove(i);
        args.remove(i).parse().expect("--turns")
    });
    let [nets, list, out] = &args[..] else { panic!("asks NETS_DIR LIST.jsonl[.gz] OUT.jsonl [--turns 8]") };
    let mut text = Vec::new();
    if list.ends_with(".gz") {
        text = std::process::Command::new("gzip").arg("-dc").arg(list).output().expect("gzip").stdout;
    } else {
        std::fs::File::open(list).and_then(|mut f| f.read_to_end(&mut text)).expect("the list");
    }
    let mut to = std::io::BufWriter::new(std::fs::File::create(out).expect("cannot write"));
    let mut maps: HashMap<String, (Engine, PvNet)> = HashMap::new();
    for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let mut v: Value = serde_json::from_slice(l).expect("a line");
        let map = v["map"].as_str().expect("a map").to_string();
        let (e, net) = maps.entry(map.clone()).or_insert_with(|| (Engine::shipped(&map), PvNet::load(std::path::Path::new(&format!("{nets}/{map}.json"))).expect("the map's network")));
        let s = marshal::situation::from_json(e, &v["state"]).expect("a situation of its map");
        let x = v["x"].as_u64().expect("a seat") as usize;
        let mut all: Vec<RawTurn> = Vec::new();
        turns_full(e, &s, x, &[None; 3], if map == "arena-21" { 0 } else { 2 }, &mut all);
        let read = net.eval(e, &s);
        // (the first of a kind on the list is the plain aim)
        let mut kinds: Vec<(usize, RawTurn)> = Vec::new();
        for t in all {
            if !kinds.iter().any(|k| k.0 == class_of(&t)) {
                kinds.push((class_of(&t), t));
            }
        }
        kinds.sort_by(|a, b| read.logits[x][b.0].total_cmp(&read.logits[x][a.0]));
        v["ask"] = kinds.iter().take(turns).map(|k| marshal::session::turn_json(s.tick, &k.1, e)).collect::<Vec<_>>().into();
        writeln!(to, "{}", json!(v)).expect("cannot write");
    }
}
