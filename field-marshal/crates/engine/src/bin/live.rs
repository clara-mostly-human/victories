//! What one live turn of the movement search costs, on real boards.
//!
//! live PACK HABITS STILL LIST DIR [BOARDS]: LIST has a line for each game: id, our seat, the opponent.

use std::hint::black_box;
use std::time::Instant;
use victris_engine::crossing::ahead::Ahead;
use victris_engine::crossing::Crossing;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::live::{Ground, Habits, Look, Reach};
use victris_engine::movemap::Wait;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::Engine;

/// Turns from different games, always the same ones: both fighters free to move or waiting, in sight of each other.
fn boards(e: &Engine, list: &str, dir: &str, n: usize) -> Vec<(String, State, usize)> {
    let games: Vec<Vec<&str>> = list.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|l| l.len() > 2 && l[2].contains("songbird")).collect();
    let (mut out, mut k) = (Vec::new(), 0);
    while out.len() < n && k < games.len() {
        let g = &games[(k * 37 + 5) % games.len()];
        k += 1;
        let Ok(text) = std::fs::read_to_string(format!("{dir}/{}.jsonl", g[0])) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let (mut s, x) = (r.engine.new_match(r.seed), g[1].parse::<usize>().unwrap());
        let from = 30 + k * 13 % 90;
        for (t, turn) in r.ticks.iter().enumerate() {
            let [a, b] = [0, 1].map(|i| s.fighters[i].pos);
            if t >= from && can_see(&e.rules, &e.map, a, b) && chebyshev(a, b) <= 8 {
                out.push((format!("{}:{t}:{x}", g[0]), s, x));
                break;
            }
            e.step(&mut s, &turn.turns);
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w: Vec<f32> = serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap();
    let list = std::fs::read_to_string(&args[3]).unwrap();
    let boards = boards(&e, &list, &args[4], args.get(5).map_or(10, |n| n.parse().unwrap()));
    let facts = Facts::of(&e);
    let mut c = Crossing::new(&e, facts, &pack, w);
    c.read_still(&std::fs::read(&args[2]).unwrap()).unwrap();
    if args.iter().any(|a| a == "--sizes") {
        let g = Ground::new(&e, &facts.m);
        for (name, s, x) in &boards {
            for i in [*x, 1 - x] {
                let t = Instant::now();
                let odds = c.odds(&e, s, 1 - i);
                let odds = Habits::new(&facts.m, |a, can, go, b| odds.of(a, can + 1, go)[b]);
                let ms = t.elapsed().as_secs_f64() * 1e3;
                println!("{name} seeker {i}, odds {ms:.0} ms");
                for least in [0.0, 1e-5, 1e-4, 1e-3] {
                    let t = Instant::now();
                    let look = g.look(s, i, &odds, Reach { ticks: 10, least });
                    let plan = t.elapsed().as_secs_f64() * 1e3;
                    let mut rooms = Look::rooms();
                    let lay = |_: usize, _: u16, _: &Wait, _: &Wait, _: &mut [i16]| {};
                    look.worths(Some(&odds), &lay, &mut rooms);
                    let t = Instant::now();
                    look.worths(Some(&odds), &lay, &mut rooms);
                    let ms = t.elapsed().as_secs_f64() * 1e3;
                    println!("  least {least}: plan {plan:.1} ms, step {ms:.1} ms, {:?}", look.sizes());
                }
            }
        }
        return;
    }
    if let Some(k) = args.iter().position(|a| a == "--sure") {
        c.read_sure(&std::fs::read(&args[k + 1]).unwrap()).unwrap();
        for (name, s, x) in &boards {
            for i in [*x, 1 - x] {
                let t = Instant::now();
                let l = c.look(&e, s, i, true);
                println!("{name} seeker {i}: {} ticks, {:.0} ms", l.map_or(0, |l| l.deep()), t.elapsed().as_secs_f64() * 1e3);
            }
        }
        return;
    }
    let t = Instant::now();
    let a = Ahead::new(&e, &c);
    println!("small tables: {:.1} MB, made in {:.1} s", a.bytes() as f64 / 1e6, t.elapsed().as_secs_f64());
    let show = !args.iter().any(|a| a == "--short");
    let mut all = Vec::new();
    for (name, s, x) in &boards {
        for i in [*x, 1 - x] {
            let f = |i: usize| (s.fighters[i].pos, s.fighters[i].cd_move, s.fighters[i].cd_dash, s.fighters[i].cd_attack);
            // (the best of some, other work being done on the machine)
            let mut ms = f64::MAX;
            for _ in 0..7 {
                let t = Instant::now();
                black_box(a.look(s, i));
                ms = ms.min(t.elapsed().as_secs_f64() * 1e3);
            }
            let l = a.look(s, i);
            let (pairs, bytes) = l.sizes();
            println!("{name} seeker {i} {:?} v {:?}: {} ticks, {ms:.2} ms, {pairs} pairs of tiles, {:.1} MB", f(i), f(1 - i), l.deep(), bytes as f64 / 1e6);
            // (the old way knows nothing of frost)
            let mut plain = *s;
            plain.n_areas = 0;
            let l = a.look(&plain, i);
            let t = Instant::now();
            let Some(whole) = c.look(&e, &plain, i, false) else { continue };
            let was = t.elapsed().as_secs_f64() * 1e3;
            let (is, want) = (l.firsts(), c.firsts(&whole));
            let both: Vec<(f32, f32)> = is.iter().zip(&want).filter_map(|(a, b)| Some(((*a)?, (*b)?))).collect();
            assert_eq!(is.map(|x| x.is_some()), want.map(|x| x.is_some()));
            let off = both.iter().map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            let lean = both.iter().map(|(a, b)| a - b).sum::<f32>() / both.len() as f32;
            let best = both.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            let lost = both.iter().map(|x| x.1).fold(0.0, f32::max) - best.1;
            println!("    was {was:.1} ms; a first move is off by {off:.3} hp at most, {lean:+.3} on average; its best move gives up {lost:.3} hp");
            if show {
                println!("    {}", both.iter().map(|(a, b)| format!("{a:.2}/{b:.2}")).collect::<Vec<_>>().join(" "));
            }
            all.push((ms, was, off, lost));
        }
    }
    let n = all.len() as f64;
    println!("{} looks: {:.2} ms on average ({:.2} at most), was {:.1} ({:.1}); off by {:.3} hp on average at most, given up {:.3} hp", all.len(), all.iter().map(|x| x.0).sum::<f64>() / n, all.iter().map(|x| x.0).fold(0.0, f64::max), all.iter().map(|x| x.1).sum::<f64>() / n, all.iter().map(|x| x.1).fold(0.0, f64::max), all.iter().map(|x| x.2 as f64).sum::<f64>() / n, all.iter().map(|x| x.3 as f64).sum::<f64>() / n);
}
