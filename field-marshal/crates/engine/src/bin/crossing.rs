//! crossing PACK HABITS DIR GAME:TICK:SEAT.. [--ticks N]: what the searcher finds on real turns, for both sides.

use std::time::Instant;
use victris_engine::crossing::Crossing;
use victris_engine::habits::Odds;
use victris_engine::movemap::facts::Facts;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ticks: usize = args.iter().position(|a| a == "--ticks").map_or(24, |i| args[i + 1].parse().unwrap());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w: Vec<f32> = serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap();
    let facts = Facts::of(&e);
    let t = Instant::now();
    let c = Crossing::new(&e, facts.m, &pack);
    println!("{} setups, ready in {:.1} s", pack.len(), t.elapsed().as_secs_f64());
    for ask in args[3..].iter().filter(|a| a.contains(':')) {
        let f: Vec<&str> = ask.split(':').collect();
        let (tick, x): (usize, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(format!("{}/{}.jsonl", args[2], f[0])).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        r.ticks[..tick].iter().for_each(|t| {
            e.step(&mut s, &t.turns);
        });
        println!("\n{} tick {tick}", f[0]);
        for (i, who) in [(x, "we"), (1 - x, "they")] {
            let p = &s.fighters[i];
            println!("  {who}: {} hp at {:?}, step in {}, dash in {}, attacks in {:?}, power until {}", p.hp, p.pos, p.cd_move, p.cd_dash, p.cd_attack, p.power_until);
        }
        for (i, who) in [(x, "WE into setups"), (1 - x, "THEY into setups on us")] {
            let t = Instant::now();
            let odds = Odds::new(facts, &e, &s, 1 - i, &w);
            let t1 = t.elapsed().as_secs_f64();
            let Some(found) = c.seek(&e, &s, i, &odds, ticks) else {
                println!("  {who}: stunned or slowed");
                continue;
            };
            println!("  {who}, {ticks} ticks ahead ({t1:.1} s for the odds, {:.1} s for the search); played: {}", t.elapsed().as_secs_f64() - t1, go_name(go_of(&r.ticks[tick].turns[i])));
            for f in found.iter() {
                let best: Vec<String> = f.setups.iter().take(2).map(|(k, t, p, at)| { let w = pack.at(*k as usize); format!("{:.0}%: {:.0} hp in {t} ticks, {:?} v {:?}", 100.0 * p, w.net, facts.m.tile(at[0]), facts.m.tile(at[1])) }).collect();
                println!("    {:<12} worth {:5.2}: a setup in {:4.1}%, after {:4.1} ticks, {:4.1} hp ({})", go_name(f.go), f.worth, 100.0 * f.odds, f.ticks, f.hp, best.join("; "));
            }
        }
    }
}
