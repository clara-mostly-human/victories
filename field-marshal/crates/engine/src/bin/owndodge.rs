//! owndodge MAP NET.json FILES.own...: self-play games: a gun shot fired from out of sight comes at a side. When it first sees the shot: would it be hit where it stands, can one step or
//! dash save it, does it get hit, and what part of its network's shares (NET) and of its search's earned shares lies on turns that save it?
//! A line a shot: file, game, shooter, tick, tiles apart, ticks since the other was in sight, 1 slower / 2 quick, hit, the tick after the shot at which the other sees it (99: never),
//! would be hit standing, can get out, then the parts: network, search (-1: not known).
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::{class_of, PvNet};
use victris_engine::pvsearch::{gets_out, PvConfig, Search};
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
    let net: &'static PvNet = Box::leak(Box::new(PvNet::load(std::path::Path::new(&a[1])).unwrap()));
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(f) = a[2..].get(n) else { break };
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
                    let (me, o) = (s.fighters[x], 1 - x);
                    if me.state != FState::Idle || me.cd_attack[gun] != 0 || n1.fighters[x].cd_attack[gun] == 0 { continue; }
                    let (p, q) = (n1.fighters[x].pos, s.fighters[o].pos);
                    let far = (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
                    if far > 5 || can_see(&e.rules, &e.map, p, q) { continue; }
                    let own = went(t, x);
                    let r1 = &g.recs[by[&(t + 1, x)]].s;
                    let old: Vec<u32> = g.recs[by[&(t, x)]].s.projectiles().iter().map(|p| p.id).collect();
                    let Some(b) = r1.projectiles().iter().find(|b| b.owner as usize == x && b.attack as usize == gun && !old.contains(&b.id) && b.origin == p) else { continue };
                    let shot = RawTurn { attack: AttackIn::Named { attack: gun as u8, target: TargetIn::Tile(b.target) }, ..own };
                    let mut turns: Vec<[RawTurn; 2]> = (t..(t + 16).min(end)).map(|k| [went(k, 0), went(k, 1)]).collect();
                    turns[0][x] = shot;
                    let mut pair = [RawTurn::IDLE; 2];
                    pair[x] = shot;
                    let kind = 1 + fly(e, &s, &[pair], x, q, 2).2 as i32;
                    let hurt = fly(e, &s, &turns, x, q, 16).0;
                    // flown as it really went until the other sees it
                    let (mut w, mut ev, mut mine, mut at) = (s, Vec::new(), None, 99);
                    for k in 0..turns.len() {
                        if let Some(id) = mine {
                            let Some(p) = w.projectiles().iter().find(|p| p.id == id) else { break };
                            if can_see(&e.rules, &e.map, w.fighters[o].pos, p.pos) { at = k; break; }
                        }
                        if w.result.is_some() { break; }
                        ev.clear();
                        e.step_events(&mut w, &turns[k], &mut ev);
                        if k == 0 { mine = ev.iter().find_map(|v| match v { Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize - 1 == x => Some(*projectile), _ => None }); if mine.is_none() { break; } }
                    }
                    let (mut stands, mut can, mut parts) = (0, 0, [-1.0f32; 2]);
                    if at < 99 {
                        let id = mine.unwrap();
                        let fine = |u: RawTurn| { let (mut v, mut ev, mut pair) = (w, Vec::new(), [RawTurn::IDLE; 2]); pair[o] = u; e.step_events(&mut v, &pair, &mut ev);
                            !ev.iter().enumerate().any(|(n, y)| matches!(y, Event::Hit { .. }) && matches!(ev.get(n + 1), Some(Event::ProjectileEnd { projectile, .. }) if *projectile == id))
                                && (v.result.is_some() || !v.projectiles().iter().any(|p| p.id == id) || gets_out(e, &v, o, id, 7, &mut Vec::new())) };
                        let mut v = w;
                        for _ in 0..9 {
                            if v.result.is_some() { break; }
                            ev.clear();
                            e.step_events(&mut v, &[RawTurn::IDLE; 2], &mut ev);
                            if ev.iter().enumerate().any(|(n, y)| matches!(y, Event::Hit { .. }) && matches!(ev.get(n + 1), Some(Event::ProjectileEnd { projectile, .. }) if *projectile == id)) { stands = 1; break; }
                        }
                        can = gets_out(e, &w, o, id, 7, &mut Vec::new()) as i32;
                        if let (1, 1, Some(i)) = (stands, can, by.get(&(t + at as i32, o))) {
                            let r = &g.recs[*i];
                            let mut se = Search::new(e, net, PvConfig::default());
                            se.iterate(&r.s, 0);
                            let l = se.root_shares()[o].clone();
                            se.end();
                            let all: f32 = l.iter().map(|a| a.1.max(0.0)).sum();
                            let mut good: Vec<(RawTurn, bool)> = Vec::new();
                            let mut ok = |t: RawTurn| { let u = RawTurn { attack: AttackIn::None, ..t }; if let Some(g) = good.iter().find(|g| g.0 == u) { return g.1; } let g = fine(u); good.push((u, g)); g };
                            parts[0] = l.iter().filter(|a| ok(a.0)).map(|a| a.1.max(0.0)).sum::<f32>() / all;
                            let (mut sum, mut yes, mut had) = (0.0f32, 0.0f32, vec![false; r.pol.len()]);
                            for a in &l { let c = class_of(&a.0); if had[c] { continue; } had[c] = true; sum += r.pol[c] as f32; if ok(a.0) { yes += r.pol[c] as f32; } }
                            if sum > 0.0 && r.kind != 0 { parts[1] = yes / sum; }
                        }
                    }
                    out += &format!("{n} {gi} {x} {t} {far} {} {kind} {} {at} {stands} {can} {:.3} {:.3}\n", if seen < 0 { 999 } else { t - seen }, hurt as u8, parts[0], parts[1]);
                }
            }
        }
        print!("{out}");
    }); });
}
