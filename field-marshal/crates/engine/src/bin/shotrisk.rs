//! What a go costs in shots and frost, from recorded games: how often a shot fired in the same turn
//! hits after a go, by how open the go leaves the fighter to one (`Dodge::open`), and what the shots
//! and blasts in the air take after a go that gives up the last way out of them.
//!
//! shotrisk LIST DIR > OUT
//!
//! LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the other's name. One line
//! a turn and fighter, `us` or `them` as the one who could be hit:
//! - A, the other could fire: game, who, tick, sees the other, tiles apart, goes it had, how many of them no
//!   shot can hit, how open the one it played was, did the other fire, hp the shot took
//! - B, something in the air it can still get out of the way of: game, who, tick, sees the other, goes it
//!   had, how many of them keep a way out, does the one it played, hp taken by what was in the air

use std::fmt::Write;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::dangers::{Dodge, Ways};
use victris_engine::movemap::MoveMap;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::stayout::go_of;
use victris_engine::{Engine, FState};

fn game(d: &Dodge, shots: &Ways, id: &str, us: usize, text: &str) -> Result<String, String> {
    let r = parse_replay(text)?;
    let (e, m) = (&r.engine, d.m);
    if !e.map.floor_tiles().map(|p| m.tile_at(p)).eq(m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let mut s = e.new_match(r.seed);
    let mut events = Vec::new();
    // by turn and the one who could be hit: the lines so far, and the hp to be put at their end
    let mut fired: Vec<[Option<String>; 2]> = Vec::new();
    let mut air: Vec<[Option<String>; 2]> = Vec::new();
    let mut took: Vec<[[i32; 2]; 2]> = Vec::new();
    // the turn each shot was fired in
    let mut from = std::collections::HashMap::new();
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let now = s.tick as usize;
        fired.push([None, None]);
        air.push([None, None]);
        took.push([[0; 2]; 2]);
        for v in 0..2 {
            let (f, o) = (&s.fighters[v], &s.fighters[1 - v]);
            let who = if v == us { "us" } else { "them" };
            let sees = can_see(&e.rules, &e.map, f.pos, o.pos) as u8;
            // a step or dash the engine refuses is no move
            let go = match go_of(&t.turns[v]) {
                g @ 1..=8 if f.state == FState::Idle && f.cd_move == 0 && !e.map.step_blocked(f.pos, g as u8 - 1) => g,
                g @ 9.. if f.state == FState::Idle && f.cd_dash == 0 => g,
                _ => 0,
            };
            if o.cd_attack[d.gun] == 0 && o.state == FState::Idle {
                let open = d.open(shots, &s, v);
                let sure = open.iter().flatten().filter(|x| **x == 0.0).count();
                let x = open[go].ok_or("a go it does not have")?;
                fired[now][v] = Some(format!("A\t{id}\t{who}\t{now}\t{sees}\t{}\t{}\t{sure}\t{x:.4}", chebyshev(f.pos, o.pos), open.iter().flatten().count()));
            }
            let threat = d.in_the_air(&s, v);
            if !threat.hits.is_empty() && d.gets_out(f, s.tick, &threat) {
                let out = d.gets_out_after(&s, v, &threat);
                let keep = out.iter().filter(|x| **x == Some(true)).count();
                air[now][v] = Some(format!("B\t{id}\t{who}\t{now}\t{sees}\t{}\t{keep}\t{}", out.iter().flatten().count(), out[go].ok_or("a go it does not have")? as u8));
            }
        }
        let before = s;
        e.step_events(&mut s, &t.turns, &mut events);
        from.extend((before.next_projectile_id..s.next_projectile_id).map(|id| (id, now)));
        for ev in &events {
            let Event::Hit { target, attack, damage, .. } = ev else { continue };
            let (v, a) = (*target as usize - 1, *attack as usize);
            let start = if a == d.gun {
                // (both can be hit in one tick: the shot that is not its own)
                let ids = events.iter().filter_map(|x| match x {
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => Some(*projectile),
                    _ => None,
                });
                let own = |id: u32| before.projectiles().iter().any(|p| p.id == id && p.owner as usize == v);
                ids.filter(|id| !own(*id)).map(|id| from[&id]).min().ok_or("a hit without a shot")?
            } else if a == d.frost {
                let Some(b) = before.areas().iter().find(|a| a.owner as usize != v && a.explodes_tick as usize == now) else { continue };
                b.launched_tick as usize
            } else {
                continue;
            };
            if a == d.gun {
                took[start][v][0] += damage;
            }
            (start + 1..=now).for_each(|t| took[t][v][1] += damage);
        }
        for v in 0..2 {
            if let Some(l) = &mut fired[now][v] {
                let shot = events.iter().any(|x| matches!(x, Event::Attack { fighter, attack, .. } if *fighter as usize == 2 - v && *attack as usize == d.gun));
                write!(l, "\t{}", shot as u8).unwrap();
            }
        }
        if t.hash.as_ref().is_some_and(|h| s.result.is_some() && *h != e.state_hash(&s)) {
            return Err("ends differently in this engine".into());
        }
    }
    let mut out = String::new();
    for ((f, a), hp) in fired.iter().zip(&air).zip(&took) {
        for v in 0..2 {
            if let Some(l) = &f[v] {
                writeln!(out, "{l}\t{}", hp[v][0]).unwrap();
            }
            if let Some(l) = &a[v] {
                writeln!(out, "{l}\t{}", hp[v][1]).unwrap();
            }
        }
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (list, dir) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1]);
    let e = Engine::shipped("columns-21");
    let m = MoveMap::new(&e, |_| true);
    let d = Dodge::new(&e, &m);
    let shots = d.shots();
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let text = std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string());
                match text.and_then(|t| game(&d, &shots, f[0], f[1].parse().unwrap(), &t)) {
                    Ok(l) => print!("{l}"),
                    Err(why) => eprintln!("{}: {why}", f[0]),
                }
            });
        }
    });
}
