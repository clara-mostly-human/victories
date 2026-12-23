//! rollhit MAP NET EVERY FILES.own...: hidden gun shots of self-play games: how often does each kind hit, and how often would it if the other moved by the
//! network's own shares from then on, or by a search of 100 lines that sees the shot? (What the search counts on against what happens.) One of EVERY turns.
//! A line a shot: file, game, side, tick, tiles apart, 1 slower or off a wall / 2 quick, did it hit, off a wall, the two odds.
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
use victris_engine::{Engine, FState, RawTurn, State};

/// The shot of fighter `x`: does it hurt within the turns given (then stands), off a wall; is it within a tile of `q` after at most 2 ticks, not off a wall.
fn fly(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize, q: [i32; 2], deep: usize) -> (bool, bool, bool) {
    let (mut s, mut ev, mut mine, mut wall, mut quick) = (*s, Vec::new(), None, false, false);
    for k in 0..deep {
        if s.result.is_some() { break; }
        ev.clear();
        e.step_events(&mut s, &turns.get(k).copied().unwrap_or([RawTurn::IDLE; 2]), &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::ProjectileBounce { projectile, .. } if Some(*projectile) == mine => wall = true,
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return (true, wall, quick || (k < 2 && !wall)); } },
                _ => {}
            }
        }
        if mine.is_none() { return (false, false, false); }
        let Some(p) = s.projectiles().iter().find(|p| Some(p.id) == mine) else { break };
        if k < 2 && !wall && (p.pos[0] - q[0]).abs().max((p.pos[1] - q[1]).abs()) <= 1 { quick = true; }
    }
    (false, wall, quick)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let net: &'static victris_engine::pvnet::PvNet = Box::leak(Box::new(victris_engine::pvnet::PvNet::load(std::path::Path::new(&a[1])).unwrap()));
    let every: usize = a[2].parse().unwrap();
    let gcd = |mut a: i32, mut b: i32| { while b != 0 { (a, b) = (b, a % b) } a.abs() };
    let lines: Vec<[i32; 2]> = (-8..=8).flat_map(|x| (-8..=8).map(move |y| [x, y])).filter(|d| *d != [0, 0] && gcd(d[0], d[1]) == 1).collect();
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(f) = a[3..].get(n) else { break };
        let mut out = String::new();
        for (gi, g) in Game::read_all(&std::fs::read(f).unwrap()).into_iter().enumerate() {
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            let end = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
            // the true position: each side's own fighter, the shots each side knows to be its own
            let whole = |t: i32| -> Option<State> {
                let (i, j) = (*by.get(&(t, 0))?, *by.get(&(t, 1))?);
                let mut s = g.recs[i].s;
                s.fighters[1] = g.recs[j].s.fighters[1];
                Some(s)
            };
            // the step or dash of side `v` in tick t
            let went = |t: i32, v: usize| -> RawTurn {
                let (Some(i), Some(j)) = (by.get(&(t, v)), by.get(&(t + 1, v))) else { return RawTurn::IDLE };
                let (p, q) = (&g.recs[*i].s.fighters[v], &g.recs[*j].s.fighters[v]);
                let d = [(q.pos[0] - p.pos[0]).signum(), (q.pos[1] - p.pos[1]).signum()];
                let Some(d) = DIR_VEC.iter().position(|w| *w == d) else { return RawTurn::IDLE };
                if q.cd_dash > p.cd_dash { RawTurn { dash: DirIn::Dir(d as u8), ..RawTurn::IDLE } } else { RawTurn { mv: DirIn::Dir(d as u8), ..RawTurn::IDLE } }
            };
            let mut seen = -1;
            for t in 0..end {
                let (Some(mut s), Some(n1)) = (whole(t), whole(t + 1)) else { continue };
                if can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) { seen = t; continue; }
                s.result = None;
                for x in 0..2 {
                    let me = s.fighters[x];
                    if me.state != FState::Idle || me.cd_attack[gun] != 0 { continue; }
                    let (p, q) = (n1.fighters[x].pos, s.fighters[1 - x].pos);
                    let far = (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
                    if far > 7 || can_see(&e.rules, &e.map, p, q) { continue; }
                    if (t as usize * 7 + gi * 3 + x) % every != 0 { continue; }
                    let own = went(t, x);
                    let fired = n1.fighters[x].cd_attack[gun] > 0;
                    let turns: Vec<[RawTurn; 2]> = (t..(t + 16).min(end)).map(|k| [went(k, 0), went(k, 1)]).collect();
                    let shot = |to: [i32; 2]| RawTurn { attack: AttackIn::Named { attack: gun as u8, target: TargetIn::Tile(to) }, ..own };
                    let (mut kind, mut hurt, mut wall) = (0, false, false);
                    if fired {
                        // its own shot as it knows it one tick on
                        let r1 = &g.recs[by[&(t + 1, x)]].s;
                        let old: Vec<u32> = g.recs[by[&(t, x)]].s.projectiles().iter().map(|p| p.id).collect();
                        let Some(b) = r1.projectiles().iter().find(|b| b.owner as usize == x && b.attack as usize == gun && !old.contains(&b.id) && b.origin == p) else { continue };
                        let mut l = turns.clone();
                        l[0][x] = shot(b.target);
                        let mut pair = [RawTurn::IDLE; 2];
                        pair[x] = shot(b.target);
                        kind = 1 + fly(e, &s, &[pair], x, q, 2).2 as i32;
                        (hurt, wall, _) = fly(e, &s, &l, x, q, 16);
                    }
                    if !fired { continue; }
                    // the same shot, the other moving by the network's shares (LINES 1) or by a short search that sees the shot
                    let (mut odds, mut rng) = ([0.0f32; 2], victris_engine::pvsearch::Rng::new((t as u64) << 8 | x as u64));
                    let r1 = &g.recs[by[&(t + 1, x)]].s;
                    let old: Vec<u32> = g.recs[by[&(t, x)]].s.projectiles().iter().map(|p| p.id).collect();
                    let Some(b) = r1.projectiles().iter().find(|b| b.owner as usize == x && b.attack as usize == gun && !old.contains(&b.id) && b.origin == p) else { continue };
                    for (o, many, lines) in [(0usize, 12, 1u32), (1, 4, 100)] {
                        for _ in 0..many {
                            let (mut w, mut ev, mut mine) = (s, Vec::new(), None);
                            'fly: for k in 0..12 {
                                if w.result.is_some() { break; }
                                let mut pair = [RawTurn::IDLE; 2];
                                if k == 0 { pair[x] = shot(b.target); } else { pair[x] = turns.get(k).copied().map_or(RawTurn::IDLE, |t| t[x]); }
                                // on the tick of the shot the other cannot know of it
                                let mut se = Search::new(e, net, PvConfig::default());
                                se.iterate(&w, if k == 0 { 1 } else { lines });
                                let v: Vec<(RawTurn, f32)> = if lines == 1 || k == 0 { se.root_shares()[1 - x].clone() } else { se.root()[1 - x].iter().map(|a| (a.0, a.1 as f32)).collect() };
                                se.end();
                                let mut c = rng.unit() as f32 * v.iter().map(|a| a.1.max(0.0)).sum::<f32>();
                                pair[1 - x] = v.iter().find(|a| { c -= a.1.max(0.0); c <= 0.0 }).or(v.last()).map_or(RawTurn::IDLE, |a| a.0);
                                ev.clear();
                                e.step_events(&mut w, &pair, &mut ev);
                                for (n, y) in ev.iter().enumerate() { match y {
                                    Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                                    Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { odds[o] += 1.0 / many as f32; break 'fly; } },
                                    _ => {}
                                } }
                                if mine.is_none() || !w.projectiles().iter().any(|p| Some(p.id) == mine) { break; }
                            }
                        }
                    }
                    out += &format!("{n} {gi} {x} {t} {far} {kind} {} {} {:.3} {:.3}\n", hurt as u8, wall as u8, odds[0], odds[1]);
                }
            }
        }
        print!("{out}");
    }); });
}
