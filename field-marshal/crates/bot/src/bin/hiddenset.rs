//! hiddenset: ladder games' turns with the opponent out of sight, and what the solver beside the search does on them by its settings.
//!
//!   hiddenset record PLAYBOOK.json OUT.jsonl REPLAY.jsonl... [--against songbird]
//!   hiddenset weigh PLAYBOOK.json IN.jsonl OUT.jsonl TILES:HP,... [--part I/N] [--ticks 6]
//!
//! `record`: the bot goes through each game as `hiddenworth --live 1` does; every turn out of sight becomes a line with the true position, the
//! positions the board might have been in, and what the searches of them came to and when they began.
//! `weigh`: for each such turn and each pair of settings (`store_guide_tiles`, `store_guide_hp`) the solver goes round the likely positions in the
//! move's time as in a game, shown each search's turns at the time that search began. What it left is played; where that is
//! not what the searches meant, both turns are solved exactly at the true position. The searches are the same for all settings.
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
    let part = take("--part", "0/1");
    let (part, parts) = part.split_once('/').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).expect("--part I/N");
    match args[0].as_str() {
        "record" => record(&book(&args[1]), &args[2], &args[3..], &against),
        "weigh" => weigh(&book(&args[1]), &args[2], &args[3], &args[4], (part, parts), ticks),
        _ => panic!("record or weigh"),
    }
}

fn record(pb: &Playbook, out: &str, games: &[String], against: &str) {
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
        let mut s = e.new_match(r.seed);
        let seed = r.seed as i64 + (1 << 40);
        let mut t = Tracker::for_engine(e.clone(), x, seed);
        (t.unseen_deeds, t.shot_origin) = (pb.track_unseen, pb.track_shot_origin);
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
                        "game": name, "map": e.map.name, "tick": s.tick, "x": x, "since": s.tick - last, "lines": d.sims, "until": h.until, "state": marshal::situation::to_json(e, &s),
                        "theirs": turn_json(s.tick, &q.turns[1 - x], e),
                        "places": h.places.iter().map(|p| json!([marshal::situation::to_json(e, &p.0), p.1])).collect::<Vec<_>>(),
                        "searched": h.searched.iter().map(|q| json!([q.0, [list(&q.1[0]), list(&q.1[1])]])).collect::<Vec<_>>(),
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
    let ways: Vec<(u32, f64)> = ways.split(',').map(|w| w.split_once(':').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).expect("TILES:HP")).collect();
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
        for (tiles, hp) in &ways {
            let pb = Playbook { store_guide_tiles: *tiles, store_guide_hp: *hp, ..pb.clone() };
            let n = places.len().min(*tiles as usize);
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
                "tiles": tiles, "hp": hp, "looked": n, "true": near, "depth": told.iter().flatten().map(|r| r.ticks).max().unwrap_or(0),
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
