//! again REPLAY SEAT FROM TO LINES NET.json...: a game played on the ladder, seen again through SEAT's eyes only (0 or 1) and with the turns really
//! sent. For each tick from FROM to TO and each network: the likeliest guess at the other and the most weighty few, the search's value, the
//! network's own value of that guess, and its value of the true position. All for SEAT.
use marshal::policy::{decide, guesses_now, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::path::Path;
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;

/// A turn in few letters, such as "SW+ranged@9,17" or "dash N".
fn name(t: &victris_engine::turn::RawTurn) -> String {
    use victris_engine::turn::{AttackIn, DirIn};
    let way = |d: u8| ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][d as usize & 7];
    let go = match (t.dash, t.mv) { (DirIn::Dir(d), _) => format!("dash {}", way(d)), (_, DirIn::Dir(d)) => way(d).into(), _ => "stay".into() };
    match t.attack { AttackIn::Named { attack, target } => format!("{go}+{}{:?}", ["frost", "gun", "push"][attack as usize % 3], target), _ => go }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = parse_replay(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let (i, from, to, lines): (usize, i32, i32, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let e = &r.engine;
    let sign = if i == 0 { 1.0 } else { -1.0 };
    for (n, f) in a[5..].iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("again-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(f, dir.join(format!("{}.json", e.map.name))).unwrap();
        let net = PvNet::load(Path::new(f)).unwrap();
        let mut b = Playbook::from_json("own", &json!({
            "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
            "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
            "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
            "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
            "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
            "tree_iters": lines, "tree_pv_wide": 0.0, "tree_pv_wander": 1e-6, "tree_pv_wander_seed": i + 1,
        }));
        b.name = "own".into();
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        let mut s = e.new_match(r.seed);
        let mut t = Tracker::for_engine(e.clone(), i, r.seed);
        t.unseen_deeds = true;
        t.healing = std::env::var("HEAL").is_ok();
        let (mut prev, mut events, mut k) = (None, Vec::new(), Since::new(i));
        println!("== {f}");
        for turn in &r.ticks {
            if s.result.is_some() || s.tick > to { break; }
            let view = View::from_state(e, &s, i);
            let told: Vec<Value> = visible_events(e, &s, i, &events).iter().map(|x| x.to_json(e)).collect();
            t.observe(&view, &told, prev);
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            k.look(&e.rules, &e.map, s.tick, p[i], Some(p[1 - i]));
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            // (QUICK=N: the search only from N ticks before FROM on)
            let quick = std::env::var("QUICK").ok().and_then(|v| v.parse::<i32>().ok());
            if quick.is_some_and(|q| s.tick < from - q) {
                marshal::policy::sent_was(r.seed, i, turn.turns[i]);
                prev = Some(turn.turns[i]);
                e.step_events(&mut s, &turn.turns, &mut events);
                continue;
            }
            let d = decide(&mut t, &view, &b);
            if s.tick >= from {
                let mut truth = s;
                truth.since = k;
                let q = &s.fighters[1 - i];
                let sees = can_see(&e.rules, &e.map, p[0], p[1]);
                LAST_ROOT.with(|l| {
                    let l = l.borrow();
                    let Some(l) = l.as_ref() else { println!("{} {} no search", s.tick, d.note); return };
                    let g = &l.root.fighters[1 - i];
                    let mut all = if sees { Vec::new() } else { guesses_now(r.seed, i) };
                    all.sort_by(|a, b| b.1.total_cmp(&a.1));
                    println!("{} {} hp {} {:?} | true {:?} hp {} {}| guess {:?} hp {} {} | search {:+.2} | network of the guess {:+.2}, of the truth {:+.2} | {}", s.tick, d.note, s.fighters[i].hp, s.fighters[i].pos,
                        q.pos, q.hp, if sees { "seen " } else { "" }, g.pos, g.hp, (0..e.map.pads.len()).map(|j| format!("{}{}", if l.root.pads[j].available { "+".into() } else { (l.root.pads[j].respawn_tick - s.tick).to_string() }, if l.root.pads[j].available == s.pads[j].available { "" } else { "!" })).collect::<Vec<_>>().join(","), l.value * sign, net.eval(e, &l.root).v0 as f64 * sign, net.eval(e, &truth).v0 as f64 * sign,
                        all.iter().take(5).map(|g| format!("{:?} {:.2}", g.0, g.1)).collect::<Vec<_>>().join(", "));
                    // MOVES=1: what the search looked at for both, by share of the lines, with the mean result for the one who plays it
                    if std::env::var("MOVES").is_ok() {
                        for (x, who) in [(i, "we"), (1 - i, "it")] {
                            let sum: u32 = l.acts[x].iter().map(|a| a.1).sum();
                            let mut v: Vec<_> = l.acts[x].iter().collect();
                            v.sort_by_key(|a| std::cmp::Reverse(a.1));
                            println!("      {who}: {}", v.iter().take(7).map(|a| format!("{} {:.0}% {:+.2}", name(&a.0), 100.0 * a.1 as f64 / sum.max(1) as f64, a.2)).collect::<Vec<_>>().join(" | "));
                        }
                    }
                    // DEEP=LINES: the likeliest guess searched by itself, without and with the shots past corners, and the position after our best turn there
                    if let Some(n) = std::env::var("DEEP").ok().and_then(|v| v.parse::<u32>().ok()) {
                        for corner in [[0u8; 2], [2; 2]] {
                            let cfg = || victris_engine::pvsearch::PvConfig { lead_at: 256, corner, ..Default::default() };
                            let mut q = victris_engine::pvsearch::Search::new(e, &net, cfg());
                            q.iterate(&l.root, n);
                            let r = q.root();
                            println!("      corner {corner:?}: value {:+.2}", q.value() * sign as f32);
                            for (x, who) in [(i, "we"), (1 - i, "it")] {
                                let sum: u32 = r[x].iter().map(|a| a.1).sum();
                                let mut v: Vec<_> = r[x].iter().collect();
                                v.sort_by_key(|a| std::cmp::Reverse(a.1));
                                println!("        {who}: {}", v.iter().take(6).map(|a| format!("{} {:.0}% {:+.2}", name(&a.0), 100.0 * a.1 as f64 / sum.max(1) as f64, a.2)).collect::<Vec<_>>().join(" | "));
                            }
                            let top = |x: usize| r[x].iter().max_by_key(|a| a.1).unwrap().0;
                            let (mut c, mut ev) = (l.root, Vec::new());
                            for step in 0..4 {
                                let turns = if step == 0 { [top(0), top(1)] } else {
                                    let mut w = victris_engine::pvsearch::Search::new(e, &net, cfg());
                                    w.iterate(&c, n);
                                    let r = w.root();
                                    let best = |x: usize| { let mut v: Vec<_> = r[x].iter().collect(); v.sort_by_key(|a| std::cmp::Reverse(a.1)); v.iter().take(4).map(|a| format!("{} {}% {:+.2}", name(&a.0), 100 * a.1 / n, a.2)).collect::<Vec<_>>().join(" | ") };
                                    println!("        tick {} us {:?} {} it {:?} {} fresh value {:+.2} | we: {} | it: {}", c.tick, c.fighters[i].pos, c.fighters[i].hp, c.fighters[1 - i].pos, c.fighters[1 - i].hp, w.value() * sign as f32, best(i), best(1 - i));
                                    [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0)
                                };
                                e.step_events(&mut c, &turns, &mut ev);
                                if c.result.is_some() { break; }
                            }
                        }
                    }
                    // PAIRS=LINES: the best few of both against each other, each pair played and what comes of it searched with that many lines
                    if let Some(n) = std::env::var("PAIRS").ok().and_then(|v| v.parse::<u32>().ok()) {
                        let best = |x: usize| { let mut v: Vec<_> = l.acts[x].iter().map(|a| (a.0, a.1)).collect(); v.sort_by_key(|a| std::cmp::Reverse(a.1)); v.truncate(5); v };
                        let (ours, theirs) = (best(i), best(1 - i));
                        println!("      {:>24}  {}", "", theirs.iter().map(|t| format!("{:>18}", name(&t.0))).collect::<String>());
                        let cells: Vec<Vec<(f32, i32, i32)>> = std::thread::scope(|sc| {
                            let rows: Vec<_> = ours.iter().map(|o| { let (o, theirs, root, net) = (o.0, theirs.clone(), l.root, &net); sc.spawn(move || theirs.iter().map(|t| {
                                let mut turns = [t.0; 2];
                                turns[i] = o;
                                let mut c = root;
                                let mut ev = Vec::new();
                                e.step_events(&mut c, &turns, &mut ev);
                                let mut q = victris_engine::pvsearch::Search::new(e, net, victris_engine::pvsearch::PvConfig { lead_at: 256, ..Default::default() });
                                q.iterate(&c, n);
                                (q.value() * sign as f32, c.fighters[i].hp, c.fighters[1 - i].hp)
                            }).collect()) }).collect();
                            rows.into_iter().map(|r| r.join().unwrap()).collect()
                        });
                        for (o, r) in ours.iter().zip(cells) { println!("      {:>24}  {}", name(&o.0), r.iter().map(|v| format!("{:>+8.2} ({:>3},{:>3})", v.0, v.1, v.2)).collect::<String>()); }
                    }
                });
            }
            marshal::policy::sent_was(r.seed, i, turn.turns[i]);
            prev = Some(turn.turns[i]);
            e.step_events(&mut s, &turn.turns, &mut events);
        }
        marshal::policy::pv_forget();
        victris_engine::pvsearch::forget_reads();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
