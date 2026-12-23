//! realweapons REPLAY...: one JSON line a game and seat: by weapon and by whether the two saw each other when it was fired, how often it was
//! fired and the hp it took; pushes into walls and the zone; power-ups and health taken, hp dealt with the power-up on, ticks with it.
use serde_json::json;
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::map::PadKind;

fn main() {
    for f in std::env::args().skip(1) {
        let r = parse_replay(&std::fs::read_to_string(&f).unwrap()).unwrap();
        let e = &r.engine;
        let names: Vec<String> = e.rules.attacks.iter().map(|a| a.name.to_string()).collect();
        let mut s = e.new_match(r.seed);
        let mut events = Vec::new();
        // of a shot or a burst: were they in sight of each other when it was fired, and was the power-up on
        let mut from: HashMap<(bool, u32), (bool, bool, i32)> = HashMap::new();
        let mut c: [HashMap<String, f64>; 2] = Default::default();
        let mut far: [Vec<i32>; 2] = Default::default();
        let mut add = |x: usize, k: String, v: f64| *c[x].entry(k).or_default() += v;
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let see = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let on = |x: usize| s.fighters[x].power_until > s.tick;
            let power = [on(0), on(1)];
            let gap = (0..2).map(|i| (s.fighters[0].pos[i] - s.fighters[1].pos[i]).abs()).max().unwrap() as i32;
            let w = |b: bool| if b { "seen" } else { "hidden" };
            for x in 0..2 { add(x, "ticks".into(), 1.0); if !see { add(x, "ticks hidden".into(), 1.0); } if power[x] { add(x, "ticks power".into(), 1.0); } }
            e.step_events(&mut s, &t.turns, &mut events);
            let mut area = 0;
            for (n, ev) in events.iter().enumerate() {
                match ev {
                    Event::Attack { fighter, attack, .. } => { let x = *fighter as usize - 1; add(x, format!("fired {} {}", names[*attack as usize], w(see)), 1.0); }
                    Event::ProjectileSpawn { projectile, owner, .. } => { from.insert((false, *projectile), (see, power[*owner as usize - 1], gap)); }
                    Event::AreaSpawn { area, owner, .. } => { from.insert((true, *area), (see, power[*owner as usize - 1], gap)); }
                    Event::AreaExplode { area: x, .. } => area = *x,
                    Event::Pickup { fighter, kind, .. } => add(*fighter as usize - 1, if matches!(kind, PadKind::Power) { "power" } else { "health" }.into(), 1.0),
                    Event::Hit { attacker, attack, damage, .. } => {
                        let x = *attacker as usize - 1;
                        let k = &names[*attack as usize];
                        let at = if k == "frostburst" { from.get(&(true, area)).copied() } else if let Some(Event::ProjectileEnd { projectile, .. }) = events.get(n + 1) { from.get(&(false, *projectile)).copied() } else { None };
                        let (seen, pw, g) = at.unwrap_or((see, power[x], gap));
                        add(x, format!("hits {k} {}", w(seen)), 1.0);
                        add(x, format!("hp {k} {}", w(seen)), *damage as f64);
                        if pw { add(x, "hp with power".into(), *damage as f64); }
                        if k == "ranged" { far[x].push(g); }
                    }
                    Event::WallSlam { attacker, damage, .. } => { add(*attacker as usize - 1, "slams".into(), 1.0); add(*attacker as usize - 1, "hp slam".into(), *damage as f64); }
                    Event::Collision { attacker, damage, .. } => add(*attacker as usize - 1, "hp bump".into(), *damage as f64),
                    Event::ZoneDamage { fighter, damage } => add(2 - *fighter as usize, "hp zone".into(), *damage as f64),
                    _ => {}
                }
            }
        }
        for x in 0..2 { println!("{}", json!({ "f": f, "seat": x, "c": c[x], "far": far[x] })); }
    }
}
