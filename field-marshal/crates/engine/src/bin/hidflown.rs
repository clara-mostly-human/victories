//! hidflown LIST DIR [MAP]: (columns-21) what hits a fighter in a turn that began with neither seeing the other. A line for each such hit of a shot or blast: game, the name of who is
//! hit, tick, turns out of sight, what (shot, blast), hp, turns since it was fired, whether the one it hits saw it being fired, for how many turns it had it
//! in sight or had seen it before while a move still led out, and whether it made one that did not in the last of these.
//! What happens beside that (pushes, slams) gets a line with "other".

use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

/// A shot or blast in the air: when it was fired, whether its target saw that and knows of it, the turns with a way out left, and whether the last of them was missed.
#[derive(Clone, Copy, Default)]
struct Flown {
    fired: usize,
    seen: bool,
    known: bool,
    out: u32,
    missed: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let base = Engine::shipped(args.get(2).map_or("columns-21", |m| m));
    let facts = Facts::of_feet(&base);
    for id in std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap()) {
        let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let (mut ev, mut since) = (Vec::new(), 0);
        let mut air: [HashMap<(bool, u32), Flown>; 2] = Default::default();
        for (k, turn) in r.ticks.iter().enumerate() {
            if s.result.is_some() {
                break;
            }
            let hidden = !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            since = if hidden { since + 1 } else { 0 };
            for i in 0..2 {
                let go = go_of(&turn.turns[i]);
                let there = facts.air(e, &s, i);
                let shots = s.projectiles().iter().filter(|p| p.owner as usize == 1 - i).map(|p| ((false, p.id), p.pos));
                let blasts = s.areas().iter().filter(|a| a.owner as usize == 1 - i).map(|a| ((true, a.id), a.pos));
                for ((id, pos), a) in shots.chain(blasts).zip(&there) {
                    let f = air[i].entry(id).or_default();
                    f.known |= f.seen || can_see(&e.rules, &e.map, s.fighters[i].pos, pos);
                    if f.known && a.out.iter().any(|o| *o == Some(true)) {
                        f.out += 1;
                        f.missed = a.out[go] != Some(true);
                    }
                }
            }
            e.step_events(&mut s, &turn.turns, &mut ev);
            for x in &ev {
                match x {
                    Event::ProjectileSpawn { projectile, owner, pos, .. } => {
                        let i = 2 - *owner as usize;
                        air[i].insert((false, *projectile), Flown { fired: k, seen: can_see(&e.rules, &e.map, s.fighters[i].pos, *pos), ..Default::default() });
                    }
                    Event::AreaSpawn { area, owner, pos, .. } => {
                        let i = 2 - *owner as usize;
                        air[i].insert((true, *area), Flown { fired: k, seen: can_see(&e.rules, &e.map, s.fighters[i].pos, *pos), ..Default::default() });
                    }
                    _ => {}
                }
            }
            if !hidden {
                continue;
            }
            for x in &ev {
                let (i, hp, what) = match x {
                    Event::Hit { target, attack, damage, .. } => (*target as usize - 1, *damage, match e.rules.attacks[*attack as usize].kind { AttackKind::Projectile { .. } => "shot", AttackKind::Area { .. } => "blast", _ => "other" }),
                    Event::WallSlam { target, damage, .. } => (*target as usize - 1, *damage, "other"),
                    _ => continue,
                };
                let ended = ev.iter().find_map(|x| match x {
                    Event::ProjectileEnd { projectile, reason: "hit", .. } if what == "shot" => air[i].get(&(false, *projectile)),
                    Event::AreaExplode { area, .. } if what == "blast" => air[i].get(&(true, *area)),
                    _ => None,
                });
                let f = ended.copied().unwrap_or(Flown { fired: k, ..Default::default() });
                println!("{id}\t{}\t{k}\t{since}\t{what}\t{hp}\t{}\t{}\t{}\t{}", r.bots[i], k - f.fired, f.seen as u8, f.out, f.missed as u8);
            }
        }
    }
}
