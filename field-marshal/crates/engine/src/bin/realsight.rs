//! realsight LIST: a line for each real game: map, the two bots, ticks, ticks out of sight, the first tick in sight, ticks of the game after it,
//! of those out of sight, and the hp dealt by both while they did not see each other and in all.
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn main() {
    let list = std::env::args().nth(1).unwrap();
    for f in std::fs::read_to_string(&list).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Some(head) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let (mut n, mut dark, mut first, mut after, mut after_dark, mut hp_dark, mut hp) = (0, 0, -1, 0, 0, 0, 0);
        let mut ev = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let see = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            n += 1;
            dark += !see as i32;
            if see && first < 0 { first = s.tick; }
            if first >= 0 { after += 1; after_dark += !see as i32; }
            ev.clear();
            e.step_events(&mut s, &t.turns, &mut ev);
            for v in &ev {
                if let Event::Hit { damage, .. } | Event::WallSlam { damage, .. } | Event::Collision { damage, .. } = v {
                    hp += *damage;
                    if !see { hp_dark += *damage; }
                }
            }
        }
        let b = |x: usize, k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
        println!("{} {} {} {n} {dark} {first} {after} {after_dark} {hp_dark} {hp}", head["map"].as_str().unwrap_or("?"), b(0, "name"), b(1, "name"));
    }
}
