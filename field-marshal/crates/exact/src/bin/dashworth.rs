//! dashworth LIST TABLE HABITS [--ticks N] [--away K] [--secs S] [--n COUNT] [--within D]: what a dash is worth to the one who has it, by the exact solver and by the
//! settled tables. Positions of real games in sight with both dashes ready, nobody held or slowed: each as it is, and with the dash of one of the two K ticks away.
//! A line a position: game, tick, seat, how far apart, whether the other's gun, push and frost are ready, the worth to it with its dash and without by
//! the solver over N ticks, then by the tables what it gets and the other gets, with its dash and without.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::crossing::onepass::settled::{Running, Settled};
use victris_engine::geom::chebyshev;
use victris_engine::movemap::{facts::Facts, wait_of};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::state::State;
use victris_engine::Engine;
use victris_exact::{Ask, Exact};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: f64| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (ticks, away, secs, within) = (number("--ticks", 7.0) as u32, number("--away", 8.0) as i32, number("--secs", 20.0), number("--within", 4.0) as i32);
    let e = Engine::shipped("columns-21");
    let (m, kinds) = (Facts::of(&e).m, weapons(&e));
    let (n, w) = (m.tiles.len(), m.n_waits());
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mean = serde_json::from_value(habits["mean"].clone()).unwrap();
    let running = habits.get("running").map(|r| Running::read(r).unwrap());
    let table = Settled::read(&std::fs::read(&args[1]).unwrap(), m.homes.len() * n * w * w, mean, running).unwrap();
    let says = |s: &State, x: usize| {
        let f = &s.fighters;
        let [wa, wb] = [wait_of(s, x), wait_of(s, 1 - x)].map(|w| m.waits.iter().position(|v| *v == w).unwrap());
        let (home, mirror) = m.home_of(m.tile_at(f[x].pos));
        let at = ((m.homes.binary_search(&home).unwrap() * w + wa) * w + wb) * n + m.place(m.image(m.tile_at(f[1 - x].pos), mirror));
        table.at(at, &table.mix([waits(s, x, &kinds).1, waits(s, 1 - x, &kinds).1]))
    };
    let mut asks = Vec::new();
    for path in std::fs::read_to_string(&args[0]).unwrap().lines() {
        let Ok(r) = parse_replay(&std::fs::read_to_string(path).unwrap()) else { continue };
        let mut s = r.engine.new_match(r.seed);
        let mut here = Vec::new();
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            let [a, b] = [waits(&s, 0, &kinds), waits(&s, 1, &kinds)];
            let quiet = s.projectiles().is_empty() && s.areas().is_empty();
            if quiet && a.0[0] == 0 && b.0[0] == 0 && a.0[1] <= 1 && b.0[1] <= 1 && a.0[2] == 0 && b.0[2] == 0 && chebyshev(s.fighters[0].pos, s.fighters[1].pos) <= within && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                here.push(s);
            }
            e.step(&mut s, &t.turns);
        }
        // (one a game, so that they have nothing to do with each other)
        if let Some(s) = here.get(here.len() / 2) {
            asks.push((path.rsplit('/').next().unwrap().to_string(), *s, asks.len() % 2));
        }
        if asks.len() >= number("--n", 100.0) as usize {
            break;
        }
    }
    eprintln!("{} positions", asks.len());
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                let exact = Exact::new(&e);
                while let Some((game, s, x)) = asks.get(next.fetch_add(1, Relaxed)) {
                    let mut without = *s;
                    without.fighters[*x].cd_dash = away;
                    let worth = [s, &without].map(|s| exact.ask(s, *x, &Ask { ticks, goes: &[0], secs, ..Default::default() }).map_or("nan".into(), |a| format!("{:.2}", a.worth)));
                    let (them, [p, q]) = (waits(s, 1 - x, &kinds).0, [says(s, *x), says(&without, *x)]);
                    println!("{game}\t{}\t{x}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}", s.tick, chebyshev(s.fighters[0].pos, s.fighters[1].pos), (them[3] == 0) as u8, (them[4] == 0) as u8, (them[5] == 0) as u8, worth[0], worth[1], p.0, p.1, q.0, q.1);
                }
            });
        }
    });
}
