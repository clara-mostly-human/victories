//! shots PACK HABITS DIR LIST OUT: every real gun shot and frost of the games in LIST, fired in sight of the other: how likely it
//! is to hit by where the other goes by habit (`shots`), what the best aim from there would have had, and whether it hit.
//! One line a shot, for finding how much of what the habits say really hits.

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::Crossing;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::wait_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::rules::AttackKind;
use victris_engine::shots::{far, FLIGHT};
use victris_engine::Engine;

/// How often a move into a shot it sees is taken beside its habits: all of these are worked out.
const EPS: [f32; 8] = [0.0, 0.02, 0.05, 0.1, 0.15, 0.25, 0.4, 1.0];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let facts = Facts::of(&e);
    let c = Crossing::new(&e, facts, &pack, serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap());
    let games: Vec<String> = std::fs::read_to_string(&args[3]).unwrap().lines().map(String::from).collect();
    let [_, frost] = far(&e);
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[4]).unwrap()));
    writeln!(out.lock().unwrap(), "game\tby\tat\tweapon\ttick\tdistance\tcan\tslowed\tpower\tseen\topen\tsaid\tbest\thit\t{}", EPS.iter().map(|k| format!("e{k}")).collect::<Vec<_>>().join("\t")).unwrap();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let names: Vec<&str> = f[2].split('|').collect();
                let Some(r) = std::fs::read_to_string(format!("{}/{}.jsonl", args[2], f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut s = r.engine.new_match(r.seed);
                // (the shot's id, its line so far, when it was fired)
                let mut rows: Vec<(i32, String, i32, String)> = Vec::new();
                let mut hits: Vec<(i32, i32)> = Vec::new();
                for turn in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let (mut n, mut events) = (s, Vec::new());
                    e.step_events(&mut n, &turn.turns, &mut events);
                    for ev in &events {
                        let (id, i, attack, target) = match *ev {
                            Event::ProjectileSpawn { attack, projectile, owner, target, .. } => (projectile, owner as usize - 1, attack as usize, target),
                            Event::AreaSpawn { area, owner, attack, pos, .. } => (area, owner as usize - 1, attack as usize, pos),
                            Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                                hits.push((projectile as i32, s.tick));
                                continue;
                            }
                            // (a frost hits who is in it; `Hit` does not name the area)
                            Event::AreaExplode { area, owner, ref tiles, .. } => {
                                if tiles.contains(&n.fighters[2 - owner as usize].pos) {
                                    hits.push((area as i32, s.tick));
                                }
                                continue;
                            }
                            _ => continue,
                        };
                        let o = &s.fighters[1 - i];
                        let from = n.fighters[i].pos;
                        if !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) || !n.fighters[1 - i].alive || from == o.pos {
                            continue;
                        }
                        let ticks = if attack == frost { 7 } else { FLIGHT };
                        let tg = c.target(&e, &s, 1 - i, ticks);
                        let odds = c.odds_from(&e, &s, 1 - i, c.m.place(c.m.tile_at(from)), &tg);
                        let danger = match e.rules.attacks[attack].kind {
                            AttackKind::Area { fuse, radius, .. } => c.bursts(&e.map, target, fuse, radius),
                            _ => c.flies(&e, attack, from, [target[0] - from[0], target[1] - from[1]]),
                        };
                        let by: Vec<f32> = EPS.iter().map(|eps| c.risk(&tg, &danger, &odds, None, *eps)).collect();
                        let best = c.aims(&e, attack, from, &tg).iter().map(|d| c.risk(&tg, &d.1, &odds, None, 0.2)).fold(0.0, f32::max);
                        let said = c.risk(&tg, &danger[..1].to_vec(), &odds, None, 1.0);
                        let w = wait_of(&s, 1 - i);
                        let can = (o.cd_move <= 0) as i32 + 2 * (o.cd_dash <= 0) as i32;
                        let known = c.m.waits.contains(&w);
                        let open = 0;
                        let row = format!("{}\t{}\t{}\t{}\t{}\t{}\t{can}\t{}\t{}\t{}\t{open}\t{said:.4}\t{best:.4}", f[0], names[i], names[1 - i], e.rules.attacks[attack].name, s.tick, chebyshev(from, o.pos), !known as i32, (s.fighters[i].power_until >= s.tick) as i32, can_see(&e.rules, &e.map, from, n.fighters[1 - i].pos) as i32);
                        rows.push((id as i32, row, s.tick, by.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join("\t")));
                    }
                    s = n;
                }
                let mut out = out.lock().unwrap();
                for (id, row, tick, by) in rows {
                    let hit = hits.iter().find(|h| h.0 == id).map_or(0, |h| h.1 - tick + 1);
                    writeln!(out, "{row}\t{hit}\t{by}").unwrap();
                }
            });
        }
    });
}
