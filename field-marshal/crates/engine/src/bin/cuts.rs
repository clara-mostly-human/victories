//! cuts LIST OUT: positions of recorded games as starts for the arena (ARENA_SETUP, ARENA_SETUP_SHARE=1). LIST: replay TAB tick; each game is saved up to that tick,
//! if both are alive and the game goes on then.

use victris_engine::azdata::{GameLog, TickLog};
use victris_engine::replay::parse_replay;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut out, mut n) = (Vec::new(), 0);
    for line in std::fs::read_to_string(&a[0]).unwrap().lines() {
        let (file, tick) = line.split_once('\t').unwrap();
        let tick: usize = tick.parse().unwrap();
        let Ok(r) = parse_replay(&std::fs::read_to_string(file).unwrap()) else { continue };
        let mut s = r.engine.new_match(r.seed);
        for t in r.ticks.iter().take(tick) {
            r.engine.step(&mut s, &t.turns);
        }
        if r.ticks.len() <= tick || s.result.is_some() {
            continue;
        }
        let ticks = r.ticks.iter().take(tick).map(|t| TickLog { turns: t.turns, q: None, pol: None, guess: [None; 2] }).collect();
        GameLog { seed: r.seed, z: 0, ticks }.write(&mut out);
        n += 1;
    }
    std::fs::write(&a[1], out).unwrap();
    println!("{n} starts");
}
