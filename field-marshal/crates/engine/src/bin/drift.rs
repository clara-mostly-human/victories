//! drift DIR LIST HABITS [--them HABITS] [--of NAME] [--starts N] [--every K] [--again M] [--hidden] [--push SHARE] [--one]: do the odds bring two fighters together as often as they
//! really meet?
//!
//! From real positions in sight of each other both are moved on by their odds (NAME, default songbird, by HABITS, the other by --them) M
//! times, for 50 ticks, with nothing fired (--push: where they end next to each other one of them pushes so often); which weapons are ready, who is powered and the pads are as they were in the game. Beside it where they
//! really were. LIST: replay, map, names with | between.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::geom::chebyshev;
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::{facts::Facts, turn_of};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::state::State;
use victris_engine::{Engine, RawTurn};

const AT: [usize; 8] = [1, 2, 3, 5, 10, 20, 30, 50];

/// Distance, up to 2, up to 4, in sight; how many.
type Sums = [f64; 5];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let e = Engine::shipped("columns-21");
    let facts = Facts::of(&e);
    let read = |p: &str| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap() };
    let (mine, other) = (read(&args[2]), read(all("--them").first().unwrap_or(&args[2])));
    let parts = [("map", Part::Map), ("weapons", Part::Weapons), ("all", Part::All)];
    let w: Vec<[Vec<f32>; 2]> = parts.iter().map(|(k, _)| [&mine, &other].map(|h| serde_json::from_value(h["weights"][format!("{k}, now")].clone()).unwrap())).collect();
    let push: f32 = all("--push").first().map_or(0.0, |v| v.parse().unwrap());
    let burst = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Burst { .. })).unwrap();
    let hidden = args.iter().any(|a| a == "--hidden");
    let games: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().map(String::from).collect();
    let (next, left, every, again) = (AtomicUsize::new(0), AtomicUsize::new(number("--starts", 400)), number("--every", 97), number("--again", 10));
    let out: Mutex<Vec<[Sums; 8]>> = Mutex::new(vec![[[0.0; 5]; 8]; 1 + parts.len()]);
    let add = |out: &mut [Sums; 8], t: usize, s: &State| {
        if let Some(k) = AT.iter().position(|a| *a == t) {
            let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos);
            let seen = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            [d as f64, (d <= 2) as u8 as f64, (d <= 4) as u8 as f64, seen as u8 as f64, 1.0].iter().zip(&mut out[k]).for_each(|(x, o)| *o += x);
        }
    };
    if args.iter().any(|a| a == "--one") {
        one_tick(&e, facts, &games, &args[0], &of, &w, every);
        return;
    }
    std::thread::scope(|sc| {
        for me in 0..4u64 {
            let (e, w, games, next, left, out, args, of, add) = (&e, &w, &games, &next, &left, &out, &args, &of, &add);
            sc.spawn(move || {
                let mut rng = 77 + me;
                let mut dice = move || { rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (rng >> 40) as f32 / (1u64 << 24) as f32 };
                loop {
                    let k = next.fetch_add(1, Relaxed);
                    let Some(line) = games.get(k) else { return };
                    let f: Vec<&str> = line.split('\t').collect();
                    let Some(i) = f[2].split('|').position(|n| n.starts_with(of.as_str())) else { continue };
                    let Some(r) = std::fs::read_to_string(format!("{}/{}.jsonl", args[0], f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                    let mut real = vec![r.engine.new_match(r.seed)];
                    for t in &r.ticks {
                        let mut s = *real.last().unwrap();
                        if s.result.is_some() {
                            break;
                        }
                        e.step(&mut s, &t.turns);
                        real.push(s);
                    }
                    for t0 in (10 + k % every..real.len().saturating_sub(52)).step_by(every) {
                        let s0 = real[t0];
                        if can_see(&e.rules, &e.map, s0.fighters[0].pos, s0.fighters[1].pos) == hidden || left.fetch_update(Relaxed, Relaxed, |x| x.checked_sub(1)).is_err() {
                            continue;
                        }
                        let mut sums = vec![[[0.0; 5]; 8]; 1 + parts.len()];
                        (1..=50).for_each(|t| add(&mut sums[0], t, &real[t0 + t]));
                        for (n, (_, part)) in parts.iter().enumerate() {
                            for _ in 0..again {
                                let mut s = s0;
                                (s.n_projectiles, s.n_areas) = (0, 0);
                                for t in 1..=50 {
                                    // (all but where they stand and what their feet wait for is as it was)
                                    let was = &real[t0 + t - 1];
                                    for k in 0..2 {
                                        (s.fighters[k].hp, s.fighters[k].cd_attack, s.fighters[k].power_until) = (was.fighters[k].hp, was.fighters[k].cd_attack, was.fighters[k].power_until);
                                    }
                                    (s.pads, s.tick, s.zone_radius) = (was.pads, was.tick, was.zone_radius);
                                    let mut turns = [RawTurn::IDLE; 2];
                                    for k in 0..2 {
                                        let moves = marks(facts, e, &s, k, s.fighters[1 - k].pos, *part);
                                        let p = odds(&w[n][(k != i) as usize], &moves);
                                        let mut x = dice();
                                        let g = p.iter().position(|p| { x -= p; x < 0.0 }).unwrap_or(0);
                                        turns[k] = turn_of(moves[g].0);
                                    }
                                    let mut then = s;
                                    e.step(&mut then, &turns);
                                    if chebyshev(then.fighters[0].pos, then.fighters[1].pos) <= 1 && dice() < push {
                                        let k = (dice() < 0.5) as usize;
                                        s.fighters[k].cd_attack[burst] = 0;
                                        turns[k].attack = victris_engine::turn::AttackIn::Named { attack: burst as u8, target: victris_engine::turn::TargetIn::Missing };
                                        then = s;
                                        e.step(&mut then, &turns);
                                    }
                                    s = then;
                                    s.result = None;
                                    add(&mut sums[1 + n], t, &s);
                                }
                            }
                        }
                        let mut out = out.lock().unwrap();
                        out.iter_mut().zip(&sums).for_each(|(o, s)| o.iter_mut().zip(s).for_each(|(o, s)| o.iter_mut().zip(s).for_each(|(o, s)| *o += s)));
                    }
                }
            });
        }
    });
    let out = out.into_inner().unwrap();
    println!("{} starts", out[0][0][4]);
    for (what, k, by) in [("distance", 0, 1.0), ("% within 2", 1, 100.0), ("% within 4", 2, 100.0), ("% in sight", 3, 100.0)] {
        println!("{what:<12} after {}", AT.map(|a| format!("{a:>6}")).join(" "));
        for (name, x) in ["real"].into_iter().chain(parts.iter().map(|p| p.0)).zip(&out) {
            println!("  {name:<16} {}", x.map(|x| format!("{:>6.1}", by * x[k] / x[4])).join(" "));
        }
    }
}

/// One tick on by the odds beside what was done, by how far apart the two are: how much nearer each comes by its own move, and how often they are within
/// 2 tiles after it, with a push that landed in that tick told apart.
fn one_tick(e: &Engine, facts: &'static Facts, games: &[String], dir: &str, of: &str, w: &[[Vec<f32>; 2]], every: usize) {
    let burst = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Burst { .. })).unwrap();
    // by distance: ticks; by fighter (0: the one of the odds) nearer really, by odds; within 2 after it: really, without pushes, by odds; ticks with a push that moved somebody
    let all = Mutex::new(vec![[0.0f64; 10]; 12]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(line) = games.get(k) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let Some(i) = f[2].split('|').position(|n| n.starts_with(of)) else { continue };
                let Some(r) = std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut mine = vec![[0.0f64; 10]; 12];
                let mut s = r.engine.new_match(r.seed);
                for (t, turn) in r.ticks.iter().enumerate() {
                    let was = s;
                    e.step(&mut s, &turn.turns);
                    if s.result.is_some() {
                        break;
                    }
                    if (t + 3 * k) % every != 0 {
                        continue;
                    }
                    let d = chebyshev(was.fighters[0].pos, was.fighters[1].pos);
                    let o = &mut mine[d.min(11) as usize];
                    // the same with the moves alone
                    let moves = |t: &RawTurn| turn_of(victris_engine::stayout::go_of(t));
                    let mut n = was;
                    e.step(&mut n, &turn.turns.map(|t| moves(&t)));
                    let pushed = (0..2).any(|k| turn.turns[k].attack != victris_engine::turn::AttackIn::None && was.fighters[k].cd_attack[burst] == 0 && s.fighters[k].cd_attack[burst] > 0) && (0..2).any(|k| s.fighters[k].pos != n.fighters[k].pos);
                    o[0] += 1.0;
                    let marks: Vec<_> = [i, 1 - i].iter().enumerate().map(|(q, k)| { let m = marks(facts, e, &was, *k, was.fighters[1 - k].pos, Part::All); let p = odds(&w[2][q], &m); (m, p) }).collect();
                    let to = |k: usize, g: usize| { let mut n = was; let mut both = [RawTurn::IDLE; 2]; both[k] = turn_of(g); e.step(&mut n, &both); n.fighters[k].pos };
                    let ends: Vec<Vec<(victris_engine::geom::P, f32)>> = [i, 1 - i].iter().zip(&marks).map(|(k, (m, p))| m.iter().zip(p).map(|(m, p)| (to(*k, m.0), *p)).collect()).collect();
                    for (q, k) in [i, 1 - i].into_iter().enumerate() {
                        let you = was.fighters[1 - k].pos;
                        let real = to(k, victris_engine::stayout::go_of(&turn.turns[k]));
                        o[1 + 2 * q] += (d - chebyshev(real, you)) as f64;
                        o[2 + 2 * q] += ends[q].iter().map(|(at, p)| (d - chebyshev(*at, you)) as f64 * *p as f64).sum::<f64>();
                    }
                    let near = |s: &State| (chebyshev(s.fighters[0].pos, s.fighters[1].pos) <= 2) as u8 as f64;
                    o[5] += near(&s);
                    o[6] += near(&n);
                    o[7] += ends[0].iter().map(|(a, p)| ends[1].iter().map(|(b, q)| (chebyshev(*a, *b) <= 2) as u8 as f64 * (p * q) as f64).sum::<f64>()).sum::<f64>();
                    o[8] += pushed as u8 as f64;
                    o[9] += (chebyshev(n.fighters[0].pos, n.fighters[1].pos) <= 1) as u8 as f64;
                }
                all.lock().unwrap().iter_mut().zip(&mine).for_each(|(a, m)| a.iter_mut().zip(m).for_each(|(a, m)| *a += m));
            });
        }
    });
    { let all = all.lock().unwrap(); println!("next to each other after the moves, a push moved somebody in {:.1}%", 100.0 * all.iter().map(|o| o[8]).sum::<f64>() / all.iter().map(|o| o[9]).sum::<f64>()); }
    println!("distance   ticks   nearer by its move: {of} really / by odds, the other really / by odds   within 2 a tick later: really, moves alone, by odds   a push moved somebody");
    for (d, o) in all.into_inner().unwrap().iter().enumerate().filter(|x| x.1[0] > 0.0) {
        println!("{d:>5}{} {:>8} {:>10.2} {:>6.2} {:>12.2} {:>6.2} {:>24.1}% {:>6.1}% {:>6.1}% {:>14.1}%", if d == 11 { "+" } else { " " }, o[0], o[1] / o[0], o[2] / o[0], o[3] / o[0], o[4] / o[0], 100.0 * o[5] / o[0], 100.0 * o[6] / o[0], 100.0 * o[7] / o[0], 100.0 * o[8] / o[0]);
    }
}
