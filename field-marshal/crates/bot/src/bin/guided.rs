//! guided: the search held to the moves the exact solver leaves, on listed positions.
//!
//!   guided PLAYBOOK.json LIST.jsonl OUT.jsonl [--ways 0,1,2] [--part I/N]
//!   guided PLAYBOOK.json LIST.jsonl OUT.jsonl --judge 1
//!   guided PLAYBOOK.json LIST.jsonl OUT.jsonl --hidden MS
//!
//! The first plays every position once for each of --ways: with so many of the playbook's
//! `tree_pv_threads` given to the solver (0: the search alone), in the same time on the clock; 11 and
//! 12: one and two threads, and the solved ticks after the root's played as solved; 22, 32: with up to
//! two or three turns each where they are equally good; 100 more: the root up to 7 ticks when time allows;
//! 1000 more: bursts that land after the solved ticks are allowed for; 2000: and past four ticks only turns with lines are asked about;
//! 3000: and what a turn gives up is taken off its results, only those above 8 hp are ruled out; 4000: as 1000, ruled out above 8 hp;
//! 5000: as 3000, but only told of: nothing below 20 hp is ruled out, and nothing is taken off.
//! 6000: as 2000 with `store_guide_twice`, ruled out above 8 hp; 7000: as 3000 with it, at --price a hp (0.003).
//! `acts`: our turns with a hundredth of the lines and more, with their lines and their mean result.
//! OUT, one line a position: for each way the turn, the lines and their average length, how the
//! root's lists were cut down and what was looked up and solved inside the tree.
//! --between MS (0: none): the list has the position a tick later as `next`. Once the search has decided the first, our turn
//! of the game is taken as sent and the solver goes on for MS (`guide::between`, on `--on` threads); then `next` is
//! played, which is what OUT tells of. Every way needs a run of its own: solvers share what they found.
//! --judge 1: only the solver's part: for 3, 4 and 5 ticks how many of the search's own turns
//! stand for each side, and what it takes.
//! --grade TICKS: the list has a turn that `was` meant and the one sent `now` (arena, ARENA_CHANGED=1): what each gives up at the
//! true position over 1 to TICKS ticks, and what it leaves at their end (`endworth`); or so for each of a list `turns`.
//! --hidden MS: the opponent is out of sight and stands on one of the tiles in `our_guesses` ([[tile, weight], ..]; or in `at`, with
//! the whole positions in `guesses`, the lines ARENA_CHANGED=3 prints): what
//! `guide::refuse` says of our ways to move after MS on `--on` threads, `--margin` hp allowed.

use marshal::policy::{decide, Playbook, LAST_GUIDED};
use marshal::session::turn_json;
use marshal::storeplay::solver;
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::time::Instant;
use victris_engine::pvsearch::{same_position, PvConfig, Search};
use victris_engine::observe::View;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let judge = take("--judge").is_some();
    let between: Option<u64> = take("--between").map(|v| v.parse().expect("--between"));
    let price: f64 = take("--price").map_or(0.003, |v| v.parse().expect("--price"));
    let hidden: Option<u64> = take("--hidden").map(|v| v.parse().expect("--hidden"));
    let on: usize = take("--on").map_or(1, |v| v.parse().expect("--on"));
    let margin: f64 = take("--margin").map_or(2.0, |v| v.parse().expect("--margin"));
    let grade: Option<u32> = take("--grade").map(|v| v.parse().expect("--grade"));
    let ways: Vec<u32> = take("--ways").unwrap_or("0,1,2".into()).split(',').map(|v| v.parse().expect("--ways")).collect();
    let (part, parts): (usize, usize) = take("--part").map_or((0, 1), |v| v.split_once('/').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).expect("--part I/N"));
    let [book, list, out] = &args[..] else { panic!("guided PLAYBOOK.json LIST.jsonl OUT.jsonl") };
    let v: Value = serde_json::from_str(&std::fs::read_to_string(book).expect("the playbook")).expect("the playbook");
    let pb = Playbook::from_json("guided", &v);
    let mut file = std::fs::File::create(out).expect("cannot write");
    let mut engines: HashMap<String, Engine> = HashMap::new();
    for (n, l) in std::fs::read_to_string(list).expect("the list").lines().enumerate().filter(|(n, _)| n % parts == part) {
        let v: Value = serde_json::from_str(l).expect("a position");
        let map = v["map"].as_str().expect("a map");
        let e = engines.entry(map.to_string()).or_insert_with(|| {
            // (a playbook may give a turn more time than a tick has)
            let mut e = Engine::shipped(map);
            let l = &mut e.rules.limits;
            (l.tick_ms, l.match_budget_ms) = (l.tick_ms.max(pb.tree_ms as _), l.match_budget_ms.max(pb.tree_ms as i32 * 1000));
            l.tick_ms += 400;
            marshal::guide::warm(&e);
            e
        });
        let mut s = marshal::situation::from_json(e, &v["state"]).expect("a situation of its map");
        let x = v["x"].as_u64().expect("a seat") as usize;
        let net = marshal::policy::pv_net(&format!("{}/{map}.json", pb.tree_pv_dir)).expect("the network");
        if let Some(most) = grade {
            let mut live = solver::Live::new(e, &s, x, 40.0, None, false);
            let named: Vec<&Value> = v["turns"].as_array().map_or(vec![&v["was"], &v["now"]], |l| l.iter().collect());
            let turns: Vec<RawTurn> = named.iter().map(|t| RawTurn::from_json(Some(t), &e.rules)).collect();
            let mut up = Vec::new();
            for d in 1..=most {
                let Some(w) = live.worth(d) else { break };
                let gives: Vec<Option<f64>> = turns.iter().map(|t| live.gives_up(d, *t, w)).collect();
                if gives.iter().any(|g| g.is_none()) {
                    break;
                }
                let ends = live.ends(d, 0, &turns);
                up.push(json!({ "ticks": d, "gives_up": gives, "ends": ends }));
            }
            writeln!(file, "{}", json!({ "map": map, "tick": s.tick, "hp": s.fighters.each_ref().map(|f| f.hp), "seen": e.map.has_line_of_sight(s.fighters[0].pos, s.fighters[1].pos), "was": v["was"], "now": v["now"], "by": up })).and_then(|_| file.flush()).expect("cannot write");
            continue;
        }
        if let Some(ms) = hidden {
            let Some(l) = v["our_guesses"].as_array().or(v["at"].as_array()).filter(|l| !l.is_empty()) else { continue };
            // (`guesses`: each as a whole position, as ARENA_CHANGED=3 has them; the solver stays with a `game` then)
            let whole: Option<Vec<State>> = v["guesses"].as_array().map(|g| g.iter().map(|g| marshal::situation::from_json(e, g).expect("a guess of its map")).collect());
            let n = v["game"].as_i64().map_or(n, |g| g as usize);
            let at: Vec<State> = whole.unwrap_or_else(|| l.iter().map(|g| {
                let mut s = s;
                s.fighters[1 - x].pos = [0, 1].map(|k| g[0][k].as_i64().expect("a tile") as i32);
                s
            }).collect());
            let asked = marshal::guide::Asked { ticks: pb.store_guide_ticks, margin, ahead: pb.store_guide_ahead, ends: pb.store_guide_end, sum: pb.store_guide_hidden_sum, saver: None, end: Instant::now() + std::time::Duration::from_millis(ms), after: Default::default() };
            let r = marshal::guide::refuse(e, n as i64, at, l.iter().map(|g| g[1].as_f64().unwrap_or(1.0) as f32).collect(), x, asked);
            std::thread::sleep(std::time::Duration::from_millis(ms + 20));
            let words: Vec<_> = r.words().iter().map(|w| json!([w.ticks, w.open, w.at, w.cost])).collect();
            let ways: Vec<_> = r.ways().iter().map(|t| turn_json(s.tick, t, e)).collect();
            writeln!(file, "{}", json!({ "game": v["game"], "tick": s.tick, "at": l, "ways": ways, "words": words })).expect("cannot write");
            continue;
        }
        if judge {
            let mut search = Search::new(e, net, PvConfig { lead_at: 256, corner: pb.corner_for(x, map), even_root: pb.wide_root(), ..Default::default() });
            search.iterate(&s, 2000);
            let r = search.root();
            let l = [x, 1 - x].map(|f| r[f].iter().map(|a| a.0).collect::<Vec<_>>());
            let mut live = solver::Live::new(e, &s, x, 60.0, None, false);
            let mut rows = Vec::new();
            let mut before = None;
            for d in 1..=5 {
                let from = Instant::now();
                let Some(w) = live.worth(d) else { break };
                let solved = from.elapsed().as_secs_f64();
                if d < 3 {
                    continue;
                }
                let from = Instant::now();
                let Some(j) = live.judge(d, w, [&l[0], &l[1]], margin, [&[]; 2], false, before.as_ref()) else { break };
                let of = |z: usize| json!([l[z].len(), j[z].open.iter().filter(|o| **o).count(), j[z].more.len(), j[z].sure, j[z].answers.len()]);
                rows.push(json!({ "ticks": d, "worth": w, "solve": solved, "judge": from.elapsed().as_secs_f64(), "ours": of(0), "theirs": of(1), "parts": j[0].secs }));
                before = Some(j);
            }
            writeln!(file, "{}", json!({ "key": v["key"], "g": v["g"], "x": x, "rows": rows })).expect("cannot write");
        }
        else {
            let mut view = View::from_state(e, &s, x);
            if view.enemy.is_none() {
                continue;
            }
            let mut row = json!({ "map": map, "key": v["key"], "g": v["g"], "x": x });
            for w in &ways {
                // (a match of its own each time, so that nothing is carried over)
                let mut t = Tracker::for_engine(e.clone(), x, (n * 100 + *w as usize) as i64 + 1);
                t.belief = Some(s);
                LAST_GUIDED.with(|l| *l.borrow_mut() = None);
                let pb = Playbook { store_guide: *w % 10, store_guide_line: *w / 10 % 10, store_guide_further: *w / 100 % 10 * 7, store_guide_ahead: *w >= 1000, store_guide_busy: matches!(*w / 1000, 2 | 3 | 5..), store_guide_twice: *w >= 6000, store_guide_price: [0.0, 0.0, 0.0, 0.012, 0.0, 1e-6, 0.0, price][*w as usize / 1000], store_guide_hp: [pb.store_guide_hp, pb.store_guide_hp, pb.store_guide_hp, 8.0, 8.0, 20.0, 8.0, 8.0][*w as usize / 1000], store_guide_lines: if *w / 10 % 10 > 0 { 4 } else { pb.store_guide_lines }, ..pb.clone() };
                let mut d = decide(&t, &view, &pb);
                if let Some(ms) = between {
                    let n = marshal::situation::from_json(e, &v["next"]).expect("the position after it");
                    let acts = marshal::policy::LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| r.acts.clone())).expect("a search");
                    let to = same_position(&n);
                    let sent = acts[x].iter().find_map(|a| {
                        acts[1 - x].iter().find_map(|b| {
                            let mut q = s;
                            e.step(&mut q, &if x == 0 { [a.0, b.0] } else { [b.0, a.0] });
                            (same_position(&q) == to).then_some((a.0, b.0))
                        })
                    });
                    let Some((ours, theirs)) = sent else { continue };
                    let replies: Vec<_> = acts[1 - x].iter().map(|a| (a.0, a.1 as f32)).collect();
                    let all: f32 = replies.iter().map(|r| r.1).sum();
                    row["share"] = json!(replies.iter().filter(|r| r.0 == theirs).map(|r| r.1).sum::<f32>() / all);
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    if ms > 0 {
                        let end = Instant::now() + std::time::Duration::from_millis(ms);
                        let _b = marshal::guide::between(e, &s, x, ours, &replies, pb.store_guide_ticks.max(pb.store_guide_further), on, end, None);
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                    }
                    (s, view) = (n, View::from_state(e, &n, x));
                    t.belief = Some(s);
                    LAST_GUIDED.with(|l| *l.borrow_mut() = None);
                    d = decide(&t, &view, &pb);
                }
                let Some(g) = LAST_GUIDED.with(|l| l.borrow_mut().take()) else { continue };
                let (lines, depth) = g.depth();
                let said = g.said.map(|k| json!({ "answer": k.answer.map(|a| turn_json(s.tick, &a, e)), "unasked": k.unasked,
                    "root": k.root.iter().map(|r| json!([r.ticks, r.at.round(), r.of, r.left, (r.worth * 1e3).round() / 1e3])).collect::<Vec<_>>(),
                    "looks": g.found.map(|f| f[0]), "hits": g.found.map(|f| f[1]), "solved": k.solved, "inside": k.inside, "priced": k.priced, "cost": k.cost.iter().map(|c| json!([turn_json(s.tick, &c.0, e), c.1])).collect::<Vec<_>>(),
                }));
                let ours = marshal::policy::LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| r.acts[x].clone())).unwrap_or_default();
                let all: u32 = ours.iter().map(|a| a.1).sum();
                let acts: Vec<_> = ours.iter().filter(|a| a.1 * 100 >= all.max(1)).map(|a| json!([turn_json(s.tick, &a.0, e), a.1, (a.2 * 1e5).round() / 1e5])).collect();
                row[format!("way{w}")] = json!({ "acts": acts, "turn": [[turn_json(s.tick, &d.turn, e), 1.0]], "score": d.score, "note": d.note, "lines": lines, "depth": (depth * 1e3).round() / 1e3, "lengths": g.lengths[..24], "held": g.held, "passed": g.passed[..12], "said": said });
                // (what the solver's threads still have under way must not cost the next one)
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            // what the search alone spends on turns the solver rules out, by the hp they may give up
            let lines = marshal::policy::LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| r.acts.clone()));
            if let (Some(acts), true) = (lines, ways == [0]) {
                let l = [x, 1 - x].map(|f| acts[f].iter().map(|a| a.0).collect::<Vec<_>>());
                let mut live = solver::Live::new(e, &s, x, 10.0, None, false);
                let mut worths = Vec::new();
                for d in 1..=5 {
                    let Some(w) = live.worth(d) else { break };
                    worths.push(w);
                }
                if worths.len() == 5 {
                    for m in [0.0, 0.5, 1.0, 2.0, 4.0] {
                        live.go_on(10.0);
                        let Some(j) = live.judge(5, worths[4], [&l[0], &l[1]], m, [&[]; 2], false, None) else { break };
                        let of = |z: usize| {
                            let a = &acts[if z == 0 { x } else { 1 - x }];
                            let all: u32 = a.iter().map(|a| a.1).sum();
                            let out: u32 = a.iter().zip(&j[z].open).filter(|k| !k.1).map(|k| k.0.1).sum();
                            json!([a.len(), j[z].open.iter().filter(|o| **o).count(), (out as f64 / all.max(1) as f64 * 1e4).round() / 1e4])
                        };
                        row["out"][m.to_string()] = json!([of(0), of(1)]);
                    }
                }
            }
            writeln!(file, "{row}").and_then(|_| file.flush()).expect("cannot write");
        }
    }
}
