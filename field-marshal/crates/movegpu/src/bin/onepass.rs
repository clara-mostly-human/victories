//! onepass MAP PACK HABITS [--ticks 200] [--least 0.02] [--games DIR] [--forms sees,mixes,odds,seesfor:0.1,mixesfor:0.1] [--powers 0,1,2,3] [--shots 1]
//!
//! The one pass of searcher/crossing/FORM.md in its three forms (they see our move, they know only our mix, they move by their
//! odds in what they get too): does it settle, how large do both numbers get, over the whole table and on real boards.

use std::time::Instant;
use victris_engine::habits::Odds;
use victris_engine::movemap::{parallel, wait_of, MoveMap, GOS};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;
use victris_movegpu::{asks, Answer, Arms, Form, MoveGpu};

const PER_HP: f32 = 512.0;

fn spread(mut v: Vec<f32>) -> String {
    v.sort_unstable_by(f32::total_cmp);
    let at = |x: f64| v[((v.len() - 1) as f64 * x) as usize];
    format!("{:6.2} on average, half under {:6.2}, one in ten under {:6.2}, one in ten over {:6.2}, one in a hundred over {:6.2}, the most {:6.2}", v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64, at(0.5), at(0.1), at(0.9), at(0.99), at(1.0))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].as_str());
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let weights: Vec<f32> = serde_json::from_value(habits["weights"][word("--weights").unwrap_or("map, now")].clone()).unwrap();
    let facts = victris_engine::movemap::facts::Facts::of(&e);
    let mut s = e.new_match(0);
    s.tick = 100;
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
    let odds = Odds::new(facts, &e, &s, 0, &weights);
    let most: usize = word("--ticks").map_or(200, |x| x.parse().unwrap());
    let least: f32 = word("--least").map_or(0.02, |x| x.parse().unwrap());
    let shot: f32 = word("--shots").map_or(1.0, |x| x.parse().unwrap());
    let mut g = MoveGpu::open_as(&m, false, Form { fade: 0.98, hp: PER_HP, fine: true, ..Form::default() }).unwrap();
    g.setups(&pack);
    g.habits(|seen, can, go, b| odds.of(seen, can, go)[b]);
    // until the table of the best aims is there: by distance, where one sees the other
    let hit = [1.0, 0.80, 0.76, 0.30, 0.20, 0.13, 0.09, 0.06, 0.04, 0.03, 0.02];
    let far = |a: usize, b: usize| {
        let (p, q) = (m.tile(m.tiles[a]), m.tile(m.tiles[b]));
        let d = (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) as usize;
        if a != b && d < hit.len() && e.map.has_line_of_sight(p, q) { hit[d] * shot } else { 0.0 }
    };
    let aims: Option<Vec<f32>> = word("--aims").map(|f| std::fs::read(f).unwrap().chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]]) as f32 / 65535.0).collect());
    let (places, w) = (m.tiles.len(), m.n_waits());
    if let Some(aims) = &aims {
        assert_eq!(aims.len(), places * places * w);
    }
    let hits = |a: usize, b: usize, x: usize| aims.as_ref().map_or_else(|| far(a, b), |y| y[(a * places + b) * w + x]);
    g.shots(hits);
    let (homes, n) = (m.homes.len(), places);
    let there: Vec<bool> = (0..homes * n).map(|i| m.homes[i / n] != m.tiles[i % n]).collect();
    println!("{}: {} setups; {} positions", args[0], pack.len(), homes * w * w * n);
    let share = |x: &str| x.split_once(':').map_or(0.1, |y| y.1.parse().unwrap());
    let forms: Vec<Answer> = word("--forms").unwrap_or("sees,mixes,odds").split(',').map(|x| match x {
        "sees" => Answer::Sees,
        "mixes" => Answer::Mixes,
        "odds" => Answer::Odds,
        x if x.starts_with("seesfor") => Answer::SeesFor(share(x)),
        x if x.starts_with("mixesfor") => Answer::MixesFor(share(x)),
        _ => panic!("{x}?"),
    }).collect();
    let powers: Vec<usize> = word("--powers").map_or((0..4).collect(), |x| x.split(',').map(|x| x.parse().unwrap()).collect());
    let real = word("--games").map(|d| boards(&e, &m, d));
    let has = |n: &str| args.iter().any(|a| a == n);
    let ready: i32 = word("--ready").map_or(0, |x| x.parse().unwrap());
    let mut out: Vec<u8> = Vec::new();
    for answer in forms {
        let mut meets = Vec::new();
        for &power in &powers {
            let t = Instant::now();
            let (mut ms, mut ticks) = (g.pass_begin(power).unwrap(), 0);
            println!("they answer: {answer:?}; power-ups {power}");
            let mut held = false;
            while ticks < most {
                let k = if ticks % 40 == 0 { 8 } else { 32 };
                ms += g.pass(power, answer, k, held).unwrap();
                ticks += k;
                let [now, then] = g.both();
                // by how much what we get, what they get and the one less the other changed at most; in how many by more than `least`
                let (mut large, mut many) = ([0f32; 3], [0usize; 3]);
                for (x, y) in now.iter().zip(then) {
                    let ([a, b], [c, d]) = ([get(x[0]), x[1]], [get(y[0]), y[1]]);
                    for (z, off) in [a - c, b - d, (a - b) - (c - d)].iter().enumerate() {
                        large[z] = large[z].max(off.abs() / PER_HP);
                        many[z] += (off.abs() > least * PER_HP) as usize;
                    }
                }
                // (once the difference rests the moves are held, and both numbers come to rest: where two moves are worth the same
                // both can jump for ever otherwise)
                let rests = !held && large[2] <= least;
                let done = held && large.iter().all(|x| *x <= least);
                if ticks % 40 == 0 || done || rests {
                    println!("  {ticks} ticks: the last one changed what we get by {:.3} hp at most (by more than {least} in {}), what they get by {:.3} ({}), the difference by {:.3} ({})", large[0], many[0], large[1], many[1], large[2], many[2]);
                }
                held |= rests;
                if done {
                    break;
                }
            }
            let now = g.both()[0];
            if let (Some(_), Answer::SeesFor(share)) = (word("--out"), answer) {
                let [now, then] = g.both();
                once_more(&m, &pack, &odds, &hits, now, then, g.best_goes(), g.answers(), power, share as f64);
                let at = |h: usize, x: usize, b: usize| (x * homes + h) * n + b;
                let every = || (0..homes).flat_map(|h| (0..w * w).flat_map(move |x| (0..n).map(move |b| at(h, x, b))));
                let word = |x: f32| (x.round().clamp(0.0, 65535.0) as u16).to_le_bytes();
                out.extend(every().flat_map(|i| word(get(now[i][0]))));
                out.extend(every().flat_map(|i| word(now[i][1])));
                out.extend(every().map(|i| if g.best_goes()[i] == 254 { g.answers()[i] as u8 & 31 } else { g.best_goes()[i] }));
            }
            if let Some(real) = &real {
                if has("--fit") {
                    meets.extend(real.iter().filter(|b| b.power == power && b.ready <= ready).filter_map(|b| meet(&m, &pack, b, &odds, |a, b, wa, wb| {
                        let (h, by) = m.home_of(a);
                        let x = now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))];
                        ([get(x[0]) / PER_HP, x[1] / PER_HP], x[0] < 0.0)
                    })));
                }
            }
            let table: Vec<[f32; 2]> = now.iter().enumerate().filter(|(i, _)| there[i % (homes * n)]).map(|(_, x)| [get(x[0]) / PER_HP, x[1] / PER_HP]).collect();
            println!("  we get   {}", spread(table.iter().map(|x| x[0]).collect()));
            println!("  they get {}", spread(table.iter().map(|x| x[1]).collect()));
            println!("  apart    {}", spread(table.iter().map(|x| x[0] - x[1]).collect()));
            println!("  we start a setup in {} of {}; {:.0} ms a tick on the GPU, {:.1?} in all", now.iter().filter(|x| x[0] < 0.0).count(), table.len(), ms / ticks as f64, t.elapsed());
            if let Some(real) = &real {
                on_boards(real, power, ready, |a, b, wa, wb| {
                    let (h, by) = m.home_of(a);
                    let x = now[((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))];
                    [get(x[0]) / PER_HP, x[1] / PER_HP]
                });
            }
        }
        if has("--fit") {
            fit(&meets);
        }
    }
    if let Some(f) = word("--out") {
        std::fs::write(f, &out).unwrap();
        println!("{} bytes written", out.len());
    }
}

/// Every position worked out once more on the cores from the table of a tick later, as the page says it and by nothing of the
/// GPU's: how far the table is from that.
#[allow(clippy::too_many_arguments)]
fn once_more(m: &MoveMap, pack: &Pack, odds: &Odds, hits: &(impl Fn(usize, usize, usize) -> f32 + Sync), now: &[[f32; 2]], then: &[[f32; 2]], went: &[u8], said: &[u16], power: usize, e: f64) {
    let t = Instant::now();
    let (homes, w, n) = (m.homes.len(), m.n_waits(), m.tiles.len());
    let place = |a: u16, b: u16, wa: usize, wb: usize| {
        let (h, by) = m.home_of(a);
        ((wa * w + wb) * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(b, by))
    };
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let cans: Vec<usize> = (0..w).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let arms = [1, 2].map(|z| Arms { waits: [0; 3], power: if power & z != 0 { 15 } else { 0 } });
    let damage = [1, 2].map(|z| if power & z != 0 { 18.0 } else { 12.0 } / 6.0);
    // how many of what we get, what they get and the difference are off by more than 0.01 hp, the most; in how many the move
    // is another one that is worth less by more than 0.01 hp
    let parts = parallel(homes, |h| {
        let a = m.homes[h];
        let (mut wrong, mut most, mut poor) = ([0u64; 3], [0f64; 3], 0u64);
        for wa in 0..w {
            let ours: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
            for wb in 0..w {
                let ask = asks(m, arms, wa, wb);
                for (i, b) in m.tiles.iter().copied().enumerate().filter(|(_, b)| *b != a) {
                    let theirs: Vec<(usize, usize)> = (0..GOS).filter_map(|x| Some((x, m.may(b, wb, x)?))).collect();
                    let from = m.place(a);
                    let chances: Vec<f64> = theirs.iter().map(|(y, _)| if cans[wb] == 0 { 1.0 } else { odds.of(from, cans[wb], *y)[i] as f64 }).collect();
                    let each: Vec<[f64; 2]> = ours.iter().map(|(x, wa2)| {
                        let after: Vec<(f64, f64, f64)> = theirs.iter().zip(&chances).map(|((y, wb2), p)| {
                            let (a2, b2) = m.after(a, b, *x, *y);
                            let [g, l] = then[place(a2, b2, *wa2, *wb2)];
                            (if g < 0.0 { p * victris_engine::crossing::CLEAR as f64 } else { *p }, get(g) as f64, l as f64)
                        }).collect();
                        let all: f64 = after.iter().map(|x| x.0).sum();
                        let bad = after.iter().fold(None::<&(f64, f64, f64)>, |x, y| if x.is_none_or(|x| y.1 - y.2 < x.1 - x.2) { Some(y) } else { x }).unwrap();
                        [(1.0 - e) * after.iter().map(|x| x.0 * x.1).sum::<f64>() / all + e * bad.1, (1.0 - e) * after.iter().map(|x| x.0 * x.2).sum::<f64>() / all + e * bad.2]
                    }).collect();
                    let best = (0..each.len()).fold(0, |x, y| if each[y][0] - each[y][1] > each[x][0] - each[x][1] { y } else { x });
                    let [gc, lc] = each[best].map(|x| 0.98 * x);
                    let [mine, his] = [pack.best(a as usize, b as usize, ask[0]), pack.best(b as usize, a as usize, ask[1])].map(|on| on.map_or(0.0, |on| (pack.win(on).net * PER_HP).round() as f64));
                    let (v, start) = match (mine > 0.0, his > 0.0) {
                        (false, false) => ([gc, lc], false),
                        (true, true) => ([mine, his], true),
                        (false, true) => (if his >= lc - gc { [0.0, his] } else { [gc, lc] }, false),
                        (true, false) => if mine >= gc - lc { ([mine, 0.0], true) } else { ([gc, lc], false) },
                    };
                    let v = [v[0] + (hits(from, i, wb) * damage[0] * PER_HP) as f64, v[1] + (hits(i, from, wa) * damage[1] * PER_HP) as f64];
                    let at = ((wa * w + wb) * homes + h) * n + i;
                    let is = [get(now[at][0]) as f64, now[at][1] as f64];
                    for (k, off) in [is[0] - v[0], is[1] - v[1], (is[0] - is[1]) - (v[0] - v[1])].map(|x| x.abs() / PER_HP as f64).into_iter().enumerate() {
                        most[k] = most[k].max(off);
                        wrong[k] += (off > 0.01) as u64;
                    }
                    let go = went[at];
                    let go = if go == 254 { said[at] as u8 & 31 } else { go };
                    poor += if start || go == 255 { start != (go == 255) } else {
                        ours.iter().position(|x| x.0 == go as usize).is_none_or(|k| each[k][0] - each[k][1] < each[best][0] - each[best][1] - 0.01 * PER_HP as f64)
                    } as u64;
                }
            }
        }
        (wrong, most, poor)
    });
    let sum = |k: usize| parts.iter().map(|p| p.0[k]).sum::<u64>();
    let most = |k: usize| parts.iter().map(|p| p.1[k]).fold(0.0, f64::max);
    println!("  on the cores ({:.1?}), of {} entries off by more than 0.01 hp: what we get {} (at most {:.4}), what they get {} ({:.4}), the difference {} ({:.4}); another move in {}",
        t.elapsed(), homes * w * w * n, sum(0), most(0), sum(1), most(1), sum(2), most(2), parts.iter().map(|p| p.2).sum::<u64>());
}

/// A turn of theirs: the game it is from, for each of their moves how likely it is by habit, what is left for us less what is
/// left for them after it (our move the one really made), and which one they made.
const PLAIN: f32 = 7.0;
struct Meet {
    game: usize,
    moves: Vec<(f32, f32, f32)>,
    made: usize,
}

fn meet(m: &MoveMap, pack: &Pack, b: &Board, odds: &Odds, of: impl Fn(u16, u16, usize, usize) -> ([f32; 2], bool)) -> Option<Meet> {
    let ([a, t], [wa, wb]) = (b.tiles, b.waits);
    if a == t || !b.songbird {
        return None;
    }
    let ours = m.may(a, wa, b.made[0])?;
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can = m.may(open, wb, 1).is_some() as usize + 2 * m.may(open, wb, 9).is_some() as usize;
    if can == 0 {
        return None;
    }
    let (mut moves, mut made) = (Vec::new(), None);
    for go in 0..GOS {
        let Some(theirs) = m.may(t, wb, go) else { continue };
        if go == b.made[1] {
            made = Some(moves.len());
        }
        let (a2, t2) = m.after(a, t, b.made[0], go);
        // (the table has every weapon ready: what is on is asked again with the waits as they are)
        let set = |arms: [Arms; 2]| {
            let [x, y] = asks(m, arms, ours, theirs);
            [pack.best(a2 as usize, t2 as usize, x), pack.best(t2 as usize, a2 as usize, y)].map(|on| on.map_or(0.0, |on| pack.win(on).net))
        };
        let ([mine, his], all) = (set(b.arms), set(b.arms.map(|a| Arms { waits: [0; 3], ..a })));
        let ([g, l], _) = of(a2, t2, ours, theirs);
        let later = if all == [mine, his] { g - l } else { PLAIN };
        let left = if mine > 0.0 && his > 0.0 { mine - his } else if mine > 0.0 { later.max(mine) } else if his > 0.0 { later.min(-his) } else { later };
        let on = mine > 0.0;
        let p = odds.of(m.place(a), can, go)[m.place(t)];
        moves.push((if on { p * victris_engine::crossing::CLEAR } else { p }, left, his));
    }
    let all: f32 = moves.iter().map(|x| x.0).sum();
    moves.iter_mut().for_each(|x| x.0 /= all);
    Some(Meet { game: b.game, moves, made: made? })
}

/// How often they take the answer that is worst for us, over what their habit does anyway.
fn fit(meets: &[Meet]) {
    // (moves within 0.1 hp of the worst for us are the worst as well)
    let worst = |x: &Meet| { let least = x.moves.iter().map(|y| y.1).fold(f32::MAX, f32::min); x.moves.iter().map(|y| y.1 <= least + 0.1).collect::<Vec<_>>() };
    let stake = |x: &Meet| x.moves.iter().map(|y| y.0 * y.1).sum::<f32>() - x.moves.iter().map(|y| y.1).fold(f32::MAX, f32::min);
    let sure = |v: &[&Meet], share: f64| v.iter().map(|x| {
        let w = worst(x);
        let many = w.iter().filter(|x| **x).count() as f64;
        ((1.0 - share) * x.moves[x.made].0.max(1e-6) as f64 + if w[x.made] { share / many } else { 0.0 }).ln()
    }).sum::<f64>() / v.len().max(1) as f64;
    for least in [1.0, 5.0, 10.0, 15.0] {
        let some: Vec<&Meet> = meets.iter().filter(|x| x.moves.iter().any(|y| y.2 >= least) && x.moves.iter().any(|y| y.2 < 1.0)).collect();
        for k in 0..2 {
            let v: Vec<&&Meet> = some.iter().filter(|x| x.game % 2 == k).collect();
            let habit: f64 = v.iter().map(|x| x.moves.iter().filter(|y| y.2 >= least).map(|y| y.0 as f64).sum::<f64>()).sum();
            let took = v.iter().filter(|x| x.moves[x.made].2 >= least).count();
            println!("  {} turns in which some move of theirs brings a setup of {least} hp or more on us and some move none: they made such a move {took} times, by habit {habit:.1}", v.len());
        }
    }
    println!("  {} turns of theirs with a choice", meets.len());
    for (from, to) in [(0.0, 1e9), (0.0, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 4.0), (4.0, 8.0), (8.0, 1e9), (3.0, 1e9)] {
        let all: Vec<&Meet> = meets.iter().filter(|x| (from..to).contains(&stake(x))).collect();
        let [half, other]: [Vec<&Meet>; 2] = [0, 1].map(|k| all.iter().filter(|x| x.game % 2 == k).copied().collect());
        if half.len() < 50 || other.len() < 50 {
            continue;
        }
        let share = (0..=100).map(|k| k as f64 / 100.0).max_by(|a, b| sure(&half, *a).total_cmp(&sure(&half, *b))).unwrap();
        let share2 = (0..=100).map(|k| k as f64 / 100.0).max_by(|a, b| sure(&other, *a).total_cmp(&sure(&other, *b))).unwrap();
        let took = |v: &[&Meet]| v.iter().filter(|x| worst(x)[x.made]).count() as f64 / v.len() as f64;
        let habit = |v: &[&Meet]| v.iter().map(|x| worst(x).iter().zip(&x.moves).map(|(w, y)| if *w { y.0 as f64 } else { 0.0 }).sum::<f64>()).sum::<f64>() / v.len() as f64;
        println!("    {from} to {to} hp at stake: {} and {} turns; they took the worst for us in {:.3} and {:.3}, by habit {:.3} and {:.3}; the share that fits best {share:.2} (the other half {share2:.2}); how likely their moves were in the other half: by habit alone {:.4}, with the share {:.4}",
            half.len(), other.len(), took(&half), took(&other), habit(&half), habit(&other), sure(&other, 0.0), sure(&other, share));
    }
}

fn get(x: f32) -> f32 {
    if x < 0.0 { -1.0 - x } else { x }
}

/// A real position as one side has it: both tiles, both waits, the power-ups (1 ours, 2 theirs); the hp each side took off the
/// other from then on, 0.98 of them for every tick later.
struct Board {
    tiles: [u16; 2],
    waits: [usize; 2],
    power: usize,
    dealt: [f32; 2],
    game: usize,
    /// the other is songbird; the moves both made; how long the longest wait for a weapon of either still is
    songbird: bool,
    made: [usize; 2],
    ready: i32,
    /// the weapons and power-ups a tick later
    arms: [Arms; 2],
}

fn boards(e: &Engine, m: &MoveMap, dir: &str) -> Vec<Board> {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    let kinds = weapons(e);
    let (mut out, mut games) = (Vec::new(), 0);
    let mut dealt_in_all = 0.0;
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        games += 1;
        let mut s = r.engine.new_match(r.seed);
        let mut game: Vec<(Option<[Board; 2]>, [f32; 2])> = Vec::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let tiles = [0, 1].map(|i| m.tile_at(s.fighters[i].pos));
            let arms = [0, 1].map(|i| { let (w, power) = waits(&s, i, &kinds); Arms { waits: [w[3] as i32, w[4] as i32, w[5] as i32], power }.after(1) });
            let made = [0, 1].map(|i| go_of(&turn.turns[i]));
            let ready = (0..2).map(|i| waits(&s, i, &kinds).0[3..6].iter().copied().max().unwrap() as i32).max().unwrap();
            let on = [0, 1].map(|i| (waits(&s, i, &kinds).1 > 0) as usize);
            let two = if let [Some(a), Some(b)] = feet {
                Some([0, 1].map(|x: usize| Board { tiles: [tiles[x], tiles[1 - x]], waits: [[a, b][x], [a, b][1 - x]], power: on[x] + 2 * on[1 - x], dealt: [0.0; 2], game: games, songbird: r.bots[1 - x].starts_with("songbird"), made: [made[x], made[1 - x]], ready, arms: [arms[x], arms[1 - x]] }))
            } else {
                None
            };
            let before = [0, 1].map(|i| s.fighters[i].hp as f32);
            r.engine.step(&mut s, &turn.turns);
            // (by side: what it took off the other)
            game.push((two, [1, 0].map(|i: usize| (before[i] - s.fighters[i].hp as f32).max(0.0))));
        }
        let mut sum = [0f32; 2];
        for (two, hit) in game.into_iter().rev() {
            dealt_in_all += hit[0] + hit[1];
            sum = [0, 1].map(|i| hit[i] + 0.98 * sum[i]);
            if let Some([mut a, mut b]) = two {
                (a.dealt, b.dealt) = (sum, [sum[1], sum[0]]);
                out.extend([a, b]);
            }
        }
    }
    println!("{games} real games, {} positions (each for both sides); {:.1} hp taken off a side a game", out.len(), dealt_in_all / games as f32 / 2.0);
    out
}

fn on_boards(real: &[Board], power: usize, ready: i32, of: impl Fn(u16, u16, usize, usize) -> [f32; 2]) {
    let v: Vec<([f32; 2], [f32; 2])> = real.iter().filter(|b| b.power == power && b.tiles[0] != b.tiles[1] && b.songbird && b.ready <= ready).map(|b| (of(b.tiles[0], b.tiles[1], b.waits[0], b.waits[1]), b.dealt)).collect();
    println!("  on {} real positions against songbird with these power-ups and no weapon to wait for longer than {ready} ticks:", v.len());
    println!("    we get   {}", spread(v.iter().map(|x| x.0[0]).collect()));
    println!("    they get {}", spread(v.iter().map(|x| x.0[1]).collect()));
    let mean = |f: &dyn Fn(&([f32; 2], [f32; 2])) -> f32| v.iter().map(|x| f(x) as f64).sum::<f64>() / v.len() as f64;
    let along = |f: &dyn Fn(&([f32; 2], [f32; 2])) -> f32, g: &dyn Fn(&([f32; 2], [f32; 2])) -> f32| {
        let (x, y) = (mean(f), mean(g));
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for z in &v {
            let (p, q) = (f(z) as f64 - x, g(z) as f64 - y);
            (a, b, c) = (a + p * q, b + p * p, c + q * q);
        }
        a / (b * c).sqrt()
    };
    println!("    what then happened in the games: we took {:.2}, they took {:.2}; how far the numbers go along with it (1: all the way): what we get {:.3}, what they get {:.3}, the difference {:.3}",
        mean(&|x| x.1[0]), mean(&|x| x.1[1]), along(&|x| x.0[0], &|x| x.1[0]), along(&|x| x.0[1], &|x| x.1[1]), along(&|x| x.0[0] - x.0[1], &|x| x.1[0] - x.1[1]));
}
