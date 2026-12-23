//! votecost MAP NET LINES LIST OUT: what it costs that a turn against an opponent out of sight is picked by the lines of all guesses together.
//! LIST: "REPLAY SEAT" a line, ladder games seen again through that seat's eyes. Every 12th tick out of sight, after five ticks of searching: our four
//! most searched turns, each against every guess (the other answering there as that guess's search expects), weighted by the guesses. Judged twice,
//! with 2,000 lines to choose and with 4,000 to grade the choice. One line a decision.
use marshal::policy::{decide, guess_states, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, lines): (&str, u32) = (&a[0], a[2].parse().unwrap());
    let dir = std::env::temp_dir().join(format!("votecost-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&a[1], dir.join(format!("{map}.json"))).unwrap();
    let seen = std::env::var("SEEN").is_ok();
    let net = PvNet::load(Path::new(&a[1])).unwrap();
    let list = std::fs::read_to_string(&a[3]).unwrap();
    let games: Vec<(&str, usize)> = list.lines().filter_map(|l| l.split_once(' ').map(|(f, s)| (f, s.trim().parse().unwrap()))).collect();
    let (next, out) = (AtomicUsize::new(0), std::sync::Mutex::new(std::fs::File::create(&a[4]).unwrap()));
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| loop {
        let Some((f, i)) = games.get(next.fetch_add(1, Relaxed)).copied() else { break };
        let Some(r) = std::fs::read_to_string(f).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
        let e = &r.engine;
        if e.map.name != map { continue; }
        let sign = if i == 0 { 1.0 } else { -1.0 };
        let mut b = Playbook::from_json("own", &json!({
            "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
            "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
            "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true, "tree_pv_fog_timers": true,
            "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
            "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
            "tree_iters": lines, "tree_pv_wide": 0.0, "tree_pv_wander": 1e-6, "tree_pv_wander_seed": i + 1,
        }));
        b.name = "own".into();
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        let mut s = e.new_match(r.seed);
        let mut t = Tracker::for_engine(e.clone(), i, r.seed);
        (t.unseen_deeds, t.healing) = (true, true);
        let (mut prev, mut events) = (None, Vec::new());
        for turn in &r.ticks {
            if s.result.is_some() { break; }
            let view = View::from_state(e, &s, i);
            let told: Vec<Value> = visible_events(e, &s, i, &events).iter().map(|x| x.to_json(e)).collect();
            t.observe(&view, &told, prev);
            let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if s.tick % 12 >= 7 || s.tick % 12 == 0 {
                LAST_ROOT.with(|l| *l.borrow_mut() = None);
                let d = decide(&mut t, &view, &b);
                // (SEEN=1: turns in sight instead, the control: there is one position and no vote, so what is found there is not the vote's)
                if s.tick % 12 == 0 && sees == seen && d.note.starts_with("pv") {
                    let guesses = if seen { LAST_ROOT.with(|l| l.borrow().as_ref().map(|l| vec![(l.root, 1.0, l.acts[1 - i].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>())]).unwrap_or_default()) } else { guess_states(r.seed, i) };
                    let mut ours: Vec<_> = LAST_ROOT.with(|l| l.borrow().as_ref().map(|l| l.acts[i].iter().map(|a| (a.0, a.1, a.2)).collect()).unwrap_or_default());
                    let all: u32 = ours.iter().map(|a| a.1).sum();
                    ours.sort_by_key(|a| std::cmp::Reverse(a.1));
                    ours.truncate(4);
                    if guesses.len() > !seen as usize && ours.len() > 1 {
                        let total: f32 = guesses.iter().map(|g| g.1).sum();
                        let worth = |n: u32| -> Vec<Vec<f32>> { ours.iter().map(|o| guesses.iter().map(|(root, _, theirs)| {
                            let mut th = theirs.clone();
                            th.sort_by_key(|a| std::cmp::Reverse(a.1));
                            th.truncate(2);
                            let m: u32 = th.iter().map(|a| a.1).sum::<u32>().max(1);
                            th.iter().map(|b| {
                                let mut turns = [b.0; 2];
                                turns[i] = o.0;
                                let (mut c, mut ev) = (*root, Vec::new());
                                e.step_events(&mut c, &turns, &mut ev);
                                let mut q = Search::new(e, &net, PvConfig { lead_at: 256, corner: [2; 2], ..Default::default() });
                                if let Some(w) = &c.result { return b.1 as f32 / m as f32 * match w.winner { Some(1) => sign, Some(2) => -sign, _ => 0.0 }; }
                                q.iterate(&c, n);
                                let v = q.value() * sign;
                                q.end();
                                b.1 as f32 / m as f32 * v
                            }).sum()
                        }).collect()).collect() };
                        let (x, y) = (worth(2000), worth(4000));
                        let mean = |v: &Vec<f32>| v.iter().zip(&guesses).map(|(v, g)| v * g.1 / total).sum::<f32>();
                        let row = |v: &[Vec<f32>]| v.iter().map(|v| format!("{:.4}", mean(v))).collect::<Vec<_>>().join(",");
                        let spread = y.iter().map(|v| v.iter().map(|w| format!("{w:.3}")).collect::<Vec<_>>().join("/")).collect::<Vec<_>>().join(",");
                        writeln!(out.lock().unwrap(), "{} {i} {} hidden {} shares {} said {} a {} b {} each {} weights {}", r.seed, s.tick, t.enemy_last_seen.map_or(-1, |l| s.tick - l.0),
                            ours.iter().map(|o| format!("{:.3}", o.1 as f32 / all.max(1) as f32)).collect::<Vec<_>>().join(","), ours.iter().map(|o| format!("{:.3}", o.2)).collect::<Vec<_>>().join(","),
                            row(&x), row(&y), spread, guesses.iter().map(|g| format!("{:.2}", g.1 / total)).collect::<Vec<_>>().join("/")).unwrap();
                    }
                }
            }
            marshal::policy::sent_was(r.seed, i, turn.turns[i]);
            prev = Some(turn.turns[i]);
            e.step_events(&mut s, &turn.turns, &mut events);
        }
        marshal::policy::pv_forget();
        victris_engine::pvsearch::forget_reads();
    }); });
    let _ = std::fs::remove_dir_all(&dir);
}
