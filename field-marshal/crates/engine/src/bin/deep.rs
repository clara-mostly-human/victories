//! How long a search 50 ticks deep over the movement map takes, both sides moving.

use std::time::Instant;
use victris_engine::geom::{add, chebyshev, octant, DIR_VEC};
use victris_engine::movemap::deep::Deep;
use victris_engine::movemap::MoveMap;
use victris_engine::Engine;

fn main() {
    let e = Engine::shipped("columns-21");
    let t = Instant::now();
    let m = MoveMap::new(&e, |x| !x.y);
    println!("map built in {:.2?}, {} homes", t.elapsed(), m.homes.len());
    // the end: we stand on the upper power pad. Not on the way: next to them with a wall behind us within the push
    let pad = [10, 8];
    let end = m.layer(|a, _, _, _| a == pad);
    let open = m.layer(|a, b, wa, _| {
        let mut p = a;
        chebyshev(a, b) == 1 && wa.held == 0 && (0..3).any(|_| { let d = octant(b, a).unwrap(); let w = e.map.step_blocked(p, d); p = add(p, DIR_VEC[d as usize]); w })
    });
    let keep = m.outside(&open);
    let t = Instant::now();
    let d = Deep::new(&m);
    println!("new form: {} pairs of tiles, {} moves that may bump, built in {:.2?}", d.pairs(), d.bumps(), t.elapsed());
    let (e2, k2) = (d.of(&end), d.of(&keep));
    let zero = d.none();
    let (mut then, mut out, mut f) = (zero.clone(), zero.clone(), d.room());
    let mut old = m.none();
    for k in 1..=30 {
        old = m.back(Some(&end), Some(&keep), &old);
        d.back(Some(&e2), Some(&k2), &then, &mut f, &mut out);
        std::mem::swap(&mut then, &mut out);
        assert!(d.of(&old) == then, "tick {k}");
    }
    println!("30 ticks: the same positions as the old form, {}", m.count(&old));
    for _ in 0..3 {
        then = zero.clone();
        let t = Instant::now();
        for _ in 1..=50 {
            d.back(Some(&e2), Some(&k2), &then, &mut f, &mut out);
            std::mem::swap(&mut then, &mut out);
        }
        println!("50 ticks: {:.2?}, {:.2?} a tick", t.elapsed(), t.elapsed() / 50);
    }
}
