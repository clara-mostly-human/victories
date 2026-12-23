//! realpads MAP KIND(power|health) OUT0 OUT1 US LIST: `ownpads` for real games: the games where a bot of US (names with commas between) is fighter
//! 0 go to OUT0, those where it is fighter 1 to OUT1. LIST: replay files (unpacked), one a line.
use std::io::Write;
use victris_engine::map::PadKind;
use victris_engine::padrace::PadRaces;
use victris_engine::replay::parse_replay;
use victris_engine::step::zone_radius_at;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let kind = if a[1] == "power" { PadKind::Power } else { PadKind::Health };
    let races = PadRaces::new(&Engine::shipped(&a[0]), kind);
    let mut out = [&a[2], &a[3]].map(|f| std::io::BufWriter::new(std::fs::File::create(f).unwrap()));
    let us: Vec<&str> = a[4].split(',').collect();
    let d = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    for f in std::fs::read_to_string(&a[5]).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let Some(x) = r.bots.iter().position(|b| us.contains(&b.as_str())) else { continue };
        let Some(end) = &r.result else { continue };
        let z = match end.winner { Some(1) => 1, Some(2) => -1, _ => 0 };
        let id: String = std::path::Path::new(f).file_name().unwrap().to_string_lossy().chars().filter(|c| c.is_ascii_digit()).take(7).collect();
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut ev = Vec::new();
        let mut all = vec![s];
        for t in &r.ticks { if s.result.is_some() { break; } e.step_events(&mut s, &t.turns, &mut ev); all.push(s); }
        let last = all.len() - 1;
        let first = e.rules.pickups.as_ref().unwrap().first_spawn;
        for i in (0..e.map.pads.len()).filter(|i| e.map.pads[*i].kind == kind) {
            let p = e.map.pads[i].pos;
            let long = if kind == PadKind::Power { e.rules.pickups.as_ref().unwrap().power.as_ref().unwrap().respawn } else { e.rules.pickups.as_ref().unwrap().health.as_ref().unwrap().respawn };
            // taken: the time it comes back jumps
            let mut fill = first;
            for t in 1..=last {
                if all[t].pads[i].respawn_tick != all[t - 1].pads[i].respawn_tick && !all[t].pads[i].available && t as i32 >= fill {
                    let by = if d(all[t].fighters[0].pos, p) <= d(all[t].fighters[1].pos, p) { 0 } else { 1 };
                    writeln!(out[x], "fill {id} {fill} {t} {by} {i} {last} 0 {z} 0").unwrap();
                    fill = t as i32 + long;
                }
            }
            if fill <= last as i32 {
                let cover = (fill..=last as i32).find(|t| zone_radius_at(&e.rules, &e.map, *t) < d(p, e.map.center)).unwrap_or(0);
                writeln!(out[x], "fill {id} {fill} 0 2 {i} {last} {cover} {z} 0").unwrap();
            }
        }
        for t in 0..last {
            for st in races.standings(e, &all[t]).unwrap_or_default() {
                writeln!(out[x], "turn {id} {t} {} {} {} 2 0 9.0 0", st.pad, st.left, st.sure.unwrap_or(2)).unwrap();
            }
        }
    }
}
