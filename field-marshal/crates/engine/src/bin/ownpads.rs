//! ownpads MAP KIND(power|health) OUT FILES.own...: every time a pad fills: which side could then surely be first (feet only, the movement
//! map), who took it and how long it lay there; and every turn with a pad free that a side could surely take: did it.
//! The true position is put together from what each side knows of itself.
use std::io::Write;
use victris_engine::map::PadKind;
use victris_engine::ownlog::Game;
use victris_engine::padrace::PadRaces;
use victris_engine::state::State;
use victris_engine::step::zone_radius_at;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let kind = if a[1] == "power" { PadKind::Power } else { PadKind::Health };
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let races = PadRaces::new(&e, kind);
    let d = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    // a free pad: filled at, sure side then (2 none, 3 not known), taken at (0 never), by (2 nobody); then a turn
    writeln!(out, "what game a b c d e f g h").unwrap();
    for g in a[3..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        let mut own: [Vec<Option<(State, Option<f32>)>>; 2] = [vec![None; 700], vec![None; 700]];
        for r in &g.recs { if (r.tick as usize) < 700 { own[r.me as usize][r.tick as usize] = Some((r.s, r.q)); } }
        let last = (0..700).rev().find(|t| own[0][*t].is_some() && own[1][*t].is_some()).unwrap_or(0);
        // the true positions
        let mut s: Vec<Option<State>> = (0..=last).map(|t| match (&own[0][t], &own[1][t]) { (Some(a), Some(b)) => { let mut s = a.0; s.fighters[1] = b.0.fighters[1]; Some(s) } _ => None }).collect();
        let pads: Vec<usize> = (0..e.map.pads.len()).filter(|i| e.map.pads[*i].kind == kind).collect();
        // who took which pad when: the one whose power-up grew, or that knows the pad as just taken while it stands by it
        let respawn = |s: &State, i: usize| s.pads[i].respawn_tick;
        for &i in &pads {
            let p = e.map.pads[i].pos;
            let first = e.rules.pickups.as_ref().unwrap().first_spawn;
            let long = if kind == PadKind::Power { e.rules.pickups.as_ref().unwrap().power.as_ref().unwrap().respawn } else { e.rules.pickups.as_ref().unwrap().health.as_ref().unwrap().respawn };
            let mut takes: Vec<(i32, usize)> = Vec::new();
            for t in 1..=last {
                for x in 0..2 {
                    let (Some(n), Some(b)) = (&own[x][t], &own[x][t - 1]) else { continue };
                    let (n, b) = (&n.0, &b.0);
                    let got = if kind == PadKind::Power { n.fighters[x].power_until > b.fighters[x].power_until } else { n.fighters[x].hp > b.fighters[x].hp };
                    if got && !n.pads[i].available && respawn(n, i) > n.tick + long - 4 && d(n.fighters[x].pos, p) <= 3
                        && takes.last().map_or(true, |k| k.0 + long - 3 < t as i32) { takes.push((t as i32, x)); }
                }
            }
            // the free times
            let mut fill = first;
            let mut k = 0;
            loop {
                let taken = takes.get(k).copied();
                let till = taken.map_or(last as i32 + 1, |v| v.0);
                // the pad as it truly is
                for t in fill - 20..till { if let Some(Some(s)) = s.get_mut(t.max(0) as usize) { s.pads[i].available = t >= fill; s.pads[i].respawn_tick = fill; } }
                if fill <= last as i32 {
                    writeln!(out, "fill {} {fill} {} {} {i} {} {} {} 0", g.id, taken.map_or(0, |v| v.0), taken.map_or(2, |v| v.1), last,
                        (fill..till).find(|t| zone_radius_at(&e.rules, &e.map, *t) < d(p, e.map.center)).unwrap_or(0), g.z).unwrap();
                }
                match taken { Some(v) => { fill = v.0 + long; k += 1; } None => break }
            }
            for t in 0..=last { if let Some(s) = &mut s[t] { for v in takes.iter() { if (v.0..v.0 + long).contains(&(t as i32)) { s.pads[i].available = false; s.pads[i].respawn_tick = v.0 + long; } } } }
        }
        // every turn: how each pad stands, and whether the next state has it taken
        for t in 0..last {
            let (Some(n), Some(m)) = (&s[t], &s[t + 1]) else { continue };
            let Some(all) = races.standings(&e, n) else { continue };
            for st in all {
                let f = &n.fighters;
                let p = e.map.pads[st.pad].pos;
                let took = st.left == 0 && !m.pads[st.pad].available;
                let by = if !took { 2 } else if d(m.fighters[0].pos, p) <= d(m.fighters[1].pos, p) { 0 } else { 1 };
                let x = st.sure.unwrap_or(2);
                let v = if x < 2 { own[x][t].as_ref().and_then(|v| v.1).unwrap_or(9.0) } else { 9.0 };
                writeln!(out, "turn {} {t} {} {} {x} {by} {} {v:.3} {}", g.id, st.pad, st.left,
                    if x < 2 { d(f[x].pos, p) * 100 + d(f[1 - x].pos, p) } else { d(f[0].pos, p).min(d(f[1].pos, p)) },
                    if x < 2 { (g.z as i32 * if x == 0 { 1 } else { -1 }) * 10000 + (f[x].hp - f[1 - x].hp) * 10 + (f[x].power_until > t as i32) as i32 } else { 0 }).unwrap();
            }
        }
    }
}
