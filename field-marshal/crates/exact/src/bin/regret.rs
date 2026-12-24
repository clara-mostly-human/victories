//! regret MAP NET LIST OUT [--lines 2400] [--deep 300] [--at-once 1] [--every 1]: what each side's turns of played games gave away, by a deep search of NET that knows where both are.
//!
//! One JSON line a tick: `v`, the position's worth for fighter 0 (-1 lost to 1 won) by a search of `--lines`, and for each side that had a choice what it played, what the search would have
//! played, and `gave`: the worth of the search's turn less that of the turn played, both against the other's likely turns, each position after them by a search of `--deep` lines.
//! From the first line to the last `v` moves by what the two gave away and by luck: the sums say in which turns a game was lost, as that network sees it.

use serde_json::json;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::tactics::attack_of;
use victris_engine::{Engine, RawTurn};
use victris_exact::go_of;

/// Of the other's turns the likeliest are taken until they make up this much, and no more than `MOST`.
const SHARE: f32 = 0.85;
const MOST: usize = 5;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (lines, deep, every) = (number("--lines", 2400) as u32, number("--deep", 300) as u32, number("--every", 1));
    let e = Engine::shipped(&args[0]);
    let net = PvNet::load(std::path::Path::new(&args[1])).expect("cannot read the network");
    let list = std::fs::read_to_string(&args[2]).unwrap();
    let games: Vec<&str> = list.lines().collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap()));
    let next = AtomicUsize::new(0);
    let of = |s: &State, lines: u32| {
        let mut search = Search::new(&e, &net, PvConfig { lead_at: 256, ..Default::default() });
        search.iterate(s, lines);
        search
    };
    let worth = |s: &State| outcome(s).unwrap_or_else(|| of(s, deep).value());
    let one = || while let Some(path) = games.get(next.fetch_add(1, Ordering::Relaxed)) {
        let Ok(r) = parse_replay(&std::fs::read_to_string(path).unwrap()) else { eprintln!("left out: {path}"); continue };
        let id = path.rsplit('/').next().unwrap().trim_end_matches(".jsonl");
        let mut s = e.new_match(r.seed);
        let mut said = Vec::new();
        for (k, t) in r.ticks.iter().enumerate() {
            if s.result.is_some() { break }
            if k % every == 0 {
                let search = of(&s, lines);
                let root = search.root();
                let sign = |x: usize| if x == 0 { 1.0 } else { -1.0 };
                let side = |x: usize| {
                    let f = &s.fighters[x];
                    if root[x].len() < 2 { return serde_json::Value::Null }
                    let mut likely: Vec<(RawTurn, f32)> = root[1 - x].iter().map(|a| (a.0, a.1 as f32 / lines as f32)).collect();
                    likely.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let mut sum = 0.0;
                    let upto = likely.iter().take(MOST).position(|a| { sum += a.1; sum >= SHARE }).map_or(MOST.min(likely.len()), |n| n + 1);
                    let likely = &likely[..upto];
                    let after = |turn: RawTurn| {
                        let (mut w, mut all) = (0.0, 0.0);
                        for (h, p) in likely {
                            let mut both = [*h; 2];
                            both[x] = turn;
                            let mut to = s;
                            e.step(&mut to, &both);
                            w += p * sign(x) * worth(&to);
                            all += p;
                        }
                        w / all
                    };
                    let (best, did) = (search.best(x), t.turns[x]);
                    let same = (go_of(&best), best.attack) == (go_of(&did), did.attack);
                    let on = root[x].iter().find(|a| (go_of(&a.0), a.0.attack) == (go_of(&did), did.attack)).map_or(0, |a| a.1);
                    let (a, b) = if same { (0.0, 0.0) } else { (after(best), after(did)) };
                    json!({"go": go_of(&did), "weapon": attack_of(&did), "best": go_of(&best), "with": attack_of(&best), "gave": a - b, "share": on as f32 / lines as f32,
                        "wait": vec![f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2]], "free": f.state == FState::Idle})
                };
                let (a, b) = (&s.fighters[0], &s.fighters[1]);
                let (at, power) = ([a, b].map(|f| f.pos), [a, b].map(|f| if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick + 1).max(0) }));
                let line = json!({"g": id, "k": k, "tick": s.tick, "v": search.value(), "sees": can_see(&e.rules, &e.map, a.pos, b.pos), "far": chebyshev(a.pos, b.pos),
                    "hp": [a.hp, b.hp], "pos": at, "power": power,
                    "side": [side(0), side(1)]});
                said.push(line.to_string());
            }
            e.step(&mut s, &t.turns);
        }
        said.push(json!({"g": id, "end": outcome(&s), "tick": s.tick, "hp": [s.fighters[0].hp, s.fighters[1].hp]}).to_string());
        let mut out = out.lock().unwrap();
        writeln!(out, "{}", said.join("\n")).unwrap();
        out.flush().unwrap();
    };
    std::thread::scope(|sc| (0..number("--at-once", 1)).for_each(|_| { sc.spawn(one); }));
}
