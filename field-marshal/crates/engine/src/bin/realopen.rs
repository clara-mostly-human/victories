//! realopen LIST: the same lines as ownopen, for real games, with map, bot, version and the other bot in front.
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn main() {
    let list = std::env::args().nth(1).unwrap();
    for f in std::fs::read_to_string(&list).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Some(head) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        let map = head["map"].as_str().unwrap_or("").to_string();
        if map != "columns-21" && map != "pillars-21" { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let pads: HashMap<usize, usize> = e.map.pads.iter().enumerate().filter(|(_, p)| p.kind == PadKind::Power).map(|(i, _)| i).enumerate().map(|(k, i)| (i, k)).collect();
        let at = |p: [i32; 2]| e.map.pads.iter().any(|d| d.kind == PadKind::Power && d.pos == p);
        let (mut dash, mut opened, mut took) = ([999; 2], [None; 8], [0; 2]);
        let (mut on20, mut ready20, mut lead) = ([0; 2], [0; 2], [0i32; 3]);
        let mut use_ = [[[0i64; 3]; 4]; 2];
        let mut tens = [[[0i64; 5]; 5]; 2];
        let mut ev = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let now = s.tick;
            for x in 0..2 { if now == 20 { on20[x] = at(s.fighters[x].pos) as u8; ready20[x] = (s.fighters[x].cd_dash <= 0) as u8; } }
            if let Some(i) = [20, 50, 80].iter().position(|q| *q == now) { lead[i] = s.fighters[0].hp - s.fighters[1].hp; }
            let see = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let on = [s.fighters[0].power_until > now, s.fighters[1].power_until > now];
            let who = (on[0] != on[1]).then(|| if on[0] { 0 } else { 1 });
            let ten = who.map_or(0, |w: usize| ((50 - (s.fighters[w].power_until - now)).clamp(0, 49) / 10) as usize);
            if let Some(w) = who { let (p, q) = (s.fighters[0].pos, s.fighters[1].pos); let v = &mut tens[w][ten]; v[0] += 1; v[1] += see as i64; v[2] += (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) as i64; }
            let cd = [s.fighters[0].cd_dash, s.fighters[1].cd_dash];
            ev.clear();
            e.step_events(&mut s, &t.turns, &mut ev);
            for x in 0..2 {
                if s.fighters[x].cd_dash > cd[x] && dash[x] == 999 { dash[x] = now; }
                let u = &mut use_[x][on[x] as usize + 2 * on[1 - x] as usize];
                u[0] += 1;
                u[1] += see as i64;
            }
            for v in &ev {
                match v {
                    Event::Pickup { fighter, pad, kind, .. } if *kind == PadKind::Power => { let (x, k) = (*fighter as usize - 1, pads[&(*pad as usize - 1)]); if opened[k].is_none() { opened[k] = Some(x); took[x] += 1; } }
                    Event::Hit { attacker, damage, .. } | Event::WallSlam { attacker, damage, .. } | Event::Collision { attacker, damage, .. } => { let x = *attacker as usize - 1; use_[x][on[x] as usize + 2 * on[1 - x] as usize][2] += *damage as i64; if let Some(w) = who { tens[w][ten][if w == x { 3 } else { 4 }] += *damage as i64; } }
                    _ => {}
                }
            }
        }
        let z = s.result.as_ref().and_then(|x| x.winner).map_or(0, |w| if w as usize == 1 { 1 } else { -1 });
        let id: u64 = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().trim_start_matches('g').split('_').next().unwrap().parse().unwrap_or(0);
        let b = |x: usize, k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
        for x in 0..2 {
            let sg = if x == 0 { 1 } else { -1 };
            println!("{map} {} {} {} {id} {} {} {} {} {} {} {} {} {} {}", b(x, "name"), b(x, "version"), b(1 - x, "name"), z * sg, dash[x], on20[x], ready20[x], took[x], lead[0] * sg, lead[1] * sg, lead[2] * sg,
                use_[x].iter().map(|u| u.map(|v| v.to_string()).join(" ")).collect::<Vec<_>>().join(" "), tens[x].iter().map(|u| u.map(|v| v.to_string()).join(" ")).collect::<Vec<_>>().join(" "));
        }
    }
}
