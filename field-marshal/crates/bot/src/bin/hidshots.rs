//! hidshots LIST LINES NET.json LANES: our own shots of real games fired at a fighter out of sight, with the odds our picture gave each of a hit.
//! LIST: a line for each game, "bot version map opponent seat file" (seat 1 or 2). The game is seen again through our seat's eyes only, with the
//! turns really sent; LANES 1: with the shots into the lanes on offer. A line for each shot: version, map, game, tick, our tile after the step, its
//! true tile, tiles apart, ticks since it was last seen, did it hurt, off a wall, the odds in the picture (it takes the turn the search expects of it, then
//! stands), of them off a wall, the same odds were it known where it stands (the true position, the same turns expected), the weight of the guesses
//! on its true tile, within one tile, how far off the guesses are on average, and what the search seen again would do: 0 no shot, 1 the same shot,
//! 2 another shot; and the odds and the wall odds of its shot.
use marshal::policy::{decide, guess_states, sent_was, Playbook, PV_ORACLE, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::{can_see, View};
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::turn::AttackIn;
use victris_engine::{Engine, RawTurn, State};

/// Does the shot fighter `x` fires in the first tick of `turns` hurt the other, and did it turn at a wall before?
fn hurts(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize) -> Option<bool> {
    let (mut s, mut ev, mut mine, mut wall) = (*s, Vec::new(), None, false);
    for k in 0..14 {
        if s.result.is_some() { return None; }
        ev.clear();
        e.step_events(&mut s, &turns.get(k).copied().unwrap_or([RawTurn::IDLE; 2]), &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::ProjectileBounce { projectile, .. } if Some(*projectile) == mine => wall = true,
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return Some(wall); } },
                _ => {}
            }
        }
        if k == 0 && mine.is_none() { return None; }
    }
    None
}

/// The odds of a hit with `turn` over the positions, and of a hit off a wall.
fn odds(e: &Engine, over: &[(State, f32, Vec<(RawTurn, u32)>)], x: usize, turn: RawTurn) -> (f64, f64) {
    let (mut p, mut w, mut all) = (0.0, 0.0, 0.0);
    for (s, weight, theirs) in over {
        let idle = vec![(RawTurn::IDLE, 1)];
        let theirs = if theirs.iter().map(|t| t.1).sum::<u32>() == 0 { &idle } else { theirs };
        let sum: u32 = theirs.iter().map(|t| t.1).sum();
        all += *weight as f64;
        for (t, n) in theirs.iter().filter(|t| t.1 > 0) {
            let mut pair = [*t; 2];
            pair[x] = turn;
            if let Some(wall) = hurts(e, s, &[pair], x) {
                let q = *weight as f64 * *n as f64 / sum as f64;
                p += q;
                if wall { w += q; }
            }
        }
    }
    (p / all.max(1e-9), w / all.max(1e-9))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (lines, lanes): (u32, bool) = (a[1].parse().unwrap(), a[3] == "1");
    for l in std::fs::read_to_string(&a[0]).unwrap().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (version, map, x, f) = (w[1], w[2], w[4].parse::<usize>().unwrap() - 1, w[5]);
        let Ok(r) = parse_replay(&std::fs::read_to_string(f).unwrap()) else { continue };
        let e = &r.engine;
        let dir = std::env::temp_dir().join(format!("hidshots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(a[2].replace("MAP", map), dir.join(format!("{map}.json"))).unwrap();
        let mut b = Playbook::from_json("own", &json!({
            "tree_ms": 10_000_000, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
            "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir.to_string_lossy(), "tree_pv_weigh": 0.0,
            "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_unseen_lead": true, "tree_pv_unseen_frost": true, "tree_pv_unseen_lanes": lanes,
            "tree_pv_fog_timers": true, "track_shot_origin": true, "track_heard_shot": true, "track_healing": true, "track_unseen": true,
            "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000, "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"],
            "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
            "tree_iters": lines, "tree_pv_wide": 0.0, "tree_pv_wander": 1e-6, "tree_pv_wander_seed": x + 1,
        }));
        b.name = "own".into();
        PV_ORACLE.with(|o| *o.borrow_mut() = None);
        PV_TRUTH.with(|o| *o.borrow_mut() = None);
        let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
        let mut s = e.new_match(r.seed);
        let mut t = Tracker::for_engine(e.clone(), x, r.seed);
        (t.unseen_deeds, t.healing, t.shot_origin, t.heard_shot) = (true, true, true, true);
        let (mut prev, mut events, mut k, mut seen) = (None, Vec::new(), Since::new(x), -1);
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let game = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().split('_').next().unwrap().to_string();
        for i in 0..turns.len() {
            if s.result.is_some() { break; }
            let view = View::from_state(e, &s, x);
            let told: Vec<Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
            t.observe(&view, &told, prev);
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            k.look(&e.rules, &e.map, s.tick, p[x], Some(p[1 - x]));
            let sees = can_see(&e.rules, &e.map, p[0], p[1]);
            if sees { seen = s.tick; }
            let d = decide(&mut t, &view, &b);
            let turn = turns[i][x];
            let fires = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == gun) && s.fighters[x].cd_attack[gun] == 0;
            if !sees && fires(&turn) {
                let mut pair = [RawTurn::IDLE; 2];
                pair[x] = RawTurn { attack: AttackIn::None, ..turn };
                let mut n = s;
                e.step(&mut n, &pair);
                let (me, q) = (n.fighters[x].pos, p[1 - x]);
                let g = guess_states(r.seed, x);
                if !can_see(&e.rules, &e.map, me, q) && !g.is_empty() {
                    let real = hurts(e, &s, &turns[i..], x);
                    let all: f64 = g.iter().map(|v| v.1 as f64).sum();
                    let off = |v: &State| { let c = v.fighters[1 - x].pos; (c[0] - q[0]).abs().max((c[1] - q[1]).abs()) };
                    let near = |m: i32| g.iter().filter(|v| off(&v.0) <= m).map(|v| v.1 as f64).sum::<f64>() / all;
                    let far = g.iter().map(|v| v.1 as f64 * off(&v.0) as f64).sum::<f64>() / all;
                    let o = odds(e, &g, x, turn);
                    // where it really is, with the turns the likeliest guess nearest to it takes
                    let best = g.iter().min_by_key(|v| off(&v.0)).unwrap();
                    let z = odds(e, &[(s, 1.0, best.2.clone())], x, turn);
                    let again = if !fires(&d.turn) { 0 } else if d.turn == turn { 1 } else { 2 };
                    let c = if again > 0 { odds(e, &g, x, d.turn) } else { (0.0, 0.0) };
                    println!("{version} {map} {game} {} {},{} {},{} {} {} {} {} {:.3} {:.3} {:.3} {:.3} {:.3} {:.2} {again} {:.3} {:.3} {}", s.tick, me[0], me[1], q[0], q[1], (me[0] - q[0]).abs().max((me[1] - q[1]).abs()), s.tick - seen,
                        real.is_some() as u8, real.unwrap_or(false) as u8, o.0, o.1, z.0, near(0), near(1), far, c.0, c.1, g.len());
                }
            }
            sent_was(r.seed, x, turn);
            prev = Some(turn);
            e.step_events(&mut s, &turns[i], &mut events);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
