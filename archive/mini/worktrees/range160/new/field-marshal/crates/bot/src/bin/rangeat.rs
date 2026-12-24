//! rangeat: storeaudit's --range for a list of single moments, one moment a thread, in the order given.
//!   rangeat --moments FILE (lines: REPLAY.jsonl TICK) --k 6 [--budget 600] [--threads 4] [--who A]
//! Writes the same "range" lines, with the worth over 1..=k ticks (`worths`) and why a solve ended.
use marshal::storeplay::solver::{best_known, Live};
use serde_json::json;
use std::io::Write;
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::State;

fn lead(s: &State, x: usize) -> i32 {
    s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let num = |n: &str, d: f64| opt(n).and_then(|v| v.parse().ok()).unwrap_or(d);
    let who = opt("--who").unwrap_or_else(|| "A".into());
    let (k, budget) = (num("--k", 6.0) as usize, num("--budget", 600.0));
    let list: Vec<(String, usize)> = std::fs::read_to_string(opt("--moments").expect("--moments FILE")).unwrap().lines()
        .filter_map(|l| l.split_once(' ').map(|(p, t)| (p.to_string(), t.trim().parse().unwrap()))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..num("--threads", 4.0) as usize {
            scope.spawn(|| loop {
                let Some((path, t)) = list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                let r = parse_replay(&std::fs::read_to_string(path).unwrap()).unwrap();
                let x = r.bots.iter().position(|b| *b == who).unwrap();
                let e = &r.engine;
                let game = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
                let mut s = e.new_match(r.seed);
                let (mut states, mut turns) = (vec![s], Vec::new());
                for q in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    e.step(&mut s, &q.turns);
                    turns.push(q.turns);
                    states.push(s);
                }
                if k > t + 1 {
                    continue;
                }
                let from = t + 1 - k;
                let (s, after) = (&states[from], &states[t + 1]);
                let at = std::time::Instant::now();
                let theirs: Vec<RawTurn> = turns[from..=*t].iter().map(|p| p[1 - x]).collect();
                let ceiling = if num("--ceiling", 1.0) > 0.0 { Some(best_known(e, s, x, &theirs)) } else { None };
                let took = at.elapsed().as_secs_f64();
                // the shallower worths first: `solve` goes one tick deeper at a time and keeps what it has
                let mut l = Live::new(e, s, x, budget, None, false);
                let g = l.solve(k as u32);
                let secs = l.secs();
                let floor = g.as_ref().filter(|g| g.depth == k as u32).map(|g| g.worth);
                let lost = |i: usize| s.fighters[i].hp.max(0) - after.fighters[i].hp.max(0);
                let row = json!({ "what": "range", "g": game, "t": t, "k": k, "hit": states[*t].fighters[x].hp.max(0) - after.fighters[x].hp.max(0), "lost": lost(x), "dealt": lost(1 - x), "real": lead(after, x) - lead(s, x),
                    "floor": floor, "ceiling": ceiling, "secs": [took, secs], "got_to": g.map(|g| json!([g.depth, g.worth])), "why": if floor.is_some() { "done" } else if secs >= budget { "time" } else { "entries" } });
                let mut o = std::io::stdout().lock();
                let _ = writeln!(o, "{row}");
                let _ = o.flush();
            });
        }
    });
}
