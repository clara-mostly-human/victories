//! hiddenworth: what playbooks play while the opponent is out of sight, weighed on the true position with the opponent's true turn.
//!
//!   hiddenworth A.json,B.json,... OUT.jsonl REPLAY.jsonl... [--every 7] [--judge 100000] [--ticks 6] [--ms 3000] [--against songbird] [--unseen 1]
//!
//! A ladder game is gone through with the bot's tracker on the seat whose opponent's name has `--against` in it: it sees what that
//! seat saw and is told of the turns that were sent. At every so many ticks out of sight each playbook decides. Where they differ,
//! each turn is weighed two ways: the position after it and the turn the opponent really sent, searched on by v11's search with
//! `--judge` lines (a value from -1 to 1 for us), and the hp it gives up on the true position over 3, 4, ... ticks by the exact solver
//! (that also where they agree with `--all 1`). `real`: the hp lead won with the turn the opponent sent, and with best play of both
//! over 1, 2, ... ticks after it: no network in it. `--seen N`: every Nth turn with the opponent in sight too.
//! `--refused HP`: only turns in sight, and of those only where the turn our bot really sent gives up HP or more over 4 and over 5
//! ticks; that turn is weighed beside the playbooks'. One line (`cost`) for every turn looked at: what both sent turns give up.
//! `--changed N`: at every Nth turn in sight the last playbook decides; where its solver changed the turn the others decide too, and for each a line for `guided --grade` is written: its turn as `was`, the last one's as `now`, and what the
//! long search makes of both after the turn the opponent really sent (`value`).
//! `--live 1`: each playbook has a tracker of its own with its own switches (`track_unseen`, `track_shot_origin`), and decides on every
//! tick out of sight and on the one before, as in a game, so that its guesses go from tick to tick; every `--every`th is weighed.
//! `--at LIST`: only the turns of LIST (the arena's lines with ARENA_CHANGED=1, its replays): each playbook decides there anew, and a line
//! for `guided --grade` is written with its turn as `was` and the one sent as `now`.
use marshal::policy::{decide, Playbook};
use marshal::session::turn_json;
use marshal::storeplay::solver::{lasting, Live};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};

const STEPS: [f64; 13] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 60.0];

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, or: &str| -> String {
        let Some(i) = args.iter().position(|a| a == name) else { return or.to_string() };
        args.remove(i);
        args.remove(i)
    };
    let num = |s: String| -> u32 { s.parse().expect("a number") };
    let (every, judge, ticks, ms) = (num(take("--every", "7")), num(take("--judge", "100000")), num(take("--ticks", "6")), num(take("--ms", "3000")));
    let seen = num(take("--seen", "0"));
    let all = num(take("--all", "0")) > 0;
    let refused = num(take("--refused", "0")) as f64;
    let (against, unseen) = (take("--against", "songbird"), num(take("--unseen", "1")) > 0);
    let changed = num(take("--changed", "0"));
    let own = num(take("--live", "0")) > 0;
    let at: Vec<Value> = Some(take("--at", "")).filter(|f| !f.is_empty()).map_or(Vec::new(), |f| {
        std::fs::read_to_string(f).expect("the list").lines().map(|l| serde_json::from_str(l).expect("a turn of the list")).collect()
    });
    let books: Vec<Playbook> = args[0]
        .split(',')
        .map(|f| Playbook::from_json(f, &serde_json::from_str(&std::fs::read_to_string(f).expect("a playbook")).expect("a playbook")))
        .collect();
    let (pb, ways) = (&books[0], books[0].flow_ways());
    marshal::gpuflow::wait(&pb.tree_pv_gpu_dir, ways);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&args[1]).expect("cannot write");
    let worth = |e: &Engine, s: &State, me: usize| -> f64 {
        let cfg = PvConfig { lead_at: pb.tree_pv_lead, max_nodes: pb.tree_pv_flow_nodes as usize, corner: pb.corner_for(me, &e.map.name), even_root: pb.wide_root(), ..Default::default() };
        let v = match s.result {
            Some(r) => r.winner.map_or(0.0, |w| if w == 1 { 1.0 } else { -1.0 }),
            None => loop {
                if let Some(mut seat) = marshal::gpuflow::seat(&pb.tree_pv_gpu_dir, ways, e, None) {
                    if let Ok(f) = seat.search(e, s, &cfg, None, judge, None) {
                        break f.value as f64;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            },
        };
        if me == 0 { v } else { -v }
    };
    let mut looked = 0u32;
    for path in &args[2..] {
        let text = std::fs::read_to_string(path).expect("a replay");
        let head: Value = serde_json::from_str(text.lines().next().expect("a header")).expect("a header");
        let name = path.rsplit('/').next().unwrap().trim_end_matches(".jsonl");
        let Some(them) = (0..2).find(|i| head["bots"][*i]["name"].as_str().is_some_and(|n| n.contains(&against))) else { continue };
        let x = 1 - them;
        let r = victris_engine::replay::parse_replay(&text).expect("a replay");
        // (the engine of the game: the solver's own has no end of the time)
        let e = &r.engine;
        let long = lasting(e);
        let mut s = e.new_match(r.seed);
        let mut t = Tracker::for_engine(e.clone(), x, r.seed as i64);
        t.unseen_deeds = unseen;
        // `--live`: a tracker for each playbook (its seed is what its guesses are kept under), and which ticks are out of sight
        let mut each: Vec<Tracker> = if own { (0..books.len()).map(|i| Tracker::for_engine(e.clone(), x, r.seed as i64 + ((i as i64 + 1) << 40))).collect() } else { Vec::new() };
        for (t, b) in each.iter_mut().zip(&books) {
            (t.unseen_deeds, t.shot_origin) = (b.track_unseen, b.track_shot_origin);
        }
        let mut dark: Vec<bool> = Vec::new();
        if own {
            let mut s = s;
            for q in &r.ticks {
                dark.push(View::from_state(e, &s, x).enemy.is_none());
                e.step(&mut s, &q.turns);
            }
        }
        let (mut prev, mut events, mut hidden, mut shown_n, mut last) = (None, Vec::new(), 0u32, 0u32, -1i32);
        for (n, q) in r.ticks.iter().enumerate() {
            if s.result.is_some() {
                break;
            }
            let view = View::from_state(e, &s, x);
            let told: Vec<Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
            t.observe(&view, &told, prev);
            let mut ready: Vec<_> = Vec::new();
            for (i, (t, b)) in each.iter_mut().zip(&books).enumerate() {
                t.observe(&view, &told, prev);
                if (dark[n] || dark.get(n + 1) == Some(&true)) && s.fighters.iter().all(|f| f.alive) {
                    marshal::policy::SOLVER_SAID.with(|l| l.take());
                    let d = decide(t, &view, b);
                    ready.push((d, marshal::policy::SOLVER_SAID.with(|l| l.take()), marshal::policy::guesses_now(r.seed as i64 + ((i as i64 + 1) << 40), x)));
                    marshal::policy::sent_was(r.seed as i64 + ((i as i64 + 1) << 40), x, q.turns[x]);
                }
            }
            let near = view.enemy.is_some();
            if near {
                last = s.tick;
            }
            let there = at.iter().find(|v| v["map"] == e.map.name && (v["game"] == r.seed || v["game"] == name) && v["x"] == x && v["now"]["tick"] == s.tick);
            if let Some(v) = there {
                for (i, b) in books.iter().enumerate() {
                    marshal::policy::SOLVER_SAID.with(|l| l.take());
                    let d = decide(&t, &view, b);
                    let said = marshal::policy::SOLVER_SAID.with(|l| l.take()).map(|s| json!({ "last": s.last.map(|l| json!([l.0, l.1, l.2, l.3])), "changed": s.changed, "answer": s.answer, "unasked": s.unasked }));
                    writeln!(out, "{}", json!({ "book": i, "solver": said, "lines": d.sims, "map": v["map"], "game": v["game"], "x": x, "sight": near, "ticks": v["ticks"], "was": turn_json(s.tick, &d.turn, e), "now": v["now"], "meant": v["was"], "state": v["state"] })).unwrap();
                }
            }
            if changed > 0 && near && s.fighters.iter().all(|f| f.alive) && s.fighters[x].state == FState::Idle {
                shown_n += 1;
                if shown_n % changed == 0 {
                    marshal::policy::SOLVER_SAID.with(|l| l.take());
                    let d = decide(&t, &view, books.last().unwrap());
                    let said = marshal::policy::SOLVER_SAID.with(|l| l.take());
                    looked += 1;
                    if let Some(meant) = said.as_ref().filter(|s| s.changed).and_then(|s| s.was) {
                        let after = |u: &RawTurn| {
                            let (mut next, mut pair) = (s, q.turns);
                            pair[x] = *u;
                            e.step(&mut next, &pair);
                            worth(e, &next, x)
                        };
                        let now = after(&d.turn);
                        for (i, b) in books[..books.len() - 1].iter().enumerate() {
                            let o = decide(&t, &view, b);
                            let was = if o.turn == d.turn { now } else { after(&o.turn) };
                            writeln!(out, "{}", json!({ "book": i, "lines": o.sims, "map": e.map.name, "game": name, "x": x, "sight": near, "ticks": said.as_ref().map_or(0, |s| s.last.map_or(0, |l| l.0)), "was": turn_json(s.tick, &o.turn, e), "now": turn_json(s.tick, &d.turn, e), "meant": turn_json(s.tick, &meant, e), "answer": said.as_ref().map(|s| s.answer), "unasked": said.as_ref().map(|s| s.unasked), "value": [was, now], "state": marshal::situation::to_json(e, &s) })).unwrap();
                        }
                    }
                }
            }
            if changed == 0 && at.is_empty() && !(near && seen == 0) && s.fighters.iter().all(|f| f.alive) && s.fighters[x].state == FState::Idle {
                let n = if near { shown_n += 1; shown_n % seen } else { hidden += 1; hidden % every };
                let mut wanted = n == 0 && (near || refused == 0.0);
                if wanted && refused > 0.0 {
                    let gives = |z: usize| -> Option<[f64; 2]> {
                        let mut live = Live::new(long, &s, z, ms as f64 / 1e3, None, false);
                        let mut out = [0.0; 2];
                        for d in 1..=5 {
                            let v = live.worth(d)?;
                            if d > 3 {
                                out[d as usize - 4] = live.at_least(d, v, &[q.turns[z]], &STEPS, false)?[0];
                            }
                        }
                        Some(out)
                    };
                    let both = [gives(x), gives(1 - x)];
                    let ours = both[0];
                    writeln!(out, "{}", json!({ "cost": both, "game": name, "bot": head["bots"][x]["name"], "tick": s.tick })).unwrap();
                    wanted = ours.is_some_and(|c| c[0] >= refused && c[1] >= refused);
                }
                if wanted {
                    let mut told: Vec<Value> = Vec::new();
                    let there = s.fighters[1 - x].pos;
                    // how much weight a playbook's guesses put on the true tile, and within two of it
                    let sure: Vec<Value> = ready.iter().map(|r| {
                        let all = r.2.iter().map(|g| g.1).sum::<f32>().max(1e-6);
                        let within = |d: i32| r.2.iter().filter(|g| (g.0[0] - there[0]).abs().max((g.0[1] - there[1]).abs()) <= d).map(|g| g.1).sum::<f32>() / all;
                        json!([within(0), within(2), r.2.len()])
                    }).collect();
                    let said: Vec<_> = books
                        .iter()
                        .enumerate()
                        .map(|(i, b)| {
                            if let Some((d, s, _)) = ready.get(i) {
                                told.push(s.as_ref().map_or(Value::Null, |s| json!([s.last.map_or(0, |l| l.0), s.changed, s.answer, s.unasked])));
                                return marshal::policy::Decision { turn: d.turn, sims: d.sims, score: d.score, note: d.note };
                            }
                            marshal::policy::SOLVER_SAID.with(|l| l.take());
                            let d = decide(&t, &view, b);
                            told.push(marshal::policy::SOLVER_SAID.with(|l| l.take()).map_or(Value::Null, |s| json!([s.last.map_or(0, |l| l.0), s.changed, s.answer, s.unasked])));
                            d
                        })
                        .collect();
                    let mut turns: Vec<RawTurn> = Vec::new();
                    said.iter().for_each(|d| if !turns.contains(&d.turn) { turns.push(d.turn) });
                    if refused > 0.0 && !turns.contains(&q.turns[x]) {
                        turns.push(q.turns[x]);
                    }
                    let (mut worths, mut costs, mut real): (Vec<f64>, Vec<Vec<f64>>, Vec<Vec<f64>>) = Default::default();
                    if turns.len() > 1 {
                        for u in &turns {
                            let (mut next, mut pair) = (s, q.turns);
                            pair[x] = *u;
                            e.step(&mut next, &pair);
                            worths.push(worth(e, &next, x));
                            // the hp lead won by the turn sent back, and by best play of both over the ticks after it
                            let lead = |s: &State| (s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)) as f64;
                            let now = lead(&next) - lead(&s);
                            let mut l = vec![now];
                            if next.result.is_none() && next.fighters.iter().all(|f| f.alive) {
                                let mut live = Live::new(long, &next, x, ms as f64 / 1e3, None, false);
                                for d in 1..ticks {
                                    let Some(v) = live.worth(d) else { break };
                                    l.push(now + v);
                                }
                            }
                            real.push(l);
                        }
                    }
                    if turns.len() > 1 || all {
                        let mut live = Live::new(long, &s, x, ms as f64 / 1e3, None, false);
                        for d in 3..=ticks {
                            let Some(v) = live.worth(d) else { break };
                            let Some(c) = live.at_least(d, v, &turns, &STEPS, false) else { break };
                            costs.push(c);
                        }
                    }
                    let shown = |u: &RawTurn| { let mut v = turn_json(s.tick, u, e); v.as_object_mut().map(|o| o.remove("tick")); v };
                    let rows: Vec<Value> = said
                        .iter()
                        .zip(told)
                        .map(|(d, told)| {
                            let i = turns.iter().position(|u| *u == d.turn).unwrap();
                            json!({ "turn": shown(&d.turn), "note": d.note, "solver": told, "lines": d.sims, "worth": worths.get(i), "real": real.get(i), "gives": costs.iter().map(|c| c[i]).collect::<Vec<_>>() })
                        })
                        .collect();
                    let i = turns.iter().position(|u| *u == q.turns[x]);
                    let was = i.map(|i| json!({ "worth": worths.get(i), "real": real.get(i), "gives": costs.iter().map(|c| c[i]).collect::<Vec<_>>() }));
                    let v = json!({ "was": was, "bot": head["bots"][x]["name"], "game": name, "map": e.map.name, "tick": s.tick, "seat": x, "since": if near { 0 } else { s.tick - last }, "hp": [s.fighters[x].hp, s.fighters[1 - x].hp], "at": [s.fighters[x].pos, s.fighters[1 - x].pos], "sent": shown(&q.turns[x]), "sure": sure, "books": rows });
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
        if changed > 0 {
            eprintln!("LOOKED {looked} {name}");
        }
    }
}
