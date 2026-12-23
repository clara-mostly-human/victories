//! Which power-ups a pair of moves takes, by the map (a step what it lands on, a dash all it enters, one that stands on it has it)
//! and by the engine.
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::map::PadKind;
use victris_engine::movemap::{position, turn_of, MoveMap, GOS};
use victris_engine::Engine;

#[test]
fn takes_what_the_engine_gives() {
    for map in ["columns-21", "pillars-21", "arena-21"] {
        let e = Engine::shipped(map);
        let m = MoveMap::new(&e, |_| true);
        let pads: Vec<(usize, [i32; 2])> = e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == PadKind::Power).map(|(i, d)| (i, d.pos)).collect();
        let near: Vec<u16> = m.tiles.iter().copied().filter(|t| pads.iter().any(|(_, p)| { let q = m.tile(*t); (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) <= 5 })).collect();
        let (mut seed, mut tried, mut took) = (1u64, 0, 0);
        let mut both = 0;
        let mut roll = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        while tried < 4_000_000 {
            let (a, b, wa, wb, ga, gb) = (near[roll(near.len())], near[roll(near.len())], roll(m.n_waits()), roll(m.n_waits()), roll(GOS), roll(GOS));
            if a == b || m.may(a, wa, ga).is_none() || m.may(b, wb, gb).is_none() {
                continue;
            }
            tried += 1;
            let mut s = position(&e, [m.tile(a), m.tile(b)], [m.waits[wa], m.waits[wb]]);
            s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 9999));
            pads.iter().for_each(|(i, _)| s.pads[*i].available = true);
            let mut events = Vec::new();
            e.step_events(&mut s, &[turn_of(ga), turn_of(gb)], &mut events);
            let mut by = [0u32; 2];
            events.iter().for_each(|x| if let Event::Pickup { fighter, pos, .. } = x { by[*fighter as usize - 1] |= 1 << pads.iter().position(|p| p.1 == *pos).unwrap() });
            let (a2, b2) = m.after(a, b, ga, gb);
            let stands = [a, b].map(|t| pads.iter().position(|p| p.1 == m.tile(t)).map_or(0, |i| 1u32 << i));
            // (after that the tables count on: only what is taken as the tick begins is held against the engine there)
            if stands != [0, 0] {
                assert!((0..2).all(|i| by[i] & stands[i] == stands[i]), "{map} {a} {b} {ga} {gb}");
                continue;
            }
            let mut said = [(a, a2, ga), (b, b2, gb)].map(|(from, to, go)| {
                let (mut p, mut out, mut n) = (m.tile(from), (0u32, 0), 0);
                while go > 0 && p != m.tile(to) {
                    p = [0, 1].map(|z| p[z] + DIR_VEC[(go - 1) % 8][z]);
                    n += 1;
                    if let Some(i) = pads.iter().position(|x| x.1 == p) { out = (1 << i, if go < 9 { 99 } else { n }) }
                }
                out
            });
            // (dashes come before steps, tile by tile; where both enter the same one the first has it)
            if said[0].0 & said[1].0 != 0 {
                both += 1;
                let late = (said[0].1 < said[1].1) as usize;
                said[late].0 = 0;
            }
            assert_eq!(by, said.map(|x| x.0), "{map}: from {:?} and {:?} by {ga} and {gb} to {:?} and {:?}", m.tile(a), m.tile(b), m.tile(a2), m.tile(b2));
            took += (by != [0, 0]) as usize;
        }
        println!("{map}: {tried} pairs of moves, {took} took a power-up; in {both} both entered the same one");
    }
}
