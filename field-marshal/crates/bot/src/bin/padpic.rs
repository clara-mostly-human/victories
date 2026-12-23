//! padpic MAP NET.json LINES LIST|self OUT [--threads T] [--games N] [--first K] [--odds 2]: how much of our picture of an opponent out of sight lies on the pads, and where it really was. LIST: a line for each real game,
//! "FILE SEAT" (0 or 1: the seat we look from; the turns are the ones really sent). `self`: N games of the network against itself. A line for each tick out of sight and each pad that is full or fills
//! within 6 ticks: game seat tick | pad number, health or power, ticks it has been full (below 0: ticks until it fills) | ticks since it was last seen, its distance to the pad then, our own distance now |
//! (A second kind of line, `T`: for each tick out of sight up to 14 after a pad filled, if we did not take it: `T game seat tick | pad kind ticks-since-it-filled out-of-sight-all-that-time | did the other take it by now | the
//! picture's weight on its having taken it | how far off it and we were as it filled`.)
//! the picture's weight on the pad, within 1, within 2, its average distance | the true distance | guesses.
use marshal::policy::{decide, guess_states, pv_forget, sent_was, Playbook, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::{visible_events, Event};
use victris_engine::map::PadKind;
use victris_engine::observe::{can_see, View};
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: usize| a.iter().position(|x| x == k).map_or(d, |i| a[i + 1].parse().unwrap());
    let (threads, games, first, odds) = (opt("--threads", 2), opt("--games", 20), opt("--first", 1_126_000), opt("--odds", 2) as u32);
    let (map, lines) = (a[0].clone(), a[2].parse::<u32>().unwrap());
    let dir = std::env::temp_dir().join(format!("padpic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&a[1], dir.join(format!("{map}.json"))).unwrap();
    let book = |lines: u32, seat: usize| {
        let mut b = Playbook::from_json("own", &json!({
            "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
            "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
            "tree_pv_nodes": 400_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
            "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
            "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
            "tree_iters": lines, "tree_pv_wide": 0.0, "tree_pv_wander": 0.0, "tree_pv_wander_seed": seat + 1,
        }));
        b.name = "own".into();
        (b.track_heard_shot, b.tree_pv_unseen_frost, b.tree_pv_unseen_lanes, b.tree_pv_unseen_odds) = (true, true, true, odds);
        (b.tree_pv_fog_timers, b.track_shot_origin) = (true, true);
        b
    };
    let own = a[3] == "self";
    let list: Vec<String> = if own { (0..games).map(|g| format!("s{} {}", first + g, first + g)).collect() } else { std::fs::read_to_string(&a[3]).unwrap().lines().map(str::to_string).collect() };
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[4]).unwrap());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let Some(l) = list.get(next.fetch_add(1, Relaxed)) else { break };
        let w: Vec<&str> = l.split_whitespace().collect();
        // (`y`: the seat we look from)
        let y = if own { 0 } else { w[1].parse::<usize>().unwrap() };
        let r = if own { (Engine::shipped(&map), w[1].parse::<i64>().unwrap(), Vec::new()) } else {
            let Ok(r) = parse_replay(&std::fs::read_to_string(w[0]).unwrap()) else { continue };
            (r.engine.clone(), r.seed, r.ticks.iter().map(|t| t.turns).collect::<Vec<_>>())
        };
        let e = &r.0;
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        pv_forget();
        let id = if own { l.clone() } else { Path::new(w[0]).file_stem().unwrap().to_string_lossy().split('_').next().unwrap().to_string() };
        let mut s = e.new_match(r.1);
        let mut ts: Vec<Tracker> = (0..2).map(|x| { let mut t = Tracker::for_engine(e.clone(), x, r.1); (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true); t }).collect();
        let (mut prev, mut events) = ([None; 2], Vec::new());
        let (mut last, mut full) = ([(-1, [0i32; 2]); 2], vec![-1i32; e.map.pads.len()]);
        // (each pad: the tick it last filled, who took it since: 0 nobody, 1 or 2 the fighter, how far off both were then, and the last tick in sight)
        let (mut fill, mut lit) = (vec![(-99i32, 0u8, [0i32; 2]); e.map.pads.len()], 0);
        let mut text = String::new();
        let far = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
        for i in 0..if own { 2000 } else { r.2.len() } {
            if s.result.is_some() { break; }
            for (k, p) in s.pads[..full.len()].iter().enumerate() { if !p.available { full[k] = -1 } else if full[k] < 0 { full[k] = s.tick } }
            let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if sees { lit = s.tick; }
            let off = |k: usize| [0, 1].map(|x| far(s.fighters[x].pos, e.map.pads[k].pos));
            if i == 0 { for k in 0..fill.len() { if s.pads[k].available { fill[k] = (s.tick, 0, off(k)); } } }
            for v in &events {
                match v {
                    Event::PickupSpawn { pad, .. } => fill[*pad as usize - 1] = (s.tick, 0, off(*pad as usize - 1)),
                    Event::Pickup { fighter, pad, .. } => fill[*pad as usize - 1].1 = *fighter,
                    _ => {}
                }
            }
            let mut turns = if own { [RawTurn::IDLE; 2] } else { r.2[i] };
            for x in 0..2 {
                if !own && x != y { continue; }
                let view = View::from_state(e, &s, x);
                let told: Vec<Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
                ts[x].observe(&view, &told, prev[x]);
                if sees { last[x] = (s.tick, s.fighters[1 - x].pos); }
                let mut b = book(lines, x);
                if own && s.tick < 12 { b.tree_pv_wander = 1.0; b.tree_pv_wander_seed = 7 + x as u64 + 2 * r.1 as u64; }
                let d = decide(&ts[x], &view, &b);
                if own { turns[x] = d.turn; }
                if !sees {
                    let g = guess_states(r.1, x);
                    let all: f64 = g.iter().map(|v| v.1 as f64).sum();
                    if all <= 0.0 { continue; }
                    for (k, p) in e.map.pads.iter().enumerate() {
                        let (at, who, off) = fill[k];
                        if s.tick - at <= 14 && who != x as u8 + 1 {
                            let took = g.iter().filter(|v| !v.0.pads[k].available).map(|v| v.1 as f64).sum::<f64>() / all;
                            text += &format!("T {id} {x} {} | {} {} {} | {} | {took:.4} | {} {}\n", s.tick, if p.kind == PadKind::Power { "power" } else { "health" }, s.tick - at, (lit < at) as u8, (who != 0) as u8, off[1 - x], off[x]);
                        }
                        let since = if s.pads[k].available { s.tick - full[k] } else { s.tick - s.pads[k].respawn_tick };
                        if since < -6 { continue; }
                        let on = |m: i32| g.iter().filter(|v| far(v.0.fighters[1 - x].pos, p.pos) <= m).map(|v| v.1 as f64).sum::<f64>() / all;
                        let mean = g.iter().map(|v| v.1 as f64 * far(v.0.fighters[1 - x].pos, p.pos) as f64).sum::<f64>() / all;
                        text += &format!("{id} {x} {} | {k} {} {since} | {} {} {} | {:.4} {:.4} {:.4} {:.2} | {} | {}\n", s.tick, if p.kind == PadKind::Power { "power" } else { "health" }, if last[x].0 < 0 { -1 } else { s.tick - last[x].0 }, if last[x].0 < 0 { -1 } else { far(last[x].1, p.pos) },
                            far(s.fighters[x].pos, p.pos), on(0), on(1), on(2), mean, far(s.fighters[1 - x].pos, p.pos), g.len());
                    }
                }
            }
            for x in 0..2 { if own || x == y { sent_was(r.1, x, turns[x]); prev[x] = Some(turns[x]); } }
            e.step_events(&mut s, &turns, &mut events);
        }
        let _ = out.lock().unwrap().write_all(text.as_bytes());
    }); });
    let _ = std::fs::remove_dir_all(&dir);
}
