//! share PACK HABITS TABLES DIR LIST [--of NAME] [--turns N] [--every K] [--guard SHARE] [--deep K]: how often a bot takes the answer that is
//! worst for the other beyond what its habits say: `onepass::GUARD`.
//!
//! For real turns of the bot NAME (default songbird) in sight of the other: what the position is worth to the other side after the
//! move it really made (`onepass`: what that side gets less what the bot gets), what it would be on average by habit, and
//! after the answer that is worst, the other side's own move as it was. The share is the one for which the real moves cost the other side as
//! much as said: (by habit - real) / (by habit - worst), over all turns. LIST: replay, map, names with | between (DIR/replay.jsonl).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::{onepass::{OnePass, Worths}, Crossing};
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

/// Game, by habit, real, worst; how likely the real move was by habit and whether it was the worst one.
type Row = (usize, f32, f32, f32, f32, bool);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: f32| all(n).first().map_or(or, |v| v.parse().unwrap());
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let start = std::time::Instant::now();
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let weights = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let now = weights("all, now");
    let facts = Facts::of(&e);
    let mut c = Crossing::new(&e, facts, &pack, weights("weapons, now"));
    c.real = number("--deep", 6.0) as usize;
    let mut o = OnePass::new(&e, &c, all("--rates").first().map(|p| std::fs::read(p).unwrap()).as_deref()).unwrap();
    o.guard = number("--guard", o.guard);
    o.after = [number("--goes-on-us", 0.0), number("--goes-on-them", 0.0)];
    let one = c.m.homes.len() * c.m.tiles.len() * c.m.n_waits() * c.m.n_waits();
    let mut tables = std::fs::read(&args[2]).unwrap();
    if tables.len() == 5 * one {
        tables = tables.repeat(4);
    }
    eprintln!("read in {:.1} s", start.elapsed().as_secs_f32());
    o.worths = Worths::read(&tables, one).unwrap();
    let games: Vec<String> = std::fs::read_to_string(&args[4]).unwrap().lines().map(String::from).collect();
    let (next, rows, most, every) = (AtomicUsize::new(0), Mutex::new(Vec::<Row>::new()), number("--turns", 2000.0) as usize, number("--every", 11.0) as usize);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(line) = games.get(k).filter(|_| rows.lock().unwrap().len() < most) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let Some(i) = f[2].split('|').position(|n| n.starts_with(&of)) else { continue };
                let Some(r) = std::fs::read_to_string(format!("{}/{}.jsonl", args[3], f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut s = r.engine.new_match(r.seed);
                let mut mine = Vec::new();
                for (t, turn) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    if (t + 3 * k) % every == 0 && s.fighters.iter().all(|f| f.alive) && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                        let moves = marks(facts, &e, &s, i, s.fighters[1 - i].pos, Part::All);
                        let p = odds(&now, &moves);
                        let (ours, made) = (go_of(&turn.turns[1 - i]), go_of(&turn.turns[i]));
                        let leads = if moves.len() > 1 { o.leads(&e, &s, 1 - i, None) } else { Vec::new() };
                        if let Some((_, after)) = leads.iter().find(|l| l.0 == ours) {
                            let (mut sum, mut all, mut worst, mut real) = (0.0, 0.0, f32::MAX, None);
                            for a in after {
                                let q = moves.iter().position(|m| m.0 == a.go).map_or(0.0, |k| p[k]) * a.often;
                                let hp = a.ours - a.theirs;
                                (sum, all, worst) = (sum + q * hp, all + q, worst.min(hp));
                                if a.go == made {
                                    real = Some((hp, q));
                                }
                            }
                            if let Some((real, q)) = real {
                                mine.push((k, sum / all, real, worst, q / all, real <= worst + 0.01));
                            }
                        }
                    }
                    e.step(&mut s, &turn.turns);
                }
                rows.lock().unwrap().extend(mine);
            });
        }
    });
    let rows = rows.into_inner().unwrap();
    let share = |part: &dyn Fn(&Row) -> bool| {
        let (mut a, mut b, mut n) = (0.0f64, 0.0f64, 0);
        for r in rows.iter().filter(|r| part(r)) {
            (a, b, n) = (a + (r.1 - r.2) as f64, b + (r.1 - r.3) as f64, n + 1);
        }
        (a / b, a / n as f64, b / n as f64, n)
    };
    // by whole games drawn again and again
    let games: Vec<usize> = { let mut g: Vec<usize> = rows.iter().map(|r| r.0).collect(); g.sort(); g.dedup(); g };
    let by: std::collections::HashMap<usize, (f64, f64)> = games.iter().map(|g| (*g, rows.iter().filter(|r| r.0 == *g).fold((0.0, 0.0), |s, r| (s.0 + (r.1 - r.2) as f64, s.1 + (r.1 - r.3) as f64)))).collect();
    let mut rng = 1u64;
    let mut again: Vec<f64> = (0..1000).map(|_| {
        let (a, b) = games.iter().fold((0.0, 0.0), |s, _| {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let g = by[&games[(rng >> 33) as usize % games.len()]];
            (s.0 + g.0, s.1 + g.1)
        });
        a / b
    }).collect();
    again.sort_by(f64::total_cmp);
    let tell = |name: &str, x: (f64, f64, f64, usize)| println!("{name:<44} {:>6} turns: share {:.3}; the real move cost {:+.2} hp more than habit says, the worst one {:+.2}", x.3, x.0, x.1, x.2);
    tell("all", share(&|_| true));
    println!("  95 of 100 by whole games: {:.3} to {:.3} ({} games)", again[25], again[974], games.len());
    tell("half of the games", share(&|r| r.0 % 2 == 0));
    tell("the other half", share(&|r| r.0 % 2 == 1));
    for (from, to) in [(0.0, 1.0), (1.0, 3.0), (3.0, 8.0), (8.0, 1e9)] {
        tell(&format!("where the worst costs {from} to {to} hp"), share(&move |r| r.1 - r.3 >= from && r.1 - r.3 < to));
    }
    let n = rows.len() as f64;
    println!("the worst answer was made in {:.1}% of turns", 100.0 * rows.iter().filter(|r| r.5).count() as f64 / n);
}
