//! situ REPLAY TICK...: the true positions of a replay as `grow3 --situations` reads them (seat 0)
use serde_json::json;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let mut s = r.engine.new_match(r.seed);
    let want: Vec<i32> = a[1..].iter().map(|t| t.parse().unwrap()).collect();
    for t in &r.ticks {
        if s.result.is_some() { break; }
        if want.contains(&s.tick) {
            for x in 0..2 { println!("{}", json!({ "map": r.engine.map.name, "g": format!("sb_{}", s.tick), "x": x, "key": format!("sb{}x{x}", s.tick), "state": marshal::situation::to_json(&r.engine, &s) })); }
        }
        r.engine.step(&mut s, &t.turns);
    }
}
