//! darkaims MAP LIST: shots of real games fired at a fighter out of sight (before the shooter's move and after it). A line each: game, bot, tiles
//! apart, did it hurt, how many shots our search has on offer with the same step (`turns_full`, corner 3), would one of them have hurt too (the
//! other plays on as it did), can the other's tile be reached from there at all, straight or off a wall; how many ways to shoot reach a tile it can
//! step to this tick or the next, and the ticks until the shot hurt.
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, TargetIn};
use victris_engine::{Engine, RawTurn, State};
type P = [i32; 2];

/// Ticks until the shot fighter `x` fires in the first tick of `turns` hurts the other, 0: never.
fn hurts(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize) -> u32 {
    let (mut s, mut ev, mut mine) = (*s, Vec::new(), None);
    for (k, t) in turns.iter().take(14).enumerate() {
        if s.result.is_some() { return 0; }
        ev.clear();
        e.step_events(&mut s, t, &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return k as u32 + 1; } },
                _ => {}
            }
        }
    }
    0
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut list = Vec::new();
    for f in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
        let id = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let mut s = e.new_match(r.seed);
        for i in 0..turns.len() {
            if s.result.is_some() { break; }
            for x in 0..2 {
                let t = turns[i][x];
                let AttackIn::Named { attack, target: TargetIn::Tile(_) } = t.attack else { continue };
                if attack as usize != gun || s.fighters[x].cd_attack[gun] != 0 { continue; }
                let q = s.fighters[1 - x].pos;
                let mut pair = [RawTurn::IDLE; 2];
                pair[x] = RawTurn { attack: AttackIn::None, ..t };
                let mut n = s;
                e.step(&mut n, &pair);
                let p: P = n.fighters[x].pos;
                if can_see(&e.rules, &e.map, s.fighters[x].pos, q) || can_see(&e.rules, &e.map, p, q) { continue; }
                let hit = hurts(e, &s, &turns[i..], x);
                turns_full(e, &s, x, &[], 3, &mut list);
                let mine: Vec<RawTurn> = list.iter().filter(|u| u.mv == t.mv && u.dash == t.dash && matches!(u.attack, AttackIn::Named { attack: b, .. } if b == attack)).copied().collect();
                let also = mine.iter().any(|u| { let mut l = turns[i..].to_vec(); l.truncate(14); l[0][x] = *u; hurts(e, &s, &l, x) > 0 });
                let reach = |c: P| e.map.shot_aim(p, c).or_else(|| e.map.shot_aim_off_wall(p, c, 2));
                // the tiles it can be on after one and two steps
                let mut near: Vec<P> = vec![q];
                for _ in 0..2 { for c in near.clone() { for d in 0..8u8 { if !e.map.step_blocked(c, d) { let v = victris_engine::geom::DIR_VEC[d as usize]; let w = [c[0] + v[0], c[1] + v[1]]; if !near.contains(&w) { near.push(w); } } } } }
                let mut aims: Vec<P> = near.iter().filter(|c| **c != p).filter_map(|c| reach(*c)).collect();
                aims.sort_unstable(); aims.dedup();
                let lanes = aims.iter().filter(|w| { let mut l = turns[i..].to_vec(); l.truncate(14); l[0][x].attack = AttackIn::Named { attack, target: TargetIn::Tile(**w) }; hurts(e, &s, &l, x) > 0 }).count();
                println!("{id} {} {} {} {} {} {} {} {} {hit}", r.bots[x].replace(' ', "_"), (p[0] - q[0]).abs().max((p[1] - q[1]).abs()), (hit > 0) as u8, mine.len(), also as u8, (p != q && reach(q).is_some()) as u8, aims.len(), lanes);
            }
            e.step(&mut s, &turns[i]);
        }
    }
}
