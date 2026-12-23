//! still MAP PACK OUT [--least 0.001] [--most 200] [--by FILE]
//!
//! The settled table of one seeker (searcher/crossing/FORM.md in the shared folder): what it can expect in every position with
//! every weapon ready if the other side sees to it that it gets as little as it can, both mixing; 0.98 of it a tick later.
//! Worked out on the GPU in floats until no position changes by more than --least hp, then every position gone through
//! once more on the cores (all pairs of moves, exact mixes), which also gives the seeker's move.
//! --by: a table of the same form to lay beside it.

use std::time::Instant;
use victris_engine::movemap::{parallel, MoveMap, GOS};
use victris_engine::setuppack::Pack;
use victris_engine::Engine;
use victris_movegpu::{solve, Arms, Form, MoveGpu};

const PER_HP: f32 = 512.0;
const FADE: f32 = 0.98;
const START: u8 = 255;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].as_str());
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let least: f32 = word("--least").map_or(0.001, |x| x.parse().unwrap());
    let most: usize = word("--most").map_or(200, |x| x.parse().unwrap());
    let by = word("--by").map(|f| std::fs::read(f).unwrap());
    let mut g = MoveGpu::open_as(&m, false, Form { alone: true, fade: FADE, hp: PER_HP, fine: true }).unwrap();
    g.setups(&pack);
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let size = homes * w * w * n;
    let home: Vec<(usize, usize)> = m.tiles.iter().map(|t| m.home_of(*t)).map(|(h, x)| (m.homes.binary_search(&h).unwrap(), m.mirrors.iter().position(|y| *y == x).unwrap())).collect();
    let image: Vec<Vec<usize>> = m.mirrors.iter().map(|x| m.tiles.iter().map(|t| m.place(m.image(*t, *x))).collect()).collect();
    let mut out: Vec<u8> = Vec::with_capacity(4 * 3 * size);
    let mut wrong_in_all = 0u64;
    for (power, name) in ["nobody has a power-up", "the seeker has one", "the other has one", "both have one"].iter().enumerate() {
        let (mut ticks, mut ms) = (16, 0.0);
        let far = loop {
            ms += g.far_part(power, ticks).unwrap();
            let far = g.fine().iter().zip(g.older_fine()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) / PER_HP;
            if far <= least || ticks >= most {
                break far;
            }
            ticks += 16;
        };
        let t = Instant::now();
        let (v, then) = (g.fine(), g.older_fine());
        let arms = [1, 2].map(|z| Arms { waits: [0; 3], power: if power & z != 0 { 15 } else { 0 } });
        let asks: Vec<u64> = (0..w * w).map(|x| g.asks(arms, x / w, x % w)[0]).collect();
        // by home: hp, go, how many differ from the GPU by more than 0.004 hp, the largest difference, how many mix
        let parts = parallel(homes, |h| {
            let a = m.homes[h];
            let (mut hp, mut go, mut wrong, mut largest, mut mixed) = (vec![0u16; w * w * n], vec![0u8; w * w * n], 0u64, 0f32, 0u64);
            for wa in 0..w {
                let ours: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
                for wb in 0..w {
                    let ask = asks[wa * w + wb];
                    for b in (0..n).filter(|b| m.tiles[*b] != a) {
                        let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(m.tiles[b], wb, x)?))).collect();
                        let game: Vec<Vec<f64>> = ours.iter().map(|(x, wa2)| theirs.iter().map(|(y, wb2)| {
                            let (a2, b2) = m.after(a, m.tiles[b], *x, *y);
                            {
                                let (h2, by) = home[m.place(a2)];
                                then[((wa2 * w + wb2) * homes + h2) * n + image[by][m.place(b2)]] as f64
                            }
                        }).collect()).collect();
                        let floors: Vec<f64> = game.iter().map(|r| r.iter().fold(f64::MAX, |x, y| x.min(*y))).collect();
                        let lo = floors.iter().fold(f64::MIN, |x, y| x.max(*y));
                        let hi = (0..theirs.len()).map(|j| game.iter().fold(f64::MIN, |x, r| x.max(r[j]))).fold(f64::MAX, f64::min);
                        let (x, i) = if lo < hi {
                            let (x, mix, _) = solve(&game);
                            mixed += 1;
                            (x, (0..mix.len()).rev().max_by(|i, j| mix[*i].total_cmp(&mix[*j])).unwrap())
                        } else {
                            (lo, floors.iter().position(|x| *x == lo).unwrap())
                        };
                        let x = x as f32 * FADE;
                        let on = pack.best(a as usize, m.tiles[b] as usize, ask).map_or(0.0, |on| pack.win(on).net * PER_HP);
                        let k = (wa * w + wb) * n + b;
                        let (x, start) = if on.round() > x { (on.round(), true) } else { (x, false) };
                        let off = (v[((wa * w + wb) * homes + h) * n + b] - x).abs() / PER_HP;
                        largest = largest.max(off);
                        wrong += (off > 0.004) as u64;
                        hp[k] = x.round() as u16;
                        go[k] = if start { START } else if x <= 0.0 { 0 } else { ours[i].0 as u8 };
                    }
                }
            }
            (hp, go, wrong, largest, mixed)
        });
        let (wrong, mixed) = (parts.iter().map(|p| p.2).sum::<u64>(), parts.iter().map(|p| p.4).sum::<u64>());
        wrong_in_all += wrong;
        let sum = |f: &dyn Fn(u16) -> f64| parts.iter().flat_map(|p| &p.0).map(|x| f(*x)).sum::<f64>();
        println!("{name}: {ticks} ticks, {:.0} ms on the GPU; the last tick changed no position by more than {far:.4} hp", ms);
        println!("  on the cores ({:.1?}): {wrong} of {} positions wrong, largest difference {:.4} hp; {mixed} mixed", t.elapsed(), size, parts.iter().map(|p| p.3).fold(0.0, f32::max));
        println!("  {:.3} hp on average, {:.1} at most; {} positions above 0, {} above 1 hp; a setup on in {}", sum(&|x| x as f64) / size as f64 / PER_HP as f64,
            parts.iter().flat_map(|p| &p.0).max().unwrap().to_owned() as f32 / PER_HP, sum(&|x| (x > 0) as u8 as f64), sum(&|x| (x > 512) as u8 as f64), parts.iter().flat_map(|p| &p.1).filter(|g| **g == START).count());
        if let Some(by) = &by {
            let block = &by[power * 3 * size..][..3 * size];
            let mut off: Vec<f32> = Vec::with_capacity(size);
            let (mut below, mut goes, mut open, mut sum) = (0u64, 0u64, 0u64, 0f64);
            for (h, p) in parts.iter().enumerate() {
                for k in 0..w * w * n {
                    let at = h * w * w * n + k;
                    let x = u16::from_le_bytes([block[2 * at], block[2 * at + 1]]) as f32 / PER_HP;
                    let y = p.0[k] as f32 / PER_HP;
                    off.push((x - y).abs());
                    sum += x as f64;
                    below += (x < y - 0.05) as u64;
                    if x > 0.05 {
                        open += 1;
                        goes += (block[2 * size + at] != p.1[k]) as u64;
                    }
                }
            }
            off.sort_unstable_by(f32::total_cmp);
            let mean = off.iter().map(|x| *x as f64).sum::<f64>() / size as f64;
            println!("  the other table: {:.3} hp on average; apart by {mean:.3} on average, half by {:.3} at most, one in ten by {:.2} or more, one in a hundred by {:.2} or more, at most {:.2}; it is the lower one (by more than 0.05 hp) in {below}; the first move differs in {goes} of {open} where it has something to gain",
                sum / size as f64, off[size / 2], off[size / 10 * 9], off[size / 100 * 99], off[size - 1]);
        }
        parts.iter().for_each(|p| out.extend(p.0.iter().flat_map(|x| x.to_le_bytes())));
        parts.iter().for_each(|p| out.extend(&p.1));
    }
    std::fs::write(&args[2], &out).unwrap();
    println!("{} bytes written; {wrong_in_all} wrong in all", out.len());
}
