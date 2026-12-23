//! ownquick MAP FILES.own...: hidden gun shots in self-play games, quick and slow: how often does each hit? As quickshot, on games of `ownplay`: the true position
//! is put together from what each side knew of itself, and the turns are rebuilt from it. A line a shot: file, game, side, tick, tiles apart (after the step), ticks
//! since the other was in sight, 1 slower or off a wall / 2 quick, did it hit, off a wall, a quick line open (0/1), and of the quick lines the part that would have
//! hit the steps the other really made; the shooter's value before the shot, 20 ticks on, the result; then its value 1, 2, 3, 4, 6, 8, 10 and 14 ticks on. A turn held: kind 0.
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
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
    let gcd = |mut a: i32, mut b: i32| { while b != 0 { (a, b) = (b, a % b) } a.abs() };
    let lines: Vec<[i32; 2]> = (-8..=8).flat_map(|x| (-8..=8).map(move |y| [x, y])).filter(|d| *d != [0, 0] && gcd(d[0], d[1]) == 1).collect();
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(f) = a[1..].get(n) else { break };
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
                    let (mut open, mut hit) = (0, 0);
                    for d in &lines {
                        let mut pair = [RawTurn::IDLE; 2];
                        pair[x] = shot([p[0] + d[0], p[1] + d[1]]);
                        if !fly(e, &s, &[pair], x, q, 2).2 { continue; }
                        open += 1;
                        let mut l = turns.clone();
                        l[0][x] = pair[x];
                        hit += fly(e, &s, &l, x, q, 16).0 as i32;
                    }
                    let sign = if x == 0 { 1.0 } else { -1.0 };
                    let val = |t: i32| by.get(&(t, x)).and_then(|i| g.recs[*i].q).map(|q| q * sign);
                    out += &format!("{n} {gi} {x} {t} {far} {} {kind} {} {} {} {:.2} {:.3} {:.3} {} {}\n", if seen < 0 { 999 } else { t - seen }, hurt as u8, wall as u8, (open > 0) as u8, hit as f32 / open.max(1) as f32, val(t).unwrap_or(0.0), val(t + 20).unwrap_or(g.z as f32 * sign), g.z as f32 * sign, [1, 2, 3, 4, 6, 8, 10, 14].map(|k| format!("{:.3}", val(t + k).unwrap_or(g.z as f32 * sign))).join(" "));
                }
            }
        }
        print!("{out}");
    }); });
}
