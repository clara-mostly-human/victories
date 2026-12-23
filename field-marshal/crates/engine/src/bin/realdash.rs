//! realdash LIST: of real games, how often a fighter has its dash ready when the two come into sight again. A line a game and seat: map, bot,
//! version, the other bot, meetings, of them with the dash ready, meetings after 6 ticks or more out of sight, of them with it ready; ticks out of
//! sight, of them with it ready; dashes started out of sight, and in sight.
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
        let mut c = [[0u32; 8]; 2];
        let mut hidden = 0;
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let see = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let cd = [s.fighters[0].cd_dash, s.fighters[1].cd_dash];
            for x in 0..2 {
                let ready = (cd[x] <= 0) as u32;
                if see && hidden > 0 { c[x][0] += 1; c[x][1] += ready; if hidden >= 6 { c[x][2] += 1; c[x][3] += ready; } }
                if !see { c[x][4] += 1; c[x][5] += ready; }
            }
            hidden = if see { 0 } else { hidden + 1 };
            e.step(&mut s, &t.turns);
            for x in 0..2 { if s.fighters[x].cd_dash > cd[x] { c[x][6 + see as usize] += 1; } }
        }
        let b = |x: usize, k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
        for x in 0..2 {
            println!("{} {} {} {} {} {}", std::path::Path::new(f).file_stem().unwrap().to_string_lossy(), map, b(x, "name"), b(x, "version"), b(1 - x, "name"), c[x].map(|v| v.to_string()).join(" "));
        }
    }
}
