//! gotaway MAP NET LINES LIST OUT [--games N] [--roll LINES] [--for TICKS] [--threads T] [--odds N]: a dash that a fighter made in a real game against the best
//! turn without one. LIST: "FILE SEAT TICK" a line (replays; SEAT's turn at TICK). The position is seen again through SEAT's eyes, with the turns really
//! sent, and searched with LINES lines. Then it is played on N times from there with the search's first dash and N times with its first turn without one,
//! the other side making its real turn of that tick; after that both sides are this network, each from its own view, ROLL lines a turn, a quarter of the turns
//! drawn, for TICKS ticks; then the value of the true position (800 lines). A line a turn:
//! file seat tick | really played | first choice, share | first dash: share, mean result | first other turn: share, mean result | value of the position | is the other in sight, its frost's and
//! gun's ticks to ready as believed, as they are | played on, dash and then the other: mean result, its error, hp lead after 20 ticks and at the end less now's, hp lost and dealt in the first 8
//! ticks, dash ready at tick 20, power-ups by tick 24, the other's
use marshal::policy::{decide, guesses_kept, guesses_put, pv_forget, sent_was, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn, RawTurn};

fn name(t: &RawTurn) -> String {
    let way = |d: u8| ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][d as usize & 7];
    let go = match (t.dash, t.mv) { (DirIn::Dir(d), _) => format!("dash-{}", way(d)), (_, DirIn::Dir(d)) => way(d).into(), _ => "stay".into() };
    match t.attack { AttackIn::Named { attack, .. } => format!("{go}+{}", ["frost", "gun", "push"][attack as usize % 3]), _ => go }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: usize| a.iter().position(|x| x == k).map_or(d, |i| a[i + 1].parse().unwrap());
    let (games, roll, long, threads, odds) = (opt("--games", 20), opt("--roll", 800) as u32, opt("--for", 40) as i32, opt("--threads", 3), opt("--odds", 0) as u32);
    // (--plain: the two turns played on are ones without an attack)
    let plain = a.iter().any(|x| x == "--plain");
    let as_sent = a.iter().any(|x| x == "--real");
    let (map, lines) = (a[0].clone(), a[2].parse::<u32>().unwrap());
    let net = PvNet::load(Path::new(&a[1])).unwrap();
    let dir = std::env::temp_dir().join(format!("gotaway-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&a[1], dir.join(format!("{map}.json"))).unwrap();
    let book = |lines: u32, seat: usize, wander: f64, seed: u64| {
        let mut b = Playbook::from_json("own", &json!({
            "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
            "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
            "tree_pv_nodes": 400_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
            "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
            "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
            "tree_iters": lines, "tree_pv_wide": 0.0, "tree_pv_wander": wander, "tree_pv_wander_seed": seed * 2 + seat as u64 + 1,
        }));
        b.name = "own".into();
        (b.track_heard_shot, b.tree_pv_unseen_frost, b.tree_pv_unseen_lanes, b.tree_pv_unseen_odds) = (true, true, true, odds);
        (b.tree_pv_fog_timers, b.track_shot_origin) = (true, true);
        b
    };
    let list: Vec<String> = std::fs::read_to_string(&a[3]).unwrap().lines().map(str::to_string).collect();
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[4]).unwrap());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let Some(l) = list.get(next.fetch_add(1, Relaxed)) else { break };
        let w: Vec<&str> = l.split_whitespace().collect();
        let (x, at) = (w[1].parse::<usize>().unwrap(), w[2].parse::<i32>().unwrap());
        let Ok(r) = parse_replay(&std::fs::read_to_string(w[0]).unwrap()) else { continue };
        let e = &r.engine;
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        pv_forget();
        let sign = if x == 0 { 1.0 } else { -1.0f32 };
        let mut s = e.new_match(r.seed);
        let mut ts = [0, 1].map(|i| { let mut t = Tracker::for_engine(e.clone(), i, r.seed); (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true); t });
        let (mut prev, mut events) = ([None; 2], Vec::new());
        let see = |t: &mut Tracker, s: &victris_engine::State, i: usize, events: &[victris_engine::events::Event], prev: Option<RawTurn>| {
            let view = View::from_state(e, s, i);
            let told: Vec<Value> = visible_events(e, s, i, events).iter().map(|x| x.to_json(e)).collect();
            t.observe(&view, &told, prev);
            view
        };
        for turn in &r.ticks {
            if s.result.is_some() || s.tick >= at { break; }
            for i in 0..2 {
                let view = see(&mut ts[i], &s, i, &events, prev[i]);
                if s.tick >= at - 8 { decide(&ts[i], &view, &book(800, i, 0.0, 0)); }
                sent_was(r.seed, i, turn.turns[i]);
                prev[i] = Some(turn.turns[i]);
            }
            e.step_events(&mut s, &turn.turns, &mut events);
        }
        if s.result.is_some() || s.tick != at { continue; }
        let real = r.ticks[at as usize].turns;
        let y = 1 - x;
        let view = see(&mut ts[y], &s, y, &events, prev[y]);
        decide(&ts[y], &view, &book(800, y, 0.0, 0));
        let view = see(&mut ts[x], &s, x, &events, prev[x]);
        LAST_ROOT.with(|l| *l.borrow_mut() = None);
        let d = decide(&ts[x], &view, &book(lines, x, 0.0, 0));
        let Some((acts, value, root)) = LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| (r.acts[x].clone(), r.value, r.root))) else { println!("{l}: no search ({})", d.note); continue };
        let all: f64 = acts.iter().map(|a| a.1 as f64).sum();
        let first = |dash: bool| acts.iter().filter(|a| (a.0.dash != DirIn::None) == dash && (!plain || a.0.attack == AttackIn::None)).max_by_key(|a| a.1).copied();
        let share = |dash: bool| acts.iter().filter(|a| (a.0.dash != DirIn::None) == dash).map(|a| a.1 as f64).sum::<f64>() / all;
        // (--real: the really sent turn against the search's first choice, where they differ)
        let pair = if as_sent { let top = acts.iter().max_by_key(|a| a.1).copied(); let its = acts.iter().find(|a| a.0 == real[x]).copied().unwrap_or((real[x], 0, f64::NAN)); if top.is_some_and(|t| t.0 == real[x]) { println!("{l}: the same turn"); continue; } (Some(its), top) } else { (first(true), first(false)) };
        let (Some(dash), Some(step)) = pair else { println!("{l}: no dash or nothing else on offer"); continue };
        let kept = [0, 1].map(|i| guesses_kept(r.seed, i));
        let from = s;
        let lead = |s: &victris_engine::State| s.fighters[x].hp - s.fighters[y].hp;
        let mut said = String::new();
        for arm in [dash.0, step.0] {
            let (mut v, mut sums) = (Vec::new(), [0f64; 7]);
            for k in 0..games {
                pv_forget();
                [0, 1].into_iter().for_each(|i| guesses_put(r.seed, i, kept[i].clone()));
                let (mut s, mut ts, mut events) = (from, ts.clone(), Vec::new());
                let mut turns = real;
                turns[x] = arm;
                let mut early = [0; 2];
                let mut dice = victris_engine::pvsearch::Rng::new(k as u64 * 7919 + at as u64 * 31 + 5);
                let mut took = [0; 2];
                let (mut ready, mut mid) = (0, None);
                let books = [0, 1].map(|i| [0.0, 1.0].map(|w| book(roll, i, w, k as u64 + 1)));
                loop {
                    (0..2).for_each(|i| sent_was(r.seed, i, turns[i]));
                    let was = s;
                    e.step_events(&mut s, &turns, &mut events);
                    if s.tick - at == 8 { early = [from.fighters[x].hp - s.fighters[x].hp, from.fighters[y].hp - s.fighters[y].hp]; }
                    if s.tick <= 24 { (0..2).for_each(|i| took[i] += (s.fighters[i].power_until > was.fighters[i].power_until.max(was.tick + 1)) as i32); }
                    if s.tick == 20 { ready = (s.fighters[x].cd_dash == 0) as i32; }
                    if s.tick - at == 20 { mid = Some(lead(&s)); }
                    if s.result.is_some() || s.tick - at >= long { break; }
                    let sent = turns;
                    for i in 0..2 {
                        let view = see(&mut ts[i], &s, i, &events, Some(sent[i]));
                        turns[i] = decide(&ts[i], &view, &books[i][(dice.unit() < 0.25) as usize]).turn;
                    }
                }
                let z = if s.result.is_some() { lead(&s).signum() as f32 } else {
                    let mut q = Search::new(e, &net, PvConfig { lead_at: 256, ..Default::default() });
                    q.iterate(&s, 800);
                    q.value() * sign
                };
                v.push(z as f64);
                let now = lead(&from);
                for (a, b) in sums.iter_mut().zip([mid.unwrap_or(lead(&s)) - now, lead(&s) - now, early[0], early[1], ready, took[x], took[y]]) { *a += b as f64 / games as f64; }
            }
            let n = v.len().max(1) as f64;
            let m = v.iter().sum::<f64>() / n;
            let sd = (v.iter().map(|z| (z - m).powi(2)).sum::<f64>() / n).sqrt();
            said += &format!(" | {m:+.3} {:.3} {:+.1} {:+.1} {:.1} {:.1} {:.2} {:.2} {:.2}", sd / n.sqrt(), sums[0], sums[1], sums[2], sums[3], sums[4], sums[5], sums[6]);
        }
        pv_forget();
        let guns = |s: &victris_engine::State| s.fighters[y].cd_attack.iter().take(2).map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
        let line = format!("{} {x} {at} | {} | {} {:.2} | {} {:.2} {:+.3} | {} {:.2} {:+.3} | {:+.3} | {} {} {}{said}", Path::new(w[0]).file_stem().unwrap().to_string_lossy().split('_').next().unwrap(), name(&real[x]),
            name(&d.turn), acts.iter().filter(|a| a.0 == d.turn).map(|a| a.1 as f64).sum::<f64>() / all, name(&dash.0), if as_sent { dash.1 as f64 / all } else { share(true) }, dash.2, name(&step.0), if as_sent { step.1 as f64 / all } else { share(false) }, step.2, value,
            view.enemy.is_some() as u8, guns(&root), guns(&s));
        println!("{line}");
        let _ = writeln!(out.lock().unwrap(), "{line}");
    }); });
    let _ = std::fs::remove_dir_all(&dir);
}
