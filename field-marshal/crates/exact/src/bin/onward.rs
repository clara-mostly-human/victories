//! onward DIR KEY OUT [--tries 32] [--ticks 16] [--every 1] [--at-once 4]: plays each way of the played-out turns of KEY (json lines of `whatif`) on by habit (`Onward`), as a
//! check of what that says against what really came. OUT: a line of json for each position, by way the hp after a third, two thirds and all of the ticks, and the worth of the end.
//! The mean and how far the tries are apart.

use serde_json::{json, Value};
use std::io::Write;
use std::sync::Mutex;
use victris_engine::onward::Onward;
use victris_engine::pvsearch::Rng;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::played;
use victris_engine::Engine;
use victris_exact::layers::Layers;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let pull = args.windows(2).find(|a| a[0] == "--pull").map_or(0.0, |a| a[1].parse().unwrap());
    let (tries, ticks) = (number("--tries", 32), number("--ticks", 16));
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", 3).unwrap();
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let positions: Vec<&str> = list.lines().step_by(number("--every", 1)).collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap()));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let marks = [ticks / 3, 2 * ticks / 3, ticks];
    let spent = Mutex::new((0.0, 0));
    let one = || while let Some(line) = positions.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let j: Value = serde_json::from_str(line).unwrap();
        let (tick, x) = (j["tick"].as_i64().unwrap() as i32, j["seat"].as_u64().unwrap() as usize);
        let r = parse_replay(&std::fs::read_to_string(j["game"].as_str().unwrap()).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        let Some(found) = l.ahead(&s, x, 1).0 else { continue };
        let on = Onward::new(&l.o, l.e, pull);
        let t0 = std::time::Instant::now();
        let mut n = 0;
        let ways: Vec<Value> = j["ways"].as_array().unwrap().iter().filter(|w| w["kind"] == "way").filter_map(|w| {
            let name = |a: Option<usize>| a.map(|a| l.e.rules.attacks[a].name.clone());
            let way = found.list.iter().find(|f| w["go"] == go_name(f.go) && w["attack"].as_str().map(str::to_owned) == name(f.attack).map(|n| n.to_string()))?;
            let turn = played(&l.o, l.e, &s, x, way, &found.replies);
            let (mut hp, mut end, mut square) = ([0.0f32; 3], 0.0, 0.0);
            for k in 0..tries {
                let (h, w) = on.once(&s, x, turn, ticks, &marks, &mut Rng::new((tick as u64 * 7919 + x as u64) * 1_000_003 + k as u64));
                (0..3).for_each(|m| hp[m] += h[m] / tries as f32);
                (end, square) = (end + w / tries as f32, square + h[2] * h[2] / tries as f32);
            }
            n += tries;
            Some(json!({ "go": w["go"], "attack": w["attack"], "hp": hp, "end": end, "spread": (square - hp[2] * hp[2]).max(0.0).sqrt() }))
        }).collect();
        let mut spent = spent.lock().unwrap();
        *spent = (spent.0 + t0.elapsed().as_secs_f64(), spent.1 + n);
        writeln!(out.lock().unwrap(), "{}", json!({ "game": j["game"], "tick": tick, "seat": x, "ways": ways })).unwrap();
    };
    std::thread::scope(|sc| (0..number("--at-once", 4)).for_each(|_| { sc.spawn(one); }));
    let spent = spent.lock().unwrap();
    println!("{} games played on, {:.3} ms each", spent.1, spent.0 * 1e3 / spent.1.max(1) as f64);
}
