//! pushrate PACK HABITS LIST NAME [--every K] [--not]: what pushes and the walls behind them really brought, by what they could bring (`Pushes`), where
//! the pusher has its push ready, sees the other, and has no setup of 5 hp and up on. NAME: whose pushes; --not: those of whoever plays it.
//! LIST: a replay a line.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::{onepass::pushes::Pushes, Crossing};
use victris_engine::events::Event;
use victris_engine::habits::{sums, Odds};
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::wait_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::weapons;
use victris_engine::setuppack::Pack;
use victris_engine::tactics::attack_of;
use victris_engine::Engine;

const STEPS: [f32; 13] = [0.01, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 13.0, 99.0];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let not = args.iter().any(|a| a == "--not") as usize;
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let weights: Vec<f32> = serde_json::from_value(habits["weights"]["weapons, now"].clone()).unwrap();
    let facts = Facts::of(&e);
    let c = Crossing::new(&e, facts, &pack, weights.clone());
    let push = weapons(&e)[1];
    let odds = Odds::from_sums(c.m.tiles.len(), &sums(facts, &e, &e.new_match(0), 0, &weights));
    let p = Pushes::new(&e, &c, &odds);
    let list = std::fs::read_to_string(&args[2]).unwrap();
    // by the group of what it could bring and whether the other is free, has just stepped or is held or slowed: turns, pushed, hp
    let (files, next, all) = (list.lines().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(vec![[[0.0f64; 4]; 3]; STEPS.len()]));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                let mut sum = vec![[[0.0f64; 4]; 3]; STEPS.len()];
                let mut events = Vec::new();
                while let Some(path) = files.get(next.fetch_add(1, Relaxed)) {
                    let Ok(text) = std::fs::read_to_string(path) else { continue };
                    let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
                    let Some(x) = (0..2).find(|i| head["bots"][*i]["name"].as_str().is_some_and(|n| n.starts_with(&args[3]))) else { continue };
                    let x = x ^ not;
                    let Ok(r) = parse_replay(&text) else { continue };
                    if r.engine.rules.hash != e.rules.hash {
                        continue;
                    }
                    let mut s = r.engine.new_match(r.seed);
                    for t in &r.ticks {
                        if s.result.is_some() {
                            break;
                        }
                        let was = s;
                        e.step_events(&mut s, &t.turns, &mut events);
                        let (us, them) = (&was.fighters[x], &was.fighters[1 - x]);
                        if us.cd_attack[push] > 0 || !can_see(&e.rules, &e.map, us.pos, them.pos) || pack.on(&was, x).is_some() {
                            continue;
                        }
                        let can = |i: usize| { let w = wait_of(&was, i); (w.held == 0 && w.step == 0) as usize | ((w.held == 0 && w.dash == 0) as usize) << 1 };
                        let place = |i: usize| c.m.place(c.m.tile_at(was.fighters[i].pos));
                        let could = p.of(place(x), place(1 - x), can(x), can(1 - x));
                        let hp: i32 = events.iter().map(|ev| match ev {
                            Event::Hit { target, attack, damage, .. } if *attack as usize == push && *target as usize == 2 - x => *damage,
                            Event::WallSlam { target, damage, .. } if *target as usize == 2 - x => *damage,
                            _ => 0,
                        }).sum();
                        let w = wait_of(&was, 1 - x);
                        let kind = if w.held > 0 || w.step > 1 { 2 } else { w.step as usize };
                        let more = if us.power_until >= was.tick { 1.5 } else { 1.0 };
                        let at = &mut sum[STEPS.iter().position(|s| could < *s).unwrap()][kind];
                        at[0] += 1.0;
                        at[1] += (attack_of(&t.turns[x]) == Some(push)) as u8 as f64;
                        at[2] += hp as f64 / more;
                        at[3] += could as f64;
                    }
                }
                all.lock().unwrap().iter_mut().flatten().flatten().zip(sum.iter().flatten().flatten()).for_each(|(a, b)| *a += b);
            });
        }
    });
    let all = all.into_inner().unwrap();
    println!("could bring (hp): turns, pushed, hp a tick really; the other free | just stepped | held or slowed | all");
    for (row, to) in all.iter().zip(STEPS) {
        let tell = |x: &[f64; 4]| format!("{:>7.0} {:>5.1}% {:>5.2}", x[0], 100.0 * x[1] / x[0].max(1.0), x[2] / x[0].max(1.0));
        let sum: [f64; 4] = std::array::from_fn(|k| row.iter().map(|x| x[k]).sum());
        println!("under {to:>5}: {} | {} | {} | {} at {:.2}", tell(&row[0]), tell(&row[1]), tell(&row[2]), tell(&sum), sum[3] / sum[0].max(1.0));
    }
}
