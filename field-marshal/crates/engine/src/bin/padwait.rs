//! padwait <replay .jsonl>...: how long a side stays beside a pad that is full and in the zone without taking it. A line a stretch of turns in which one side could have the pad in
//! 2 turns or fewer, from 8 turns on: game, side, its name, 1 for a power pad, the first tick, how many turns, in how many of them it did nothing, in how many both did nothing,
//! in how many the two saw each other, the hp it was missing when it began, the turns the other needed then, and how it ended (0 it took the pad, 1 the other did, 2 neither).

use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::step::zone_radius_at;
use victris_engine::RawTurn;

fn main() {
    let mut facts: Option<(String, Facts)> = None;
    for f in std::env::args().skip(1) {
        let Some(r) = std::fs::read_to_string(&f).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
        let (e, name) = (&r.engine, f.rsplit('/').next().unwrap().trim_end_matches(".jsonl"));
        if facts.as_ref().map_or(true, |x| x.0 != e.map.name) {
            facts = Some((e.map.name.clone(), Facts::of_feet(e)));
        }
        let facts = &facts.as_ref().unwrap().1;
        let (mut s, mut events) = (e.new_match(r.seed), Vec::new());
        // (for each side and pad: first tick, turns, still, both still, seen, missing hp, the other's turns)
        let mut runs = vec![[None::<[i32; 7]>; 2]; e.map.pads.len()];
        let mut out = String::new();
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let seen = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let radius = zone_radius_at(&e.rules, &e.map, s.tick);
            let turns = |s: &victris_engine::State, i: usize, p: usize| facts.at(s, i).map_or(99, |at| facts.turns_to(at, e.map.pads[p].pos) as i32);
            let before = s;
            e.step_events(&mut s, &t.turns, &mut events);
            let took: Vec<(usize, usize)> = events.iter().filter_map(|ev| if let Event::Pickup { fighter, pad, .. } = ev { Some((*pad as usize - 1, *fighter as usize - 1)) } else { None }).collect();
            let idle = |i: usize| t.turns[i] == RawTurn { shout: t.turns[i].shout, ..RawTurn::IDLE };
            for (p, pad) in e.map.pads.iter().enumerate() {
                for i in 0..2 {
                    let near = before.pads[p].available && chebyshev(pad.pos, e.map.center) <= radius && turns(&before, i, p) <= 2;
                    if near {
                        let x = runs[p][i].get_or_insert_with(|| [before.tick, 0, 0, 0, 0, e.rules.max_hp - before.fighters[i].hp, turns(&before, 1 - i, p)]);
                        x[1] += 1;
                        x[2] += idle(i) as i32;
                        x[3] += (idle(0) && idle(1)) as i32;
                        x[4] += seen as i32;
                    }
                    let taken = took.iter().find(|x| x.0 == p).map(|x| (x.1 != i) as i32);
                    if !near || taken.is_some() || s.result.is_some() {
                        if let Some(x) = runs[p][i].take().filter(|x| x[1] >= 8) {
                            out += &format!("{name}\t{i}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", r.bots[i], (pad.kind == PadKind::Power) as u8, x[0], x[1], x[2], x[3], x[4], x[5], x[6], taken.unwrap_or(2));
                        }
                    }
                }
            }
        }
        println!("{name}\tend\t{}\t{}\t{}", r.bots[0], r.bots[1], s.tick);
        print!("{out}");
    }
}
