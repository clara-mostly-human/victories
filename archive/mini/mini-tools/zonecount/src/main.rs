// For each replay (.jsonl): per fighter what took hp and gave it back, from the rules engine, with the recorded hash of every tick checked.
use serde_json::json;
use victris_engine::{events::Event, map::PadKind, replay::parse_replay};
fn main() {
    for f in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&f).unwrap();
        let r = match parse_replay(&text) { Ok(r) => r, Err(e) => { println!("{}", json!({"file": f, "error": e})); continue } };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let max = e.rules.max_hp;
        let mut o = [[0i64; 8]; 2]; // zone, hits+slams+collisions taken, health pads, healed, power pads, ticks outside the zone, zone in last 60 ticks, still while outside
        let (mut wrong, mut unexplained) = (0, 0i64);
        let mut zones: Vec<(usize, i64, i64)> = vec![];
        let mut first_zone = [-1i64; 2]; let (mut run, mut stay) = ([1i64; 2], [0i64; 2]);
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let before = [s.fighters[0].hp, s.fighters[1].hp];
            let pos = [s.fighters[0].pos, s.fighters[1].pos];
            let mut ev = vec![];
            e.step_events(&mut s, &t.turns, &mut ev);
            if let Some(h) = &t.hash { if e.state_hash(&s) != *h { wrong += 1; } }
            let mut lost = [0i64; 2]; let mut pads = [0i64; 2];
            for x in &ev { match x {
                Event::ZoneDamage { fighter, damage } => { let i = (*fighter - 1) as usize; o[i][0] += *damage as i64; lost[i] += *damage as i64; o[i][5] += 1; zones.push((i, t.tick, *damage as i64)); if first_zone[i] < 0 { first_zone[i] = t.tick; } if pos[i] == s.fighters[i].pos { o[i][7] += 1; } }
                Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } => { let i = (*target - 1) as usize; o[i][1] += *damage as i64; lost[i] += *damage as i64; }
                Event::Collision { fighters, damage, .. } => { for g in fighters { let i = (*g - 1) as usize; o[i][1] += *damage as i64; lost[i] += *damage as i64; } }
                Event::Pickup { fighter, kind, .. } => { let i = (*fighter - 1) as usize; if *kind == PadKind::Health { o[i][2] += 1; pads[i] += 1; } else { o[i][4] += 1; } }
                _ => {}
            } }
            for i in 0..2 {
                run[i] = if pos[i] == s.fighters[i].pos { run[i] + 1 } else { 1 }; stay[i] = stay[i].max(run[i]);
                let d = s.fighters[i].hp as i64 - before[i] as i64 + lost[i];
                if pads[i] > 0 { o[i][3] += d.max(0); if d < 0 { unexplained += -d; } }
                else if d != 0 && s.fighters[i].hp > 0 { unexplained += d.abs(); }
            }
        }
        let last = s.tick as i64;
        for (i, t, d) in &zones { if last - t <= 60 { o[*i][6] += d; } }
        let side = |i: usize| json!({"zone": o[i][0], "taken": o[i][1], "hpads": o[i][2], "healed": o[i][3], "power": o[i][4], "zone_ticks": o[i][5], "zone_last60": o[i][6], "zone_still": o[i][7], "first_zone": first_zone[i], "longest_stay": stay[i], "hp": s.fighters[i].hp});
        println!("{}", json!({"file": f, "bots": r.bots, "winner": s.result.as_ref().and_then(|x| x.winner), "ticks": last, "max": max, "wrong": wrong, "unexplained": unexplained, "s": [side(0), side(1)]}));
    }
}
