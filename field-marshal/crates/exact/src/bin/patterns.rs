//! patterns TABLES games LIST OUT [--at-once 4] [--every 1] : what a position looks like, for each turn in sight and either side of the played games of LIST, beside what came of it.
//! patterns TABLES own LIST OUT [--at-once 4] [--part 2] : the same from lessons of the blind self-play (`ownlog`), each side by the position as it believed it;
//! one tick in `--part` of each side.
//! patterns TABLES ways KEY OUT [--at-once 4] : the same for the positions each way of the played-out turns of KEY (json lines of `whatif`) leads to, by the other's likely moves.
//! OUT: rows of f32, `WIDE` numbers of the position with four in front (games: game, tick, hp after 12 and after 24 ticks; ways: turn, way, odds, hp of this tick).

use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use victris_engine::crossing::onepass::oneturn::near_waits;
use victris_engine::movemap::turn_of;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, BEFORE};
use victris_engine::patterns::{look, WIDE};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::played;
use victris_engine::Engine;
use victris_exact::layers::Layers;

const PAD: usize = 86 - WIDE;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", 3).unwrap();
    let list = std::fs::read_to_string(&args[2]).unwrap();
    let lines: Vec<&str> = list.lines().step_by(number("--every", 1)).collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap()));
    let (part, next) = (number("--part", 2), AtomicUsize::new(0));
    let near = near_waits(l.o.c.m);
    let write = |rows: &[f32]| {
        let bytes: Vec<u8> = rows.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.lock().unwrap().write_all(&bytes).unwrap();
    };
    let game = |k: usize, path: &str| {
        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let (mut rows, mut lead) = (Vec::new(), Vec::new());
        for t in &r.ticks {
            if s.result.is_some() { break }
            let hp = |i: usize| s.fighters[i].hp.max(0) as f32;
            lead.push(hp(0) - hp(1));
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            if s.fighters.iter().all(|f| f.alive) && can_see(&r.engine.rules, &r.engine.map, a, b) {
                (0..2).for_each(|x| rows.push((lead.len() - 1, x, look(&l.o, &r.engine, &s, x, &near))));
            }
            r.engine.step(&mut s, &t.turns);
        }
        lead.push((s.fighters[0].hp.max(0) - s.fighters[1].hp.max(0)) as f32);
        let mut all = Vec::with_capacity(rows.len() * (WIDE + PAD + 4));
        for (t, x, v) in rows {
            let after = |n: usize| (lead[(t + n).min(lead.len() - 1)] - lead[t]) * if x == 0 { 1.0 } else { -1.0 };
            all.extend([k as f32, t as f32, after(12), after(24)]);
            all.extend(v);
            all.extend([0.0; PAD]);
        }
        write(&all);
        Some(())
    };
    let own = |k: usize, path: &str| {
        for (n, g) in Game::read_all(&std::fs::read(path).ok()?).iter().enumerate() {
            let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0) as usize;
            // (each side is sure of its own hp; who lost by dying has none left)
            let mut hp = vec![[f32::NAN; 2]; last + 2];
            g.recs.iter().for_each(|r| hp[r.tick as usize][r.me as usize & 1] = r.s.fighters[r.me as usize & 1].hp.max(0) as f32);
            for t in 1..=last {
                (0..2).filter(|i| hp[t][*i].is_nan()).collect::<Vec<_>>().into_iter().for_each(|i| hp[t][i] = hp[t - 1][i]);
            }
            hp[last + 1] = hp[last];
            if g.z != 0 && last + 1 < l.e.rules.max_ticks as usize {
                hp[last + 1][(g.z > 0) as usize] = 0.0;
            }
            let mut all = Vec::new();
            for r in g.recs.iter().filter(|r| r.kind != BEFORE && (r.tick as usize + r.me as usize) % part == 0 && r.s.fighters.iter().all(|f| f.alive) && can_see(&l.e.rules, &l.e.map, r.s.fighters[0].pos, r.s.fighters[1].pos)) {
                let (t, x) = (r.tick as usize, r.me as usize);
                let lead = |t: usize| { let h = hp[t.min(last + 1)]; h[x] - h[1 - x] };
                if lead(t).is_nan() { continue }
                all.extend([(k * 1000 + n) as f32, t as f32, lead(t + 12) - lead(t), lead(t + 24) - lead(t)]);
                all.extend(look(&l.o, l.e, &r.s, x, &near));
                all.extend([0.0; PAD]);
            }
            write(&all);
        }
        Some(())
    };
    let ways = |k: usize, line: &str| {
        let j: Value = serde_json::from_str(line).unwrap();
        let (tick, x) = (j["tick"].as_i64().unwrap() as i32, j["seat"].as_u64().unwrap() as usize);
        let r = parse_replay(&std::fs::read_to_string(j["game"].as_str().unwrap()).ok()?).ok()?;
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            l.e.step(&mut s, &turns.next().unwrap());
        }
        let found = l.ahead(&s, x, 1).0?;
        let mut likely = found.replies.clone();
        likely.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut all = Vec::new();
        for (n, w) in j["ways"].as_array().unwrap().iter().enumerate().filter(|w| w.1["kind"] == "way") {
            let name = |a: Option<usize>| a.map(|a| l.e.rules.attacks[a].name.to_string());
            let Some(way) = found.list.iter().find(|f| w["go"] == go_name(f.go) && w["attack"].as_str().map(str::to_owned) == name(f.attack)) else { continue };
            let turn = played(&l.o, l.e, &s, x, way, &found.replies);
            let mut sum = 0.0;
            for (h, p) in &likely {
                if sum > 0.93 { break }
                sum += p;
                let mut t = [turn_of(*h); 2];
                t[x] = turn;
                let mut to = s;
                l.e.step(&mut to, &t);
                let lost = [x, 1 - x].map(|i| (s.fighters[i].hp - to.fighters[i].hp) as f32);
                all.extend([k as f32, n as f32, *p, lost[1] - lost[0]]);
                all.extend(if to.result.is_none() && to.fighters.iter().all(|f| f.alive) { look(&l.o, l.e, &to, x, &near).to_vec() } else { vec![0.0; WIDE] });
                all.extend([0.0; PAD]);
            }
        }
        write(&all);
        Some(())
    };
    let one = || loop {
        let k = next.fetch_add(1, Ordering::Relaxed);
        let Some(line) = lines.get(k) else { break };
        let done = match &args[1][..] {
            "games" => game(k, line),
            "own" => own(k, line),
            _ => ways(k, line),
        };
        if done.is_none() { eprintln!("left out: {}", &line[..line.len().min(100)]) }
    };
    std::thread::scope(|sc| (0..number("--at-once", 4)).for_each(|_| { sc.spawn(one); }));
}
