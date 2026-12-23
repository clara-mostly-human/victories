//! foretold PACK HABITS LIST NAME [--every K]: how well the odds foresee the moves of the bots whose name starts with NAME, in sight of the other.
//! LIST: a replay a line. Beside that, by the odds and really, the other's own move as it was: how often it ends in a setup of 5 hp and up
//! on it, how often in one of its own, and how often it starts one of its own that is on.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::turn_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::tactics::attack_of;
use victris_engine::Engine;

/// Sums over turns.
#[derive(Default, Clone, Debug)]
struct Sum {
    turns: f64,
    log: [f64; 2],
    /// into a setup on it, into one of its own: foretold, really, and turns where some of its moves do
    into: [[f64; 3]; 2],
    /// one of its own is on: turns, started, hp of them, hp of the started
    on: [f64; 4],
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let every = args.windows(2).find(|a| a[0] == "--every").map_or(1, |a| a[1].parse::<i32>().unwrap());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let weights = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let by = [(weights("weapons, now"), Part::Weapons), (weights("all, now"), Part::All)];
    let facts = Facts::of(&e);
    let list = std::fs::read_to_string(&args[2]).unwrap();
    let (files, next, all) = (list.lines().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(Sum::default()));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                let mut sum = Sum::default();
                while let Some(path) = files.get(next.fetch_add(1, Relaxed)) {
                    let Ok(text) = std::fs::read_to_string(path) else { continue };
                    let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
                    let Some(x) = (0..2).find(|i| head["bots"][*i]["name"].as_str().is_some_and(|n| n.starts_with(&args[3]))) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    if r.engine.rules.hash != e.rules.hash {
                        continue;
                    }
                    let mut s = r.engine.new_match(r.seed);
                    for t in &r.ticks {
                        if s.result.is_some() {
                            break;
                        }
                        if s.tick % every == 0 && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                            let us = s.fighters[1 - x].pos;
                            let real = go_of(&t.turns[x]);
                            let after = |go: usize, side: usize| {
                                let (mut n, mut turns) = (s, t.turns);
                                turns[x] = turn_of(go);
                                turns[1 - x] = turn_of(go_of(&t.turns[1 - x]));
                                e.step(&mut n, &turns);
                                n.result.is_none() && pack.on(&n, side).is_some()
                            };
                            let mut ok = true;
                            for (k, (w, part)) in by.iter().enumerate() {
                                let moves = marks(facts, &e, &s, x, us, *part);
                                if moves.len() < 2 || !moves.iter().any(|m| m.0 == real) {
                                    ok = false;
                                    break;
                                }
                                let p = odds(w, &moves);
                                let at = moves.iter().position(|m| m.0 == real).unwrap();
                                sum.log[k] -= (p[at].max(1e-9) as f64).ln();
                                if k == 1 {
                                    for (j, side) in [1 - x, x].into_iter().enumerate() {
                                        let into: Vec<bool> = moves.iter().map(|m| after(m.0, side)).collect();
                                        if into.iter().any(|i| *i) && !into.iter().all(|i| *i) {
                                            sum.into[j][0] += into.iter().zip(&p).filter(|i| *i.0).map(|i| *i.1 as f64).sum::<f64>();
                                            sum.into[j][1] += into[at] as u8 as f64;
                                            sum.into[j][2] += 1.0;
                                        }
                                    }
                                }
                            }
                            if ok {
                                sum.turns += 1.0;
                            }
                        }
                        if let Some(on) = pack.on(&s, x) {
                            let net = pack.win(on).net as f64;
                            let same = pack.turns(on).iter().any(|(_, u)| go_of(u) == go_of(&t.turns[x]) && attack_of(u) == attack_of(&t.turns[x]));
                            (sum.on[0], sum.on[2]) = (sum.on[0] + 1.0, sum.on[2] + net);
                            if same {
                                (sum.on[1], sum.on[3]) = (sum.on[1] + 1.0, sum.on[3] + net);
                            }
                        }
                        e.step(&mut s, &t.turns);
                    }
                }
                let mut a = all.lock().unwrap();
                a.turns += sum.turns;
                (0..2).for_each(|k| a.log[k] += sum.log[k]);
                (0..2).for_each(|k| (0..3).for_each(|j| a.into[k][j] += sum.into[k][j]));
                (0..4).for_each(|k| a.on[k] += sum.on[k]);
            });
        }
    });
    let s = all.into_inner().unwrap();
    println!("{}: {:.0} turns with a choice; as good as choosing between {:.2} moves by \"weapons, now\", {:.2} by \"all, now\"", args[3], s.turns, (s.log[0] / s.turns).exp(), (s.log[1] / s.turns).exp());
    for (k, what) in ["into a setup on it", "into one of its own"].iter().enumerate() {
        let i = s.into[k];
        println!("  {what}: {:.0} turns where some of its moves do; foretold {:.1}, really {:.0}, that is {:.2} of it (+-{:.2})", i[2], i[0], i[1], i[1] / i[0], 1.96 * i[1].sqrt() / i[0]);
    }
    println!("  its own on: {:.0} turns, {:.1} hp each; started {:.0}% of them, {:.1} hp each", s.on[0], s.on[2] / s.on[0], 100.0 * s.on[1] / s.on[0], s.on[3] / s.on[1]);
}
