//! shotsee: who shoots at whom unseen, and what those shots are worth, measured on ladder replays.
//!
//!   shotsee --bots A,B [--versus X,Y*] <replay dir or files>...
//!
//! For every game of a counted bot it splits each side's ranged shots by whether the shooter could
//! see the other fighter on the tick it fired (sight radius and line of sight, as the server rules
//! it), and counts the hits each kind of shot made, direct and by ricochet. It also counts the
//! ticks each side stood in the other's sight, so a gap in shots fired can be read against a gap
//! in chances to fire.

use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if path.to_string_lossy().ends_with(".jsonl.gz") {
        out.push(path.to_path_buf());
    }
}

#[derive(Default, Clone, Copy)]
struct Side {
    shots_seen: u64,
    shots_unseen: u64,
    hits_seen: u64,
    hits_unseen: u64,
    dmg_seen: i64,
    dmg_unseen: i64,
    ricochet_hits: u64,
    ricochet_dmg: i64,
    ready_seen_ticks: u64,
    ready_seen_held: u64,
    dist_seen: u64,
    dist_unseen: u64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let bots: Option<Vec<String>> = opt("--bots").map(|s| s.split(',').map(str::to_string).collect());
    let versus: Option<Vec<String>> = opt("--versus").map(|s| s.split(',').map(str::to_string).collect());
    let is_versus = |name: &str| versus.as_ref().map(|v| v.iter().any(|p| p.strip_suffix('*').map(|pre| name.starts_with(pre)).unwrap_or(p == name))).unwrap_or(true);
    let mut files = Vec::new();
    let mut skip = false;
    for a in &args {
        if skip {
            skip = false;
            continue;
        }
        if a == "--bots" || a == "--versus" {
            skip = true;
            continue;
        }
        collect(Path::new(a), &mut files);
    }
    // [us, them]
    let mut side = [Side::default(); 2];
    let mut seen_ticks = 0u64;
    let mut all_ticks = 0u64;
    let mut games = 0u64;
    let mut cshots = [[0u64; 6]; 2];
    let mut chits = [[0u64; 6]; 2];
    let mut fshots = [[0u64; 6]; 2];
    // [moved twice running, same step both times, stood still, ticks] while the other sees them
    let mut persist = [[0u64; 4]; 2];
    // unseen shots by how far the aim was from where the target really stood (9 = 9+)
    let mut aim_err = [[0u64; 10]; 2];
    let mut fhits = [[0u64; 6]; 2];
    for path in &files {
        let mut text = String::new();
        if std::fs::File::open(path).map(|f| GzDecoder::new(f).read_to_string(&mut text)).is_err() {
            continue;
        }
        let Ok(replay) = parse_replay(&text) else { continue };
        let e = &replay.engine;
        let counted: Vec<bool> = (0..2)
            .map(|i| {
                bots.as_ref().map(|b| replay.bots.get(i).map(|n| b.contains(n)).unwrap_or(false)).unwrap_or(true)
                    && replay.bots.get(1 - i).map(|n| is_versus(n)).unwrap_or(false)
            })
            .collect();
        if !counted[0] && !counted[1] {
            continue;
        }
        let us = if counted[0] { 0 } else { 1 };
        let ranged = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap_or(0) as u8;
        games += 1;
        let mut s = e.new_match(replay.seed);
        let mut events = Vec::new();
        // projectile id -> (owner index, fired with the target in sight)
        let mut last_d = [[0i32; 2]; 2];
        let mut proj: HashMap<u32, (usize, bool, usize, Option<usize>)> = HashMap::new();
        for t in replay.ticks.iter() {
            if s.result.is_some() {
                break;
            }
            // class of a shot fired by x: target pinned (cannot step next tick) x distance bucket
            let class = |x: usize| {
                let o = &s.fighters[1 - x];
                let pinned = o.state != victris_engine::state::FState::Idle || o.cd_move > 1;
                let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos);
                (pinned as usize) * 3 + if d <= 2 { 0 } else if d <= 4 { 1 } else { 2 }
            };
            let cls = [class(0), class(1)];
            let mob = |x: usize| {
                (s.fighters[1 - x].cd_move.clamp(0, 2)) as usize
            };
            let mobs = [mob(0), mob(1)];
            let opp_pos = [s.fighters[1].pos, s.fighters[0].pos];
            let sees = |x: usize| can_see(&e.rules, &e.map, s.fighters[x].pos, s.fighters[1 - x].pos);
            let saw = [sees(0), sees(1)];
            let dist = chebyshev(s.fighters[0].pos, s.fighters[1].pos) as u64;
            all_ticks += 1;
            if saw[us] {
                seen_ticks += 1;
            }
            for x in 0..2 {
                if saw[x] && s.fighters[x].cd_attack[ranged as usize] <= 0 {
                    let k = if x == us { 0 } else { 1 };
                    side[k].ready_seen_ticks += 1;
                }
            }
            let before = [s.fighters[0].pos, s.fighters[1].pos];
            e.step_events(&mut s, &t.turns, &mut events);
            for x in 0..2 {
                let k = if x == us { 0 } else { 1 };
                let d = [s.fighters[x].pos[0] - before[x][0], s.fighters[x].pos[1] - before[x][1]];
                if saw[1 - x] && s.fighters[x].state == victris_engine::state::FState::Idle {
                    if d != [0, 0] && last_d[x] != [0, 0] {
                        persist[k][0] += 1;
                        if d == last_d[x] {
                            persist[k][1] += 1;
                        }
                    }
                    if d == [0, 0] {
                        persist[k][2] += 1;
                    }
                    persist[k][3] += 1;
                }
                if d != [0, 0] { last_d[x] = d; }
            }
            let mut fired = [false; 2];
            let mut led = [false; 2];
            for ev in &events {
                if let Event::Attack { fighter, attack, target } = ev {
                    if *attack == ranged {
                        let x = *fighter as usize - 1;
                        led[x] = *target != opp_pos[x];
                        if !saw[x] {
                            let k = if x == us { 0 } else { 1 };
                            let err = chebyshev(*target, opp_pos[x]).min(9) as usize;
                            aim_err[k][err] += 1;
                        }
                    }
                }
            }
            for ev in &events {
                match ev {
                    Event::Attack { fighter, attack, .. } if *attack == ranged => {
                        let x = *fighter as usize - 1;
                        fired[x] = true;
                        let k = if x == us { 0 } else { 1 };
                        if saw[x] {
                            side[k].shots_seen += 1;
                            side[k].dist_seen += dist;
                        } else {
                            side[k].shots_unseen += 1;
                            side[k].dist_unseen += dist;
                        }
                    }
                    Event::ProjectileSpawn { projectile, owner, attack, .. } if *attack == ranged => {
                        let x = *owner as usize - 1;
                        let fc = if saw[x] && cls[x] % 3 != 0 && cls[x] < 3 { Some((led[x] as usize) * 3 + mobs[x]) } else { None };
                        proj.insert(*projectile, (x, saw[x], cls[x], fc));
                        if saw[x] {
                            let k = if x == us { 0 } else { 1 };
                            cshots[k][cls[x]] += 1;
                            if let Some(f) = fc {
                                fshots[k][f] += 1;
                            }
                        }
                    }
                    Event::Hit { attacker, attack, damage, ricochet, .. } if *attack == ranged && *ricochet => {
                        let x = *attacker as usize - 1;
                        let k = if x == us { 0 } else { 1 };
                        side[k].ricochet_hits += 1;
                        side[k].ricochet_dmg += *damage as i64;
                    }
                    _ => {}
                }
            }
            // credit hits to the shot that made them: a Hit comes in the same tick as the
            // projectile's end with reason "hit"
            let mut hit_dmg: [i64; 2] = [0; 2];
            for ev in &events {
                if let Event::Hit { attacker, attack, damage, .. } = ev {
                    if *attack == ranged {
                        hit_dmg[*attacker as usize - 1] += *damage as i64;
                    }
                }
            }
            for ev in &events {
                if let Event::ProjectileEnd { projectile, reason, .. } = ev {
                    if let Some((x, seen, c, fc)) = proj.remove(projectile) {
                        if *reason == "hit" {
                            let k = if x == us { 0 } else { 1 };
                            if seen {
                                chits[k][c] += 1;
                            }
                            if let Some(f) = fc {
                                fhits[k][f] += 1;
                            }
                            let d = std::mem::take(&mut hit_dmg[x]);
                            if seen {
                                side[k].hits_seen += 1;
                                side[k].dmg_seen += d;
                            } else {
                                side[k].hits_unseen += 1;
                                side[k].dmg_unseen += d;
                            }
                        }
                    }
                }
            }
            let _ = fired;
        }
    }
    let g = games.max(1) as f64;
    println!("{games} games; {:.0}% of ticks with the two in sight of each other ({:.0} ticks a game)", 100.0 * seen_ticks as f64 / all_ticks.max(1) as f64, seen_ticks as f64 / g);
    println!("per game              us     them");
    let row = |name: &str, f: &dyn Fn(&Side) -> f64| println!("{name:<20}{:>6.1}{:>9.1}", f(&side[0]), f(&side[1]));
    row("shots in sight", &|s| s.shots_seen as f64 / g);
    row("shots unseen", &|s| s.shots_unseen as f64 / g);
    row("hits in sight", &|s| s.hits_seen as f64 / g);
    row("hits unseen", &|s| s.hits_unseen as f64 / g);
    row("dmg in sight", &|s| s.dmg_seen as f64 / g);
    row("dmg unseen", &|s| s.dmg_unseen as f64 / g);
    row("ricochet hits", &|s| s.ricochet_hits as f64 / g);
    row("ricochet dmg", &|s| s.ricochet_dmg as f64 / g);
    row("hit% in sight", &|s| 100.0 * s.hits_seen as f64 / s.shots_seen.max(1) as f64);
    row("hit% unseen", &|s| 100.0 * s.hits_unseen as f64 / s.shots_unseen.max(1) as f64);
    row("dist in sight", &|s| s.dist_seen as f64 / s.shots_seen.max(1) as f64);
    row("dist unseen", &|s| s.dist_unseen as f64 / s.shots_unseen.max(1) as f64);
    row("ready+sight ticks", &|s| s.ready_seen_ticks as f64 / g);
    println!("in-sight shots by target state and distance: shots a game / hit%  (us | them)");
    for c in 0..6 {
        let name = format!("{} d{}", if c >= 3 { "pinned" } else { "free  " }, ["1-2", "3-4", "5+ "][c % 3]);
        println!("{name:<14}{:>6.1} {:>4.0}% | {:>6.1} {:>4.0}%", cshots[0][c] as f64 / g, 100.0 * chits[0][c] as f64 / cshots[0][c].max(1) as f64, cshots[1][c] as f64 / g, 100.0 * chits[1][c] as f64 / cshots[1][c].max(1) as f64);
    }
    println!("in the other's sight: same step as last tick {:.0}% | {:.0}%;  standing still {:.0}% | {:.0}%", 100.0 * persist[0][1] as f64 / persist[0][0].max(1) as f64, 100.0 * persist[1][1] as f64 / persist[1][0].max(1) as f64, 100.0 * persist[0][2] as f64 / persist[0][3].max(1) as f64, 100.0 * persist[1][2] as f64 / persist[1][3].max(1) as f64);
    for k in 0..2 {
        let tot: u64 = aim_err[k].iter().sum();
        let pc: Vec<String> = aim_err[k].iter().map(|&v| format!("{:.0}", 100.0 * v as f64 / tot.max(1) as f64)).collect();
        println!("unseen shots' aim off by 0..9+ tiles ({}): {}%", ["us", "them"][k], pc.join(" "));
    }
    println!("free in-sight shots at distance 3+: aimed at / led, by the target's move cooldown");
    for c in 0..6 {
        let name = format!("{} steps{}", if c >= 3 { "led   " } else { "direct" }, ["cd0", "cd1", "cd2"][c % 3]);
        println!("{name:<16}{:>6.1} {:>4.0}% | {:>6.1} {:>4.0}%", fshots[0][c] as f64 / g, 100.0 * fhits[0][c] as f64 / fshots[0][c].max(1) as f64, fshots[1][c] as f64 / g, 100.0 * fhits[1][c] as f64 / fshots[1][c].max(1) as f64);
    }
}
