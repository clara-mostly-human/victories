//! hidticks A <replay .jsonl>...: every tick of arena replays as a line: game, tick, 1 if they see each other, the zone's radius after it, then for A and
//! for the other: how far from the centre, hp, hp lost to the zone and to all else on the tick, the ticks its power-up still runs, the move made.

use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::step::zone_radius_at;
use victris_engine::stayout::go_of;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for f in &args[1..] {
        let Some(r) = std::fs::read_to_string(f).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
        let Some(me) = r.bots.iter().position(|n| *n == args[0]) else { continue };
        let (e, name) = (&r.engine, f.rsplit('/').next().unwrap().trim_end_matches(".jsonl"));
        let (mut s, mut events, mut out) = (e.new_match(r.seed), Vec::new(), String::new());
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let (seen, tick) = (can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos), s.tick);
            e.step_events(&mut s, &t.turns, &mut events);
            out += &format!("{name}\t{tick}\t{}\t{}", seen as u8, zone_radius_at(&e.rules, &e.map, tick));
            for i in [me, 1 - me] {
                let (mut zone, mut hits) = (0, 0);
                for ev in &events {
                    match ev {
                        Event::ZoneDamage { fighter, damage } if *fighter as usize == i + 1 => zone += damage,
                        Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target as usize == i + 1 => hits += damage,
                        _ => {}
                    }
                }
                let f = &s.fighters[i];
                out += &format!("\t{}\t{}\t{zone}\t{hits}\t{}\t{}", chebyshev(f.pos, e.map.center), f.hp, f.power_until.max(s.tick) - s.tick, go_of(&t.turns[i]));
            }
            out += "\n";
        }
        print!("{out}");
    }
}
