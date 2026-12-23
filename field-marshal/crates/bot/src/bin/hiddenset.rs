//! hiddenset: ladder games' turns with the opponent out of sight, and what the solver beside the search does on them by its settings.
//!
//!   hiddenset record PLAYBOOK.json OUT.jsonl REPLAY.jsonl... [--against songbird] [--times 1]
//!   hiddenset weigh PLAYBOOK.json IN.jsonl OUT.jsonl TILES:HP:STEP:CORES:ALONE,... [--part I/N] [--ticks 6]
//!   hiddenset table IN.jsonl OUT.jsonl [--part I/N] [--ticks 5]
//!
//! `record`: the bot goes through each game as `hiddenworth --live 1` does; every turn out of sight becomes a line with the true position, the
//! positions the board might have been in, and what the searches of them came to and when they began. `--times N`: with N times the move's time,
//! for the lines of a faster Mac; `weigh` counts all times in N'ths, so that the solver has a move's time as ever.
//! (ALONE 14: `store_guide_alone` 4 with `store_guide_alone_on`)
//! `weigh`: for each such turn and each set of settings (`store_guide_tiles`, `store_guide_hp`, `store_guide_fine`, `store_guide`,
//! `store_guide_alone`) the solver goes round the likely positions in the
//! move's time as in a game, shown each search's turns at the time that search began. What it left is played; where that is
//! not what the searches meant, both turns are solved exactly at the true position. The searches are the same for all settings.
/// The steps of `table`'s costs in hp.
const FINE: [f64; 15] = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0];

use marshal::policy::{decide, left_by, solver_as, Hidden, Playbook, LAST_HIDDEN};
use marshal::session::turn_json;
use marshal::storeplay::solver::Live;
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, Instant};
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};

fn book(f: &str) -> Playbook {
    Playbook::from_json(f, &serde_json::from_str(&std::fs::read_to_string(f).expect("a playbook")).expect("a playbook"))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, or: &str| -> String {
        let Some(i) = args.iter().position(|a| a == name) else { return or.to_string() };
        args.remove(i);
        args.remove(i)
    };
    let against = take("--against", "songbird");
    let ticks: u32 = take("--ticks", "6").parse().expect("--ticks");
    let times: u64 = take("--times", "1").parse().expect("--times");
    let part = take("--part", "0/1");
    let (part, parts) = part.split_once('/').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).expect("--part I/N");
    match args[0].as_str() {
        "record" => record(&book(&args[1]), &args[2], &args[3..], &against, times),
        "weigh" => weigh(&book(&args[1]), &args[2], &args[3], &args[4], (part, parts), ticks),
        "table" => table(&args[1], &args[2], (part, parts), ticks.min(5)),
        _ => panic!("record, weigh or table"),
    }
}

fn record(pb: &Playbook, out: &str, games: &[String], against: &str, times: u64) {
    marshal::gpuflow::wait(&pb.tree_pv_gpu_dir, pb.flow_ways());
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(out).expect("cannot write");
    for path in games {
        let text = std::fs::read_to_string(path).expect("a replay");
        let head: Value = serde_json::from_str(text.lines().next().expect("a header")).expect("a header");
        let name = path.rsplit('/').next().unwrap().trim_end_matches(".jsonl");
        let Some(them) = (0..2).find(|i| head["bots"][*i]["name"].as_str().is_some_and(|n| n.contains(against))) else { continue };
        let x = 1 - them;
        let r = victris_engine::replay::parse_replay(&text).expect("a replay");
        let e = &r.engine;
        // (with the map's own settings, as in a match)
        let pb = pb.on_map(&e.map.name);
        let pb = &Playbook { tree_ms: pb.tree_ms * times, ..pb };
        let mut s = e.new_match(r.seed);
        let seed = r.seed as i64 + (1 << 40);
        let mut slow = e.clone();
        slow.rules.limits.tick_ms *= times as i32;
        slow.rules.limits.match_budget_ms *= times as i32;
        let mut t = Tracker::for_engine(slow, x, seed);
        (t.unseen_deeds, t.shot_origin, t.healing) = (pb.track_unseen, pb.track_shot_origin, pb.track_healing);
        let mut dark: Vec<bool> = Vec::new();
        {
            let mut s = s;
            for q in &r.ticks {
                dark.push(View::from_state(e, &s, x).enemy.is_none());
                e.step(&mut s, &q.turns);
            }
        }
        let (mut prev, mut events, mut last) = (None, Vec::new(), -1i32);
        for (n, q) in r.ticks.iter().enumerate() {
            if s.result.is_some() {
                break;
            }
            let view = View::from_state(e, &s, x);
            let told: Vec<Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
            t.observe(&view, &told, prev);
            if view.enemy.is_some() {
                last = s.tick;
            }
            if (dark[n] || dark.get(n + 1) == Some(&true)) && s.fighters.iter().all(|f| f.alive) {
                LAST_HIDDEN.with(|l| *l.borrow_mut() = Some(Hidden { places: Vec::new(), until: 0, searched: Vec::new() }));
                let d = decide(&t, &view, pb);
                let h = LAST_HIDDEN.with(|l| l.borrow_mut().take()).filter(|h| !h.searched.is_empty());
                marshal::policy::sent_was(seed, x, q.turns[x]);
                if let (Some(h), true, true) = (h, dark[n], s.fighters[x].state == FState::Idle) {
                    let list = |l: &[(RawTurn, u32, f32)]| l.iter().map(|a| json!([turn_json(s.tick, &a.0, e), a.1, a.2])).collect::<Vec<_>>();
                    let v = json!({
                        "game": name, "map": e.map.name, "tick": s.tick, "x": x, "since": s.tick - last, "lines": d.sims, "until": h.until / times, "state": marshal::situation::to_json(e, &s),
                        "theirs": turn_json(s.tick, &q.turns[1 - x], e),
                        "places": h.places.iter().map(|p| json!([marshal::situation::to_json(e, &p.0), p.1])).collect::<Vec<_>>(),
                        "searched": h.searched.iter().map(|q| json!([q.0 / times, [list(&q.1[0]), list(&q.1[1])]])).collect::<Vec<_>>(),
                    });
                    writeln!(out, "{v}").unwrap();
                }
            }
            prev = Some(q.turns[x]);
            e.step_events(&mut s, &q.turns, &mut events);
            if q.hash.as_ref().is_some_and(|h| e.state_hash(&s) != *h) {
                eprintln!("{name} at tick {}: not this engine's game any more", s.tick);
                break;
            }
        }
    }
}

fn weigh(pb: &Playbook, from: &str, out: &str, ways: &str, (part, parts): (usize, usize), ticks: u32) {
    let ways: Vec<Vec<f64>> = ways.split(',').map(|w| w.split(':').map(|v| v.parse().expect("TILES:HP:STEP:CORES:ALONE")).collect()).collect();
    let mut out = std::fs::File::create(out).expect("cannot write");
    let mut engines: HashMap<String, Engine> = HashMap::new();
    for l in std::fs::read_to_string(from).expect("the turns").lines().enumerate().filter(|(n, _)| n % parts == part).map(|l| l.1) {
        let v: Value = serde_json::from_str(l).expect("a turn");
        let map = v["map"].as_str().expect("a map");
        let e = &*engines.entry(map.to_string()).or_insert_with(|| Engine::shipped(map));
        let state = |v: &Value| marshal::situation::from_json(e, v).expect("a situation of its map");
        let (s, me) = (state(&v["state"]), v["x"].as_u64().expect("a seat") as usize);
        let places: Vec<(State, f32)> = v["places"].as_array().unwrap().iter().map(|p| (state(&p[0]), p[1].as_f64().unwrap() as f32)).collect();
        let list = |v: &Value| -> Vec<(RawTurn, u32, f32)> {
            v.as_array().unwrap().iter().map(|a| (RawTurn::from_json(Some(&a[0]), &e.rules), a[1].as_u64().unwrap() as u32, a[2].as_f64().unwrap() as f32)).collect()
        };
        let searched: Vec<(u64, [Vec<(RawTurn, u32, f32)>; 2])> = v["searched"].as_array().unwrap().iter().map(|q| (q[0].as_u64().unwrap(), [list(&q[1][0]), list(&q[1][1])])).collect();
        let there = s.fighters[1 - me].pos;
        let all: f32 = places.iter().take(searched.len()).map(|p| p.1).sum::<f32>().max(1e-9);
        let stood = || searched.iter().zip(&places).map(|(q, p)| (p.1 / all, q.1[me].clone(), None)).collect::<Vec<(f32, Vec<(RawTurn, u32, f32)>, Option<Vec<bool>>)>>();
        let most = |l: Vec<(RawTurn, f32, f32)>| l.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0);
        let Some(was) = left_by(&[], me, &mut stood()).and_then(most) else { continue };
        let deadline = Duration::from_millis(v["until"].as_u64().unwrap());
        let mut said: Vec<(RawTurn, Value)> = Vec::new();
        for way in &ways {
            let [tiles, hp, step, cores, alone] = way[..] else { panic!("TILES:HP:STEP:CORES:ALONE") };
            let pb = Playbook { store_guide_tiles: tiles as u32, store_guide_hp: hp, store_guide_fine: step, store_guide: cores as u32, store_guide_alone: alone as u32 % 10, store_guide_alone_on: alone >= 10.0, ..pb.clone() };
            let n = places.len().min(tiles as usize);
            let started = Instant::now();
            let beside = marshal::guide::start_round(e, &places[..n], me, solver_as(&pb, started, started + deadline));
            for (q, b) in searched.iter().zip(&beside) {
                std::thread::sleep(Duration::from_millis(q.0).saturating_sub(started.elapsed()));
                b.guide.show([0, 1].map(|f| q.1[f].iter().map(|a| a.0).collect()));
            }
            std::thread::sleep(deadline.saturating_sub(started.elapsed()));
            let mut stood = stood();
            let now = left_by(&beside, me, &mut stood).and_then(most).unwrap_or(was);
            let told: Vec<_> = beside.iter().map(|b| b.said().root).collect();
            let near = places[..n].iter().filter(|p| p.0.fighters[1 - me].pos == there).map(|p| p.1).sum::<f32>() / places[..n].iter().map(|p| p.1).sum::<f32>().max(1e-9);
            said.push((now, json!({
                "tiles": tiles, "hp": hp, "step": step, "cores": cores, "alone": alone, "looked": n, "true": near, "depth": told.iter().flatten().map(|r| r.ticks).max().unwrap_or(0),
                "first": told.iter().flatten().map(|r| r.at).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.min(b)))),
                "refused": stood.iter().any(|g| g.2.as_ref().is_some_and(|l| l.contains(&false))), "changed": now != was, "now": turn_json(s.tick, &now, e),
            })));
            // (the solver's thread ends by itself)
            std::thread::sleep(Duration::from_millis(8));
        }
        // what the turns give up at the true position, `was` first
        let mut turns = vec![was];
        said.iter().for_each(|d| if !turns.contains(&d.0) { turns.push(d.0) });
        let mut gives: Vec<Vec<f64>> = Vec::new();
        let mut live = Live::new(e, &s, me, 20.0, None, false);
        // (where all settings play the same, five ticks do)
        for d in 1..=if turns.len() > 1 { ticks } else { ticks.min(5) } {
            let Some(w) = live.worth(d) else { break };
            let Some(l) = turns.iter().map(|t| live.gives_up(d, *t, w)).collect::<Option<Vec<f64>>>() else { break };
            gives.push(l);
        }
        let of = |t: &RawTurn| gives.iter().map(|g| g[turns.iter().position(|u| u == t).unwrap()]).collect::<Vec<_>>();
        let rows: Vec<Value> = said.into_iter().map(|(t, mut v)| { v["gives"] = json!(of(&t)); v }).collect();
        let v = json!({ "game": v["game"], "map": map, "tick": s.tick, "x": me, "since": v["since"], "hp": [s.fighters[me].hp, s.fighters[1 - me].hp], "was": turn_json(s.tick, &was, e), "gives": of(&was),
            "places": places.len(), "among": places.iter().position(|p| p.0.fighters[1 - me].pos == there), "ways": rows });
        writeln!(out, "{v}").and_then(|_| out.flush()).expect("cannot write");
    }
}

/// What the solver could find with no limit of time: what each turn the searches looked at gives up on each likely position and on the true one, over
/// 3, 4, ... ticks. Where the searches' turn costs next to nothing on the likely ones only its own costs are there.
fn table(from: &str, out: &str, (part, parts): (usize, usize), ticks: u32) {
    let mut out = std::fs::File::create(out).expect("cannot write");
    let mut engines: HashMap<String, Engine> = HashMap::new();
    for l in std::fs::read_to_string(from).expect("the turns").lines().enumerate().filter(|(n, _)| n % parts == part).map(|l| l.1) {
        let v: Value = serde_json::from_str(l).expect("a turn");
        let map = v["map"].as_str().expect("a map");
        let e = &*engines.entry(map.to_string()).or_insert_with(|| Engine::shipped(map));
        let state = |v: &Value| marshal::situation::from_json(e, v).expect("a situation of its map");
        let (s, me) = (state(&v["state"]), v["x"].as_u64().expect("a seat") as usize);
        let there = s.fighters[1 - me].pos;
        let places: Vec<(State, f32)> = v["places"].as_array().unwrap().iter().map(|p| (state(&p[0]), p[1].as_f64().unwrap() as f32)).collect();
        let whole: f32 = places.iter().map(|p| p.1).sum::<f32>().max(1e-9);
        let near: Vec<&(State, f32)> = places.iter().take(10).filter(|p| p.1 > 0.004 * whole).collect();
        let k = v["searched"].as_array().unwrap().len();
        let all: f32 = places.iter().take(k).map(|p| p.1).sum::<f32>().max(1e-9);
        // our turns with their part of the lines, most first
        let mut turns: Vec<(RawTurn, f32)> = Vec::new();
        for (q, p) in v["searched"].as_array().unwrap().iter().zip(&places) {
            let l = q[1][me].as_array().unwrap();
            let lines = l.iter().map(|a| a[1].as_f64().unwrap()).sum::<f64>().max(1.0);
            for a in l {
                let (t, w) = (RawTurn::from_json(Some(&a[0]), &e.rules), p.1 / all * (a[1].as_f64().unwrap() / lines) as f32);
                match turns.iter_mut().find(|b| b.0 == t) {
                    Some(b) => b.1 += w,
                    None => turns.push((t, w)),
                }
            }
        }
        turns.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut at: Vec<Live> = near.iter().map(|p| &p.0).chain([&s]).map(|s| Live::new(e, s, me, 30.0, None, false)).collect();
        // (by place, turn and number of ticks from three on)
        let mut costs = |list: &[RawTurn]| -> Option<Vec<Vec<Vec<f64>>>> {
            at.iter_mut().map(|live| {
                live.go_on(30.0);
                let mut found = vec![Vec::new(); list.len()];
                for d in 1..=ticks {
                    let w = live.worth(d)?;
                    if d >= 3 {
                        live.at_least(d, w, list, &FINE, false)?.iter().zip(&mut found).for_each(|(c, l)| l.push(*c));
                    }
                }
                Some(found)
            }).collect()
        };
        let list: Vec<RawTurn> = turns.iter().map(|t| t.0).collect();
        let Some(mut c) = costs(&list[..1]) else { continue };
        let sum: f32 = near.iter().map(|p| p.1).sum::<f32>().max(1e-9);
        let meant: f64 = c.iter().zip(&near).map(|(c, p)| c[0].iter().rev().take(2).copied().fold(0.0, f64::max) * (p.1 / sum) as f64).sum();
        if meant >= 0.5 && list.len() > 1 {
            let Some(l) = costs(&list) else { continue };
            c = l;
        }
        let v = json!({ "game": v["game"], "map": map, "tick": s.tick, "x": me, "since": v["since"], "lines": v["lines"], "searched": k, "weights": near.iter().map(|p| p.1).collect::<Vec<_>>(),
            "among": places.iter().position(|p| p.0.fighters[1 - me].pos == there), "meant": meant, "turns": turns.iter().take(c[0].len()).map(|t| json!([turn_json(s.tick, &t.0, e), t.1])).collect::<Vec<_>>(),
            "costs": &c[..near.len()], "true": c[near.len()] });
        writeln!(out, "{v}").and_then(|_| out.flush()).expect("cannot write");
    }
}
