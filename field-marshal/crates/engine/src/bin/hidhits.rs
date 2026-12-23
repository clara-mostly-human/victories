//! hidhits: in arena replays, what a named playbook and its opponent lose hp to and what they
//! fire, by how long the two fighters have been out of each other's sight.
//!
//!   hidhits --bot A <replay dir or .jsonl files>...
//!
//! Every tick is put in one of five kinds by the state at its start: in sight; just out (in
//! sight, and out of sight at some tick in the last five); hidden for 1-5 ticks, 6-10 ticks,
//! 11 ticks or more. Per kind it prints the hp a game each side loses by what hit it, and the
//! attacks a game each side starts, and what is not a hit: zone damage, health pads taken with
//! the hp they gave back (a pad taken near full hp gives little), power pads taken.

use std::path::{Path, PathBuf};
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if path.to_string_lossy().ends_with(".jsonl") {
        out.push(path.to_path_buf());
    }
}

const KINDS: [&str; 5] = ["in sight", "just out", "hidden 1-5", "hidden 6-10", "hidden 11+"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bot = args.iter().position(|a| a == "--bot").and_then(|i| args.get(i + 1)).cloned().unwrap_or_else(|| "A".into());
    let mut files = Vec::new();
    let mut skip = false;
    for a in &args {
        if skip {
            skip = false;
            continue;
        }
        if a == "--bot" {
            skip = true;
            continue;
        }
        collect(Path::new(a), &mut files);
    }
    // [kind of tick][side: 0 the named playbook, 1 its opponent][what: the rules' attacks, then slam, collision]
    let mut lost = [[[0f64; 8]; 2]; 5];
    let mut made = [[[0f64; 8]; 2]; 5];
    // [kind of tick][side][zone damage, health pads, hp healed, power pads]
    let mut other = [[[0f64; 4]; 2]; 5];
    let mut ticks = [0u64; 5];
    let mut names: Vec<String> = Vec::new();
    let mut games = 0u32;
    // shots fired while neither saw the other: [side hit][fired, hits, hp], hits by ticks since; and by game what each side lost to them
    let (mut blind, mut after, mut each) = ([[0f64; 3]; 2], [[0u32; 8]; 2], Vec::new());
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let Ok(replay) = parse_replay(&text) else { continue };
        let Some(me) = replay.bots.iter().position(|n| *n == bot) else { continue };
        let e = &replay.engine;
        if names.is_empty() {
            names = e.rules.attacks.iter().map(|a| a.name.clone()).collect();
            names.push("wall slam".into());
            names.push("collision".into());
        }
        let n = e.rules.attacks.len().min(6);
        games += 1;
        let mut s = e.new_match(replay.seed);
        let mut events = Vec::new();
        // ticks in a row out of sight, and ticks since the two last could not see each other
        let (mut out, mut since) = (0u32, 1000u32);
        let (mut flying, mut took): (Vec<(u32, u8, i32)>, [f64; 2]) = (Vec::new(), [0.0; 2]);
        let side = |fighter: u8| if fighter as usize - 1 == me { 0 } else { 1 };
        for t in replay.ticks.iter() {
            if s.result.is_some() {
                break;
            }
            let seen = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if seen {
                out = 0;
                since += 1;
            } else {
                out += 1;
                since = 0;
            }
            let kind = if seen {
                if since <= 5 { 1 } else { 0 }
            } else if out <= 5 {
                2
            } else if out <= 10 {
                3
            } else {
                4
            };
            ticks[kind] += 1;
            let hp = [s.fighters[0].hp, s.fighters[1].hp];
            e.step_events(&mut s, &t.turns, &mut events);
            for ev in &events {
                match ev {
                    Event::ProjectileSpawn { projectile, owner, .. } if !seen => {
                        blind[1 - side(*owner)][0] += 1.0;
                        flying.push((*projectile, *owner, s.tick));
                    }
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                        if let Some(f) = flying.iter().find(|f| f.0 == *projectile) {
                            let hp: i32 = events.iter().find_map(|x| match x {
                                Event::Hit { attacker, attack, damage, .. } if *attacker == f.1 && matches!(e.rules.attacks[*attack as usize].kind, victris_engine::rules::AttackKind::Projectile { .. }) => Some(*damage),
                                _ => None,
                            }).unwrap_or(0);
                            let x = 1 - side(f.1);
                            blind[x][1] += 1.0;
                            blind[x][2] += hp as f64;
                            took[x] += hp as f64;
                            after[x][((s.tick - f.2) as usize).min(7)] += 1;
                        }
                    }
                    Event::Hit { target, attack, damage, .. } => lost[kind][side(*target)][(*attack as usize).min(n - 1)] += *damage as f64,
                    Event::WallSlam { target, damage, .. } => lost[kind][side(*target)][n] += *damage as f64,
                    Event::Collision { fighters, damage, .. } => {
                        for f in fighters {
                            lost[kind][side(*f)][n + 1] += *damage as f64;
                        }
                    }
                    Event::ZoneDamage { fighter, damage } => other[kind][side(*fighter)][0] += *damage as f64,
                    Event::Pickup { fighter, kind: pad, .. } => match pad {
                        victris_engine::map::PadKind::Health => {
                            let amount = e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map(|h| h.amount).unwrap_or(0);
                            let room = (e.rules.max_hp - hp[*fighter as usize - 1]).max(0);
                            other[kind][side(*fighter)][1] += 1.0;
                            other[kind][side(*fighter)][2] += amount.min(room) as f64;
                        }
                        victris_engine::map::PadKind::Power => other[kind][side(*fighter)][3] += 1.0,
                    },
                    Event::Attack { fighter, attack, .. } => made[kind][side(*fighter)][(*attack as usize).min(n - 1)] += 1.0,
                    _ => {}
                }
            }
        }
        each.push(took);
    }
    let g = games.max(1) as f64;
    let mean = each.iter().map(|x| x[0] - x[1]).sum::<f64>() / g;
    let off = 1.96 * (each.iter().map(|x| (x[0] - x[1] - mean).powi(2)).sum::<f64>()).sqrt() / g;
    println!("shots fired while neither saw the other: {bot} lost {:.1} hp a game to them, its opponent {:.1}, {mean:+.1} +-{off:.1}; fired at it {:.1} / {:.1} a game, hits {:.3} / {:.3} a shot; by ticks since {:?} / {:?}", blind[0][2] / g, blind[1][2] / g, blind[0][0] / g, blind[1][0] / g, blind[0][1] / blind[0][0], blind[1][1] / blind[1][0], after[0], after[1]);
    println!("{games} games of {bot}; hp a game lost to each kind of hit, and attacks a game started, by kind of tick ({bot} / opponent)");
    for k in 0..5 {
        println!("== {} ({:.0} ticks a game)", KINDS[k], ticks[k] as f64 / g);
        let mut line = String::from("   lost: ");
        let (mut a, mut b) = (0.0, 0.0);
        for (i, name) in names.iter().enumerate() {
            line += &format!("{} {:.1} / {:.1}; ", name, lost[k][0][i] / g, lost[k][1][i] / g);
            a += lost[k][0][i];
            b += lost[k][1][i];
        }
        println!("{line}all {:.1} / {:.1}", a / g, b / g);
        let mut line = String::from("   started: ");
        for (i, name) in names.iter().enumerate().take(names.len().saturating_sub(2)) {
            line += &format!("{} {:.1} / {:.1}; ", name, made[k][0][i] / g, made[k][1][i] / g);
        }
        println!("{line}");
        let o = &other[k];
        println!(
            "   other: zone damage {:.1} / {:.1}; health pads {:.2} / {:.2}; hp healed {:.1} / {:.1}; power pads {:.2} / {:.2}",
            o[0][0] / g, o[1][0] / g, o[0][1] / g, o[1][1] / g, o[0][2] / g, o[1][2] / g, o[0][3] / g, o[1][3] / g
        );
    }
}
