//! realtick20 LIST: the dash and the first power pads at tick 20 in real games. A line a game and side: map game bot version opponent | dash ready at tick 20, the other's | tick of its last dash
//! before 20 (-1 none), and why, as far as the position tells: 1 a shot in sight would have hit it and no step got it out, 2 a shot would have hit it but a step would have done, 3 it stood
//! where frost was to land within 3 ticks and steps alone did not get it out, 4 the same but steps would have done, 0 none of these; hp it lost before that dash | dashes in ticks 0-8, in 9-19 | power-ups by tick 24, the other's | tiles to the nearest power pad at
//! ticks 14 and 18 | hp lead at 20 and 60, result | frosts and shots it sent off before tick 20 | dash ready, its own and the other's, at ticks 8, 11, 14, 17.
use victris_engine::map::PadKind;
use victris_engine::pvsearch::ways_out;
use victris_engine::replay::parse_replay;
use victris_engine::RawTurn;

/// can `x` be unhurt when all of the other's frosts of now have gone off, by steps alone (the other standing)?
fn walks(e: &victris_engine::Engine, s: &victris_engine::state::State, x: usize, hp: i32) -> bool {
    if s.fighters[x].hp < hp || s.result.is_some() { return false; }
    if !s.areas().iter().any(|a| a.owner as usize != x) { return true; }
    let mut l = vec![RawTurn::IDLE];
    if s.fighters[x].cd_move == 0 { l.extend((0..8).map(RawTurn::step)); }
    l.into_iter().any(|t| { let mut v = *s; let mut p = [RawTurn::IDLE; 2]; p[x] = t; e.step(&mut v, &p); walks(e, &v, x, hp) })
}

fn main() {
    for f in std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Some(head) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let mut s = e.new_match(r.seed);
        let mut at = vec![s];
        for t in turns.iter().take(61) { if s.result.is_some() { break; } e.step(&mut s, t); at.push(s); }
        while s.result.is_none() && (s.tick as usize) < turns.len() { let t = s.tick as usize; e.step(&mut s, &turns[t]); }
        if at.len() < 26 { continue; }
        let far = |x: usize, t: usize| { let p = at[t].fighters[x].pos; pads.iter().map(|q| (p[0] - q[0]).abs().max((p[1] - q[1]).abs())).min().unwrap_or(99) };
        let took = |x: usize| (18..25).filter(|t| at[t + 1].fighters[x].power_until > at[*t].fighters[x].power_until.max(*t as i32 + 1)).count();
        for x in 0..2 {
            let (mut last, mut why, mut lost, mut made) = (-1i32, 0, 0, [0; 2]);
            for t in 0..20 {
                let (p, q) = (&at[t].fighters[x], &at[t + 1].fighters[x]);
                if !(p.cd_dash == 0 && q.cd_dash > 0) { continue; }
                made[(t > 8) as usize] += 1;
                let mut w = at[t];
                w.result = None;
                // (the shot is seen or not: here all count that are in sight)
                why = match ways_out(e, &w, x) {
                    Some(o) if !o[0] || o.iter().any(|b| !*b) => if (0..9).any(|m| o[m]) { 2 } else { 1 },
                    _ => {
                        let frost = at[t].areas().iter().any(|a| a.owner as usize != x && a.explodes_tick - t as i32 <= 3 && (a.pos[0] - p.pos[0]).abs().max((a.pos[1] - p.pos[1]).abs()) <= a.radius);
                        if frost { if walks(e, &w, x, p.hp) { 4 } else { 3 } } else { 0 }
                    }
                };
                (last, lost) = (t as i32, at[0].fighters[x].hp - p.hp);
            }
            let b = |x: usize, k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
            let last_ = at.len() - 1;
            let lead = |t: usize| at[t.min(last_)].fighters[x].hp - at[t.min(last_)].fighters[1 - x].hp;
            let z = s.fighters[x].hp - s.fighters[1 - x].hp;
            println!("{} {} {} {} {} | {} {} | {last} {why} {lost} | {} {} | {} {} | {} {} | {} {} {} | {} {} | {}", head["map"].as_str().unwrap(), std::path::Path::new(f).file_stem().unwrap().to_string_lossy().split('_').next().unwrap(), b(x, "name"), b(x, "version"), b(1 - x, "name"),
                (at[20].fighters[x].cd_dash == 0) as u8, (at[20].fighters[1 - x].cd_dash == 0) as u8, made[0], made[1], took(x), took(1 - x), far(x, 14), far(x, 18), lead(20), lead(60), z.signum(), { let mut l: Vec<u32> = at[..21].iter().flat_map(|s| s.areas().iter().filter(|a| a.owner as usize == x).map(|a| a.id).collect::<Vec<_>>()).collect(); l.sort(); l.dedup(); l.len() }, { let mut l: Vec<u32> = at[..21].iter().flat_map(|s| s.projectiles().iter().filter(|a| a.owner as usize == x).map(|a| a.id).collect::<Vec<_>>()).collect(); l.sort(); l.dedup(); l.len() }, [8usize, 11, 14, 17].map(|t| format!("{} {}", (at[t].fighters[x].cd_dash == 0) as u8, (at[t].fighters[1 - x].cd_dash == 0) as u8)).join(" "));
        }
    }
}
