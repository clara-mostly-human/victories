//! owntick20 MAP FILES.own...: the dash and the first power pads at tick 20 in self-play games. A line a game and side: file game side | dash ready at tick 20, the same of the other, tick of its
//! last dash before 20 (-1 none), was that dash its search's most shared kind of turn (1) or only drawn (0), the share its search gave to dashes there | power-ups it took by tick 24, the
//! other's | tiles to the nearest power pad at ticks 14 and 18 | its search's value for itself at ticks 12, 16, 20 and the result (win 1, draw 0) | the shares its search gave to dashes in
//! ticks 0-8 and 9-19, added up over the ticks in which it could dash, and how many dashes it made in them | hp lead at ticks 20 and 60 | frosts and shots it sent off before tick 20 | dash ready, its own and the other's, at ticks 8, 11, 14, 17.
use std::collections::HashMap;
use victris_engine::map::PadKind;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::ATTACKS;
use victris_engine::state::Fighter;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
    for (fi, f) in a[1..].iter().enumerate() {
        for (gi, g) in Game::read_all(&std::fs::read(f).unwrap()).into_iter().enumerate() {
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            let own = |t: i32, x: usize| -> Option<Fighter> { (0..4).find_map(|k| by.get(&(t - k, x)).map(|i| { let mut f = g.recs[*i].s.fighters[x]; f.cd_dash = (f.cd_dash - k).max(0); f })) };
            if own(24, 0).is_none() || own(24, 1).is_none() { continue; }
            let ready = |x: usize| own(20, x).unwrap().cd_dash == 0;
            for x in 0..2 {
                let (mut last, mut best, mut part, mut sums, mut made) = (-1, 0, 0.0f32, [0.0f32; 2], [0; 2]);
                for t in 0..20 {
                    let (Some(i), Some(p), Some(q)) = (by.get(&(t, x)), own(t, x), own(t + 1, x)) else { continue };
                    if p.cd_dash > 0 { continue; }
                    let pol = &g.recs[*i].pol;
                    let all: f32 = pol.iter().map(|v| *v as f32).sum();
                    let share = if all > 0.0 { pol.iter().enumerate().filter(|(c, _)| c / ATTACKS >= 9).map(|(_, v)| *v as f32).sum::<f32>() / all } else { 0.0 };
                    let late = (t > 8) as usize;
                    sums[late] += share;
                    if q.cd_dash > 0 {
                        made[late] += 1;
                        let top = (0..pol.len()).max_by_key(|c| pol[*c]).unwrap();
                        (last, best, part) = (t, (top / ATTACKS >= 9) as i32, share);
                    }
                }
                let took = |x: usize| (18..25).filter(|t| own(*t, x).zip(own(*t + 1, x)).is_some_and(|(p, q)| q.power_until > p.power_until && q.power_until > *t + 1)).count();
                let far = |t: i32| own(t, x).map_or(99, |f| pads.iter().map(|p| (p[0] - f.pos[0]).abs().max((p[1] - f.pos[1]).abs())).min().unwrap());
                let sign = if x == 0 { 1.0 } else { -1.0 };
                let val = |t: i32| (0..4).find_map(|k| by.get(&(t + k, x)).and_then(|i| g.recs[*i].q)).map_or(9.0, |q| q * sign);
                let lead = |t: i32| own(t, x).zip(own(t, 1 - x)).map_or(999, |(a, b)| a.hp - b.hp);
                println!("{fi} {gi} {x} | {} {} {last} {best} {part:.3} | {} {} | {} {} | {:.3} {:.3} {:.3} {} | {:.3} {:.3} {} {} | {} {} | {} {} | {}", ready(x) as u8, ready(1 - x) as u8, took(x), took(1 - x), far(14), far(18), val(12), val(16), val(20), g.z as i32 * sign as i32, sums[0], sums[1], made[0], made[1], lead(20), lead(60), { let mut l: Vec<i32> = (1..21).filter_map(|t| by.get(&(t, x))).flat_map(|i| g.recs[*i].s.areas().iter().filter(|a| a.owner as usize == x).map(|a| a.launched_tick).collect::<Vec<_>>()).collect(); l.sort(); l.dedup(); l.len() }, { let mut l: Vec<u32> = (1..21).filter_map(|t| by.get(&(t, x))).flat_map(|i| g.recs[*i].s.projectiles().iter().filter(|a| a.owner as usize == x).map(|a| a.id).collect::<Vec<_>>()).collect(); l.sort(); l.dedup(); l.len() }, [8, 11, 14, 17].map(|t| format!("{} {}", own(t, x).is_some_and(|f| f.cd_dash == 0) as u8, own(t, 1 - x).is_some_and(|f| f.cd_dash == 0) as u8)).join(" "));
            }
        }
    }
}
