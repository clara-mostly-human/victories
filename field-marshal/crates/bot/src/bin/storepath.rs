//! storepath: does the bot find in its store what is in there, from what it sees?
//!
//!   storepath STORE --games DIR [--games DIR]... SOLVED.jsonl...
//!       SOLVED: lines of grow3 (`g`, `t`, `x`, `rows`). Every game named there is played again
//!       with the bot's own tracker in each seat, told only what that fighter could see. On each
//!       solved tick with the opponent in sight and the fighter free to act, what the tracker
//!       believes is looked up as the bot does, and so is the true position.
//!   storepath STORE --misses MISSES.jsonl...
//!       MISSES: a bot's own list. How often one position came up twice, at 5, 6 and 7 ticks.

use marshal::solved::Book;
use marshal::tracker::Tracker;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::{Engine, FState};

#[derive(Default, Debug)]
struct Counts {
    n: BTreeMap<&'static str, usize>,
    /// found from what the bot sees, by ticks solved
    deep: BTreeMap<u32, usize>,
    apart: BTreeMap<String, usize>,
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut games: HashMap<String, PathBuf> = HashMap::new();
    while let Some(i) = args.iter().position(|a| a == "--games") {
        args.remove(i);
        for f in std::fs::read_dir(args.remove(i)).expect("--games DIR").flatten() {
            if let Some(n) = f.file_name().to_str().and_then(|n| n.strip_suffix(".jsonl")) {
                games.insert(n.to_string(), f.path());
            }
        }
    }
    // --plain: with the tracker as it was before `unseen_deeds`
    let plain = args.iter().position(|a| a == "--plain").map(|i| args.remove(i)).is_some();
    let book = Book::open(&args[0], 5, 7).expect("the store");
    if args[1] == "--misses" {
        return misses(&book, &args[2..]);
    }
    // game -> the ticks solved at 5 ticks or more
    let mut solved: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for f in &args[1..] {
        for l in std::fs::read_to_string(f).expect("SOLVED").lines() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
            let deep = v["rows"].as_array().into_iter().flatten().filter_map(|r| r["d"].as_u64()).max().unwrap_or(0);
            if let (true, Some(g), Some(t)) = (deep >= 5, v["g"].as_str(), v["t"].as_i64()) {
                solved.entry(g.to_string()).or_default().push(t as i32);
            }
        }
    }
    let list: Vec<(&String, &Vec<i32>)> = solved.iter().collect();
    let all = Mutex::new(Counts::default());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                while let Some((g, ticks)) = list.get(next.fetch_add(1, Relaxed)) {
                    let Some(r) = games.get(*g).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| parse_replay(&t).ok()) else { continue };
                    let e: Engine = r.engine.clone();
                    let mut s = e.new_match(r.seed);
                    let mut trackers = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, r.seed));
                    trackers.iter_mut().for_each(|t| t.unseen_deeds = !plain);
                    let (mut prev, mut events) = ([None, None], Vec::new());
                    for t in &r.ticks {
                        if s.result.is_some() {
                            break;
                        }
                        for i in 0..2 {
                            let view = View::from_state(&e, &s, i);
                            let told: Vec<serde_json::Value> = visible_events(&e, &s, i, &events).iter().map(|v| v.to_json(&e)).collect();
                            trackers[i].observe(&view, &told, prev[i]);
                            let Some(b) = trackers[i].belief else { continue };
                            if view.enemy.is_none() || b.fighters[i].state != FState::Idle {
                                continue;
                            }
                            let listed = ticks.contains(&s.tick);
                            let left = |f: &dyn Fn() -> bool| {
                                let before = book.left_out.load(Relaxed);
                                (f(), book.left_out.load(Relaxed) > before)
                            };
                            let (seen, held) = (book.find(&e, &b, i).or_else(|| book.find(&e, &trackers[i].other_case()?, i)), left(&|| book.find(&e, &s, i).is_some()));
                            let mut c = all.lock().unwrap();
                            let mut add = |k: &'static str| *c.n.entry(k).or_default() += 1;
                            if !listed {
                                add("other turns in sight");
                                if seen.is_some() {
                                    add("other turns in sight, found");
                                }
                                continue;
                            }
                            add("solved positions, in sight");
                            if held.0 {
                                add("  found from the true position");
                            } else {
                                add("  not found even from the true position (mostly: one can die, hp alone was counted)");
                            }
                            if let Some(f) = &seen {
                                add("  found from what the bot sees");
                                *c.deep.entry(f.depth).or_default() += 1;
                            } else if held.0 {
                                add("  LOST: in the store, but not found from what the bot sees");
                                let k = differs(&e, &b, &s, i);
                                *c.apart.entry(k).or_default() += 1;
                            }
                        }
                        prev = [Some(t.turns[0]), Some(t.turns[1])];
                        e.step_events(&mut s, &t.turns, &mut events);
                    }
                }
            });
        }
    });
    let c = all.into_inner().unwrap();
    println!("{} games", list.len());
    c.n.iter().for_each(|(k, n)| println!("{n:>7} {k}"));
    println!("found from what the bot sees, by ticks solved: {:?}", c.deep);
    println!("what the bot had wrong in the lost ones:");
    let mut l: Vec<_> = c.apart.iter().collect();
    l.sort_by_key(|k| std::cmp::Reverse(k.1));
    l.iter().take(16).for_each(|(k, n)| println!("{n:>7} {k}"));
}

/// Where what is believed is not what is so.
fn differs(e: &Engine, b: &victris_engine::State, s: &victris_engine::State, x: usize) -> String {
    let mut b = *b;
    let free = |f: &victris_engine::state::Fighter| f.state == FState::Idle;
    if (0..2).all(|i| free(&b.fighters[i]) && free(&s.fighters[i])) {
        (0..2).for_each(|i| b.fighters[i].state_end = s.fighters[i].state_end);
    }
    // (how far off each of the other's timers is)
    let (p, q) = (b.fighters[1 - x], s.fighters[1 - x]);
    let off: Vec<String> = [("step", p.cd_move, q.cd_move)].into_iter().chain((0..3).map(|i| (["gun", "frost", "repulsor"][i], p.cd_attack[i], q.cd_attack[i]))).filter(|t| t.1 != t.2).map(|t| format!("{} {}", t.0, if t.1 < t.2 { "believed readier" } else { "believed less ready" })).collect();
    let pads: Vec<String> = e.map.pads.iter().enumerate().filter(|(i, _)| b.pads[*i].available != s.pads[*i].available).map(|(i, p)| {
        let taken = s.tick - s.pads[i].respawn_tick + if matches!(p.kind, victris_engine::map::PadKind::Power) { 200 } else { 120 };
        format!("{:?} pad {}{}", p.kind, if b.pads[i].available { "believed there" } else { "believed gone" }, if s.pads[i].available { String::new() } else { format!(", taken {} ticks ago, the other's hp {}", if taken < 4 { "under 4" } else if taken < 15 { "4 to 14" } else if taken < 50 { "15 to 49" } else { "50 or more" }, if q.hp >= 125 { "full" } else { "not full" }) })
    }).collect();
    let b = &b;
    let (b, s) = (marshal::situation::to_json(e, b), marshal::situation::to_json(e, s));
    let mut out = Vec::new();
    fn walk(at: String, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
        match (a, b) {
            (serde_json::Value::Object(x), serde_json::Value::Object(y)) => x.iter().for_each(|(k, v)| walk(format!("{at}.{k}"), v, y.get(k).unwrap_or(&serde_json::Value::Null), out)),
            (serde_json::Value::Array(x), serde_json::Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).for_each(|(p, q)| walk(at.clone(), p, q, out)),
            _ if a != b => out.push(at),
            _ => {}
        }
    }
    walk(String::new(), &b, &s, &mut out);
    out.retain(|k| !["rng", "damage_dealt", ".id", "seed", "shout"].iter().any(|n| k.contains(n)));
    out.sort();
    out.dedup();
    out.retain(|k| !k.contains("cooldowns") && !k.contains("pickups.available") && !k.contains("next_projectile") && !k.contains("max_travel") && !k.contains("areas.origin"));
    out.extend(off);
    out.extend(pads);
    out.join(", ")
}

fn misses(book: &Book, files: &[String]) {
    let mut seen: BTreeMap<(String, u32), HashMap<u128, Vec<String>>> = BTreeMap::new();
    let (mut n, mut found) = (0, 0);
    for f in files {
        for l in std::fs::read_to_string(f).expect("MISSES").lines() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
            let (Some(st), Some(map), Some(x)) = (v.get("state"), v["map"].as_str(), v["x"].as_u64()) else { continue };
            let e = Engine::shipped(map);
            let Some(s) = marshal::situation::from_json(&e, st) else { continue };
            n += 1;
            found += book.find(&e, &s, x as usize).is_some() as usize;
            for (d, k) in book.keys(&e, &s, x as usize) {
                seen.entry((map.to_string(), d)).or_default().entry(k).or_default().push(format!("{} seat {x} tick {}", v["g"], s.tick));
            }
        }
    }
    println!("{n} positions the bot did not find; {found} of them are in the store now");
    for ((map, d), l) in &seen {
        let mut again: Vec<&Vec<String>> = l.values().filter(|v| v.len() > 1).collect();
        again.sort_by_key(|v| std::cmp::Reverse(v.len()));
        println!("{map}, {d} ticks: {} different positions, {} came up more than once{}", l.len(), again.len(), again.first().map(|v| format!(", the most common {} times ({})", v.len(), v.iter().take(4).cloned().collect::<Vec<_>>().join(", "))).unwrap_or_default());
    }
}
