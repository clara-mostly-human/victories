//! brought PACK HABITS LIST NAME [--not] [--gun]: what a weapon that was ready really brought, by what it could bring where the two stood: a push and
//! the wall behind it (`Pushes`, where no setup of 5 hp and up was on for it), or with --gun a shot with the best aim (`gun_hits`, 12 hp a hit).
//! NAME: whose weapon; --not: that of whoever plays it. LIST: a replay a line. Damage by a power-up is taken back to that without.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::{onepass::{gun_hits, pushes::Pushes}, Crossing};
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

const STEPS: [f32; 13] = [0.01, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 11.5, 99.0];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is = |n: &str| args.iter().any(|a| a == n);
    let (not, gun) = (is("--not") as usize, is("--gun"));
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let weights: Vec<f32> = serde_json::from_value(habits["weights"]["weapons, now"].clone()).unwrap();
    let facts = Facts::of(&e);
    let c = Crossing::new(&e, facts, &pack, weights.clone());
    let weapon = weapons(&e)[!gun as usize];
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    let odds = Odds::from_sums(n, &sums(facts, &e, &e.new_match(0), 0, &weights));
    let pushes = Pushes::new(&e, &c, &odds);
    let hits = if gun { gun_hits(&e, &c, &odds, true) } else { Vec::new() };
    let list = std::fs::read_to_string(&args[2]).unwrap();
    // in sight and not; by what it could bring; the other free, just stepped, held or slowed: turns, used, hp, what it could, hp where used
    type Sum = Vec<[[f64; 5]; 3]>;
    let none = || -> [Sum; 2] { [vec![Default::default(); STEPS.len()], vec![Default::default(); STEPS.len()]] };
    let (files, next, all) = (list.lines().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(none()));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                let mut sum = none();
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
                    let mut turns = Vec::new();
                    // the turn each shot was fired in, and the hp of each turn's weapon
                    let (mut from, mut hp) = (HashMap::new(), vec![0.0f64; r.ticks.len()]);
                    for (k, t) in r.ticks.iter().enumerate() {
                        if s.result.is_some() {
                            break;
                        }
                        let was = s;
                        e.step_events(&mut s, &t.turns, &mut events);
                        for (i, ev) in events.iter().enumerate() {
                            match ev {
                                Event::ProjectileSpawn { projectile, .. } => { from.insert(*projectile, k); }
                                Event::Hit { target, attack, damage, .. } if *attack as usize == weapon && *target as usize == 2 - x => {
                                    let at = match events.get(i + 1) { Some(Event::ProjectileEnd { projectile, .. }) if gun => from[projectile], _ => k };
                                    hp[at] += *damage as f64;
                                }
                                Event::WallSlam { target, damage, .. } if !gun && *target as usize == 2 - x => hp[k] += *damage as f64,
                                _ => {}
                            }
                        }
                        let (us, them) = (&was.fighters[x], &was.fighters[1 - x]);
                        let sees = can_see(&e.rules, &e.map, us.pos, them.pos);
                        if us.cd_attack[weapon] > 0 || wait_of(&was, x).held > 0 || (!gun && (!sees || pack.on(&was, x).is_some())) {
                            continue;
                        }
                        let can = |i: usize| { let w = wait_of(&was, i); (w.held == 0 && w.step == 0) as usize | ((w.held == 0 && w.dash == 0) as usize) << 1 };
                        let place = |i: usize| c.m.place(c.m.tile_at(was.fighters[i].pos));
                        let their = wait_of(&was, 1 - x);
                        let could = if gun {
                            // (a wait the map does not have: as the nearest it has)
                            let near = (0..w).min_by_key(|k| { let v = c.m.waits[*k]; (v.held - their.held).abs() * 9 + (v.step - their.step).abs() * 3 + (v.dash - their.dash).abs() }).unwrap();
                            12.0 * hits[(place(x) * n + place(1 - x)) * w + near]
                        } else {
                            pushes.of(place(x), place(1 - x), can(x), can(1 - x))
                        };
                        let kind = if their.held > 0 || their.step > 1 { 2 } else { their.step as usize };
                        let more = if us.power_until >= was.tick { 1.5 } else { 1.0 };
                        turns.push((k, sees, STEPS.iter().position(|s| could < *s).unwrap(), kind, attack_of(&t.turns[x]) == Some(weapon), could, more));
                    }
                    for (k, sees, group, kind, used, could, more) in turns {
                        let (at, hp) = (&mut sum[!sees as usize][group][kind], hp[k] / more);
                        (at[0], at[1], at[2], at[3], at[4]) = (at[0] + 1.0, at[1] + used as u8 as f64, at[2] + hp, at[3] + could as f64, at[4] + if used { hp } else { 0.0 });
                    }
                }
                all.lock().unwrap().iter_mut().flatten().flatten().flatten().zip(sum.iter().flatten().flatten().flatten()).for_each(|(a, b)| *a += b);
            });
        }
    });
    let all = all.into_inner().unwrap();
    println!("could bring (hp): turns, used, hp a tick really, hp each time it was used; the other free | just stepped | held or slowed | all");
    for (part, what) in all.iter().zip(["in sight", "out of sight"]) {
        println!("{what}");
        for (row, to) in part.iter().zip(STEPS) {
            let tell = |x: &[f64; 5]| format!("{:>7.0} {:>5.1}% {:>5.2} {:>5.2}", x[0], 100.0 * x[1] / x[0].max(1.0), x[2] / x[0].max(1.0), x[4] / x[1].max(1.0));
            let sum: [f64; 5] = std::array::from_fn(|k| row.iter().map(|x| x[k]).sum());
            if sum[0] > 0.0 {
                println!("under {to:>5}: {} | {} | {} | {} at {:.2}", tell(&row[0]), tell(&row[1]), tell(&row[2]), tell(&sum), sum[3] / sum[0]);
            }
        }
    }
}
