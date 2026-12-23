//! realaims MAP LIST: where every shot and frost of real games was aimed, a line each: game, bot, kind, in sight (1) or not, tiles between the
//! aim and the other's tile before the turn, the same after it, tiles between the two fighters, did it hurt, and is such a turn (same move, same
//! attack, same tile) on the search's list with the shots past corners, off walls and the frost beside corners (`turns_full`, corner 3).
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, TargetIn};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut list = Vec::new();
    for f in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut ev = Vec::new();
        let mut rows: Vec<(String, bool)> = Vec::new();
        let mut from: HashMap<(bool, u32), usize> = HashMap::new();
        let id = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            let see = can_see(&e.rules, &e.map, p[0], p[1]);
            let on: [i32; 2] = [0, 1].map(|x| {
                let AttackIn::Named { attack, target: TargetIn::Tile(q) } = t.turns[x].attack else { return -1 };
                turns_full(e, &s, x, &[], 3, &mut list);
                list.iter().any(|u| u.mv == t.turns[x].mv && u.dash == t.turns[x].dash && matches!(u.attack, AttackIn::Named { attack: b, target: TargetIn::Tile(w) } if b == attack && w == q)) as i32
            });
            e.step_events(&mut s, &t.turns, &mut ev);
            let far = |q: [i32; 2], w: [i32; 2]| (q[0] - w[0]).abs().max((q[1] - w[1]).abs());
            let mut area = 0;
            for (n, v) in ev.iter().enumerate() {
                match v {
                    Event::ProjectileSpawn { projectile, owner, target, .. } => {
                        let x = *owner as usize - 1;
                        from.insert((false, *projectile), rows.len());
                        rows.push((format!("{id} {} shot {} {} {} {} {}", r.bots[x].replace(' ', "_"), see as u8, far(*target, p[1 - x]), far(*target, s.fighters[1 - x].pos), far(p[0], p[1]), on[x]), false));
                    }
                    Event::AreaSpawn { area, owner, pos, .. } => {
                        let x = *owner as usize - 1;
                        from.insert((true, *area), rows.len());
                        rows.push((format!("{id} {} frost {} {} {} {} {}", r.bots[x].replace(' ', "_"), see as u8, far(*pos, p[1 - x]), far(*pos, s.fighters[1 - x].pos), far(p[0], p[1]), on[x]), false));
                    }
                    Event::AreaExplode { area: x, .. } => area = *x,
                    Event::Hit { attack, .. } => {
                        let k = if e.rules.attacks[*attack as usize].name == "frostburst" { Some((true, area)) } else if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { Some((false, *projectile)) } else { None };
                        if let Some(i) = k.and_then(|k| from.get(&k)) { rows[*i].1 = true; }
                    }
                    _ => {}
                }
            }
        }
        for (l, h) in rows { println!("{l} {}", h as u8); }
    }
}
