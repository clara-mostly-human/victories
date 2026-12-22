//! openings: which positions a game most likely comes to from its start, for the solver to take in
//! that order.
//!
//!   openings NETS_DIR MAP STORE OUT.jsonl [--ticks 12] [--keep 60000] [--count 5000] [--seeds 4000]
//!            [--share 0.02] [--deep 7] [--threads 4]
//!
//! From every start the map has, both fighters play the turns they are likely to: the stored ones
//! where the position is solved, else the network's by its odds (those of at least --share). The
//! chance of a position is the product of the chances of the turns that lead to it; positions that
//! are the same to the store (`Window::key`, 8 ticks) are one, with their chances added. OUT gets
//! the --count likeliest of those in sight without an answer --deep ticks deep, likeliest first, as
//! `grow3 --situations` reads them (`n`: the chance, in a million games).

use marshal::solved::Book;
use marshal::window::Window;
use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;
use victris_engine::observe::can_see;
use victris_engine::pvnet::{class_of, turns_full, PvNet};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, FState, State};

/// Where the store has an answer: how much of the time its turns are played (the rest: the network's).
const STORED: f32 = 0.7;

struct At {
    s: State,
    chance: f64,
}

/// The likely turns of fighter `x`, with their odds.
fn likely(e: &Engine, net: &PvNet, book: &Book, s: &State, x: usize, logits: &[f32], share: f32) -> Vec<(RawTurn, f32)> {
    if s.fighters[x].state != FState::Idle {
        return vec![(RawTurn::IDLE, 1.0)];
    }
    let mut l = Vec::with_capacity(256);
    turns_full(e, s, x, &[None; 3], if net.map == "arena-21" { 0 } else { 2 }, &mut l);
    let mut same: HashMap<usize, f32> = HashMap::new();
    l.iter().for_each(|t| *same.entry(class_of(t)).or_default() += 1.0);
    let top = l.iter().map(|t| logits[class_of(t)]).fold(f32::MIN, f32::max);
    let mut out: Vec<(RawTurn, f32)> = l.iter().map(|t| (*t, (logits[class_of(t)] - top).exp() / same[&class_of(t)])).collect();
    let all: f32 = out.iter().map(|t| t.1).sum();
    out.iter_mut().for_each(|t| t.1 /= all);
    if let Some(f) = book.find(e, s, x).filter(|_| can_see(&e.rules, &e.map, s.fighters[x].pos, s.fighters[1 - x].pos)) {
        out.iter_mut().for_each(|t| t.1 *= 1.0 - STORED);
        for (t, p) in f.mix {
            match out.iter_mut().find(|o| o.0 == t) {
                Some(o) => o.1 += STORED * p,
                None => out.push((t, STORED * p)),
            }
        }
    }
    out.retain(|t| t.1 >= share);
    out
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut num = |name: &str, or: f64| -> f64 {
        args.iter().position(|a| a == name).map_or(or, |i| {
            args.remove(i);
            args.remove(i).parse().unwrap_or_else(|_| panic!("{name}"))
        })
    };
    let (ticks, keep, count, seeds) = (num("--ticks", 12.0) as i32, num("--keep", 60000.0) as usize, num("--count", 5000.0) as usize, num("--seeds", 4000.0) as i64);
    let (share, deep, threads) = (num("--share", 0.02) as f32, num("--deep", 7.0) as u32, num("--threads", 4.0) as usize);
    let [nets, map, store, out] = &args[..] else { panic!("openings NETS_DIR MAP STORE OUT.jsonl [options]") };
    let e = Engine::shipped(map);
    let net = PvNet::load(std::path::Path::new(&format!("{nets}/{map}.json"))).expect("the map's network");
    let book = Book::open(store, 5, 8).expect("the store");
    let key = |win: &Window, s: &State| win.key(s, 0, 8).0.min(win.key(s, 1, 8).0);
    let mut layer: HashMap<u128, At> = HashMap::new();
    {
        let win = Window::new(&e);
        for seed in 1..=seeds {
            let s = e.new_match(seed);
            layer.entry(key(&win, &s)).or_insert(At { s, chance: 0.0 }).chance += 1.0 / seeds as f64;
        }
    }
    println!("{map}: {} different starts", layer.len());
    // positions in sight without an answer deep enough
    let mut wanted: Vec<(f64, State)> = Vec::new();
    for tick in 0..=ticks {
        let mut all: Vec<At> = layer.into_values().collect();
        all.sort_by(|a, b| b.chance.total_cmp(&a.chance));
        let whole: f64 = all.iter().map(|a| a.chance).sum();
        let n = all.len();
        all.truncate(keep);
        // in sight and one of them free to act: these are looked up in play
        let asked: Vec<&At> = all.iter().filter(|a| can_see(&e.rules, &e.map, a.s.fighters[0].pos, a.s.fighters[1].pos) && a.s.fighters.iter().any(|f| f.state == FState::Idle)).collect();
        let sight: f64 = asked.iter().map(|a| a.chance).sum();
        let depth = |a: &At| book.find(&e, &a.s, 0).map_or(0, |f| f.depth);
        let depths: Vec<u32> = asked.iter().map(|a| depth(a)).collect();
        let held = |d: u32| 100.0 * asked.iter().zip(&depths).filter(|a| *a.1 >= d).map(|a| a.0.chance).sum::<f64>() / sight.max(1e-12);
        // how many of the likeliest make up half and four fifths of them
        let upto = |p: f64| {
            let mut left = p * sight;
            asked.iter().position(|a| {
                left -= a.chance;
                left <= 0.0
            }).map_or(asked.len(), |i| i + 1)
        };
        println!(
            "tick {tick:>2}: {n:>7} positions, {:>5.1}% of games followed, in sight {:>5.1}%: {:>6} positions, half of it in {:>5}, 80% in {:>6}; solved 5 ticks or deeper {:>5.1}%, {deep} or deeper {:>5.1}%",
            100.0 * whole, 100.0 * sight, asked.len(), upto(0.5), upto(0.8), held(5), held(deep)
        );
        wanted.extend(asked.iter().zip(&depths).filter(|a| *a.1 < deep).map(|(a, _)| (a.chance, a.s)));
        if tick == ticks {
            break;
        }
        let next = Mutex::new(HashMap::<u128, At>::new());
        std::thread::scope(|sc| {
            for part in all.chunks(all.len().div_ceil(threads).max(1)) {
                let (e, net, book, next, key) = (&e, &net, &book, &next, &key);
                sc.spawn(move || {
                    let win = Window::new(e);
                    let mut mine: HashMap<u128, At> = HashMap::new();
                    for a in part {
                        let read = net.eval(e, &a.s);
                        let [ours, theirs] = [0, 1].map(|x| likely(e, net, book, &a.s, x, &read.logits[x], share));
                        for (t, p) in &ours {
                            for (u, q) in &theirs {
                                let mut s = a.s;
                                e.step(&mut s, &[*t, *u]);
                                if s.result.is_none() {
                                    mine.entry(key(&win, &s)).or_insert(At { s, chance: 0.0 }).chance += a.chance * *p as f64 * *q as f64;
                                }
                            }
                        }
                    }
                    let mut next = next.lock().unwrap();
                    for (k, a) in mine {
                        next.entry(k).or_insert(At { s: a.s, chance: 0.0 }).chance += a.chance;
                    }
                });
            }
        });
        layer = next.into_inner().unwrap();
    }
    wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut file = std::io::BufWriter::new(std::fs::File::create(out).expect("cannot write"));
    for (i, (chance, s)) in wanted.iter().take(count).enumerate() {
        let l = json!({ "map": map, "g": format!("open{i}"), "t": s.tick, "x": 0, "n": chance * 1e6, "state": marshal::situation::to_json(&e, s) });
        writeln!(file, "{l}").expect("cannot write");
    }
    println!("{} positions without an answer {deep} ticks deep, the {} likeliest written", wanted.len(), wanted.len().min(count));
}
