//! frostcount OUT NAME=DIR[:BOT].. [--map columns-21]: how often a frost that is ready is thrown, by how long the other's dash still takes and
//! how far it is, and what both lost in the 10 ticks after. BOT: only what the bot whose name begins so throws; !BOT: only the others.
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::weapons;
use victris_engine::state::FState;
use victris_engine::Engine;

const DASH: usize = 13;
const FAR: usize = 12;
const AFTER: usize = 10;

/// ready ticks, thrown, thrown in one of the next 5 ticks; hp the other and the thrower lost in 10 ticks: when thrown, when not
#[derive(Clone, Copy, Default)]
struct Cell([f64; 7]);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let map = args.iter().position(|a| a == "--map").map_or("columns-21", |i| args[i + 1].as_str());
    let e = Engine::shipped(map);
    let frost = weapons(&e)[2];
    let mut out = serde_json::Map::new();
    for part in args[1..].iter().filter(|a| a.contains('=')) {
        let (name, rest) = part.split_once('=').unwrap();
        let (dir, bot) = rest.split_once(':').unwrap_or((rest, ""));
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
        files.sort();
        let mut games: Vec<Vec<Cell>> = Vec::new();
        let mut places: Vec<Vec<[f64; 3]>> = Vec::new();
        for f in files {
            let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
            if r.engine.map.name != e.map.name { continue }
            let throws = [0, 1].map(|i| match bot.strip_prefix('!') { Some(b) => !r.bots[i].starts_with(b), None => r.bots[i].starts_with(bot) });
            let mut s = r.engine.new_match(r.seed);
            let mut events = Vec::new();
            // by tick: for each fighter whether its frost is ready, the other's dash, how far; thrown; hp each lost
            let mut way: Vec<([Option<(usize, usize)>; 2], [bool; 2], [f64; 2])> = Vec::new();
            // (whether the frost of each waits: how long, the other's dash, how far)
            let mut waits: Vec<[Option<[usize; 3]>; 2]> = Vec::new();
            for turn in &r.ticks {
                if s.result.is_some() { break }
                let was = s;
                let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos).clamp(1, FAR as i32) as usize - 1;
                let ready = [0, 1].map(|i| {
                    let (x, y) = (&s.fighters[i], &s.fighters[1 - i]);
                    (throws[i] && x.cd_attack[frost] == 0 && x.state == FState::Idle && x.power_until <= s.tick && y.power_until <= s.tick && y.state == FState::Idle).then(|| (y.cd_dash.clamp(0, 12) as usize, d))
                });
                waits.push([0, 1].map(|i| {
                    let (x, y) = (&s.fighters[i], &s.fighters[1 - i]);
                    (throws[i] && x.state == FState::Idle && x.power_until <= s.tick && y.power_until <= s.tick && y.state == FState::Idle && s.tick >= 40).then(|| [match x.cd_attack[frost] { 0 => 0, 1..=4 => 1, _ => 2 }, match y.cd_dash { 0 => 0, 1..=6 => 1, 7..=9 => 2, _ => 3 }, match d { 0..=1 => 0, 2..=3 => 1, 4..=6 => 2, _ => 3 }])
                }));
                r.engine.step_events(&mut s, &turn.turns, &mut events);
                let mut thrown = [false; 2];
                for x in &events { if let Event::AreaSpawn { owner, .. } = x { thrown[*owner as usize - 1] = true } }
                way.push((ready, thrown, [0, 1].map(|i| (was.fighters[i].hp - s.fighters[i].hp).max(0) as f64)));
            }
            let mut cells = vec![Cell::default(); DASH * FAR];
            for t in 0..way.len() {
                for i in 0..2 {
                    let Some((dash, d)) = way[t].0[i] else { continue };
                    let lost = |i: usize| way[t..].iter().take(AFTER + 1).map(|x| x.2[i]).sum::<f64>();
                    let c = &mut cells[dash * FAR + d].0;
                    let now = way[t].1[i];
                    c[0] += 1.0;
                    c[1] += now as u8 as f64;
                    c[2] += way[t..].iter().take(5).any(|x| x.1[i]) as u8 as f64;
                    let k = if now { 3 } else { 5 };
                    c[k] += lost(1 - i);
                    c[k + 1] += lost(i);
                }
            }
            let mut place = vec![[0f64; 3]; 48];
            for (t, w) in waits.iter().enumerate() {
                for i in 0..2 {
                    let Some([f, d, a]) = w[i] else { continue };
                    let c = &mut place[(f * 4 + d) * 4 + a];
                    let lost = |i: usize| way[t..].iter().take(12).enumerate().map(|(k, x)| 0.98f64.powi(k as i32) * x.2[i]).sum::<f64>();
                    *c = [c[0] + 1.0, c[1] + lost(1 - i), c[2] + lost(i)];
                }
            }
            places.push(place);
            games.push(cells);
        }
        println!("{name}: {} games; by the other's dash, then how far: ready ticks, thrown in the tick, within 5; in the tick and 10 more the other lost less the thrower lost: thrown, not thrown, the first less the second", games.len());
        for (dash, d) in [("ready", 0..1usize), ("1-3", 1..4), ("4-6", 4..7), ("7-9", 7..10), ("10-12", 10..13)] {
            for (far, a) in [("1-2", 0..2usize), ("3-4", 2..4), ("5-6", 4..6), ("7-8", 6..8), ("9+", 8..12), ("all up to 8", 0..8)] {
                let of: Vec<[f64; 7]> = games.iter().map(|g| d.clone().flat_map(|x| a.clone().map(move |y| x * FAR + y)).fold([0.0; 7], |s, k| std::array::from_fn(|z| s[z] + g[k].0[z]))).collect();
                let s = of.iter().fold([0.0; 7], |s, x| std::array::from_fn(|z| s[z] + x[z]));
                if s[0] < 1.0 { continue }
                let (n1, n0) = (s[1].max(1.0), (s[0] - s[1]).max(1.0));
                let (m1, m0) = ((s[3] - s[4]) / n1, (s[5] - s[6]) / n0);
                // (its error by games)
                let err = of.iter().map(|x| ((x[3] - x[4] - m1 * x[1]) / n1 - (x[5] - x[6] - m0 * (x[0] - x[1])) / n0).powi(2)).sum::<f64>().sqrt();
                println!("  dash {dash:<6} {far:<12} {:>6} ready, {:.3} in the tick, {:.3} within 5; thrown the other loses {:5.1}, the thrower {:5.1}; not thrown {:5.1}, {:5.1}; {:+.1} (+-{err:.1})", s[0], s[1] / s[0], s[2] / s[0], s[3] / n1, s[4] / n1, s[5] / n0, s[6] / n0, m1 - m0);
            }
        }
        println!("  whether it is thrown or not: what the other (its dash so) and the owner of the frost lose in 12 ticks with the frost ready, waiting 1 to 4, waiting 5 and more; what ready costs the other more than 5 and more, both sides");
        for (a, far) in ["1-2", "3-4", "5-7", "8+"].iter().enumerate() {
            for (d, dash) in ["ready", "1-6", "7-9", "10-12"].iter().enumerate() {
                let sum = |f: usize| places.iter().fold([0.0; 3], |s, g| std::array::from_fn(|z| s[z] + g[(f * 4 + d) * 4 + a][z]));
                let v = [0, 1, 2].map(sum);
                let m = v.map(|x| [x[1] / x[0].max(1.0), x[2] / x[0].max(1.0)]);
                let err = places.iter().map(|g| [0usize, 2].iter().map(|f| { let x = g[(f * 4 + d) * 4 + a]; (if *f == 0 { 1.0 } else { -1.0 }) * (x[1] - x[2] - (m[*f][0] - m[*f][1]) * x[0]) / v[*f][0].max(1.0) }).sum::<f64>().powi(2)).sum::<f64>().sqrt();
                println!("    {far} tiles, dash {dash:<6} {}; {:+.2} (+-{err:.2})", [0, 1, 2].map(|f| format!("{:5.2} {:5.2} ({})", m[f][0], m[f][1], v[f][0])).join(" | "), m[0][0] - m[0][1] - m[2][0] + m[2][1]);
            }
        }
        let sum: Vec<[f64; 7]> = (0..DASH * FAR).map(|k| games.iter().fold([0.0; 7], |s, g| std::array::from_fn(|z| s[z] + g[k].0[z]))).collect();
        out.insert(name.into(), serde_json::json!({ "games": games.len(), "cells": sum.chunks(FAR).collect::<Vec<_>>() }));
    }
    std::fs::write(&args[0], serde_json::to_string(&serde_json::json!({ "map": map, "cells": "[the other's dash ready in 0 to 12 ticks][how far, 1 to 12 and more]: [ticks in which the frost is ready and both are free and unpowered, thrown in that tick, thrown in one of 5 ticks from that one on, hp the other lost in that tick and 10 more where thrown, hp the thrower lost there, the same two where not thrown]; sums, divide by the counts", "who": out })).unwrap()).unwrap();
}
