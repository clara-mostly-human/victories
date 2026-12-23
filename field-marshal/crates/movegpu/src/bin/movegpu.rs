//! Times steps back over the movement map on the GPU and checks them against trying every move on the CPU.
//!
//! movegpu [MAP] [--ticks N] [--check N]
//!
//! The example end: they stand beside us where our push throws them into a wall; forbidden: the same the other way round.

use std::time::Instant;
use victris_engine::geom::{add, chebyshev, octant, DIR_VEC};
use victris_engine::movemap::{MoveMap, GOS};
use victris_engine::rules::AttackKind;
use victris_engine::Engine;
use victris_movegpu::{mark, MoveGpu, UNMARKED};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str, or: usize| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(or);
    let map = args.first().filter(|a| !a.starts_with("--")).map_or("columns-21", |s| s.as_str());
    let e = Engine::shipped(map);
    let m = MoveMap::new(&e, |k| args.iter().all(|a| a != "--plain") || !k.x && !k.y);
    let push = e.rules.attacks.iter().find_map(|a| if let AttackKind::Burst { push } = a.kind { Some(push) } else { None }).unwrap();
    let slam = m.layer(|a, b, _, wb| {
        if chebyshev(a, b) != 1 || wb.held > 0 {
            return false;
        }
        let (d, mut p) = (octant(a, b).unwrap(), b);
        (0..push).any(|_| {
            let hit = e.map.step_blocked(p, d);
            p = add(p, DIR_VEC[d as usize]);
            hit
        })
    });
    let broken = m.swapped(&slam);
    let marks = |a: u16, b: u16, wa: usize, wb: usize| if m.has(&broken, a, b, wa, wb) { mark(false, 0.0) } else if m.has(&slam, a, b, wa, wb) { mark(true, 1.0) } else { UNMARKED };
    let (ticks, check) = (flag("--ticks", 50), flag("--check", 200_000));
    let t = Instant::now();
    let mut g = MoveGpu::open(&m, check > 0).unwrap();
    g.start(marks);
    println!("{map}: {} homes, {} rows of {} places; ready in {:.0?}", m.homes.len(), g.rows(), m.tiles.len(), t.elapsed());
    let mut dice = 7u64;
    let mut below = |n: usize| {
        dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((dice >> 33) % n as u64) as usize
    };
    let (mut ms, mut least) = (0.0, f64::MAX);
    let n = m.n_waits();
    for k in 1..=ticks {
        let before = if check > 0 { Some(g.values().to_vec()) } else { None };
        let took = g.back(1).unwrap();
        ms += took;
        least = least.min(took);
        let (mut wrong, mut worst) = (0, 0f64);
        if let Some(before) = before {
            let old = |a: u16, b: u16, wa: usize, wb: usize| before[g.place(a, b, wa, wb)];
            for _ in 0..check {
                let (a, b, wa, wb) = (m.tiles[below(m.tiles.len())], m.tiles[below(m.tiles.len())], below(n), below(n));
                if a == b {
                    continue;
                }
                let want = {
                    let mut game = Vec::new();
                    for ga in 0..GOS {
                        let Some(wa2) = m.may(a, wa, ga) else { continue };
                        game.push((0..GOS).filter_map(|gb| Some((gb, m.may(b, wb, gb)?))).map(|(gb, wb2)| {
                            let (a2, b2) = m.after(a, b, ga, gb);
                            old(a2, b2, wa2, wb2) as f64
                        }).collect::<Vec<f64>>());
                    }
                    let is = marks(a, b, wa, wb);
                    let (x, to) = (worth(&game), (is & !1) as f64);
                    if is == UNMARKED { x } else if is & 1 != 0 { x.min(to) } else { x.max(to) }
                };
                let off = (want - g.values()[g.place(a, b, wa, wb)] as f64).abs();
                worst = worst.max(off / 32766.0);
                wrong += (off > 1.01) as usize;
            }
        }
        if k <= 3 || k % 10 == 0 {
            let v = g.values();
            let (one, zero) = (v.iter().filter(|x| **x == 32766).count(), v.iter().filter(|x| **x == 0).count());
            let mean = v.iter().map(|x| *x as f64).sum::<f64>() / 32766.0 / v.len() as f64;
            let (mixed, off, most) = g.mixed(check > 0);
            println!("{k:>2} ticks: at 1 {one}, at 0 {zero}, on average {mean:.5}; both mix in {mixed} of {} (bounds {off:.1e} apart, at most {most:.1e}); {took:.2} ms on the GPU; {wrong} of {check} wrong, the most {worst:.1e}", v.len());
        }
    }
    println!("{ticks} ticks, one by one: {ms:.1} ms on the GPU, the quickest {least:.2}");
    g.start(marks);
    for _ in 0..flag("--again", 3) {
        let t = Instant::now();
        let took = g.back(ticks).unwrap();
        println!("{ticks} ticks in one go: {took:.1} ms on the GPU, {:.1?} on the clock, {:.2} ms a tick", t.elapsed(), took / ticks as f64);
    }
    println!("all done");
    std::thread::sleep(std::time::Duration::from_secs(flag("--linger", 0) as u64));
}

/// What a game is worth to the side of the rows, each side mixing: the simplex, in f64.
fn worth(a: &[Vec<f64>]) -> f64 {
    let (m, n) = (a.len(), a[0].len());
    let low = a.iter().flatten().fold(f64::MAX, |x, y| x.min(*y)) - 1000.0;
    let mut t: Vec<Vec<f64>> = a.iter().enumerate().map(|(i, r)| r.iter().map(|v| (v - low) / 1000.0).chain([1.0 + 1e-10 * (i as f64 * 0.618).fract()]).collect()).collect();
    t.push((0..=n).map(|j| if j < n { -1.0 } else { 0.0 }).collect());
    for _ in 0..1000 {
        let Some(q) = (0..n).filter(|j| t[m][*j] < -1e-12).min_by(|x, y| t[m][*x].total_cmp(&t[m][*y])) else { break };
        let p = (0..m).filter(|i| t[*i][q] > 1e-12).min_by(|x, y| (t[*x][n] / t[*x][q]).total_cmp(&(t[*y][n] / t[*y][q]))).unwrap();
        let inv = 1.0 / t[p][q];
        t[p].iter_mut().for_each(|x| *x *= inv);
        let own = t[p].clone();
        for i in (0..=m).filter(|i| *i != p) {
            let f = t[i][q];
            t[i].iter_mut().zip(&own).for_each(|(x, y)| *x -= f * y);
            t[i][q] = -f * inv;
        }
        t[p][q] = inv;
    }
    1000.0 / t[m][n] + low
}
