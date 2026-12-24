//! How large the facts of the movement map are, how long they take to work out and to ask for.
//!
//! facts MAP

use std::hint::black_box;
use std::time::Instant;
use victris_engine::movemap::facts::{Facts, Stand, AWAY_TURNS, PAD_TURNS};
use victris_engine::movemap::position;
use victris_engine::geom::chebyshev;
use victris_engine::rules::AttackKind;
use victris_engine::state::{Area, EMPTY_AREA};
use victris_engine::Engine;

fn main() {
    let e = Engine::shipped(&std::env::args().nth(1).unwrap_or("columns-21".into()));
    let t = Instant::now();
    let f = Facts::of(&e);
    println!("worked out in {:.1} s, {:.1} MB", t.elapsed().as_secs_f64(), f.bytes() as f64 / 1e6);
    let m = &f.m;
    // positions all over the map, always the same ones
    let mut dice = 1u64;
    let mut below = |n: usize| {
        dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((dice >> 33) % n as u64) as usize
    };
    let mut at = || (m.tiles[below(m.tiles.len())], below(m.waits.len()));
    let some: Vec<_> = (0..1_000_000).map(|_| (at(), at())).filter(|(a, b)| a.0 != b.0).collect();
    for (pad, d) in e.map.pads.iter().enumerate() {
        let t = Instant::now();
        let mut n = [[0usize; 3]; PAD_TURNS + 1];
        for (i, (a, b)) in some.iter().enumerate() {
            let clock = i % (PAD_TURNS + 1);
            n[clock][f.pad_at(pad, clock, *a, *b).unwrap() as usize] += 1;
        }
        let ns = t.elapsed().as_nanos() as f64 / some.len() as f64;
        let share = |k: usize| n[k].map(|x| 100.0 * x as f64 / n[k].iter().sum::<usize>() as f64);
        println!("pad {:?} {:?}: {ns:.0} ns a question; sure, open, lost: {:.1?} % when it is there, {:.1?} % 12 turns before, {:.1?} % {PAD_TURNS} turns before", d.kind, d.pos, share(0), share(12), share(PAD_TURNS));
    }
    // as states of a match: with everything ready, and with our step slowed
    let states: Vec<_> = some.iter().take(20_000).map(|(a, b)| position(&e, [m.tile(a.0), m.tile(b.0)], [m.waits[a.1], m.waits[b.1]])).collect();
    let slowed: Vec<_> = states.iter().map(|s| { let mut s = *s; s.fighters[0].cd_move = 3; s }).collect();
    for (name, states) in [("on the map", &states), ("slowed", &slowed)] {
        let time = |ask: &dyn Fn(&victris_engine::State)| {
            let t = Instant::now();
            states.iter().for_each(ask);
            t.elapsed().as_nanos() as f64 / 1000.0 / states.len() as f64
        };
        println!("{name}: a wall push {:.2} us, its moves {:.1}; a pad 12 turns before {:.2}, its moves {:.1}; away {:.2}, its moves {:.1}",
            time(&|s| { black_box(f.push(&e, s, 0)); }), time(&|s| { black_box(f.push_moves(&e, s, 0)); }),
            time(&|s| { let mut s = *s; s.pads[0].available = false; s.pads[0].respawn_tick = s.tick + 12; black_box(f.pad(&s, 0, 0)); }),
            time(&|s| { let mut s = *s; s.pads[0].available = false; s.pads[0].respawn_tick = s.tick + 12; black_box(f.pad_moves(&s, 0, 0)); }),
            time(&|s| { black_box(f.away(s, 0, AWAY_TURNS)); }), time(&|s| { black_box(f.away_moves(s, 0, AWAY_TURNS)); }));
    }
    // the two near each other, and the first in the other's frost, thrown one to six turns ago
    let (mut frosted, burst) = (Vec::new(), e.rules.attacks.iter().position(|a| a.is_burst()).unwrap());
    let AttackKind::Area { fuse, radius, slow, .. } = e.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Area { .. })).unwrap().kind else { unreachable!() };
    for (k, s) in states.iter().filter(|s| chebyshev(s.fighters[0].pos, s.fighters[1].pos) <= 4).take(1000).enumerate() {
        let (mut s, ago) = (*s, 1 + k as i32 % fuse);
        s.areas[0] = Area { owner: 1, pos: s.fighters[0].pos, launched_tick: s.tick - ago, explodes_tick: s.tick - ago + fuse, radius, slow, ..EMPTY_AREA };
        s.n_areas = 1;
        s.fighters[1].cd_attack[burst] = 0;
        frosted.push(s);
    }
    let near: Vec<_> = frosted.iter().map(|s| { let mut s = *s; s.n_areas = 0; s }).collect();
    for (name, states, ask) in [("in frost, near: its moves", &frosted, false), ("near, no frost: its moves", &near, false), ("near: its moves if frost is thrown now", &near, true)] {
        let mut us: Vec<f64> = states.iter().map(|s| {
            let t = Instant::now();
            black_box(if ask { f.push_moves_in_frost(&e, s, 0) } else { f.push_moves(&e, s, 0) });
            t.elapsed().as_nanos() as f64 / 1000.0
        }).collect();
        us.sort_by(f64::total_cmp);
        println!("a wall push, {name}: {:.1} us on average, half below {:.1}, one in a hundred over {:.1}", us.iter().sum::<f64>() / us.len() as f64, us[us.len() / 2], us[us.len() * 99 / 100]);
    }
    let count = |ask: &dyn Fn(&victris_engine::State) -> Stand| {
        let mut n = [0usize; 3];
        states.iter().for_each(|s| n[ask(s) as usize] += 1);
        n.map(|x| 100.0 * x as f64 / states.len() as f64)
    };
    println!("wall push ready: sure, open, lost {:.1?} %", count(&|s| f.push(&e, s, 0).unwrap()));
    println!("away within {AWAY_TURNS} turns: sure, open, lost {:.1?} %", count(&|s| f.away(s, 0, AWAY_TURNS)));
    let t = Instant::now();
    some.iter().take(20_000).for_each(|(a, b)| {
        black_box(f.dark(4, a.1, *b));
    });
    println!("tiles that stay dark for 4 turns: {:.1} us", t.elapsed().as_micros() as f64 / 20_000.0);
    // of the tiles out of the sight of one that may do anything, from how many a shot hits
    let hits: Vec<u32> = m.tiles.iter().map(|t| f.hit_from((*t, 0)).iter().map(|w| w.count_ones()).sum()).collect();
    println!("tiles from which a shot hits one that may do anything: {:.1} on average, {} to {}", hits.iter().sum::<u32>() as f64 / hits.len() as f64, hits.iter().min().unwrap(), hits.iter().max().unwrap());
}
