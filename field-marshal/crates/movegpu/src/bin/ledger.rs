//! ledger MAP GAMES --them NAME: a line of JSON for every tick of recorded games: where both stood, their hp, waits and
//! power-ups, what each did, and what each took off the other in the tick, by its cause. "us" is whoever isn't NAME.

use serde_json::{json, Map, Value};
use victris_engine::events::Event;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::turn::AttackIn;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&args[0]);
    let them = &args[args.iter().position(|a| a == "--them").unwrap() + 1];
    let kinds = weapons(&e);
    let mut files: Vec<_> = std::fs::read_dir(&args[1]).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    let mut events = Vec::new();
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        let us = r.bots[0].starts_with(them) as usize;
        let mut s = r.engine.new_match(r.seed);
        for turn in &r.ticks {
            let side = |i: usize| {
                let (w, power) = waits(&s, i, &kinds);
                let p = s.fighters[i].pos;
                let did = match turn.turns[i].attack { AttackIn::Named { attack, .. } => kinds.iter().position(|k| *k == attack as usize).map_or(0, |k| k + 1), _ => 0 };
                json!({"at": p, "hp": s.fighters[i].hp, "waits": w.to_vec(), "power": power, "go": go_of(&turn.turns[i]), "did": did})
            };
            let (tick, both) = (s.tick, [side(us), side(1 - us)]);
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            let mut took = [Map::new(), Map::new()];
            for x in &events {
                let (by, what, damage) = match x {
                    Event::Hit { attacker, attack, damage, .. } => (*attacker as usize - 1, ["gun", "push", "frost"][kinds.iter().position(|k| *k == *attack as usize).unwrap_or(0)], *damage),
                    Event::WallSlam { attacker, damage, .. } => (*attacker as usize - 1, "wall", *damage),
                    Event::Collision { attacker, damage, .. } => (*attacker as usize - 1, "bump", *damage),
                    Event::ZoneDamage { fighter, damage } => (2 - *fighter as usize, "zone", *damage),
                    _ => continue,
                };
                let of = took[(by != us) as usize].entry(what).or_insert(Value::from(0));
                *of = Value::from(of.as_i64().unwrap() + damage as i64);
            }
            println!("{}", json!({"game": r.seed, "tick": tick, "us": both[0], "them": both[1], "we took": took[0], "they took": took[1]}));
        }
    }
}
