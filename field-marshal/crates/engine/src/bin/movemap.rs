//! The movement map of a map (`victris_engine::movemap`): how many positions it has, how large
//! it is, how long it takes, and a backward pass over it.
//!
//! movemap [MAP] [--check 1] [--reached 1] [--ticks N] [--setups FILE [--gain HP] [--theirs N]]
//!
//! With --setups the passes are over the setups of the file (`victris_engine::setups`), with all our
//! weapons ready and theirs N ticks away (0); without, over an example.

use std::time::Instant;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::movemap::MoveMap;
use victris_engine::setups::{Arms, Setups};
use victris_engine::step::zone_radius_at;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let map = args.first().filter(|a| !a.starts_with("--")).map_or("columns-21", |s| s.as_str());
    let e = Engine::shipped(map);
    let t = Instant::now();
    let m = MoveMap::new(&e, |_| true);
    let built = t.elapsed();
    println!("{map}: {} floor tiles, {} mirror images, {} waits a fighter, built in {built:.2?}", m.tiles.len(), m.mirrors.len(), m.n_waits());

    let row = |name: &str, x: [u64; 3], beside: u64| println!("{name:<52} {:>16} {:>14} {:>14}", x[0] * beside, x[1] * beside, x[2] * beside);
    println!("{:<52} {:>16} {:>14} {:>14}", "positions", "all", "mirrors once", "+ seats once");
    row("tiles only", m.placements(), 1);
    row("dash ready or not", m.with_states(2), 1);
    let ready = |f: &dyn Fn(&victris_engine::movemap::Wait) -> (bool, bool)| {
        let mut v: Vec<(bool, bool)> = m.waits.iter().map(f).collect();
        v.sort();
        v.dedup();
        v.len() as u64
    };
    let kinds = ready(&|w| (w.step == 0, w.dash == 0));
    row("step and dash ready or not", m.with_states(kinds), 1);
    let exact = m.with_states(m.n_waits() as u64);
    row("exact waits for step and dash", exact, 1);
    let mut radii: Vec<i32> = (0..e.rules.max_ticks).map(|t| zone_radius_at(&e.rules, &e.map, t)).collect();
    radii.dedup();
    let pads = e.map.pads.len() as u32;
    row(&format!("  x {} zone stages {radii:?}", radii.len()), exact, radii.len() as u64);
    row(&format!("  x pads there or not ({})", 1 << pads), exact, radii.len() as u64 * (1 << pads));
    let pr = e.rules.pickups.as_ref().unwrap();
    let clocks: f64 = e.map.pads.iter().map(|p| 1.0 + if p.kind == PadKind::Health { pr.health.unwrap().respawn } else { pr.power.unwrap().respawn } as f64).product();
    println!("  x exact pad waits and game clock: {:.1e}", exact[1] as f64 * clocks * e.rules.max_ticks as f64);
    println!("map: {} bytes for {} moves of both; one bit a position: {} bytes", m.bytes(), m.moves(), exact[1] / 8);

    if flag("--reached") > 0 {
        let t = Instant::now();
        let r = m.reached([e.map.spawns[0], e.map.spawns[1]]);
        println!("can come up from the start of a game: {} of {} ({:.2?})", m.count(&r), exact[1], t.elapsed());
    }
    if flag("--check") > 0 {
        let t = Instant::now();
        let (played, wrong) = m.check(&e, &m.homes);
        println!("check against the engine: {played} moves played, {wrong} differ ({:.2?})", t.elapsed());
    }
    let ticks = flag("--ticks");
    if let Some(file) = args.iter().position(|a| a == "--setups").and_then(|i| args.get(i + 1)) {
        let (s, refused) = Setups::read(&m, &std::fs::read_to_string(file).expect("the setups"));
        let mut why = std::collections::BTreeMap::new();
        refused.iter().for_each(|r| *why.entry(r.split_once(": ").unwrap().1).or_insert(0) += 1);
        why.iter().for_each(|(r, n)| println!("{n} lines not used: {r}"));
        let (ready, gain) = (Arms::default(), flag("--gain") as f64);
        // power that lasts: a setup that needs it counts
        let powered = Arms { power: i32::MAX, ..ready };
        let theirs = Arms { waits: [flag("--theirs") as i32; 3], power: 0 };
        for (name, ours) in [("without power", ready), ("with power", powered)] {
            let marked = s.marked(&m, &ours, &theirs, gain);
            println!("{} setups, {name}: {} positions", s.all.len(), m.count(&marked));
            println!("  one tick before, by how many of their replies get out of our best move: {:?}", m.by_escapes(&marked));
            // the same setups against us, and from where we surely stay out of them
            let clear = m.outside(&m.swapped(&marked));
            let (force, mut out) = (s.force(&m, &ours, &theirs, gain, ticks), clear.clone());
            for (k, f) in force.iter().rev().enumerate() {
                println!("  {k:>2} ticks: we can force one from {:>9} positions, can surely stay out of theirs from {:>9}", m.count(f), m.count(&out));
                out = m.back(None, Some(&clear), &out);
            }
        }
    } else if ticks > 0 {
        // an example goal: we stand beside them, they did not dash this tick, and a push of the
        // repulsor from here throws them into a wall
        let push = e.rules.attacks.iter().find_map(|a| match a.kind {
            victris_engine::rules::AttackKind::Burst { push } => Some(push),
            _ => None,
        });
        let slam = m.layer(|a, b, _, wb| {
            if chebyshev(a, b) != 1 || wb.held > 0 {
                return false;
            }
            let d = victris_engine::geom::octant(a, b).unwrap();
            let mut p = b;
            (0..push.unwrap()).any(|_| {
                let hit = e.map.step_blocked(p, d);
                p = victris_engine::geom::add(p, victris_engine::geom::DIR_VEC[d as usize]);
                hit
            })
        });
        println!("wall-push spots: {}", m.count(&slam));
        // the same spots with them pushing us: the ones we stay out of
        let clear = m.outside(&m.swapped(&slam));
        let mut force = slam.clone();
        let mut out = clear.clone();
        for k in 1..=ticks {
            let t = Instant::now();
            force = m.back(Some(&slam), None, &force);
            let took = t.elapsed();
            out = m.back(None, Some(&clear), &out);
            if k == 1 {
                let by = m.by_escapes(&slam);
                println!("one tick before one, by how many of their replies get out of our best move: {by:?} (last: no move leads there)");
            }
            println!("{k:>2} ticks: we can force one on them from {:>9} positions, can surely stay out of theirs from {:>9}   ({took:.2?} a pass)", m.count(&force), m.count(&out));
        }
    }
}
