//! came LIST TABLE HABITS [--hidden]: what came of every position in sight in real games, beside what the settled tables say of it. LIST: a replay a line.
//! A line for each of the two, free to move: game, tick, seat, its name, the other's name, how far apart they are, its waits (step, dash, gun, push,
//! frost), the other's (held, step, dash, gun, push, frost), the ticks of power-up left of each, the hp of each, whether the other throws a frost now, what the
//! tables say it gets and the other gets, then the hp it dealt and took in the next 6, 10, 14, 24 and 50 ticks; last what the two did in this tick:
//! its move (0 stand, 1 step, 2 dash), its weapon (- none, 0 frost, 1 gun, 2 push), the other's move and weapon, and how far apart they are after it, then the ticks until the zone next
//! shrinks and how far each of the two stands outside of what it is from then on (less than 0: inside). With --hidden the positions out of sight
//! in place of those in sight, and at the end for how many ticks they have been.

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::onepass::settled::{Running, Settled};
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::wait_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::tactics::attack_of;
use victris_engine::step::zone_radius_at;
use victris_engine::turn::DirIn;
use victris_engine::Engine;

const AFTER: [usize; 5] = [6, 10, 14, 24, 50];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let (m, kinds) = (Facts::of(&e).m, weapons(&e));
    let (n, w) = (m.tiles.len(), m.n_waits());
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mean = serde_json::from_value(habits["mean"].clone()).unwrap();
    let running = habits.get("running").map(|r| Running::read(r).unwrap());
    let table = Settled::read(&std::fs::read(&args[1]).unwrap(), m.homes.len() * n * w * w, mean, running).unwrap();
    let hidden = args.iter().any(|a| a == "--hidden");
    let list = std::fs::read_to_string(&args[0]).unwrap();
    let (files, next, out) = (list.lines().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(std::io::BufWriter::new(std::io::stdout())));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| while let Some(path) = files.get(next.fetch_add(1, Relaxed)) {
                let text = std::fs::read_to_string(path).unwrap();
                let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
                let name = |i: usize| head["bots"][i]["name"].as_str().unwrap_or("?");
                // (games by older rules are left out)
                let Ok(r) = parse_replay(&text) else { continue };
                let mut s = r.engine.new_match(r.seed);
                // hp lost by each up to each tick, heals not counted
                let (mut lost, mut lines, mut apart) = (vec![[0; 2]], Vec::new(), Vec::new());
                let mut seen = 0;
                for t in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let sight = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                    seen = if sight { s.tick } else { seen };
                    for x in (0..2).filter(|_| sight != hidden) {
                        let ways = [wait_of(&s, x), wait_of(&s, 1 - x)].map(|w| m.waits.iter().position(|v| *v == w));
                        let ([Some(wa), Some(wb)], ((us, power), (them, their))) = (ways, (waits(&s, x, &kinds), waits(&s, 1 - x, &kinds))) else { continue };
                        if us[0] > 0 {
                            continue;
                        }
                        let (f, a) = (&s.fighters, m.tile_at(s.fighters[x].pos));
                        let (home, mirror) = m.home_of(a);
                        let at = ((m.homes.binary_search(&home).unwrap() * w + wa) * w + wb) * n + m.place(m.image(m.tile_at(f[1 - x].pos), mirror));
                        let (ours, theirs) = table.at(at, &table.mix([power, their]));
                        let throws = attack_of(&t.turns[1 - x]) == Some(kinds[2]);
                        let tabs = |l: &[i32]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\t");
                        let did = |i: usize| format!("{}\t{}", if t.turns[i].dash != DirIn::None { 2 } else { (t.turns[i].mv != DirIn::None) as u8 }, attack_of(&t.turns[i]).map_or("-".into(), |k| k.to_string()));
                        let next = (s.tick..=e.rules.max_ticks).find(|t| zone_radius_at(&e.rules, &e.map, *t) < s.zone_radius).unwrap_or(e.rules.max_ticks);
                        let out = [x, 1 - x].map(|i| chebyshev(f[i].pos, e.map.center) - zone_radius_at(&e.rules, &e.map, next));
                        lines.push((lost.len() - 1, x, [format!("{}\t{}", did(x), did(1 - x)), format!("{}\t{}\t{}{}", next - s.tick, out[0], out[1], if hidden { format!("\t{}", s.tick - seen) } else { String::new() })], format!("{}\t{}\t{x}\t{}\t{}\t{}\t{}\t{}\t{power}\t{their}\t{}\t{}\t{}\t{ours:.2}\t{theirs:.2}", path.rsplit('/').next().unwrap(), s.tick, name(x), name(1 - x),
                            chebyshev(f[0].pos, f[1].pos), tabs(&us[1..].iter().map(|x| *x as i32).collect::<Vec<_>>()), tabs(&them.iter().map(|x| *x as i32).collect::<Vec<_>>()), f[x].hp, f[1 - x].hp, throws as u8)));
                    }
                    let was = s.fighters.map(|f| f.hp);
                    e.step(&mut s, &t.turns);
                    apart.push(chebyshev(s.fighters[0].pos, s.fighters[1].pos));
                    lost.push([0, 1].map(|i| lost.last().unwrap()[i] + (was[i] - s.fighters[i].hp).max(0)));
                }
                let mut out = out.lock().unwrap();
                for (k, x, did, line) in lines {
                    write!(out, "{line}").unwrap();
                    AFTER.iter().for_each(|d| { let then = lost[(k + d).min(lost.len() - 1)]; write!(out, "\t{}\t{}", then[1 - x] - lost[k][1 - x], then[x] - lost[k][x]).unwrap() });
                    writeln!(out, "\t{}\t{}\t{}", did[0], apart[k], did[1]).unwrap();
                }
            });
        }
    });
}
