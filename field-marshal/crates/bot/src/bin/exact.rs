//! exact: every combination of both fighters' turns for D ticks from positions of real games.
//!
//!   exact --list FILES.txt --ticks TICKS.txt --vs NAME --out OUT.jsonl [--depth 3] [--cap 300000000] [--threads T]
//!         [--moves SBBENCH.jsonl] [--flip] [--only-real] [--limit N]
//!
//! --moves grades the `sent` turn of an sbbench output instead of the turn the game sent;
//! --flip grades the --vs fighter itself. Depth 3 takes about 0.4 s a position on 4 cores,
//! depth 4 about ten times that.
//!
//! Our fighter is the one that played against --vs NAME. From the true state at each tick the
//! engine plays every pair of turns for D ticks and scores the change in hp lead (ours less
//! theirs). Both move at once, so there are two exact numbers:
//!   low   the most we can guarantee if they knew our turn each tick (we pick, then they answer)
//!   high  the most we get if we knew theirs (they pick, then we answer)
//! The true worth of the position lies between. Where low == high the position has ONE right
//! answer for the window, whoever guesses whom. `played` is what the turn really sent guarantees.
//! Turn lists: the engine's full list, plus shots led onto every tile the other can step to.

use serde_json::json;
use std::io::Write;
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};

struct Ctx<'a> {
    e: &'a Engine,
    x: usize,
    lead0: i32,
    nodes: u64,
    cap: u64,
}

fn lead(s: &State, x: usize) -> i32 {
    s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)
}

fn turns(e: &Engine, s: &State, seat: usize, out: &mut Vec<RawTurn>) {
    turns_full(e, s, seat, &[None; 3], 2, out);
    let o = 1 - seat;
    let at = s.fighters[o].pos;
    let mut reach = Vec::new();
    for d in 0..8u8 {
        let mut s1 = *s;
        let mut alone = [RawTurn::IDLE; 2];
        alone[o] = RawTurn::step(d);
        e.step(&mut s1, &alone);
        let p = s1.fighters[o].pos;
        if p != at && !reach.contains(&p) {
            reach.push(p);
        }
    }
    let n = out.len();
    for i in 0..n {
        let t = out[i];
        if let AttackIn::Named { attack, target: TargetIn::Tile(p) } = t.attack {
            if p == at && matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                for q in &reach {
                    out.push(RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(*q) }, ..t });
                }
            }
        }
    }
}

fn step(c: &mut Ctx, s: &State, ours: RawTurn, theirs: RawTurn) -> State {
    let mut st = *s;
    let mut pair = [RawTurn::IDLE; 2];
    pair[c.x] = ours;
    pair[1 - c.x] = theirs;
    c.e.step(&mut st, &pair);
    c.nodes += 1;
    st
}

/// Our turns, the likeliest best first: by the lead after the tick if they do nothing.
fn ordered(c: &mut Ctx, s: &State, seat: usize) -> Vec<RawTurn> {
    let mut v = Vec::new();
    turns(c.e, s, seat, &mut v);
    let mut scored: Vec<(i32, RawTurn)> = v.into_iter().map(|t| {
        let st = if seat == c.x { step(c, s, t, RawTurn::IDLE) } else { step(c, s, RawTurn::IDLE, t) };
        (lead(&st, c.x), t)
    }).collect();
    if seat == c.x {
        scored.sort_by_key(|k| -k.0);
    } else {
        scored.sort_by_key(|k| k.0);
    }
    scored.into_iter().map(|k| k.1).collect()
}

/// What our turn `m` guarantees: the least over their answers (they know `m`).
fn low_move(c: &mut Ctx, s: &State, m: RawTurn, theirs: &[RawTurn], d: u32, alpha: i32, beta: i32) -> i32 {
    let mut kids: Vec<State> = theirs.iter().map(|r| step(c, s, m, *r)).collect();
    kids.sort_by_key(|st| lead(st, c.x));
    let mut v = i32::MAX;
    for st in &kids {
        let val = low(c, st, d - 1, alpha, beta.min(v));
        v = v.min(val);
        if v <= alpha || c.nodes > c.cap {
            break;
        }
    }
    v
}

fn low(c: &mut Ctx, s: &State, d: u32, alpha: i32, beta: i32) -> i32 {
    if d == 0 || s.result.is_some() || c.nodes > c.cap {
        return lead(s, c.x) - c.lead0;
    }
    let ours = ordered(c, s, c.x);
    let theirs = ordered(c, s, 1 - c.x);
    let (mut best, mut a) = (i32::MIN, alpha);
    for m in &ours {
        let v = low_move(c, s, *m, &theirs, d, a, beta);
        best = best.max(v);
        a = a.max(best);
        if a >= beta || c.nodes > c.cap {
            break;
        }
    }
    best
}

/// What their turn `r` leaves us at most: the best over our answers (we know `r`).
fn high_move(c: &mut Ctx, s: &State, r: RawTurn, ours: &[RawTurn], d: u32, alpha: i32, beta: i32) -> i32 {
    let mut kids: Vec<State> = ours.iter().map(|m| step(c, s, *m, r)).collect();
    kids.sort_by_key(|st| -lead(st, c.x));
    let mut v = i32::MIN;
    for st in &kids {
        let val = high(c, st, d - 1, alpha.max(v), beta);
        v = v.max(val);
        if v >= beta || c.nodes > c.cap {
            break;
        }
    }
    v
}

fn high(c: &mut Ctx, s: &State, d: u32, alpha: i32, beta: i32) -> i32 {
    if d == 0 || s.result.is_some() || c.nodes > c.cap {
        return lead(s, c.x) - c.lead0;
    }
    let ours = ordered(c, s, c.x);
    let theirs = ordered(c, s, 1 - c.x);
    let (mut best, mut b) = (i32::MAX, beta);
    for r in &theirs {
        let v = high_move(c, s, *r, &ours, d, alpha, b);
        best = best.min(v);
        b = b.min(best);
        if alpha >= b || c.nodes > c.cap {
            break;
        }
    }
    best
}

fn named(want: &Option<String>, name: &str) -> bool {
    match want {
        None => true,
        Some(w) => match w.strip_suffix('*') {
            Some(p) => name.starts_with(p),
            None => name == w,
        },
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let list = opt("--list").expect("--list FILES.txt");
    let ticks_path = opt("--ticks").expect("--ticks TICKS.txt");
    let vs = opt("--vs");
    let out_path = opt("--out").expect("--out OUT.jsonl");
    let depth: u32 = opt("--depth").and_then(|s| s.parse().ok()).unwrap_or(3);
    let cap: u64 = opt("--cap").and_then(|s| s.parse().ok()).unwrap_or(300_000_000);
    let threads: usize = opt("--threads").and_then(|s| s.parse().ok()).unwrap_or(1);
    // --moves FILE.jsonl: lines {"g":stem,"t":tick,"sent":turn}: grade THAT turn instead of the one the game sent (sbbench output)
    let moves: Option<std::collections::HashMap<(String, i64), serde_json::Value>> = opt("--moves").map(|p| {
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}")).lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).filter(|r| r.get("sent").is_some()).map(|r| ((r["g"].as_str().unwrap_or("").to_string(), r["t"].as_i64().unwrap_or(-1)), r["sent"].clone())).collect()
    });
    // --only-real: just the worth of the graded turn against their real turn (fast)
    let only_real = args.iter().any(|a| a == "--only-real");
    let flip = args.iter().any(|a| a == "--flip");
    let limit: usize = opt("--limit").and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let mut wanted: std::collections::HashMap<String, Vec<i32>> = std::collections::HashMap::new();
    for l in std::fs::read_to_string(&ticks_path).expect("cannot read --ticks").lines() {
        let mut it = l.split_whitespace();
        if let (Some(g), Some(t)) = (it.next(), it.next().and_then(|t| t.parse().ok())) {
            wanted.entry(g.to_string()).or_default().push(t);
        }
    }
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut jobs: Vec<(String, i32)> = Vec::new();
    for f in &files {
        let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(ts) = wanted.get(&stem) {
            for t in ts {
                jobs.push((f.clone(), *t));
            }
        }
    }
    jobs.truncate(limit);
    let out = std::sync::Mutex::new(std::fs::File::create(&out_path).expect("cannot write --out"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((path, tick)) = jobs.get(j) else { break };
                let Ok(text) = std::fs::read_to_string(path) else { continue };
                let Ok(r) = parse_replay(&text) else { continue };
                if r.bots.len() < 2 {
                    continue;
                }
                let Some(x) = (0..2).find(|&x| named(&vs, &r.bots[1 - x])) else { continue };
                // --flip: grade the --vs fighter itself with the same search
                let x = if flip { 1 - x } else { x };
                let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let e = &r.engine;
                let mut s = e.new_match(r.seed);
                let mut found: Option<(State, [RawTurn; 2], Vec<State>)> = None;
                for (k, t) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    if s.tick == *tick {
                        // the real states of the window, for what really happened
                        let mut after = Vec::new();
                        let mut s2 = s;
                        for t2 in r.ticks.iter().skip(k).take(depth as usize) {
                            e.step(&mut s2, &t2.turns);
                            after.push(s2);
                        }
                        found = Some((s, t.turns, after));
                        break;
                    }
                    e.step(&mut s, &t.turns);
                }
                let Some((start, mut real, after)) = found else { continue };
                if let Some(m) = &moves {
                    let Some(sent) = m.get(&(stem.clone(), start.tick as i64)) else { continue };
                    real[x] = RawTurn::from_json(Some(sent), &e.rules);
                }
                let lead0 = lead(&start, x);
                let mut c = Ctx { e, x, lead0, nodes: 0, cap };
                let ours = ordered(&mut c, &start, x);
                let theirs = ordered(&mut c, &start, 1 - x);
                // against the turn they REALLY sent this tick (they could not see ours, nor we theirs):
                // what the graded turn is worth after it, with the rest of the window exact
                let after_real = step(&mut c, &start, real[x], real[1 - x]);
                let vs_real_low = low(&mut c, &after_real, depth - 1, i32::MIN, i32::MAX);
                let vs_real_high = high(&mut c, &after_real, depth - 1, i32::MIN, i32::MAX);
                let mut vs_real_best = i32::MIN;
                for m in &ours {
                    let st = step(&mut c, &start, *m, real[1 - x]);
                    let v = low(&mut c, &st, depth - 1, vs_real_best, i32::MAX);
                    vs_real_best = vs_real_best.max(v);
                }
                if only_real {
                    let line = json!({ "g": stem, "t": start.tick, "depth": depth, "ours": ours.len(), "vs_real_low": vs_real_low, "vs_real_high": vs_real_high, "vs_real_best": vs_real_best, "done": c.nodes <= c.cap });
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                    continue;
                }
                // low: the best guarantee, and which turn gives it
                let (mut lo, mut lo_turn) = (i32::MIN, RawTurn::IDLE);
                for m in &ours {
                    let v = low_move(&mut c, &start, *m, &theirs, depth, lo, i32::MAX);
                    if v > lo {
                        lo = v;
                        lo_turn = *m;
                    }
                }
                let hi = high(&mut c, &start, depth, i32::MIN, i32::MAX);
                // what the turn we really sent guarantees (its nearest match in the list by what it does)
                let played = low_move(&mut c, &start, real[x], &theirs, depth, i32::MIN, i32::MAX);
                // how many of our turns guarantee the best
                let ties = if c.nodes <= c.cap { ours.iter().filter(|m| low_move(&mut c, &start, **m, &theirs, depth, lo - 1, lo + 1) >= lo).count() } else { 0 };
                let (pa, pb) = (start.fighters[x].pos, start.fighters[1 - x].pos);
                let dist = (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs());
                let done = c.nodes <= c.cap;
                let real_change = after.last().map(|s| lead(s, x) - lead0);
                let line = json!({
                    "g": stem, "t": start.tick, "x": x, "depth": depth, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp],
                    "dist": dist,
                    "ours": ours.len(), "theirs": theirs.len(), "low": lo, "high": hi, "played": played, "ties": ties,
                    "real": real_change,
                    "best_turn": marshal::session::turn_json(start.tick, &lo_turn, e), "real_turn": marshal::session::turn_json(start.tick, &real[x], e),
                    "their_real": marshal::session::turn_json(start.tick, &real[1 - x], e),
                    "vs_real_low": vs_real_low, "vs_real_high": vs_real_high, "vs_real_best": vs_real_best, "nodes": c.nodes, "done": done,
                });
                let mut f = out.lock().unwrap();
                let _ = writeln!(f, "{line}");
            });
        }
    });
}
