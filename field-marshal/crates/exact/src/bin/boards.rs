//! boards LIST: the whole board at a turn of a recorded game, as the solver takes it (`situation::to_json`). LIST: a turn a line, tabs between: a group, the
//! replay, the tick, the seat, whatever else. A line of json for each: "game", "tick", "seat" and "state".

use serde_json::json;
use victris_engine::replay::parse_replay;

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).expect("boards LIST")).unwrap();
    for line in list.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let (tick, mut s, mut turns) = (f[2].parse::<i32>().unwrap(), r.engine.new_match(r.seed), r.ticks.iter().map(|t| t.turns));
        while s.tick < tick && s.result.is_none() {
            r.engine.step(&mut s, &turns.next().unwrap());
        }
        println!("{}", json!({ "game": f[1], "tick": s.tick, "seat": f[3].parse::<usize>().unwrap(), "state": victris_exact::situation::to_json(&r.engine, &s) }));
    }
}
