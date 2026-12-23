//! hitread: what every hit in recorded games came from. For each game file named on stdin (plain
//! JSON Lines), one line a tick with both fighters as they stand BEFORE the tick (tiles, hp,
//! state, waits, power-up), their turns, and one line a hit with the tick its weapon was used.
//!
//!   ls games/* | hitread [--dist 9] > ticks.jsonl
//!   hitread --clean [--map columns-21] < keys.jsonl > situations.jsonl
//!
//! `--clean` makes whole positions for `grow3 --situations` out of short ones: both fighters'
//! tiles, states, waits and power-up, on the map with no pads, no zone, nothing in the air and
//! nobody near death, so that the answer is what the two can do to each other and nothing else.
//! With `"line": [[ours, theirs], ..]` those turns are played first, and `f` in the answer has both
//! fighters as they stand after them.
//!
//! A fighter is written `[x, y, hp, state, free, step, dash, gun, push, frost, power]`: state 0
//! idle, 1 recovering, 2 stunned; free = ticks until it may act again; waits as the engine holds
//! them before the turn (0 = may do it now); power = ticks the power-up still lasts.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::state::{Fighter, NO_BUFF};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};

fn go(t: &RawTurn) -> i32 {
    match (t.mv, t.dash) {
        (DirIn::Dir(d), DirIn::None) => 1 + d as i32,
        (DirIn::None, DirIn::Dir(d)) => 9 + d as i32,
        _ => 0,
    }
}

/// A fighter as it is written, before turn `tick`; `arms`: the places of gun, push and frost.
fn short(f: &Fighter, tick: i32, arms: [usize; 3]) -> Value {
    let k = match f.state {
        FState::Idle => 0,
        FState::Stunned => 2,
        _ => 1,
    };
    let free = if k == 0 { 0 } else { f.state_end - tick };
    let power = if f.power_until == NO_BUFF { 0 } else { (f.power_until - tick + 1).max(0) };
    let [gun, push, frost] = arms.map(|a| f.cd_attack[a]);
    json!([f.pos[0], f.pos[1], f.hp, k, free, f.cd_move, f.cd_dash, gun, push, frost, power])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    if args.iter().any(|a| a == "--clean") {
        let map = args.iter().position(|a| a == "--map").map_or("columns-21", |i| args[i + 1].as_str());
        return clean(map, &mut out);
    }
    let dist: i32 = args.iter().position(|a| a == "--dist").and_then(|i| args[i + 1].parse().ok()).unwrap_or(9);
    for path in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut text = String::new();
        if std::fs::File::open(&path).and_then(|mut f| f.read_to_string(&mut text)).is_err() {
            continue;
        }
        let r = match parse_replay(&text) {
            Ok(r) => r,
            Err(m) => {
                eprintln!("{path}: {m}");
                continue;
            }
        };
        let e = &r.engine;
        let slot = |n: &str| e.rules.attack_index(n).unwrap() as usize;
        let (gun, push, frost) = (slot("ranged"), slot("repulsor"), slot("frostburst"));
        let g = path.rsplit('/').next().unwrap().trim_end_matches(".jsonl").to_string();
        let mut s = e.new_match(r.seed);
        let mut ev = Vec::new();
        // shots by number: tick fired; blasts by number: tick thrown
        let mut born: HashMap<u32, i32> = HashMap::new();
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let b = s;
            e.step_events(&mut s, &t.turns, &mut ev);
            for x in &ev {
                match x {
                    Event::ProjectileSpawn { projectile, .. } => drop(born.insert(*projectile, b.tick)),
                    Event::AreaSpawn { area, .. } => drop(born.insert(*area, b.tick)),
                    _ => {}
                }
            }
            let near = chebyshev(b.fighters[0].pos, b.fighters[1].pos) <= dist;
            if near {
                let f: Vec<Value> = b
                    .fighters
                    .iter()
                    .map(|f| short(f, b.tick, [gun, push, frost]))
                    .collect();
                let turns: Vec<Value> = t
                    .turns
                    .iter()
                    .map(|t| match t.attack {
                        AttackIn::Named { attack, target } => {
                            let p = if let TargetIn::Tile(p) = target { p } else { [-1, -1] };
                            json!([go(t), if attack as usize == gun { 1 } else if attack as usize == push { 2 } else { 3 }, p[0], p[1]])
                        }
                        _ => json!([go(t), 0]),
                    })
                    .collect();
                let air: Vec<Value> = b.projectiles().iter().map(|p| json!([p.owner, p.pos[0], p.pos[1]])).collect();
                let ice: Vec<Value> = b.areas().iter().map(|a| json!([a.owner, a.pos[0], a.pos[1], a.explodes_tick - b.tick])).collect();
                let pads: Vec<i32> = b.pads[..e.map.pads.len()].iter().map(|p| p.available as i32).collect();
                let saw = can_see(&e.rules, &e.map, b.fighters[0].pos, b.fighters[1].pos) as i32;
                let _ = writeln!(out, "{}", json!({"g": g, "t": b.tick, "f": f, "u": turns, "air": air, "ice": ice, "pads": pads, "zr": b.zone_radius, "saw": saw}));
            }
            // hits: who, on whom, hp, with what, and the tick the weapon was used
            let mut i = 0;
            while i < ev.len() {
                let (by, on, hp, what, at) = match &ev[i] {
                    Event::Hit { attacker, target, attack, damage, ricochet } => {
                        let k = *attack as usize;
                        // a shot's or a blast's end is told beside its hit
                        let at = if k == push {
                            b.tick
                        } else if k == gun {
                            let id = b.projectiles().iter().chain(s.projectiles()).map(|p| p.id).chain(ev.iter().filter_map(|x| if let Event::ProjectileSpawn { projectile, .. } = x { Some(*projectile) } else { None }));
                            let ended: Vec<u32> = ev.iter().filter_map(|x| if let Event::ProjectileEnd { projectile, reason, .. } = x { (*reason == "hit").then_some(*projectile) } else { None }).collect();
                            let own = |id: u32| {
                                b.projectiles().iter().any(|p| p.id == id && p.owner + 1 == *attacker)
                                    || ev.iter().any(|x| matches!(x, Event::ProjectileSpawn { projectile, owner, .. } if *projectile == id && owner == attacker))
                            };
                            drop(id);
                            ended.iter().filter(|id| own(**id)).filter_map(|id| born.get(id)).max().copied().unwrap_or(-1)
                        } else {
                            ev.iter().filter_map(|x| if let Event::AreaExplode { area, owner, .. } = x { (owner == attacker).then(|| born.get(area).copied()).flatten() } else { None }).max().unwrap_or(-1)
                        };
                        let name = if k == gun { if *ricochet { "bounce" } else { "shot" } } else if k == push { "push" } else { "frost" };
                        (*attacker, *target, *damage, name, at)
                    }
                    Event::WallSlam { attacker, target, damage } => (*attacker, *target, *damage, "slam", b.tick),
                    Event::Collision { attacker, fighters, damage } => (*attacker, if fighters[0] == *attacker { fighters[1] } else { fighters[0] }, *damage, "bump", b.tick),
                    Event::ZoneDamage { fighter, damage } => (0, *fighter, *damage, "zone", b.tick),
                    _ => {
                        i += 1;
                        continue;
                    }
                };
                let _ = writeln!(out, "{}", json!({"g": g, "hit": b.tick, "by": by, "on": on, "hp": hp, "what": what, "at": at, "both": what == "bump"}));
                i += 1;
            }
        }
        let _ = writeln!(out, "{}", json!({"g": g, "end": s.tick, "bots": r.bots, "hp": [s.fighters[0].hp, s.fighters[1].hp], "alive": [s.fighters[0].alive, s.fighters[1].alive], "dealt": [s.fighters[0].damage_dealt, s.fighters[1].damage_dealt]}));
    }
}

fn clean(map: &str, out: &mut impl Write) {
    let e = Engine::shipped(map);
    let slot = |n: &str| e.rules.attack_index(n).unwrap() as usize;
    let (gun, push, frost) = (slot("ranged"), slot("repulsor"), slot("frostburst"));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&line).expect("a line of JSON");
        let mut s: State = e.new_match(1);
        s.tick = 30;
        for p in s.pads.iter_mut() {
            (p.available, p.respawn_tick) = (false, 100_000);
        }
        for (i, f) in s.fighters.iter_mut().enumerate() {
            let n: Vec<i32> = v["f"][i].as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect();
            f.pos = [n[0], n[1]];
            f.hp = 130;
            f.state = [FState::Idle, FState::Recovering, FState::Stunned][n[3] as usize];
            f.state_end = if n[3] == 0 { 0 } else { s.tick + n[4] };
            (f.cd_move, f.cd_dash) = (n[5], n[6]);
            (f.cd_attack[gun], f.cd_attack[push], f.cd_attack[frost]) = (n[7], n[8], n[9]);
            f.power_until = if n[10] > 0 { s.tick + n[10] - 1 } else { NO_BUFF };
        }
        for turns in v["line"].as_array().into_iter().flatten() {
            let turns = [0, 1].map(|i| RawTurn::from_json(turns.get(i), &e.rules));
            e.step(&mut s, &turns);
        }
        let mut text = String::new();
        e.state_json(&s, &mut text);
        let state: Value = serde_json::from_str(&text).unwrap();
        let mut o = json!({"map": map, "g": v["id"], "t": s.tick, "x": 0, "state": state});
        if v.get("line").is_some() {
            o["f"] = [0, 1].map(|i| short(&s.fighters[i], s.tick, [gun, push, frost])).to_vec().into();
        }
        let _ = writeln!(out, "{}", o);
    }
}
