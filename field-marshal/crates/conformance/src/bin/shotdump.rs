//! shotdump: one JSON line per ranged shot of every replay named on stdin, and one "game" line
//! per replay with its totals.
//!
//!   ls replays/*/*.jsonl.gz | shotdump > shots.jsonl
//!
//! A shot's line says what the shooter could see when it fired (sight at the start of the tick
//! and after both moved, line of sight, distance, ticks since it last saw the target), where
//! both stood before and after the move, and where it was aimed. A hit adds what the victim
//! could do about it: how many decisions it had with the shot in view, its state and move
//! cooldown, how long it had stood still, and how long since it last saw the shooter. Made for
//! the Dec 13 2026 review of shots fired out of sight; any tally is then a few lines of script.

use flate2::read::GzDecoder;
use serde_json::json;
use std::collections::HashMap;
use std::io::{BufRead, Read};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

struct Shot {
    row: serde_json::Value,
    owner: usize,
    first_vis: Option<i64>,
    bounced: bool,
}

fn main() {
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(path) = line else { continue };
        let path = path.trim().to_string();
        if path.is_empty() {
            continue;
        }
        let mut text = String::new();
        if std::fs::File::open(&path).map(|f| GzDecoder::new(f).read_to_string(&mut text)).is_err() {
            continue;
        }
        let Ok(replay) = parse_replay(&text) else { continue };
        let e = &replay.engine;
        let ranged = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap_or(0) as u8;
        let id = std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().replace(".jsonl.gz", "")).unwrap_or_default();
        let mut s = e.new_match(replay.seed);
        let mut events = Vec::new();
        let mut shots: Vec<Shot> = Vec::new();
        let mut live: HashMap<u32, usize> = HashMap::new();
        let mut last_saw = [-1i64; 2];
        let mut last_moved = [0i64; 2];
        let mut dmg = [[0i64; 6]; 2]; // by attacker: ranged, frost, repulsor, slam, collision, zone(on other)
        let (mut ticks, mut sight_ticks) = (0i64, 0i64);
        let mut ready_sight = [0i64; 2];
        let mut ready_ticks = [0i64; 2];
        let mut pads = [[0i64; 2]; 2];
        for t in replay.ticks.iter() {
            if s.result.is_some() {
                break;
            }
            let tick = t.tick;
            let pos = [s.fighters[0].pos, s.fighters[1].pos];
            let saw = [can_see(&e.rules, &e.map, pos[0], pos[1]), can_see(&e.rules, &e.map, pos[1], pos[0])];
            let los = e.map.has_line_of_sight(pos[0], pos[1]);
            let dist = chebyshev(pos[0], pos[1]);
            ticks += 1;
            if saw[0] {
                sight_ticks += 1;
            }
            for x in 0..2 {
                if saw[x] {
                    last_saw[x] = tick;
                }
                if s.fighters[x].cd_attack[ranged as usize] <= 0 {
                    ready_ticks[x] += 1;
                    if saw[x] {
                        ready_sight[x] += 1;
                    }
                }
            }
            let pre = [s.fighters[0], s.fighters[1]];
            let powered = [s.fighters[0].power_until >= s.tick, s.fighters[1].power_until >= s.tick];
            e.step_events(&mut s, &t.turns, &mut events);
            let post = [s.fighters[0].pos, s.fighters[1].pos];
            let saw_after = [can_see(&e.rules, &e.map, post[0], post[1]), can_see(&e.rules, &e.map, post[1], post[0])];
            let mut aim = [None, None];
            for ev in &events {
                match ev {
                    Event::Attack { fighter, attack, target } if *attack == ranged => aim[*fighter as usize - 1] = Some(*target),
                    Event::Pickup { fighter, kind, .. } => {
                        let k = if kind.name() == "power" { 0 } else { 1 };
                        pads[*fighter as usize - 1][k] += 1;
                    }
                    Event::WallSlam { attacker, damage, .. } => dmg[*attacker as usize - 1][3] += *damage as i64,
                    Event::Collision { attacker, damage, .. } => dmg[*attacker as usize - 1][4] += *damage as i64,
                    Event::ZoneDamage { fighter, damage } => dmg[2 - *fighter as usize][5] += *damage as i64,
                    Event::Hit { attacker, attack, damage, .. } => {
                        let name = e.rules.attacks[*attack as usize].name.as_str();
                        let k = if name == "ranged" { 0 } else if name == "frostburst" { 1 } else { 2 };
                        dmg[*attacker as usize - 1][k] += *damage as i64;
                    }
                    _ => {}
                }
            }
            for ev in &events {
                match ev {
                    Event::ProjectileSpawn { projectile, owner, attack, .. } if *attack == ranged => {
                        let x = *owner as usize - 1;
                        let hidden_for = if saw[x] { 0 } else if last_saw[x] < 0 { 9999 } else { tick - last_saw[x] };
                        let a = aim[x].unwrap_or(pos[1 - x]);
                        let row = json!({
                            "game": id, "map": e.map.name, "shooter": replay.bots.get(x), "victim": replay.bots.get(1 - x),
                            "x": x, "tick": tick, "spos": pos[x], "tpos": pos[1 - x], "tpos_after": post[1 - x], "spos_after": post[x], "aim": a,
                            "saw": saw[x], "saw_after": saw_after[x], "los": los, "dist": dist, "hidden_for": hidden_for,
                            "powered": powered[x], "aim_err": chebyshev(a, pos[1 - x]),
                            "v_saw_s": saw[1 - x],
                        });
                        live.insert(*projectile, shots.len());
                        shots.push(Shot { row, owner: x, first_vis: None, bounced: false });
                    }
                    Event::ProjectileBounce { projectile, .. } => {
                        if let Some(i) = live.get(projectile) {
                            shots[*i].bounced = true;
                        }
                    }
                    _ => {}
                }
            }
            let mut hit_dmg: [i64; 2] = [0; 2];
            let mut hits_n: [i64; 2] = [0; 2];
            for ev in &events {
                if let Event::Hit { attacker, attack, damage, .. } = ev {
                    if *attack == ranged {
                        hit_dmg[*attacker as usize - 1] += *damage as i64;
                        hits_n[*attacker as usize - 1] += 1;
                    }
                }
            }
            for ev in &events {
                if let Event::ProjectileEnd { projectile, reason, pos: ppos } = ev {
                    if let Some(i) = live.remove(projectile) {
                        let sh = &mut shots[i];
                        let x = sh.owner;
                        let v = 1 - x;
                        sh.row["end"] = json!(reason);
                        sh.row["end_tick"] = json!(tick);
                        if *reason == "hit" {
                            let n = hits_n[x].max(1);
                            let d = hit_dmg[x] / n;
                            hit_dmg[x] -= d;
                            hits_n[x] -= 1;
                            let warn = sh.first_vis.map(|f| tick - f + 1).unwrap_or(0);
                            let v_hidden = if saw[v] { 0 } else if last_saw[v] < 0 { 9999 } else { tick - last_saw[v] };
                            sh.row["hit"] = json!({
                                "dmg": d, "bounced": sh.bounced, "warn": warn, "pos": ppos,
                                "v_state": format!("{:?}", pre[v].state), "v_cd_move": pre[v].cd_move,
                                "v_still_for": tick - last_moved[v], "v_moved": post[v] != pos[v], "v_pos": pos[v], "v_pos_after": post[v],
                                "v_hidden_for": v_hidden, "v_powered": powered[v], "s_powered": powered[x],
                                "s_pos": pos[x], "dist": dist,
                            });
                        }
                    }
                }
            }
            for x in 0..2 {
                if post[x] != pos[x] {
                    last_moved[x] = tick + 1;
                }
            }
            // which of the flying shots the victim is shown at the start of the next tick
            for p in s.projectiles() {
                if let Some(i) = live.get(&p.id) {
                    let sh = &mut shots[*i];
                    if sh.first_vis.is_none() && can_see(&e.rules, &e.map, s.fighters[1 - sh.owner].pos, p.pos) {
                        sh.first_vis = Some(tick + 1);
                    }
                }
            }
        }
        for sh in &shots {
            println!("{}", sh.row);
        }
        let winner = s.result.as_ref().map(|r| format!("{:?}", r));
        println!(
            "{}",
            json!({"type": "game", "game": id, "map": e.map.name, "bots": replay.bots, "ticks": ticks, "sight_ticks": sight_ticks,
                   "ready_sight": ready_sight, "ready_ticks": ready_ticks, "dmg": dmg, "pads": pads, "hp": [s.fighters[0].hp, s.fighters[1].hp], "result": winner})
        );
    }
}
