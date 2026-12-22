//! livesolve: the bot's live solve (`marshal::netsolve`) on listed situations: how deep it gets
//! in how much time, and whether it solves right.
//!
//!   livesolve NET.json LIST.jsonl[.gz] [--count 40] [--skip 0] [--ms 450] [--threads 4] [--stages 2:8:6,3:6:5] [--right 1] [--say 1]
//!
//! LIST: joined answers (`state`, `us`), as in solver-race/answers-for-nets, or misses (`state`, `x`). --right 1 also solves
//! each position by trying every pair of turns, for the small stages, and compares the worths.

use marshal::netsolve::{solve_by, Asked, STAGES};
use marshal::storeplay::solver::lp_game;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use victris_engine::pvnet::{class_of, turns_full, PvNet};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// The same worth by the plain way: all pairs of the `inner` best liked turns.
fn plain(e: &Engine, net: &PvNet, s: &State, x: usize, left: u32, inner: usize) -> f64 {
    let sign = if x == 0 { 1.0 } else { -1.0 };
    if let Some(r) = s.result {
        return r.winner.map_or(0.0, |w| if w as usize == x + 1 { 1.0 } else { -1.0 });
    }
    let read = net.eval(e, s);
    if left == 0 {
        return sign * read.v0 as f64;
    }
    let walls = e.map.name != "arena-21";
    let list = |f: usize| {
        let mut l = Vec::new();
        turns_full(e, s, f, &[None; 3], if walls { 2 } else { 0 }, &mut l);
        let same = |t: &RawTurn| l.iter().filter(|o| class_of(o) == class_of(t)).count() as f32;
        let mut l: Vec<(f32, RawTurn)> = l.iter().map(|t| (read.logits[f][class_of(t)] - same(t).ln(), *t)).collect();
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        l.truncate(inner);
        l
    };
    let (a, b) = (list(x), list(1 - x));
    let mut m = Vec::new();
    for (_, p) in &a {
        for (_, q) in &b {
            let mut pair = [RawTurn::IDLE; 2];
            (pair[x], pair[1 - x]) = (*p, *q);
            let mut st = *s;
            e.step(&mut st, &pair);
            m.push(plain(e, net, &st, x, left - 1, inner));
        }
    }
    lp_game(&m, a.len(), b.len()).0
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let num = |v: Option<String>, d: u64| v.map_or(d, |v| v.parse().expect("a number"));
    let (count, skip, ms, threads) = (num(take("--count"), 40) as usize, num(take("--skip"), 0) as usize, num(take("--ms"), 450), num(take("--threads"), 4) as usize);
    let stages: Vec<(u32, usize, usize)> = take("--stages").map_or(STAGES.to_vec(), |v| {
        v.split(',')
            .map(|g| {
                let n: Vec<usize> = g.split(':').map(|n| n.parse().expect("--stages ticks:now:inside,...")).collect();
                (n[0] as u32, n[1], n[2])
            })
            .collect()
    });
    let (right, say) = (take("--right").is_some(), take("--say").is_some());
    let net = PvNet::load(std::path::Path::new(&args[0])).expect("the network");
    let text = if args[1].ends_with(".gz") { std::process::Command::new("gzip").arg("-dc").arg(&args[1]).output().expect("gzip").stdout } else { std::fs::read(&args[1]).expect("the list") };
    let maps: Vec<Engine> = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| Engine::shipped(m)).collect();
    // by stage: how many finished in time, and when
    let mut by: BTreeMap<(u32, usize, usize), Vec<f64>> = BTreeMap::new();
    let (mut n, mut reads, mut secs, mut bad, mut checked) = (0, 0u64, 0.0, 0, 0);
    for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()).skip(skip).take(count) {
        let v: serde_json::Value = serde_json::from_slice(l).expect("a line");
        let (e, s) = maps.iter().filter(|e| e.map.name == net.map).find_map(|e| marshal::situation::from_json(e, &v["state"]).map(|s| (e, s))).expect("a situation of the network's map");
        let x = v.get("us").or(v.get("x")).and_then(serde_json::Value::as_u64).expect("a seat (us, x)") as usize;
        let ask = Asked { among: None, until: Instant::now() + Duration::from_millis(ms), threads, most: 9 };
        let mut at = 0;
        let mut told = Vec::new();
        let got = solve_by(e, &net, &s, x, &ask, &stages, |g| {
            by.entry(stages[at]).or_default().push(g.at);
            at += 1;
            told.push(g.clone());
        });
        let Some(g) = got else { continue };
        (n, reads, secs) = (n + 1, reads + g.reads, secs + g.secs);
        if say {
            println!("{} {} seat {} ({:.0} ms, {} positions read)", v.get("game").or(v.get("g")).and_then(serde_json::Value::as_str).unwrap_or("?"), s.tick, x + 1, g.secs * 1e3, g.reads);
            for t in &told {
                let mix: Vec<String> = t.mix.iter().map(|m| format!("{} {:.2}", marshal::session::turn_json(s.tick, &m.0, e), m.1)).collect();
                println!("   {} ticks, {} turns: {:+.4} at {:.0} ms: {}", t.depth, t.wide, t.worth, t.at * 1e3, mix.join("  "));
            }
        }
        if right {
            // one position a level down, as the solve takes it
            let mut st = s;
            e.step(&mut st, &[told[0].mix[0].0, RawTurn::IDLE]);
            for (left, inner) in [(1, 6), (2, 4)] {
                let a = plain(e, &net, &st, x, left, inner);
                let ask = Asked { among: None, until: Instant::now() + Duration::from_secs(60), threads: 1, most: 9 };
                let b = marshal::netsolve::worth_of(e, &net, &st, x, &ask, left, inner).expect("in time");
                checked += 1;
                if (a - b).abs() > 0.0045 * left as f64 {
                    bad += 1;
                    println!("NOT THE SAME: {left} ticks, {inner} turns: every pair tried {a:+.5}, the solve {b:+.5}");
                }
            }
        }
    }
    println!("{n} positions, {ms} ms on {threads} threads: {:.0} positions read each, {:.1} microseconds of a thread per read", reads as f64 / n as f64, secs * threads as f64 * 1e6 / reads as f64);
    for (g, l) in &by {
        let mut l = l.clone();
        l.sort_by(f64::total_cmp);
        println!("  {} ticks, {} turns now and {} inside: in time {} of {n}, at {:.0} ms in the middle, {:.0} ms at the latest", g.0, if g.1 == 0 { "all".to_string() } else { g.1.to_string() }, g.2, l.len(), l[l.len() / 2] * 1e3, l[l.len() - 1] * 1e3);
    }
    if right {
        println!("{checked} worths checked against trying every pair of turns, {bad} not the same");
        std::process::exit((bad > 0) as i32);
    }
}
