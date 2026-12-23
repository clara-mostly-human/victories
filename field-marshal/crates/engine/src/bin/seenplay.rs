//! seen LIST NET MAP DEEP LINES REPS TICKS < PICKS: turns of recorded games (one "game turn how" a line; how 1: also from after the turn really made there). What the network and a search of DEEP lines say of
//! each, what really came of it, and what comes of it when the same network plays both sides on with LINES lines: hp lost by both after 12 and 24 turns, and the worth after TICKS turns.
//! With FORCED set only from after the turn really made. Always for ours (the one whose name is not songbird's). One JSON line a turn.
use serde_json::json;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::turn::DirIn;
use victris_engine::{Engine, RawTurn, State};

/// hp both lost to hits (health pads left out) and hp got from pads, from one state to the next
fn step(e: &Engine, s: &mut State, u: &[RawTurn; 2], c: &mut [f64; 4]) {
    let was = [s.fighters[0].hp, s.fighters[1].hp];
    let mut ev = Vec::new();
    e.step_events(s, u, &mut ev);
    use victris_engine::events::Event;
    for i in 0..2 {
        let hurt: i32 = ev.iter().map(|v| match v { Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target as usize == i + 1 => *damage, Event::Collision { fighters, damage, .. } if fighters.iter().any(|f| *f as usize == i + 1) => *damage, Event::ZoneDamage { fighter, damage } if *fighter as usize == i + 1 => *damage, _ => 0 }).sum();
        c[i] += hurt as f64;
        if s.fighters[i].alive { c[2 + i] += (s.fighters[i].hp as i32 - was[i] as i32 + hurt).max(0) as f64 }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[1])).expect("the network");
    let e: &'static Engine = Box::leak(Box::new(Engine::shipped(&a[2])));
    let n = |k: usize| a[k].parse::<usize>().unwrap();
    let (deep, lines, reps, ticks) = (n(3) as u32, n(4) as u32, n(5), n(6));
    let mut picks: HashMap<String, Vec<(usize, bool)>> = HashMap::new();
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    for l in text.lines() { let w: Vec<&str> = l.split_whitespace().collect(); picks.entry(w[0].into()).or_default().push((w[1].parse().unwrap(), w[2] == "1")) }
    let mut q = Vec::new();
    for path in std::fs::read_to_string(&a[0]).unwrap().lines() {
        let g = path.rsplit('/').next().unwrap().split(['_', '.']).next().unwrap().to_string();
        let Some(want) = picks.remove(&g) else { continue };
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        if r.engine.map.name != a[2] { continue }
        let me = r.bots.iter().position(|n| !n.contains("songbird")).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut all = vec![s];
        let mut lost = vec![[0.0; 4]];
        for t in &r.ticks {
            if s.result.is_some() { break }
            let mut c = *lost.last().unwrap();
            step(e, &mut s, &t.turns, &mut c);
            all.push(s); lost.push(c);
        }
        for (t, how) in want {
            if t + 1 >= all.len() { continue }
            let real = [12, 24].map(|k| { let l = lost[(t + k).min(lost.len() - 1)]; [0, 1, 2, 3].map(|i| l[i] - lost[t][i]) });
            q.push((g.clone(), me, t, all[t], r.ticks[t].turns, how, real));
        }
    }
    let h = |i: usize| (i as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15).rotate_left(29).wrapping_mul(0xBF58476D1CE4E5B9);
    let mut order: Vec<usize> = (0..q.len()).collect();
    order.sort_by_key(|i| h(*i));
    eprintln!("{} turns", q.len());
    let only = std::env::var_os("FORCED").is_some();
    let (next, lock) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|sc| for _ in 0..4 { sc.spawn(|| while let Some((g, me, t, s, real_turn, how, real)) = order.get(next.fetch_add(1, Relaxed)).map(|i| &q[*i]) {
        let me = *me;
        let sign = if me == 0 { 1.0 } else { -1.0 };
        let on = std::env::var_os("DODGE").is_some(); let cfg = |m: usize| PvConfig { lead_at: 256, max_nodes: m as _, corner: [2; 2], reach: true, whole: true, dodge: on, ..Default::default() };
        let mine = |c: [f64; 4]| [c[me], c[1 - me], c[2 + me], c[3 - me]];
        let mut first = Search::new(e, &net, cfg(400_000));
        first.iterate(s, deep);
        // how much of the search goes to turns with a dash, for ours and for songbird; and the worth it gives the best with and without
        let dash = [me, 1 - me].map(|i| {
            let root = &first.root()[i];
            let sum: u32 = root.iter().map(|t| t.1).sum();
            let d = |t: &&(RawTurn, u32, f32)| !matches!(t.0.dash, DirIn::None);
            let top = |x: bool| root.iter().filter(|t| d(t) == x).max_by_key(|t| t.1).map(|t| t.2);
            json!([root.iter().filter(d).map(|t| t.1).sum::<u32>() as f32 / sum.max(1) as f32, top(true), top(false)])
        });
        let mut out = Vec::new();
        for forced in [false, true] {
            if forced && !how || !forced && only { out.push(json!(null)); continue }
            let (mut end, mut at, mut dashed) = (0.0, [[0.0; 4]; 2], [0.0; 2]);
            for rep in 0..reps {
                let mut m = *s;
                let mut c = [0.0; 4];
                for k in 0..ticks {
                    if k == 12 { for i in 0..4 { at[0][i] += c[i] / reps as f64 } }
                    if k == 24 { for i in 0..4 { at[1][i] += c[i] / reps as f64 } }
                    if m.result.is_some() { continue }
                    let u = if k == 0 && forced { *real_turn } else { let mut f = Search::new(e, &net, cfg(40_000)); f.iterate(&m, lines + 40 * rep as u32); [f.best(0), f.best(1)] };
                    if k < 24 { for (j, i) in [me, 1 - me].into_iter().enumerate() { if m.fighters[i].cd_dash == 0 && !matches!(u[i].dash, DirIn::None) { dashed[j] += 1.0 / reps as f64 } } }
                    step(e, &mut m, &u, &mut c);
                }
                if ticks <= 24 { for i in 0..4 { at[1][i] += c[i] / reps as f64 } }
                end += match &m.result { Some(r) => r.winner.map_or(0.0, |w| if w as usize == me + 1 { 1.0 } else { -1.0 }), None => { let mut f = Search::new(e, &net, cfg(40_000)); f.iterate(&m, lines); (sign * f.value()) as f64 } } / reps as f64;
            }
            out.push(json!({ "end": end, "h12": mine(at[0]), "h24": mine(at[1]), "dashes": dashed }));
        }
        let _g = lock.lock().unwrap();
        println!("{}", json!({ "g": g, "t": t, "net": sign * net.eval(e, s).v0, "search": sign * first.value(), "dash": dash, "real": [mine(real[0]), mine(real[1])], "free": out[0], "turn": out[1] }));
    }); });
}
