//! darkflight LIST: shots of real games fired at a fighter out of sight (before the shooter's step and after it). A line each: map, bot, version, tiles
//! apart, ticks since the other was last seen, did it hurt, off a wall; if the other stood still: ticks until it hurts (0: never), off a wall; the nearest
//! the shot comes to the tile the other stood on (tiles), and the tick of it, and off a wall by then.
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::turn::AttackIn;
use victris_engine::{Engine, RawTurn, State};

/// Tick in which the shot of fighter `x` hurts, was it off a wall; nearest it came to `q`, in which tick, off a wall by then.
fn fly(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize) -> (i32, bool, i32, i32, bool) {
    let q = s.fighters[1 - x].pos;
    let (mut s, mut ev, mut mine, mut wall) = (*s, Vec::new(), None, false);
    let mut near = (99, 0, false);
    for k in 0..16 {
        if s.result.is_some() { break; }
        ev.clear();
        e.step_events(&mut s, &turns.get(k).copied().unwrap_or([RawTurn::IDLE; 2]), &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::ProjectileBounce { projectile, .. } if Some(*projectile) == mine => wall = true,
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return (k as i32 + 1, wall, 0, k as i32 + 1, wall); } },
                _ => {}
            }
        }
        if let Some(p) = s.projectiles().iter().find(|p| Some(p.id) == mine) {
            let d = (p.pos[0] - q[0]).abs().max((p.pos[1] - q[1]).abs());
            if d < near.0 { near = (d, k as i32 + 1, wall); }
        } else if k > 0 { break; }
    }
    (0, wall, near.0, near.1, near.2)
}

fn main() {
    for f in std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Some(head) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        if head["map"] == "arena-21" { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let (mut s, mut seen) = (e.new_match(r.seed), -1);
        for i in 0..turns.len() {
            if s.result.is_some() { break; }
            let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if sees { seen = s.tick; }
            for x in 0..2 {
                let t = turns[i][x];
                let AttackIn::Named { attack, .. } = t.attack else { continue };
                if sees || attack as usize != gun || s.fighters[x].cd_attack[gun] != 0 || s.fighters[x].state != victris_engine::FState::Idle { continue; }
                let mut pair = [RawTurn::IDLE; 2];
                pair[x] = RawTurn { attack: AttackIn::None, ..t };
                let mut n = s;
                e.step(&mut n, &pair);
                let (p, q) = (n.fighters[x].pos, s.fighters[1 - x].pos);
                if can_see(&e.rules, &e.map, p, q) { continue; }
                let real = fly(e, &s, &turns[i..], x);
                pair[x] = t;
                let still = fly(e, &s, &[pair], x);
                let b = |k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
                println!("{} {} {} {} {} {} {} {} {} {} {} {}", head["map"].as_str().unwrap(), b("name"), b("version"), (p[0] - q[0]).abs().max((p[1] - q[1]).abs()), if seen < 0 { 999 } else { s.tick - seen }, (real.0 > 0) as u8, real.1 as u8, still.0, still.1 as u8, still.2, still.3, still.4 as u8);
            }
            e.step(&mut s, &turns[i]);
        }
    }
}
