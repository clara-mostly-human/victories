//! prices: what a hp of the solver's cost is worth on top of what the search says of a turn.
//!
//!   prices PLAYBOOK.json OUT.jsonl REPLAY.jsonl... [--every 11] [--lines 200000] [--judge 600000] [--kid 25000] [--ticks 5] [--ms 3000] [--first 0]
//!
//! One line a position: for the turns with most lines, their share of the lines, the search's mean result, what each costs over 3, 4
//! and 5 ticks by the solver, and its worth by longer searches (each answer of a longer search's mix, and the position after it
//! searched on). `prices.py` fits the price a hp from them.
use marshal::policy::Playbook;
use marshal::storeplay::solver::{lasting, Live};
use std::io::Write;
use std::time::Instant;
use victris_engine::observe::can_see;
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};

const STEPS: [f64; 10] = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0];

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, or: u32| -> u32 {
        let Some(i) = args.iter().position(|a| a == name) else { return or };
        args.remove(i);
        args.remove(i).parse().expect(name)
    };
    let (every, lines, judge, kid, ticks, first) = (take("--every", 11), take("--lines", 200_000), take("--judge", 600_000), take("--kid", 25_000), take("--ticks", 5), take("--first", 0));
    let secs = take("--ms", 3000) as f64 / 1e3;
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("the playbook")).expect("the playbook");
    let pb = Playbook::from_json("margins", &v);
    let ways = pb.flow_ways();
    marshal::gpuflow::wait(&pb.tree_pv_gpu_dir, ways);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&args[1]).expect("cannot write");
    let search = |e: &Engine, s: &State, me: usize, lines: u32| {
        let cfg = PvConfig { lead_at: pb.tree_pv_lead, max_nodes: pb.tree_pv_flow_nodes as usize, corner: pb.corner_for(me, &e.map.name), even_root: pb.wide_root(), ..Default::default() };
        loop {
            if let Some(mut seat) = marshal::gpuflow::seat(&pb.tree_pv_gpu_dir, ways, e, None) {
                if let Ok(f) = seat.search(e, s, &cfg, None, lines, None, None) {
                    return f;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    // a turn in a word: m or d with the way it goes, the attack's first letter with its tile
    let shown = |t: &RawTurn| -> String {
        let v = marshal::session::turn_json(0, t, &Engine::shipped("arena-21"));
        let mut w = String::new();
        if let Some(d) = v["move"].as_str() { w += &format!("m{d}"); }
        if let Some(d) = v["dash"].as_str() { w += &format!("d{d}"); }
        if let Some(a) = v["attack"]["name"].as_str() { w += &format!("{}{},{}", &a[..2], v["attack"]["target"][0], v["attack"]["target"][1]); }
        if w.is_empty() { "stay".into() } else { w.replace("null,null", "") }
    };
    for path in &args[2..] {
        let text = std::fs::read_to_string(path).expect("a replay");
        let r = victris_engine::replay::parse_replay(&text).expect("a replay");
        let e = lasting(&r.engine);
        let mut s = e.new_match(r.seed);
        let (mut asked, name) = (first, path.rsplit('/').next().unwrap().trim_end_matches(".jsonl"));
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let near = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if near && s.tick % every as i32 == 0 {
                asked += 1;
                let x = (asked % 2) as usize;
                if s.fighters.iter().all(|f| f.alive) && s.fighters[x].state == FState::Idle {
                    let f = search(e, &s, x, lines);
                    let root = &f.root[x];
                    let list: Vec<RawTurn> = root.iter().map(|a| a.0).collect();
                    let most = |ok: &dyn Fn(usize) -> bool| (0..list.len()).filter(|i| ok(*i)).max_by_key(|i| root[*i].1);
                    if let (Some(a), true) = (most(&|_| true), list.len() > 1) {
                        let from = Instant::now();
                        let mut live = Live::new(e, &s, x, secs, None, false);
                        let (mut costs, mut ms): (Vec<Vec<f64>>, Vec<u128>) = Default::default();
                        for d in 3..=ticks {
                            let Some(v) = live.worth(d) else { break };
                            let Some(c) = live.at_least(d, v, &list, &STEPS, false) else { break };
                            costs.push(c);
                            ms.push(from.elapsed().as_millis());
                        }
                        let all: f64 = root.iter().map(|q| q.1 as f64).sum();
                        // the turns to weigh: the six with most lines, and the one with most lines of those that cost less than 2 and 8 hp
                        let mut by: Vec<usize> = (0..list.len()).filter(|i| root[*i].1 as f64 >= 0.003 * all).collect();
                        by.sort_by_key(|i| std::cmp::Reverse(root[*i].1));
                        by.truncate(6);
                        for m in [2.0, 8.0] {
                            if let Some(b) = costs.last().and_then(|c| most(&|i| c[i] < m)) {
                                if !by.contains(&b) {
                                    by.push(b);
                                }
                            }
                        }
                        let told = costs.iter().any(|c| by.iter().any(|i| c[*i] != c[a]));
                        let mut worths: Vec<f64> = Vec::new();
                        if told {
                            let far = search(e, &s, x, judge);
                            let mut theirs: Vec<(RawTurn, f64)> = far.root[1 - x].iter().map(|q| (q.0, q.1 as f64)).collect();
                            theirs.sort_by(|p, q| q.1.total_cmp(&p.1));
                            let all: f64 = theirs.iter().map(|q| q.1).sum();
                            let mut sum = 0.0;
                            theirs.retain(|q| { let on = sum < 0.95 * all; sum += q.1; on });
                            theirs.truncate(8);
                            let all: f64 = theirs.iter().map(|q| q.1).sum();
                            for i in &by {
                                worths.push(theirs.iter().map(|(u, n)| {
                                    let (mut next, mut pair) = (s, [RawTurn::IDLE; 2]);
                                    (pair[x], pair[1 - x]) = (list[*i], *u);
                                    e.step(&mut next, &pair);
                                    let v0 = match next.result {
                                        Some(r) => r.winner.map_or(0.0, |w| if w == 1 { 1.0 } else { -1.0 }),
                                        None => search(e, &next, x, kid).value as f64,
                                    };
                                    n / all * if x == 0 { v0 } else { -v0 }
                                }).sum());
                            }
                        }
                        let turns: Vec<serde_json::Value> = by.iter().enumerate().map(|(k, i)| serde_json::json!({ "turn": shown(&list[*i]), "share": root[*i].1 as f64 / all, "mean": root[*i].2, "cost": costs.iter().map(|c| c[*i]).collect::<Vec<_>>(), "worth": worths.get(k) })).collect();
                        writeln!(out, "{}", serde_json::json!({ "game": name, "tick": s.tick, "seat": x, "map": e.map.name, "hp": [s.fighters[x].hp, s.fighters[1 - x].hp], "ms": ms, "turns": turns })).unwrap();
                    }
                }
            }
            e.step(&mut s, &t.turns);
            if t.hash.as_ref().is_some_and(|h| e.state_hash(&s) != *h) {
                writeln!(out, "END {name} at tick {}: not this engine's game any more", s.tick).unwrap();
                break;
            }
        }
    }
}
