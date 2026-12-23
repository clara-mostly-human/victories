//! mirrors HABITS: do the odds of the other's moves come out the same on a position and on its mirror images, and if not, by which marks?
use std::collections::BTreeMap;
use victris_engine::habits::{marks, Odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::state::FState;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let w: Vec<f32> = serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap();
    let (facts, m) = (Facts::of(&e), Facts::of(&e).m);
    let mut s = e.new_match(0);
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 900));
    let odds = Odds::new(facts, &e, &s, 0, &w);
    let (mut off, mut all, mut most) = (0, 0, (0.0f32, String::new()));
    let mut by: BTreeMap<u32, (usize, f32)> = BTreeMap::new();
    for mi in m.mirrors.iter().filter(|x| x.x || x.y) {
        for (a, ta) in m.tiles.iter().enumerate() {
            for (b, tb) in m.tiles.iter().enumerate().filter(|b| b.0 != a) {
                let (a2, b2) = (m.place(m.image(*ta, *mi)), m.place(m.image(*tb, *mi)));
                for can in 1..4 {
                    let mut worst = 0.0f32;
                    for g in 0..GOS {
                        let d = (odds.of(a, can, g)[b] - odds.of(a2, can, m.flip_go(g, *mi))[b2]).abs();
                        all += 1;
                        off += (d > 1e-3) as usize;
                        worst = worst.max(d);
                    }
                    if worst > most.0 {
                        most = (worst, format!("other on {:?}, mover on {:?}, may {can}, mirror x {} y {}", m.tile(*ta), m.tile(*tb), mi.x, mi.y));
                    }
                    if worst > 1e-3 {
                        let at = |a: usize, b: usize| {
                            let mut s = s;
                            (s.fighters[0].pos, s.fighters[0].state) = (m.tile(m.tiles[b]), FState::Idle);
                            (s.fighters[0].cd_move, s.fighters[0].cd_dash) = ((can & 1 == 0) as i32, 5 * (can & 2 == 0) as i32);
                            s.fighters[1].pos = m.tile(m.tiles[a]);
                            marks(facts, &e, &s, 0, s.fighters[1].pos, Part::Map)
                        };
                        let (one, two) = (at(a, b), at(a2, b2));
                        for (g, x) in &one {
                            let Some((_, y)) = two.iter().find(|y| y.0 == m.flip_go(*g, *mi)) else { continue };
                            let sum = |v: &[(u32, f32)], k: u32| v.iter().filter(|p| p.0 == k).map(|p| p.1).sum::<f32>();
                            for k in x.iter().chain(y.iter()).map(|p| p.0).collect::<std::collections::BTreeSet<_>>() {
                                let d = (sum(x, k) - sum(y, k)).abs();
                                if d > 1e-6 {
                                    let e = by.entry(if k < 66 { k } else { 1000 + (k - 66) / 100 }).or_default();
                                    *e = (e.0 + 1, e.1.max(d * w[k as usize].abs()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!("{off} of {all} odds differ by more than 0.001 between mirror images; most {:.3}: {}", most.0, most.1);
    by.iter().for_each(|(k, (n, d))| println!("mark {k}: {n} times, up to {d:.3} in weight"));
}
