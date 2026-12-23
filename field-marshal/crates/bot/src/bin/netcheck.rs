//! netcheck: the solve with the network at its end over every turn of both (`marshal::netall`): is it right, how long does it take?
//!
//!   netcheck NET.json LIST.jsonl[.gz] [--count 40] [--skip 0] [--ticks 3] [--plain T] [--pairs 5000] [--secs 60] [--say 1]
//!   netcheck NET.json --games REPLAY.jsonl...
//!
//! LIST: positions (`state`, `us` or `x`). Each is solved over 1 to --ticks ticks. --plain T: up to T ticks also by trying every pair
//! of turns on every tick, where that is at most --pairs positions a tick, as the worth has to come out the same.
//! --each 1 with it: a line a tick: file, tick, what it says for seat 1, whether they see each other, whether each could act.
//! --games: what the network says of the positions of these games, for the one who won, by seat and by how long before the end.

use marshal::netall::All;
use marshal::netsolve::Asked;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::observe::can_see;
use victris_engine::Engine;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let num = |v: Option<String>, d: u64| v.map_or(d, |v| v.parse().expect("a number"));
    let (count, skip, ticks) = (num(take("--count"), 40) as usize, num(take("--skip"), 0) as usize, num(take("--ticks"), 3) as u32);
    let (plain, pairs, secs, say) = (num(take("--plain"), 0) as u32, num(take("--pairs"), 5000) as usize, num(take("--secs"), 60), take("--say").is_some());
    let each = take("--each").is_some();
    let net = PvNet::load(std::path::Path::new(&args[0])).expect("the network");
    if args[1] == "--games" {
        // by seat of the winner and by ticks before the end: positions, sum of the network's word, how often it was for the winner
        let mut by = [[(0u32, 0.0f64, 0u32); 6]; 2];
        for f in &args[2..] {
            let Some(r) = std::fs::read_to_string(f).ok().and_then(|t| victris_engine::replay::parse_replay(&t).ok()) else { continue };
            let mut s = r.engine.new_match(r.seed);
            let mut said = Vec::new();
            for t in &r.ticks {
                said.push(net.eval(&r.engine, &s).v0 as f64);
                if each {
                    let [a, b] = &s.fighters;
                    let idle = |f: &victris_engine::state::Fighter| (f.state == victris_engine::state::FState::Idle) as u8;
                    println!("each {f} {} {:.4} {} {} {}", s.tick, said[said.len() - 1], can_see(&r.engine.rules, &r.engine.map, a.pos, b.pos) as u8, idle(a), idle(b));
                }
                r.engine.step(&mut s, &t.turns);
            }
            let Some(w) = s.result.and_then(|r| r.winner) else { continue };
            for (n, v) in said.iter().rev().enumerate() {
                let v = if w == 1 { *v } else { -v };
                let b = &mut by[w as usize - 1][[3, 10, 20, 40, 80].iter().filter(|m| n >= **m).count()];
                *b = (b.0 + 1, b.1 + v, b.2 + (v > 0.0) as u32);
            }
        }
        for (w, l) in by.iter().enumerate() {
            for (b, name) in l.iter().zip(["0 to 2", "3 to 9", "10 to 19", "20 to 39", "40 to 79", "80 and more"]) {
                println!("seat {} won, {name} ticks before the end: {} positions, the network says {:+.3} for the winner, on its side in {:.0}%", w + 1, b.0, b.1 / b.0.max(1) as f64, 100.0 * b.2 as f64 / b.0.max(1) as f64);
            }
        }
        return;
    }
    let text = if args[1].ends_with(".gz") { std::process::Command::new("gzip").arg("-dc").arg(&args[1]).output().expect("gzip").stdout } else { std::fs::read(&args[1]).expect("the list") };
    let maps: Vec<Engine> = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| Engine::shipped(m)).collect();
    let mut took: Vec<Vec<f64>> = vec![Vec::new(); ticks as usize + 1];
    let mut late = vec![0; ticks as usize + 1];
    let (mut right, mut wrong) = (vec![0; ticks as usize + 1], vec![0; ticks as usize + 1]);
    for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()).skip(skip).take(count) {
        let v: serde_json::Value = serde_json::from_slice(l).expect("a line");
        let Some((e, s)) = maps.iter().filter(|e| e.map.name == net.map).find_map(|e| marshal::situation::from_json(e, &v["state"]).map(|s| (e, s))) else { continue };
        let x = v.get("us").or(v.get("x")).and_then(serde_json::Value::as_u64).expect("a seat (us, x)") as usize;
        for d in 1..=ticks {
            let t0 = Instant::now();
            let ask = Asked { among: None, until: t0 + Duration::from_secs(secs), threads: 1, most: d };
            let mut all = All::new(e, &net, x, &ask);
            let Some(a) = all.solve(&s, d) else {
                late[d as usize] += 1;
                println!("tick {} turns ?: {d} ticks not in {secs} s", s.tick);
                break;
            };
            let t = t0.elapsed().as_secs_f64();
            took[d as usize].push(t);
            if say {
                let mix: Vec<String> = a.mix.iter().map(|m| format!("{} {:.2}", marshal::session::turn_json(s.tick, &m.0, e), m.1)).collect();
                println!("tick {} turns {:?}: {d} ticks {:+.4}, {:.1} ms, {} read, {:?} games, {} limits: {}", s.tick, a.turns, a.worth, t * 1e3, a.reads, all.solved, all.asked, mix.join("  "));
            }
            if d <= plain && a.turns[0] * a.turns[1] <= pairs {
                let ask = Asked { among: None, until: Instant::now() + Duration::from_secs(3600), threads: 1, most: d };
                let b = All::new(e, &net, x, &ask).plain(&s, d).expect("no clock");
                // (each tick's game is solved to within `NEAR`)
                if (a.worth - b).abs() <= 0.002 * d as f64 + 1e-6 { right[d as usize] += 1 } else {
                    wrong[d as usize] += 1;
                    println!("NOT THE SAME: tick {} over {d} ticks: every pair tried {b:+.5}, the solve {:+.5}", s.tick, a.worth);
                }
            }
        }
    }
    for d in 1..=ticks as usize {
        let l = &mut took[d];
        l.sort_by(f64::total_cmp);
        if !l.is_empty() {
            println!("{d} ticks: {} solved, {:.1} ms in the middle, {:.1} on average, {:.1} at 9 in 10, {:.1} the longest; {} not in time; against every pair: {} the same, {} not", l.len(), l[l.len() / 2] * 1e3, l.iter().sum::<f64>() / l.len() as f64 * 1e3, l[l.len() * 9 / 10] * 1e3, l[l.len() - 1] * 1e3, late[d], right[d], wrong[d]);
        }
    }
    std::process::exit((wrong.iter().sum::<i32>() > 0) as i32);
}
