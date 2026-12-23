//! gapwhy MAP NET LINES THREADS FILES...: which part of our picture of an opponent out of sight is wrong, and what does each part cost? Real games
//! (replays), seen through each seat's eyes with the turns really sent, the mends on. At every turn out of sight: the likeliest guess of the search
//! against the true position. For each part (its tile, hp, guns, ...): how far the network's value moves when that part alone is taken from the guess
//! and all else is true, and when that part alone of the guess is put right.
use marshal::policy::{decide, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::{Since, State};

const PARTS: [&str; 19] = ["tile", "hp", "guns", "dash and step", "power-up", "pads", "its shots in the air", "its frost on the ground", "time in the zone",
    "pads and hp", "health: gone, thought there", "health: there, thought gone", "health: back at another time", "power: any", "pads, hp and tile", "its dash", "its step", "stunned or dashing", "our own side"];

/// `s` with one part of the picture of fighter `o` as in `from`.
fn with(s: &State, from: &State, o: usize, part: usize, kinds: &[bool]) -> State {
    let mut t = *s;
    // (the pads one by one: `truth` is the one of the two that is not the guess, told by `kinds` of 2 more)
    if part >= 10 && part <= 13 {
        let guess_is_from = kinds[kinds.len() - 1];
        for i in 0..kinds.len() - 1 {
            let (g, r) = if guess_is_from { (from.pads[i], s.pads[i]) } else { (s.pads[i], from.pads[i]) };
            let this = match (kinds[i], g.available, r.available) { (true, ..) => 13, (_, true, false) => 10, (_, false, true) => 11, _ => 12 };
            if this == part { t.pads[i] = from.pads[i]; }
        }
        return t;
    }
    let (a, b) = (&mut t.fighters[o], &from.fighters[o]);
    match part {
        0 => a.pos = b.pos,
        1 => a.hp = b.hp,
        2 => a.cd_attack = b.cd_attack,
        3 => (a.cd_dash, a.cd_move, a.state, a.state_end) = (b.cd_dash, b.cd_move, b.state, b.state_end),
        4 => a.power_until = b.power_until,
        5 => t.pads = from.pads,
        6 => (t.projectiles, t.n_projectiles) = (from.projectiles, from.n_projectiles),
        7 => (t.areas, t.n_areas) = (from.areas, from.n_areas),
        8 => a.ticks_outside = b.ticks_outside,
        9 => { a.hp = b.hp; t.pads = from.pads; }
        15 => a.cd_dash = b.cd_dash,
        16 => a.cd_move = b.cd_move,
        17 => { a.state = b.state; if b.state != victris_engine::state::FState::Idle { a.state_end = b.state_end; } }
        18 => t.fighters[1 - o] = from.fighters[1 - o],
        _ => { (a.hp, a.pos) = (b.hp, b.pos); t.pads = from.pads; }
    }
    t
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, lines, threads): (&str, u32, usize) = (&a[0], a[2].parse().unwrap(), a[3].parse().unwrap());
    let net = PvNet::load(Path::new(&a[1])).unwrap();
    let dir = std::env::temp_dir().join(format!("gapwhy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&a[1], dir.join(format!("{map}.json"))).unwrap();
    let files = &a[4..];
    let next = AtomicUsize::new(0);
    // turns; |guess - true|; its square; loss of the guess and of the truth against the result; then for each part: wrong at all, |moved| when it
    // alone is wrong, |left| when it alone is put right, loss when it alone is wrong
    let sums: Mutex<Vec<f64>> = Mutex::new(vec![0.0; 6 + 4 * PARTS.len()]);
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| while let Some(f) = files.get(next.fetch_add(1, Relaxed)) {
        let Ok(r) = parse_replay(&std::fs::read_to_string(f).unwrap()) else { continue };
        let e = &r.engine;
        let Some(end) = &r.result else { continue };
        if e.map.name != map { continue; }
        for i in 0..2 {
            let sign = if i == 0 { 1.0 } else { -1.0 };
            let z = match end.winner { Some(1) => 1.0, Some(2) => 0.0, _ => 0.5 };
            let z = if i == 0 { z } else { 1.0 - z };
            let mut b = Playbook::from_json("own", &json!({
                "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
                "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
                "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true,
                "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": [map],
                "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": [map],
                "tree_iters": lines, "tree_pv_fog_timers": true, "track_shot_origin": true,
            }));
            b.name = "own".into();
            let mut s = e.new_match(r.seed);
            let mut t = Tracker::for_engine(e.clone(), i, r.seed);
            (t.unseen_deeds, t.healing, t.shot_origin) = (true, true, true);
            let (mut prev, mut events, mut k) = (None, Vec::new(), Since::new(i));
            let mut n = vec![0.0; 6 + 4 * PARTS.len()];
            for turn in &r.ticks {
                if s.result.is_some() { break; }
                let view = View::from_state(e, &s, i);
                let told: Vec<Value> = visible_events(e, &s, i, &events).iter().map(|x| x.to_json(e)).collect();
                t.observe(&view, &told, prev);
                let p = [s.fighters[0].pos, s.fighters[1].pos];
                k.look(&e.rules, &e.map, s.tick, p[i], Some(p[1 - i]));
                LAST_ROOT.with(|l| *l.borrow_mut() = None);
                decide(&mut t, &view, &b);
                if can_see(&e.rules, &e.map, p[0], p[1]) == std::env::var("INSIGHT").is_ok() {
                    if let Some(g) = LAST_ROOT.with(|l| l.borrow().as_ref().map(|l| l.root)) {
                        let mut truth = s;
                        truth.since = k;
                        let v = |s: &State| net.eval(e, s).v0 as f64 * sign;
                        let loss = |v: f64| { let p = ((1.0 + v) / 2.0).clamp(1e-4, 1.0 - 1e-4); -(z * p.ln() + (1.0 - z) * (1.0 - p).ln()) };
                        let (vg, vt) = (v(&g), v(&truth));
                        for (n, x) in n.iter_mut().zip([1.0, (vg - vt).abs(), (vg - vt).powi(2), loss(vg), loss(vt), vg - vt]) { *n += x; }
                        for j in 0..PARTS.len() {
                            let mut kinds: Vec<bool> = e.map.pads.iter().map(|d| d.kind == victris_engine::map::PadKind::Power).collect();
                            kinds.push(true);
                            let w = with(&truth, &g, 1 - i, j, &kinds);
                            let vw = if w == truth { vt } else { v(&w) };
                            *kinds.last_mut().unwrap() = false;
                            let right = with(&g, &truth, 1 - i, j, &kinds);
                            let vr = if right == g { vg } else { v(&right) };
                            for (m, x) in [(w != truth) as u8 as f64, (vw - vt).abs(), (vr - vt).abs(), loss(vw)].into_iter().enumerate() { n[6 + 4 * j + m] += x; }
                        }
                    }
                }
                marshal::policy::sent_was(r.seed, i, turn.turns[i]);
                prev = Some(turn.turns[i]);
                e.step_events(&mut s, &turn.turns, &mut events);
            }
            marshal::policy::pv_forget();
            victris_engine::pvsearch::forget_reads();
            sums.lock().unwrap().iter_mut().zip(n).for_each(|(a, b)| *a += b);
        }
    }); });
    let _ = std::fs::remove_dir_all(&dir);
    let n = sums.into_inner().unwrap();
    let of = |k: usize| n[k] / n[0];
    println!("{map}: {} turns; the guess's value is off the truth's by {:.4} (mean {:+.4}, root of the squares {:.4}); loss against the result: guess {:.4}, truth {:.4}", n[0], of(1), of(5), of(2).sqrt(), of(3), of(4));
    for (j, p) in PARTS.iter().enumerate() {
        println!("  {p:>24}: wrong in {:5.1}%; alone wrong moves the value by {:.4}, costs {:+.4} of loss; alone put right leaves {:.4} (of {:.4})", 100.0 * of(6 + 4 * j), of(7 + 4 * j), of(9 + 4 * j) - of(4), of(8 + 4 * j), of(1));
    }
}
