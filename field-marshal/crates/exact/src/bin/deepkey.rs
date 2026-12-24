//! deepkey MAP NET KEY OUT [--lines 2400] [--deep 300] [--pick 800] [--step 3] [--at-once 2] [--real 1]: what every way of the turns of KEY (json lines of `whatif`) is worth by a deep search of NET.
//!
//! KEY's line once more with `deep` for every way: the worth for the side asked (-50 lost to 50 won) against the other's likely turns, each position after them by a search of `--deep`
//! lines; `--real 1`: against the turn the other really made in that game, which no search was told of. `now`: the position's worth; the way of kind `today`: what the bot with NET plays at `--pick` lines.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::state::State;
use victris_engine::tactics::attack_of;
use victris_engine::{Engine, RawTurn};
use victris_exact::go_of;

const SHARE: f32 = 0.9;
const MOST: usize = 6;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (lines, deep, pick) = (number("--lines", 2400) as u32, number("--deep", 300) as u32, number("--pick", 800) as u32);
    let real = number("--real", 0) > 0;
    let e = Engine::shipped(&args[0]);
    let net = PvNet::load(std::path::Path::new(&args[1])).expect("cannot read the network");
    let key = std::fs::read_to_string(&args[2]).unwrap();
    let turns: Vec<&str> = key.lines().step_by(number("--step", 3)).collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap()));
    let next = AtomicUsize::new(0);
    let of = |s: &State, lines: u32| {
        let mut search = Search::new(&e, &net, PvConfig { lead_at: 256, ..Default::default() });
        search.iterate(s, lines);
        search
    };
    let one = || while let Some(line) = turns.get(next.fetch_add(1, Ordering::Relaxed)) {
        let mut j: Value = serde_json::from_str(line).unwrap();
        let (tick, x) = (j["tick"].as_i64().unwrap() as i32, j["seat"].as_u64().unwrap() as usize);
        let Some(r) = std::fs::read_to_string(j["game"].as_str().unwrap()).ok().and_then(|t| parse_replay(&t).ok()) else { eprintln!("no game: {}", j["game"]); continue };
        let mut s = r.engine.new_match(r.seed);
        let mut played = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            e.step(&mut s, &played.next().unwrap());
        }
        let sign = if x == 0 { 50.0 } else { -50.0 };
        let search = of(&s, lines);
        let root = search.root();
        let mut likely: Vec<(RawTurn, f32)> = match played.next().filter(|_| real) {
            Some(t) => vec![(t[1 - x], 1.0)],
            None => root[1 - x].iter().map(|a| (a.0, a.1 as f32 / lines as f32)).collect(),
        };
        likely.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut sum = 0.0;
        let upto = likely.iter().take(MOST).position(|a| { sum += a.1; sum >= SHARE }).map_or(MOST.min(likely.len()), |n| n + 1);
        // (of the turns that differ in their aim only, the one the search went through most)
        let mut best: HashMap<(usize, Option<usize>), (RawTurn, u32)> = HashMap::new();
        for a in &root[x] {
            let of = best.entry((go_of(&a.0), attack_of(&a.0))).or_insert((a.0, a.1));
            if a.1 > of.1 { *of = (a.0, a.1) }
        }
        let worth: HashMap<(String, Option<String>), f32> = best.iter().map(|((go, attack), (turn, _))| {
            let (mut w, mut all) = (0.0, 0.0);
            for (h, p) in &likely[..upto] {
                let mut both = [*h; 2];
                both[x] = *turn;
                let mut to = s;
                e.step(&mut to, &both);
                w += p * sign * outcome(&to).unwrap_or_else(|| of(&to, deep).value());
                all += p;
            }
            ((go_name(*go).to_string(), attack.map(|a| e.rules.attacks[a].name.to_string())), w / all)
        }).collect();
        let today = of(&s, pick).best(x);
        let today = (go_name(go_of(&today)).to_string(), attack_of(&today).map(|a| e.rules.attacks[a].name.to_string()));
        let ways: Vec<Value> = j["ways"].as_array().unwrap().iter().map(|w| {
            let mut w = w.clone();
            if w["kind"] == "today" { (w["go"], w["attack"]) = (json!(today.0), json!(today.1)) }
            w["deep"] = json!(worth.get(&(w["go"].as_str().unwrap_or("").to_string(), w["attack"].as_str().map(str::to_string))));
            w
        }).collect();
        (j["ways"], j["now"]) = (json!(ways), json!(sign * search.value()));
        let mut out = out.lock().unwrap();
        writeln!(out, "{j}").unwrap();
        out.flush().unwrap();
    };
    std::thread::scope(|sc| (0..number("--at-once", 2)).for_each(|_| { sc.spawn(one); }));
}
