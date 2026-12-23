//! hidworth LIST DIR WEIGHTS.f32 NOBODY.still OURS.still THEIRS.still [--every N] [--who NAME]: do the settled tables, averaged over where we think the
//! other is, tell what comes? A line for each N-th turn of each game: game, tick, turns out of sight, worth by where we think it is, worth
//! by where it is, hp dealt less taken in the next 10, 20 and 40 ticks (each tick 2% less),
//! and the two worths for fighters as good as each other (`Worth::even`; --pack-even OUT writes it). --pack OUT: only writes the three tables in one
//! file, for `unseen_still` of a playbook. --parts: how far our moves are apart in each part of `Unseen::counted`, and whether the best move is another without it.
//! --moves: a line for each turn out of sight, of the move played: its parts beside the mean of all moves, what came in 5, 10,
//! 20 and 40 ticks, the waits of our weapons and dash, whether the plan is to track, and how the two stand (`Unseen::stand`).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::Event;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::seek::Plan;
use victris_engine::stillworth::Worth;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let every: usize = args.windows(2).find(|a| a[0] == "--every").map_or(3, |a| a[1].parse().unwrap());
    let who = args.windows(2).find(|a| a[0] == "--who").map_or("songbirdx_com".to_string(), |a| a[1].clone());
    let e = Engine::shipped("columns-21");
    let facts = &Facts::of_feet(&e);
    let w: Vec<f32> = std::fs::read(&args[2]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t = Tables::new(&e, facts, w);
    let files = [3, 4, 5].map(|k| std::fs::read(&args[k]).unwrap());
    let worth = Worth::read(t.m, [0, 1, 2].map(|k| &files[k][..])).unwrap();
    let even = worth.even();
    if let Some(out) = args.windows(2).find(|a| a[0] == "--pack-even") {
        return std::fs::write(&out[1], even.packed()).unwrap();
    }
    if let Some(out) = args.windows(2).find(|a| a[0] == "--pack") {
        return std::fs::write(&out[1], worth.packed()).unwrap();
    }
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let next = AtomicUsize::new(0);
    let parts = args.iter().any(|a| a == "--parts");
    let moves = args.iter().any(|a| a == "--moves");
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| loop {
                let Some(id) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                // ("B": both sides of our own test games)
                for i in (0..2).filter(|i| r.bots[1 - i].starts_with(&who)) {
                    let mut s = r.engine.new_match(r.seed);
                    let mut u = Unseen::new(&t);
                    let mut played = Vec::new();
                    let (mut hp, mut rows, mut ev, mut since) = (Vec::new(), Vec::new(), Vec::new(), 0);
                    for (k, turn) in r.ticks.iter().enumerate() {
                        if s.result.is_some() {
                            break;
                        }
                        let v = View::from_state(&e, &s, i);
                        u.told(&v);
                        since = if v.enemy.is_none() { since + 1 } else { 0 };
                        // (how far the moves are apart in each part, and how often the best of all is the best without it)
                        if parts && since > 0 {
                            if let Some(all) = u.parts(&worth) {
                                let all: Vec<[f32; 5]> = all.iter().flatten().copied().collect();
                                let best = |f: &dyn Fn(&[f32; 5]) -> f32| (0..all.len()).max_by(|a, b| f(&all[*a]).total_cmp(&f(&all[*b]))).unwrap();
                                let far = |k: usize| all.iter().map(|x| x[k]).fold(f32::MIN, f32::max) - all.iter().map(|x| x[k]).fold(f32::MAX, f32::min);
                                let sum = |x: &[f32; 5]| x.iter().sum::<f32>();
                                let top = best(&sum);
                                println!("P\t{since}\t{}\t{}", [0, 1, 2, 3, 4].map(|k| format!("{:.2}", far(k))).join("\t"), [0, 1, 2, 3, 4].map(|k| (best(&|x: &[f32; 5]| sum(x) - x[k]) != top) as u8).map(|x| x.to_string()).join("\t"));
                            }
                        }
                        // (every move out of sight: what it was in each part above the mean of the moves there were)
                        if moves && since > 0 {
                            let go = victris_engine::stayout::go_of(&turn.turns[i]);
                            if let Some(all) = u.parts(&even).filter(|a| a[go].is_some()) {
                                let n = all.iter().flatten().count() as f32;
                                let mean: [f32; 5] = std::array::from_fn(|j| all.iter().flatten().map(|x| x[j]).sum::<f32>() / n);
                                let top = all.iter().flatten().map(|x| x.iter().sum::<f32>()).fold(f32::MIN, f32::max);
                                let me = &s.fighters[i];
                                let track = u.reasons().is_some_and(|r| r.plan() == Plan::Track);
                                played.push((k, since, go, mean, all[go].unwrap(), top, me.cd_attack.clone(), me.cd_dash, track, u.stand()));
                            }
                        }
                        if k % every == 0 {
                            let f = [&s.fighters[i], &s.fighters[1 - i]];
                            let left = f.map(|f| if f.power_until > s.tick { f.power_until - s.tick } else { 0 });
                            let [a, b] = f.map(|f| t.m.place(t.m.tile_at(f.pos)));
                            let [wa, wb] = f.map(|f| t.near(f.cd_move, f.cd_dash, f.state != victris_engine::FState::Idle));
                            let mut there = vec![0.0f32; t.n * t.w];
                            there[b * t.w + wb] = 1.0;
                            rows.push((k, since, [&worth, &even].map(|w| [w.over(a, wa, &u.them.0, left), w.over(a, wa, &there, left)])));
                        }
                        e.step_events(&mut s, &turn.turns, &mut ev);
                        let hit = |on: usize| ev.iter().filter_map(|x| match x { Event::Hit { target, damage, .. } if *target as usize == on + 1 => Some(*damage as f32), _ => None }).sum::<f32>();
                        hp.push(hit(1 - i) - hit(i));
                    }
                    let mut out = String::new();
                    for (k, since, go, mean, had, top, loads, dash, track, stand) in played {
                        let came = [5, 10, 20, 40].map(|n| hp[k..(k + n).min(hp.len())].iter().enumerate().map(|(j, h)| h * 0.98f32.powi(j as i32)).sum::<f32>());
                        let list = |x: &[f32]| x.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join("\t");
                        out += &format!("M\t{id}-{i}\t{k}\t{since}\t{go}\t{}\t{}\t{top:.3}\t{}\t{}\t{dash}\t{}\t{}\n", list(&mean), list(&had), list(&came), loads.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","), track as u8, list(&stand));
                    }
                    for (k, since, [[x, y], [p, q]]) in rows {
                        let came = [10, 20, 40].map(|n| hp[k..(k + n).min(hp.len())].iter().enumerate().map(|(j, h)| h * 0.98f32.powi(j as i32)).sum::<f32>());
                        out += &format!("{id}\t{k}\t{since}\t{x:.3}\t{y:.3}\t{:.2}\t{:.2}\t{:.2}\t{p:.3}\t{q:.3}\n", came[0], came[1], came[2]);
                    }
                    print!("{out}");
                }
            });
        }
    });
}
