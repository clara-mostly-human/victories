//! inseat MAP NET LINES LIST OUT [--threads T] [--from A] [--to B] [--odds N]: our network in the seat of a real player. LIST: "FILE SEAT" a line (replays). At every tick from A to B (1
//! to 20 without them) the position as SEAT was shown it, with the turns really sent, is searched with LINES lines. A line a tick:
//! file seat tick | the other's dash as it is, as believed; own dash; is the other in sight | really played: kind (dash, step or stay), attack (gun, frost, push, none), tiles to the
//! nearest power pad before and after its step | the search's first choice, the same four | shares of the lines on frost, gun, dashes, and on turns that end nearer to the pad | the really played
//! turn: is it on offer (2: the same aim, 1: the same step and attack with another aim, 0: no), its share, its mean result, the first choice's mean result | value
use marshal::policy::{decide, pv_forget, sent_was, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::visible_events;
use victris_engine::map::PadKind;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn, RawTurn};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: usize| a.iter().position(|x| x == k).map_or(d, |i| a[i + 1].parse().unwrap());
    let (threads, from, to, odds) = (opt("--threads", 2), opt("--from", 1) as i32, opt("--to", 20) as i32, opt("--odds", 0) as u32);
    let (map, lines) = (a[0].clone(), a[2].parse::<u32>().unwrap());
    let dir = std::env::temp_dir().join(format!("inseat-{}", std::process::id()));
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
    let list: Vec<String> = std::fs::read_to_string(&a[3]).unwrap().lines().map(str::to_string).collect();
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[4]).unwrap());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let Some(l) = list.get(next.fetch_add(1, Relaxed)) else { break };
        let w: Vec<&str> = l.split_whitespace().collect();
        let x = w[1].parse::<usize>().unwrap();
        let y = 1 - x;
        let Ok(r) = parse_replay(&std::fs::read_to_string(w[0]).unwrap()) else { continue };
        let e = &r.engine;
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        pv_forget();
        let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
        let far = |p: [i32; 2]| pads.iter().map(|q| (p[0] - q[0]).abs().max((p[1] - q[1]).abs())).min().unwrap_or(99);
        let mut s = e.new_match(r.seed);
        let mut t = Tracker::for_engine(e.clone(), x, r.seed);
        (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true);
        let (mut prev, mut events) = (None, Vec::new());
        let gun = |t: &RawTurn| match t.attack { AttackIn::Named { attack, .. } => 1 + attack as usize % 3, _ => 0 };
        let mut text = String::new();
        for turn in &r.ticks {
            if s.result.is_some() || s.tick > to { break; }
            let view = View::from_state(e, &s, x);
            let told: Vec<Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
            t.observe(&view, &told, prev);
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            let d = decide(&t, &view, &book(if s.tick >= from { lines } else { 800 }, x));
            let real = turn.turns[x];
            // where a turn takes the fighter, the other standing
            let ends = |t: &RawTurn| { let (mut v, mut p) = (s, [RawTurn::IDLE; 2]); p[x] = RawTurn { attack: AttackIn::None, ..*t }; e.step(&mut v, &p); far(v.fighters[x].pos) };
            let here = far(s.fighters[x].pos);
            let kind = |t: &RawTurn| format!("{} {} {here} {}", if t.dash != DirIn::None { "dash" } else if t.mv != DirIn::None { "step" } else { "stay" }, ["none", "frost", "gun", "push"][gun(t)], ends(t));
            if s.tick >= from && s.fighters[x].state == victris_engine::state::FState::Idle {
                if let Some((acts, value, root)) = LAST_ROOT.with(|l| l.borrow().as_ref().map(|r| (r.acts[x].clone(), r.value, r.root))) {
                    let all: f64 = acts.iter().map(|a| a.1 as f64).sum::<f64>().max(1.0);
                    let part = |f: &dyn Fn(&RawTurn) -> bool| acts.iter().filter(|a| f(&a.0)).map(|a| a.1 as f64).sum::<f64>() / all;
                    let top = acts.iter().max_by_key(|a| a.1).copied().unwrap();
                    let alike: Vec<_> = acts.iter().filter(|a| a.0.mv == real.mv && a.0.dash == real.dash && gun(&a.0) == gun(&real)).collect();
                    let same = alike.iter().find(|a| a.0 == real);
                    let its = same.or(alike.iter().max_by_key(|a| a.1));
                    text += &format!("{} {x} {} | {} {} {} {} | {} | {} | {:.3} {:.3} {:.3} {:.3} | {} {:.3} {:+.3} {:+.3} | {:+.3}\n", Path::new(w[0]).file_stem().unwrap().to_string_lossy().split('_').next().unwrap(), s.tick,
                        s.fighters[y].cd_dash, root.fighters[y].cd_dash, s.fighters[x].cd_dash, view.enemy.is_some() as u8, kind(&real), kind(&d.turn),
                        part(&|t| gun(t) == 1), part(&|t| gun(t) == 2), part(&|t| t.dash != DirIn::None), part(&|t| ends(t) < here),
                        if same.is_some() { 2 } else { its.is_some() as u8 }, its.map_or(0.0, |a| a.1 as f64 / all), its.map_or(f64::NAN, |a| a.2), top.2, value);
                }
            }
            sent_was(r.seed, x, real);
            prev = Some(real);
            e.step_events(&mut s, &turn.turns, &mut events);
        }
        let _ = out.lock().unwrap().write_all(text.as_bytes());
    }); });
    let _ = std::fs::remove_dir_all(&dir);
}
