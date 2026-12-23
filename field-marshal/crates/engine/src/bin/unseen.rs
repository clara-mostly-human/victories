//! unseen WEIGHTS LIST DIR [--games N] [--who NAME] [--part dark]: how well `victris_engine::unseen` follows a fighter that is
//! out of sight, on recorded games. --shots OUT: a line for every turn in which a fighter could have fired without seeing the
//! other: the best shot by what it is told and whether that was a sure hit on the way the other really went, and the same for
//! the shot it did fire. LIST has one game a line, its id first; WEIGHTS comes from `bin/habits --hidden`.

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::Event;
use victris_engine::movemap::dangers::Late;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{wait_of, GOS};
use victris_engine::observe::{blast_tiles, View};
use victris_engine::replay::parse_replay;
use victris_engine::stayout::go_of;
use victris_engine::unseen::{Aim, Tables, Unseen, FLIGHT};
use victris_engine::{Engine, FState};

const SPANS: [(usize, &str); 6] = [(2, "1 to 2"), (5, "3 to 5"), (10, "6 to 10"), (20, "11 to 20"), (40, "21 to 40"), (usize::MAX, "more")];

/// A turn in which a fighter could have fired blind: the best shot, the one it fired, and whether they meet the other.
struct Open {
    i: usize,
    tick: i32,
    ago: Option<i32>,
    step: bool,
    aims: Vec<Aim>,
    met: Vec<bool>,
    says: f32,
    shot: Option<f32>,
    better: Option<usize>,
    age: usize,
}

/// Something fired or thrown without seeing the other, and the hp it took after so many ticks. For a frost: how likely the
/// other was in it after that turn and when it goes off, the most that was to be had, and whether it was in it.
struct Thrown {
    i: usize,
    id: u32,
    frost: bool,
    tick: i32,
    hp: i32,
    after: i32,
    mass: [f32; 3],
    on: bool,
    /// the hp the other lost in these ten ticks
    lost: i32,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    n: f64,
    /// halvings the true tile was given, its chance, times it was the likeliest, tiles still possible
    log: f64,
    chance: f64,
    first: f64,
    tiles: f64,
    none: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let of = |n: &str| args.windows(2).find(|a| a[0] == n).map(|a| a[1].clone());
    let games: usize = of("--games").map_or(100, |v| v.parse().unwrap());
    let (who, part) = (of("--who").unwrap_or("songbirdx_com".into()), of("--part").unwrap_or("dark, after".into()));
    let e = Engine::shipped("columns-21");
    let start = std::time::Instant::now();
    let facts = Facts::of(&e);
    println!("facts {:.1} s", start.elapsed().as_secs_f32());
    let w: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let start = std::time::Instant::now();
    let t = Tables::new(&e, facts, serde_json::from_value(w["weights"][&part].clone()).expect("the weights"));
    let hits: usize = t.aims.iter().flatten().map(|a| a.hits.len()).sum();
    println!("tables {:.1} s; {:.0} aims a tile, {:.1} hits an aim", start.elapsed().as_secs_f32(), t.aims.iter().map(Vec::len).sum::<usize>() as f32 / t.n as f32, hits as f32 / t.aims.iter().map(Vec::len).sum::<usize>() as f32);
    let list: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().filter(|l| l.contains(&who)).map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let (next, all) = (AtomicUsize::new(0), Mutex::new([[[Sum::default(); 6]; 2]; 2]));
    let out = of("--shots").map(|p| Mutex::new(std::fs::File::create(p).unwrap()));
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Projectile { .. })).unwrap();
    let blind = Mutex::new(Vec::new());
    let dangers = Mutex::new((String::new(), 0.0f64, 0usize));
    let (fits, fired_n) = (Mutex::new([0.0f64; 16]), Mutex::new(0usize));
    let time = Mutex::new((0.0f64, 0usize));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(id) = list.get(k).filter(|_| k < games) else { return };
                let Ok(text) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[2])) else { continue };
                let Some(r) = parse_replay(&text).ok().filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut mine = [[[Sum::default(); 6]; 2]; 2];
                let mut both = [Unseen::new(&t), Unseen::new(&t)];
                let mut s = r.engine.new_match(r.seed);
                let mut spent = 0.0;
                let mut waiting: Vec<Open> = Vec::new();
                let mut thrown: Vec<Thrown> = Vec::new();
                let mut events = Vec::new();
                for turn in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let views = [0, 1].map(|i| View::from_state(&e, &s, i));
                    let from = std::time::Instant::now();
                    (0..2).for_each(|i| both[i].told(&views[i]));
                    spent += from.elapsed().as_secs_f64();
                    for i in 0..2 {
                        if views[i].enemy.is_some() {
                            continue;
                        }
                        let ago = both[i].seen.map_or(usize::MAX, |x| (s.tick - x) as usize);
                        let span = SPANS.iter().position(|x| ago <= x.0).unwrap();
                        let them = (r.bots[1 - i] == who) as usize;
                        // what we make of them, and what we think they make of us
                        for (kind, g, at) in [(0, &both[i].them, s.fighters[1 - i].pos), (1, &both[i].us, s.fighters[i].pos)] {
                            let p = g.tiles(t.w);
                            let truth = p[t.m.place(t.m.tile_at(at))];
                            let x = &mut mine[kind][if kind == 0 { them } else { 1 - them }][span];
                            x.n += 1.0;
                            x.log -= truth.max(1e-4).log2() as f64;
                            x.chance += truth as f64;
                            x.first += p.iter().all(|q| *q <= truth) as u8 as f64;
                            x.tiles += p.iter().filter(|q| **q > 0.0).count() as f64;
                            x.none += (truth < 1e-4) as u8 as f64;
                            if kind == 0 && truth < 1e-4 && args.iter().any(|a| a == "--lost") {
                                let f = &s.fighters[1 - i];
                                let was = both[i].them.tiles(t.w).iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| t.m.tile(t.m.tiles[x.0]));
                                println!("{id} tick {} ago {ago} them {} really {:?} {:?} step {} dash {}; likeliest {:?}; me {:?}", s.tick, r.bots[1 - i], f.pos, f.state, f.cd_move, f.cd_dash, was, s.fighters[i].pos);
                            }
                        }
                    }
                    let before = s;
                    e.step_events(&mut s, &turn.turns, &mut events);
                    if out.is_none() {
                        continue;
                    }
                    // everything thrown or fired blind, and what it really took
                    for x in &events {
                        match x {
                            Event::ProjectileSpawn { projectile, owner, .. } if views[*owner as usize - 1].enemy.is_none() => {
                                thrown.push(Thrown { i: *owner as usize - 1, id: *projectile, frost: false, tick: before.tick, hp: 0, after: 0, mass: [0.0; 3], on: false, lost: 0 });
                            }
                            Event::AreaSpawn { area, owner, pos, .. } if views[*owner as usize - 1].enemy.is_none() => {
                                let i = *owner as usize - 1;
                                let next = both[i].next();
                                let tiles: Vec<usize> = blast_tiles(&e.map, *pos, 1).iter().map(|p| t.m.place(t.m.tile_at(*p))).collect();
                                let mass = |g: &victris_engine::unseen::Guess| tiles.iter().map(|b| g.0[b * t.w..][..t.w].iter().sum::<f32>()).sum::<f32>();
                                let there = t.m.place(t.m.tile_at(s.fighters[1 - i].pos));
                                let best = (0..t.n).filter(|c| t.sees[t.m.place(t.m.tile_at(s.fighters[i].pos))][*c]).map(|c| blast_tiles(&e.map, t.m.tile(t.m.tiles[c]), 1).iter().map(|p| next[0][0].0[t.m.place(t.m.tile_at(*p)) * t.w..][..t.w].iter().sum::<f32>()).sum::<f32>()).fold(0.0, f32::max);
                                thrown.push(Thrown { i, id: *area, frost: true, tick: before.tick, hp: 0, after: 0, mass: [mass(&next[0][0]), mass(&next[0][FLIGHT - 1]), best], on: tiles.contains(&there), lost: 0 });
                            }
                            _ => {}
                        }
                    }
                    for o in thrown.iter_mut().filter(|o| before.tick - o.tick < 10) {
                        o.lost += before.fighters[1 - o.i].hp - s.fighters[1 - o.i].hp;
                    }
                    // (a hit is told with the end of what made it, in the same tick)
                    for x in &events {
                        let (id, frost) = match x {
                            Event::ProjectileEnd { projectile, reason: "hit", .. } => (*projectile, false),
                            Event::AreaExplode { area, .. } => (*area, true),
                            _ => continue,
                        };
                        if let Some(o) = thrown.iter_mut().find(|o| o.id == id && o.frost == frost) {
                            let took = events.iter().find_map(|x| match x {
                                Event::Hit { attacker, attack, damage, .. } if *attacker as usize == o.i + 1 && matches!(e.rules.attacks[*attack as usize].kind, victris_engine::rules::AttackKind::Area { .. }) == frost => Some(*damage),
                                _ => None,
                            });
                            (o.hp, o.after) = (took.unwrap_or(0), before.tick - o.tick);
                        }
                    }
                    // what our move and the one with the least risk make of the shot that was then fired
                    for i in 0..2 {
                        let f = &before.fighters[i];
                        let Some(wait) = t.m.waits.iter().position(|w| *w == wait_of(&before, i)).filter(|_| views[i].enemy.is_none()) else { continue };
                        let next = both[i].next();
                        let from = std::time::Instant::now();
                        let risk = both[i].risk(&next, (f.pos, wait));
                        let took = from.elapsed().as_secs_f64();
                        let made = go_of(&turn.turns[i]);
                        let Some(made) = risk[made].map(|_| made) else { continue };
                        let least = (0..GOS).filter(|g| risk[*g].is_some()).min_by(|a, b| risk[*a].unwrap().1.total_cmp(&risk[*b].unwrap().1)).unwrap();
                        let shot = events.iter().find_map(|x| match x {
                            Event::ProjectileSpawn { owner, pos, target, .. } if *owner as usize == 2 - i => Some(t.aim(*pos, [target[0] - pos[0], target[1] - pos[1]])),
                            _ => None,
                        });
                        let a = t.m.tile_at(f.pos);
                        // (hit in the turn it is fired, or left with no way out)
                        let hit = |g: usize| {
                            let (to, then) = (t.m.place(t.m.alone(a, g)), t.m.may(a, wait, g).unwrap());
                            shot.as_ref().is_some_and(|s| s.hits.iter().any(|h| h.tick == 0 && h.tile as usize == to && h.waits >> then & 1 != 0)) as u8
                        };
                        let of_go = |g: usize| risk[g].unwrap();
                        // the same over the ticks to come: on the way we really went, and on the one of least danger
                        let hits = |k: usize, tile: usize, x: Option<usize>| shot.as_ref().is_some_and(|s| s.hits.iter().any(|h| h.tick as usize == k && h.tile as usize == tile && x.map_or(true, |x| h.waits >> x & 1 != 0)));
                        let (mut real, mut safe) = (false, false);
                        if shot.is_some() {
                            let mut s2 = before;
                            for (k, (b, x)) in both[i].way(&next, (f.pos, wait)).into_iter().enumerate() {
                                let Some(turn) = r.ticks.get(before.tick as usize + k).filter(|_| s2.result.is_none()) else { break };
                                e.step(&mut s2, &turn.turns);
                                real |= hits(k, t.m.place(t.m.tile_at(s2.fighters[i].pos)), t.m.waits.iter().position(|w| *w == wait_of(&s2, i)));
                                safe |= hits(k, b, Some(x));
                            }
                        }
                        let mean = (0..GOS).filter(|g| risk[*g].is_some()).map(|g| hit(g) as f32).sum::<f32>() / risk.iter().flatten().count() as f32;
                        let mut d = dangers.lock().unwrap();
                        d.0 += &format!("{id}\t{}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{}\t{}\t{}\t{mean:.3}\t{}\t{}\t{}\n", r.bots[i], before.tick, before.tick - both[i].seen.unwrap_or(-999), shot.is_some() as u8, of_go(made).0, of_go(made).1, of_go(least).0, of_go(least).1, hit(made), hit(least), (made == least) as u8, before.fighters[1 - i].cd_attack[gun], real as u8, safe as u8);
                        (d.1, d.2) = (d.1 + took, d.2 + 1);
                    }
                    // the shots on their way, against where the other really is now
                    for o in waiting.iter_mut().filter(|o| o.age < FLIGHT) {
                        let f = &s.fighters[1 - o.i];
                        let at = t.m.place(t.m.tile_at(f.pos));
                        let wait = t.m.waits.iter().position(|w| *w == wait_of(&s, 1 - o.i));
                        for (aim, met) in o.aims.iter().zip(&mut o.met) {
                            let on = |h: &Late| h.tick as usize == o.age && h.tile as usize == at && wait.map_or(true, |w| h.waits >> w & 1 != 0);
                            *met |= aim.hits.iter().any(on);
                        }
                        o.age += 1;
                    }
                    for i in 0..2 {
                        let f = &before.fighters[i];
                        if views[i].enemy.is_some() || f.cd_attack[gun] > 0 || f.state != FState::Idle || s.fighters[i].state != FState::Idle {
                            continue;
                        }
                        let at = s.fighters[i].pos;
                        let there = both[i].next();
                        let place = t.m.place(t.m.tile_at(at));
                        let all: Vec<f32> = t.aims[place].iter().map(|a| t.meets(a, &there[0])).collect();
                        let best = (0..all.len()).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap();
                        let shot = events.iter().find_map(|x| match x {
                            Event::ProjectileSpawn { owner, pos, target, .. } if *owner as usize == i + 1 => Some(t.aim(*pos, [target[0] - pos[0], target[1] - pos[1]])),
                            _ => None,
                        });
                        let once = |a: &Aim| t.meets_once(at, a.dir, &both[i].them, t.m.place(t.m.tile_at(views[i].me.pos)), before.tick, &(0..e.map.pads.len()).map(|p| Facts::pad_clock(&before, p) as i32).collect::<Vec<_>>());
                        if let Some(a) = &shot {
                            // which of the table's aims it is most like, and how likely some ways to choose make that one
                            let like = |b: &Aim| a.hits.iter().filter(|h| b.hits.iter().any(|g| g.tick == h.tick && g.tile == h.tile)).count() as i32 * 2 - b.hits.len() as i32;
                            let k = (0..all.len()).max_by_key(|k| like(&t.aims[place][*k])).unwrap();
                            let mut f = fits.lock().unwrap();
                            for (n, x) in f.iter_mut().enumerate() {
                                let by = |q: f32| if n < 8 { [0.0, 3.0, 6.0, 10.0, 15.0, 25.0, 40.0, 80.0][n] * q } else { [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0][n - 8] * q / all[best].max(1e-6) };
                                let sum: f32 = all.iter().map(|q| by(*q).exp()).sum();
                                *x += (0.8 * by(all[k]).exp() / sum + 0.2 / all.len() as f32).log2() as f64;
                            }
                            *fired_n.lock().unwrap() += 1;
                        }
                        let mut aims = vec![t.aims[place][best].clone()];
                        let says = shot.as_ref().map(&once);
                        let better = shot.as_ref().map(|a| t.meets(a, &there[0])).map(|x| all.iter().filter(|y| **y > x).count());
                        aims.extend(shot);
                        if of("--look").is_some_and(|x| x == format!("{id},{},{i}", before.tick)) {
                            println!("{id} tick {}: {} at {at:?} (was {:?}), the other at {:?} waits {:?}, seen {:?}", before.tick, r.bots[i], f.pos, before.fighters[1 - i].pos, wait_of(&before, 1 - i), both[i].seen);
                            println!("aim {:?} says {}", aims[0].dir, once(&aims[0]));
                            aims[0].hits.iter().for_each(|h| println!("   tick {} {:?} waits {:022b}", h.tick, t.m.tile(t.m.tiles[h.tile as usize]), h.waits));
                            for (k, g) in std::iter::once(&both[i].them).chain(&there[0]).enumerate() {
                                let mut x: Vec<(f32, usize)> = g.0.iter().enumerate().map(|x| (*x.1, x.0)).collect();
                                x.sort_by(|a, b| b.0.total_cmp(&a.0));
                                println!("  after {k}: {}", x.iter().take(10).map(|x| format!("{:?} {:?} {:.2}", t.m.tile(t.m.tiles[x.1 / t.w]), (t.m.waits[x.1 % t.w].step, t.m.waits[x.1 % t.w].dash), x.0)).collect::<Vec<_>>().join("; "));
                            }
                            let mut s2 = before;
                            for turn in r.ticks.iter().skip(before.tick as usize).take(7) {
                                e.step(&mut s2, &turn.turns);
                                println!("  really {:?} {:?} (the shooter {:?})", s2.fighters[1 - i].pos, wait_of(&s2, 1 - i), s2.fighters[i].pos);
                            }
                        }
                        let mut o = Open { i, age: 0, met: vec![false; aims.len()], aims, says: once(&t.aims[place][best]), shot: says, better, ago: both[i].seen.map(|x| before.tick - x), tick: before.tick, step: f.pos != at };
                        // (its first tick is the turn just played)
                        let g = &s.fighters[1 - i];
                        let there = t.m.place(t.m.tile_at(g.pos));
                        let wait = t.m.waits.iter().position(|w| *w == wait_of(&s, 1 - i));
                        for (aim, met) in o.aims.iter().zip(&mut o.met) {
                            *met |= aim.hits.iter().any(|h| h.tick == 0 && h.tile as usize == there && wait.map_or(true, |w| h.waits >> w & 1 != 0));
                        }
                        o.age = 1;
                        waiting.push(o);
                    }
                }
                blind.lock().unwrap().extend(thrown.iter().map(|o| format!("{id}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}\t{:.3}\t{}\t{}\n", r.bots[o.i], o.tick, o.frost as u8, o.hp, o.after, o.mass[0], o.mass[1], o.mass[2], o.on as u8, o.lost)));
                if let Some(out) = &out {
                    let mut text = String::new();
                    for o in &waiting {
                        let num = |x: Option<f32>| x.map_or("-".into(), |x| format!("{x:.4}"));
                        text += &format!("{id}\t{}\t{}\t{}\t{:.4}\t{}\t{}\t{}\t{}\t{}\n", r.bots[o.i], o.tick, o.ago.unwrap_or(999), o.says, o.met[0] as u8, num(o.shot), o.met.get(1).map_or("-".into(), |m| (*m as u8).to_string()), o.better.map_or("-".into(), |b| b.to_string()), o.step as u8);
                    }
                    out.lock().unwrap().write_all(text.as_bytes()).unwrap();
                }
                let mut a = all.lock().unwrap();
                for (a, m) in a.iter_mut().flatten().flatten().zip(mine.iter().flatten().flatten()) {
                    (a.n, a.log, a.chance, a.first, a.tiles, a.none) = (a.n + m.n, a.log + m.log, a.chance + m.chance, a.first + m.first, a.tiles + m.tiles, a.none + m.none);
                }
                let mut x = time.lock().unwrap();
                *x = (x.0 + spent, x.1 + 2 * r.ticks.len());
            });
        }
    });
    let x = time.lock().unwrap();
    let n = *fired_n.lock().unwrap() as f64;
    let d = dangers.lock().unwrap();
    println!("{:.0} us a turn for `risk`", d.1 * 1e6 / d.2.max(1) as f64);
    if let Some(p) = of("--blind") {
        std::fs::write(p, blind.lock().unwrap().concat()).unwrap();
    }
    if let Some(p) = of("--risk") {
        std::fs::write(p, &d.0).unwrap();
    }
    let f = fits.lock().unwrap().map(|x| -x / n);
    println!("halvings of the aim taken: by the chance {:.2?}, by its share of the best {:.2?}", &f[..8], &f[8..]);
    println!("{:.0} us a turn for `told`", x.0 * 1e6 / x.1 as f64);
    for (kind, name) in ["where the other is", "what the other makes of us, as we see it"].iter().enumerate() {
        for who_ in 0..2 {
            println!("{name}, of {}:", if who_ == 1 { &who } else { "the bots against it" });
            for (k, (_, span)) in SPANS.iter().enumerate() {
                let x = all.lock().unwrap()[kind][who_][k];
                println!(
                    "  {span:>9} ticks: {:>6} turns, the true tile {:.1}% on average, {:.2} halvings, likeliest {:.1}%, {:.0} tiles open, ruled out {:.1}%",
                    x.n, 100.0 * x.chance / x.n, x.log / x.n, 100.0 * x.first / x.n, x.tiles / x.n, 100.0 * x.none / x.n
                );
            }
        }
    }
}
