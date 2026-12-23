//! padlog REPLAY: damage by what did it, and every pad: when it came back, where both stood, who took it
use std::collections::BTreeMap;
use victris_engine::events::Event;
use victris_engine::observe::can_see;
fn main() {
    let f = std::env::args().nth(1).unwrap();
    let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let e = &r.engine;
    let mut s = e.new_match(r.seed);
    let mut by: BTreeMap<(u8, String, bool), i32> = BTreeMap::new();
    let mut ev = Vec::new();
    let mut up: Vec<Option<(i32, String)>> = e.map.pads.iter().map(|_| None).collect();
    for t in &r.ticks {
        if s.result.is_some() { break; }
        let seen = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
        let b4 = s;
        for (k, p) in s.pads.iter().enumerate().take(e.map.pads.len()) {
            if p.available && up[k].is_none() { up[k] = Some((s.tick, format!("us {:?} {} them {:?} {}{}", s.fighters[0].pos, s.fighters[0].hp, s.fighters[1].pos, s.fighters[1].hp, if seen { " in sight" } else { " hidden" }))); }
        }
        e.step_events(&mut s, &t.turns, &mut ev);
        for v in &ev {
            match v {
                Event::Hit { attacker, attack, damage, ricochet, .. } => *by.entry((*attacker, format!("{}{}", e.rules.attacks[*attack as usize].name, if *ricochet { " off a wall" } else { "" }), seen)).or_default() += damage,
                Event::WallSlam { attacker, damage, .. } => *by.entry((*attacker, "wall slam".into(), seen)).or_default() += damage,
                Event::Collision { attacker, damage, .. } => *by.entry((*attacker, "collision".into(), seen)).or_default() += damage,
                Event::ZoneDamage { fighter, damage } => *by.entry((3 - *fighter, "zone".into(), seen)).or_default() += damage,
                Event::Pickup { fighter, pad, kind, pos } => {
                    let k = *pad as usize - 1;
                    let i = *fighter as usize - 1;
                    println!("tick {} {} {:?} {} taken by {} (hp {} to {}); back since {}", b4.tick, kind.name(), pos, k, if i == 0 { "us" } else { "them" }, b4.fighters[i].hp, s.fighters[i].hp, up.get(k).cloned().flatten().map_or("?".into(), |u| format!("{}: {}", u.0, u.1)));
                    if k < up.len() { up[k] = None; }
                }
                _ => {}
            }
        }
    }
    for (k, v) in by { println!("by {} {} {}: {v}", if k.0 == 1 { "us" } else { "them" }, k.1, if k.2 { "in sight" } else { "out of sight when it hit" }); }
    println!("end hp {} {} dealt {} {}", s.fighters[0].hp, s.fighters[1].hp, s.fighters[0].damage_dealt, s.fighters[1].damage_dealt);
}
