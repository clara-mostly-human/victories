//! ownopen MAP FILES.own...: the opening and the use of the power-up in the lesson games. A line a game and side: game, result for this side, tick of
//! its first dash, on a power pad at tick 20, dash ready at tick 20, how many of the two opening power pads it took first, hp lead at ticks 20, 50
//! and 80; then for the ticks in which neither, only this side, only the other, and both have the power-up: ticks, ticks in sight, hp it dealt; then while
//! only this side has it, for each ten ticks of the fifty: ticks, ticks in sight, tiles apart (sum), hp dealt, hp taken.
use std::collections::HashMap;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let z = &e.rules.zone;
    let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
    for g in a[1..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        // each side as it knows itself, tick by tick
        let own: HashMap<(i32, usize), _> = g.recs.iter().map(|r| ((r.tick, r.me as usize), &r.s.fighters[r.me as usize])).collect();
        let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
        // a side that may not act (stunned) has no record of that tick: it is taken as in its last one, and the hp it lost counts at its next
        let mut own = own;
        for t in 1..=last { for x in 0..2 { if !own.contains_key(&(t, x)) { if let Some(f) = own.get(&(t - 1, x)).copied() { own.insert((t, x), f); } } } }
        let mut dash = [None; 2];
        let mut opened: Vec<Option<usize>> = vec![None; pads.len()];
        let mut took = [0; 2];
        let mut use_ = [[[0i64; 3]; 4]; 2];
        let mut tens = [[[0i64; 5]; 5]; 2];
        for t in 0..last {
            let (Some(p), Some(q)) = (own.get(&(t, 0)), own.get(&(t, 1))) else { continue };
            let (Some(pn), Some(qn)) = (own.get(&(t + 1, 0)), own.get(&(t + 1, 1))) else { continue };
            let (now, next) = ([p, q], [pn, qn]);
            let see = can_see(&e.rules, &e.map, p.pos, q.pos);
            let on = [p.power_until > t, q.power_until > t];
            for x in 0..2 {
                if next[x].cd_dash > now[x].cd_dash && dash[x].is_none() { dash[x] = Some(t); }
                if next[x].power_until > now[x].power_until && next[x].power_until > t + 1 {
                    if let Some(i) = pads.iter().position(|d| *d == next[x].pos) { if opened[i].is_none() { opened[i] = Some(x); took[x] += 1; } }
                }
                let o = 1 - x;
                let k = on[x] as usize + 2 * on[o] as usize;
                let zone = if next[o].ticks_outside > now[o].ticks_outside { (z.damage_base + z.damage_step * now[o].ticks_outside.div_euclid(z.damage_step_ticks)) as i64 } else { 0 };
                let u = &mut use_[x][k];
                u[0] += 1;
                u[1] += see as i64;
                let dealt = ((now[o].hp - next[o].hp) as i64 - zone).max(0);
                u[2] += dealt;
                if on[x] != on[o] {
                    let who = if on[x] { x } else { o };
                    let v = &mut tens[who][((50 - (now[who].power_until - t)).clamp(0, 49) / 10) as usize];
                    if who == x { v[0] += 1; v[1] += see as i64; v[2] += (p.pos[0] - q.pos[0]).abs().max((p.pos[1] - q.pos[1]).abs()) as i64; v[3] += dealt; } else { v[4] += dealt; }
                }
            }
        }
        // the last blow
        if g.z != 0 {
            let o = if g.z > 0 { 1 } else { 0 };
            if let (Some(f), Some(q)) = (own.get(&(last, o)), own.get(&(last, 1 - o))) {
                if f.hp <= 40 { use_[1 - o][(q.power_until > last) as usize + 2 * (f.power_until > last) as usize][2] += f.hp as i64; }
            }
        }
        let lead = |t: i32, x: usize| own.get(&(t, x)).zip(own.get(&(t, 1 - x))).map_or(0, |(p, q)| p.hp - q.hp);
        for x in 0..2 {
            let f = own.get(&(20, x));
            println!("{} {} {} {} {} {} {} {} {} {} {}", g.id, g.z as i32 * if x == 0 { 1 } else { -1 }, dash[x].unwrap_or(999), f.is_some_and(|f| pads.contains(&f.pos)) as u8, f.is_some_and(|f| f.cd_dash <= 0) as u8,
                took[x], lead(20, x), lead(50, x), lead(80, x), use_[x].iter().map(|u| u.map(|v| v.to_string()).join(" ")).collect::<Vec<_>>().join(" "), tens[x].iter().map(|u| u.map(|v| v.to_string()).join(" ")).collect::<Vec<_>>().join(" "));
        }
    }
}
