//! evade PACK HABITS STILL DIR LIST [--of NAME] [--turns N] [--every K]: how strongly bots steer clear of where the other gets into a
//! setup on them.
//!
//! For real turns of the bot NAME (default songbird) in sight of the other: how likely each of its moves is by habit
//! (`habits`) and what the other would expect after it (`crossing`). The odds of a move are taken as habit * exp(-b * hp it
//! leaves to the other); b is fitted, and what habit alone and habit with b expect is set beside what was done.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::Crossing;
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::turn_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::{Engine, RawTurn};

struct Row {
    game: usize,
    /// by move: how likely by habit, what the other expects after it, the hp of the setup that is on then (0: none)
    moves: Vec<(f32, f32, f32)>,
    made: usize,
    /// the other made the move it expects most from
    seeks: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let facts = Facts::of(&e);
    let mut c = Crossing::new(&e, facts, &pack, w("map, after"));
    c.read_still(&std::fs::read(&args[2]).unwrap()).unwrap();
    let after = w("all, after");
    let games: Vec<String> = std::fs::read_to_string(&args[4]).unwrap().lines().map(String::from).collect();
    let (next, rows, most, every) = (AtomicUsize::new(0), Mutex::new(Vec::new()), number("--turns", 2000), number("--every", 11));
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
                    let mut n = s;
                    e.step(&mut n, &turn.turns);
                    if (t + 3 * k) % every == 0 && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) && n.fighters[1 - i].pos != s.fighters[i].pos {
                        let moves = marks(facts, &e, &s, i, n.fighters[1 - i].pos, Part::All);
                        let made = moves.iter().position(|m| m.0 == go_of(&turn.turns[i])).filter(|_| moves.len() > 1);
                        if let (Some(made), Some(look)) = (made, c.look(&e, &s, 1 - i, false)) {
                            let ours = go_of(&turn.turns[1 - i]);
                            let p = odds(&after, &moves);
                            let of = |g: usize| {
                                let mut both = turn.turns;
                                both[i] = turn_of(g);
                                let mut n = s;
                                e.step(&mut n, &[both[0], both[1]] as &[RawTurn; 2]);
                                (c.after(&look, ours, g), pack.on(&n, 1 - i).map_or(0.0, |on| pack.win(on).net))
                            };
                            mine.push(Row { game: k, moves: moves.iter().zip(p).map(|(m, p)| { let (v, on) = of(m.0); (p, v, on) }).collect(), made, seeks: ours == c.first(&look).0 });
                        }
                    }
                    s = n;
                }
                rows.lock().unwrap().extend(mine);
            });
        }
    });
    let rows = rows.into_inner().unwrap();
    // by b: how likely the moves made were, the mean hp left to the other and the share that ended in a setup
    let tell = |b: f32, part: &dyn Fn(&Row) -> bool| {
        let (mut log, mut left, mut on, mut n) = (0.0f64, 0.0f64, 0.0f64, 0);
        for r in rows.iter().filter(|r| part(r)) {
            let least = r.moves.iter().map(|m| m.1).fold(f32::MAX, f32::min);
            let p: Vec<f32> = r.moves.iter().map(|m| m.0 * (-b * (m.1 - least)).exp()).collect();
            let all: f32 = p.iter().sum();
            log -= (p[r.made] / all).max(1e-6).ln() as f64;
            left += p.iter().zip(&r.moves).map(|(p, m)| (p / all * m.1) as f64).sum::<f64>();
            on += p.iter().zip(&r.moves).filter(|x| x.1 .2 > 0.0).map(|(p, _)| (p / all) as f64).sum::<f64>();
            n += 1;
        }
        let n = n as f64;
        (log / n, left / n, 100.0 * on / n)
    };
    let real = |part: &dyn Fn(&Row) -> bool| {
        let of: Vec<_> = rows.iter().filter(|r| part(r)).map(|r| r.moves[r.made]).collect();
        let n = of.len() as f64;
        (of.len(), of.iter().map(|m| m.1 as f64).sum::<f64>() / n, 100.0 * of.iter().filter(|m| m.2 > 0.0).count() as f64 / n)
    };
    let could = |r: &Row| r.moves.iter().any(|m| m.2 > 0.0);
    for (name, part) in [("all turns", &(|_: &Row| true) as &dyn Fn(&Row) -> bool), ("where some move ends in a setup", &could), ("where the other made the move best for a setup", &|r: &Row| r.seeks), ("where a setup is likelier than 1 in 10 by habit", &|r: &Row| r.moves.iter().filter(|m| m.2 > 0.0).map(|m| m.0).sum::<f32>() > 0.1), ("odd games", &|r: &Row| r.game % 2 == 1), ("even games", &|r: &Row| r.game % 2 == 0)] {
        let (n, left, on) = real(part);
        println!("{name}: {n} turns; what was done left the other {left:.2} hp and ended in a setup in {on:.2}%");
        for b in [0.0, 0.05, 0.1, 0.2, 0.3, 0.5, 0.8, 1.2, 2.0] {
            let (log, left, on) = tell(b, part);
            println!("  b {b:<4}: as good as choosing between {:.3} moves; would leave {left:.2} hp, end in a setup in {on:.2}%", log.exp());
        }
    }
}
