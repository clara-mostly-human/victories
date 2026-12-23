//! zonecount DIR [--them songbird] [--map columns-21]: what the closing zone takes in recorded games, by stage: how many games get there, hp a
//! tick by weapons and by the zone, how the one outside got there.
use victris_engine::geom::chebyshev;
use victris_engine::replay::parse_replay;
use victris_engine::step::zone_radius_at;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].as_str());
    let e = Engine::shipped(word("--map").unwrap_or("columns-21"));
    let them = word("--them").unwrap_or("songbird");
    let from = [0, 200, 260, 320, 380, 440, 500];
    // by stage: games there, ticks, [us, them]: hp lost by weapons, by the zone, ticks outside, times it began: by its own step, stayed as it shrank, pushed
    let mut sum = vec![[[0f64; 6]; 2]; from.len()];
    let (mut games, mut ticks, mut wins) = (vec![0f64; from.len()], vec![0f64; from.len()], vec![[0f64; 2]; from.len()]);
    // by ticks to the next shrink, 40 before to 20 after, on the one who is outside of the next ring: [us, them]
    let mut late = vec![[[0f64; 2]; 60]; 2];
    let mut files: Vec<_> = std::fs::read_dir(&args[0]).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(f).unwrap();
        let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap_or("")).unwrap_or_default();
        let Some(q) = (0..2).find(|i| head["bots"][*i]["name"].as_str().unwrap_or("").starts_with(them)) else { continue };
        let Some(r) = parse_replay(&text).ok().filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
        let mut s = r.engine.new_match(r.seed);
        let mut seen = 0;
        for turn in &r.ticks {
            if s.result.is_some() { break }
            let k = from.iter().rposition(|t| s.tick >= *t).unwrap();
            for z in seen..=k { games[z] += 1.0 }
            seen = k + 1;
            ticks[k] += 1.0;
            let was = s;
            e.step(&mut s, &turn.turns);
            for i in 0..2 {
                let who = (i == q) as usize;
                let (x, y) = (&was.fighters[i], &s.fighters[i]);
                let (d0, d1) = (chebyshev(x.pos, e.map.center), chebyshev(y.pos, e.map.center));
                let out = d1 > was.zone_radius;
                let z = if out { (e.rules.zone.damage_base + e.rules.zone.damage_step * x.ticks_outside.div_euclid(e.rules.zone.damage_step_ticks)).min(x.hp) } else { 0 };
                let c = &mut sum[k][who];
                c[1] += z as f64;
                c[0] += (x.hp - y.hp - z).max(0) as f64;
                c[2] += out as u8 as f64;
                if out && x.ticks_outside == 0 {
                    let pushed = (x.pos != y.pos) && victris_engine::stayout::go_of(&turn.turns[i]) == 0;
                    c[if pushed { 5 } else if x.pos == y.pos || d1 <= d0 { 4 } else { 3 }] += 1.0;
                }
                let next = zone_radius_at(&e.rules, &e.map, was.tick + 40);
                if next < was.zone_radius || zone_radius_at(&e.rules, &e.map, was.tick) < zone_radius_at(&e.rules, &e.map, was.tick - 20) {
                    let to = (0..60).find(|k| zone_radius_at(&e.rules, &e.map, was.tick - 20 + k) > zone_radius_at(&e.rules, &e.map, was.tick - 19 + k));
                    if let Some(to) = to { let r = zone_radius_at(&e.rules, &e.map, was.tick - 19 + to); late[who][59 - to as usize][0] += 1.0; late[who][59 - to as usize][1] += (d1 > r) as u8 as f64; }
                }
            }
        }
        let won = s.result.as_ref().and_then(|x| x.winner);
        for z in 0..seen { if let Some(w) = won { wins[z][(w as usize == q + 1) as usize] += 1.0 } }
    }
    for k in 0..from.len() {
        println!("from tick {:3} (radius {:2}): {:5} games, {:6} ticks; won by us {:.2}, by {them} {:.2}", from[k], zone_radius_at(&e.rules, &e.map, from[k]), games[k], ticks[k], wins[k][0] / games[k], wins[k][1] / games[k]);
        for who in 0..2 {
            let c = sum[k][who];
            println!("    {}: a tick {:.3} hp by weapons, {:.3} by the zone; {:.2} hp a game there by the zone, {:.2} ticks outside; began by a step out {:.2} a game, as it shrank {:.2}, moved without a move {:.2}", if who == 0 { "we" } else { them }, c[0] / ticks[k], c[1] / ticks[k], c[1] / games[k], c[2] / games[k], c[3] / games[k], c[4] / games[k], c[5] / games[k]);
        }
    }
    for who in 0..2 { println!("  {} outside of the next ring, 40 ticks before the shrink to 20 after: {}", if who == 0 { "we" } else { them }, (0..60).step_by(4).map(|k| format!("{}: {:.2}", k as i32 - 40, late[who][k][1] / late[who][k][0].max(1.0))).collect::<Vec<_>>().join(", ")) }
}
