//! padtally NAME DIR..: the pads taken in the arena's replays of DIR, a game, by the fighter NAME and by its opponent: power pads and hp healed, each pad's first taking and all its
//! later ones apart, and the difference with its 95% range over the games. With --each, first a line for every time a pad fills: game, tick, 1 for a power pad, 0 the first time,
//! steps to it for NAME and for the other 15, 10, 5 and 0 ticks before, hp of both when it filled, 1 if they saw each other then, who took it (0 NAME, 1 the other, 2 nobody), how
//! many ticks after, and hp of NAME less the other's when it was taken and 25, 50 and 80 ticks later.

use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::events::Event;
use victris_engine::geom::{add, DIR_VEC, P};
use victris_engine::Engine;

/// Steps from every tile to `target` (u16::MAX where it cannot be reached).
fn dist_map(e: &Engine, target: P) -> Vec<u16> {
    let idx = |p: P| (p[1] * e.map.w + p[0]) as usize;
    let mut d = vec![u16::MAX; (e.map.w * e.map.h) as usize];
    d[idx(target)] = 0;
    let mut next = std::collections::VecDeque::from([target]);
    while let Some(p) = next.pop_front() {
        for dir in 0..8u8 {
            let from = add(p, DIR_VEC[((dir + 4) % 8) as usize]);
            if !e.map.in_bounds(from) || e.map.is_wall(from) || e.map.step_blocked(from, dir) || d[idx(from)] != u16::MAX { continue; }
            d[idx(from)] = d[idx(p)] + 1;
            next.push_back(from);
        }
    }
    d
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let each = a.iter().position(|x| x == "--each").map(|k| a.remove(k)).is_some();
    // a game's [first power, later power, first healed, later healed][side: 0 NAME]
    let mut games: Vec<[[f64; 2]; 4]> = Vec::new();
    for f in a[1..].iter().flat_map(|d| std::fs::read_dir(d).unwrap()) {
        let f = f.unwrap().path();
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        let Some(me) = r.bots.iter().position(|n| *n == a[0]) else { continue };
        let e = &r.engine;
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health.as_ref()).map_or(0, |h| h.amount);
        let (mut s, mut events, mut taken, mut g) = (e.new_match(r.seed), Vec::new(), vec![false; e.map.pads.len()], [[0.0; 2]; 4]);
        // (each pad's last filling: its line so far and the tick, till it is taken)
        let mut full: Vec<Option<(String, i32)>> = vec![None; e.map.pads.len()];
        let steps: Vec<Vec<u16>> = e.map.pads.iter().map(|p| dist_map(e, p.pos)).collect();
        let (mut trail, mut ahead, mut rows) = (Vec::new(), Vec::new(), Vec::new());
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            trail.push([s.fighters[me].pos, s.fighters[1 - me].pos]);
            ahead.push(s.fighters[me].hp - s.fighters[1 - me].hp);
            let hp = [s.fighters[0].hp, s.fighters[1].hp];
            e.step_events(&mut s, &t.turns, &mut events);
            for ev in &events {
                if let Event::PickupSpawn { pad, kind, .. } = ev {
                    let p = *pad as usize - 1;
                    let far = |back: usize, i: usize| trail.get(trail.len().wrapping_sub(1 + back)).map_or(99, |x: &[P; 2]| steps[p][(x[i][1] * e.map.w + x[i][0]) as usize]);
                    let far: Vec<String> = [15, 10, 5, 0].iter().map(|b| format!("{}\t{}", far(*b, 0), far(*b, 1))).collect();
                    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) as u8;
                    let line = format!("{}\t{}\t{}\t{}\t{}", f.file_stem().unwrap().to_string_lossy(), s.tick, (*kind == PadKind::Power) as u8, taken[p] as u8, far.join("\t"));
                    full[p] = Some((format!("{line}\t{}\t{}\t{sees}", s.fighters[me].hp, s.fighters[1 - me].hp), s.tick));
                }
                let Event::Pickup { fighter, pad, kind, .. } = ev else { continue };
                if let Some((line, tick)) = full[*pad as usize - 1].take().filter(|_| each) {
                    rows.push((format!("{line}\t{}\t{}", (*fighter as usize - 1 != me) as u8, s.tick - tick), ahead.len() - 1));
                }
                let (i, later) = (*fighter as usize - 1, std::mem::replace(&mut taken[*pad as usize - 1], true) as usize);
                let (row, worth) = match kind {
                    PadKind::Power => (later, 1.0),
                    PadKind::Health => (2 + later, heal.min((e.rules.max_hp - hp[i]).max(0)) as f64),
                };
                g[row][(i != me) as usize] += worth;
            }
        }
        ahead.push(s.fighters[me].hp - s.fighters[1 - me].hp);
        for (line, at) in rows {
            let then: Vec<String> = [0, 25, 50, 80].iter().map(|k| ahead[(at + k).min(ahead.len() - 1)].to_string()).collect();
            println!("{line}\t{}", then.join("\t"));
        }
        for (line, _) in full.into_iter().flatten().filter(|_| each) {
            println!("{line}\t2\t999");
        }
        games.push(g);
    }
    let n = games.len().max(1) as f64;
    println!("{} games, a game: {} / its opponent", games.len(), a[0]);
    for (k, name) in ["power pads, first", "power pads, later", "hp healed, first", "hp healed, later"].iter().enumerate() {
        let mean = |f: &dyn Fn(&[f64; 2]) -> f64| games.iter().map(|g| f(&g[k])).sum::<f64>() / n;
        let d = mean(&|x| x[0] - x[1]);
        let off = 1.96 * (mean(&|x| (x[0] - x[1] - d).powi(2)) / n).sqrt();
        println!("{name}: {:.2} / {:.2}, {d:+.2} +-{off:.2}", mean(&|x| x[0]), mean(&|x| x[1]));
    }
}
