//! The movement search with all setups in it, on the GPU: how long it takes, and whether it is right.
//!
//! movegpu [MAP] --setups FILE [--far N] [--anew] [--check N] [--boards N] [--again N] [--linger S]
//!
//! FILE: the setups (`setuppack::Pack`), as lines or packed (then it ends in .pack; one is written beside the lines).
//! --games DIR: from --each ticks of every recorded game there on this map, only timed.
//! --at: after how many ticks the positions that are checked come up (1,2,5,9,13).
//! --lasts: a power-up that lasts this many ticks longer than every wait counts as there for good (8); 99: none does.
//! --whole: with --games, every entry of the first turn against the search of all positions.
//! --powers: with --games, what that costs and spoils.
//! --power: up to how long the power-ups of the made-up boards last; over 12: always.
//! --far: how deep the far part is worked out (kept beside FILE; --anew: not from there). --check: positions to work out again on the CPU from the tick after, trying
//! every pair of moves. --boards: how many boards to search from.

use std::time::Instant;
use victris_engine::movemap::{wait_of, MoveMap, GOS};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::Engine;
use victris_movegpu::{solve, Arms, MoveGpu, Now, HP};

struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let flag = |name: &str, or: usize| word(name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(or);
    let map = args.first().filter(|a| !a.starts_with("--")).map_or("columns-21", |s| s.as_str());
    let (far, check, boards) = (flag("--far", 50), flag("--check", 20_000), flag("--boards", 10));
    let e = Engine::shipped(map);
    let m = MoveMap::new(&e, |_| true);
    let t = Instant::now();
    let file = word("--setups").expect("--setups FILE");
    let pack = if file.ends_with(".pack") {
        Pack::from_bytes(&e, &std::fs::read(file).unwrap()).unwrap()
    } else {
        let (p, refused) = Pack::new(&e, &std::fs::read_to_string(file).unwrap());
        println!("{} lines refused {:?}", refused.len(), refused.first());
        std::fs::write(format!("{file}.pack"), p.to_bytes(&e)).unwrap();
        p
    };
    let mut lists: Vec<usize> = m.homes.iter().flat_map(|a| m.tiles.iter().map(|b| { let l = pack.lies(*a as usize, *b as usize); l.1 - l.0 })).collect();
    lists.sort_unstable();
    println!("{map}: {} setups read in {:.1?}; at {} of {} pairs of tiles, half of those have {} at most, the longest list {}", pack.len(), t.elapsed(),
        lists.iter().filter(|n| **n > 0).count(), lists.len(), { let on: Vec<_> = lists.iter().filter(|n| **n > 0).collect(); *on[on.len() / 2] }, lists.last().unwrap());
    let t = Instant::now();
    let mut g = MoveGpu::open(&m, check > 0).unwrap();
    g.setups(&pack);
    println!("ready in {:.0?}", t.elapsed());
    let file = format!("{file}.sure{far}");
    match std::fs::read(&file).ok().filter(|_| args.iter().all(|a| a != "--anew")) {
        Some(b) => g.read_far(&b, far).unwrap(),
        None => {
            for power in 0..4 {
                let ms = g.far_part(power, far).unwrap();
                let v = g.values();
                let mean = |f: &dyn Fn(i16) -> f64| v.iter().map(|x| f(*x)).sum::<f64>() / v.len() as f64 / HP as f64;
                let moved = v.iter().zip(g.older()).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap();
                println!("far part, {far} ticks, power-ups {power}: {:.2} ms a tick on the GPU; worth {:.3} hp on average, {:.3} either way, the most {:.1}; in the last tick no worth changed by more than {:.3} hp; both mixed in {} of {} positions",
                    ms / (far + 1) as f64, mean(&|x| x as f64), mean(&|x| (x as f64).abs()), *v.iter().max().unwrap() as f32 / HP, moved as f32 / HP, g.mixed(false).0, v.len());
            }
            let t = Instant::now();
            g.settle(far).unwrap();
            std::fs::write(&file, g.far_bytes()).unwrap();
            println!("the far part, all four, {far} ticks deep: {:.1?}", t.elapsed());
        }
    }
    let tos: Vec<usize> = word("--at").map_or(vec![1, 2, 5, 9, 13], |x| x.split(',').map(|x| x.parse().unwrap()).collect());
    let longest = flag("--power", 12);
    let mut dice = Dice(flag("--seed", 7) as u64);
    let n = m.n_waits();
    g.lasts = flag("--lasts", g.lasts as usize) as i32;
    let has = |n: &str| args.iter().any(|a| a == n);
    if let Some(dir) = word("--games") {
        return games(&e, &m, &mut g, dir, flag("--each", 3), flag("--again", 3), has("--spread"), has("--powers"), if has("--whole") { far } else { 0 }, &mut dice);
    }
    let (mut wrong, mut worst, mut checked, mut other, mut furthest, mut apart) = (0, 0f64, 0, 0, 0, 0f64);
    let (mut spent, mut most, mut clock) = (0.0, 0f64, 0.0);
    for board in 0..boards {
        let now = loop {
            let (a, b) = (m.tiles[dice.below(m.tiles.len())], m.tiles[dice.below(m.tiles.len())]);
            let mut arms = || Arms { waits: [dice.below(7) as i32, dice.below(13) as i32, dice.below(15) as i32], power: if longest > 12 || dice.below(4) == 0 { dice.below(longest) as i32 } else { 0 } };
            let arms = [arms(), arms()];
            if a != b {
                break Now { tiles: [a, b], waits: [dice.below(n), dice.below(n)], arms };
            }
        };
        let mut least = f64::MAX;
        for _ in 0..flag("--again", 3) {
            let t = Instant::now();
            let ms = g.search(&now, 1).unwrap();
            clock = t.elapsed().as_secs_f64() * 1e3;
            least = least.min(ms);
        }
        println!("board {board}: {} ticks and {far} more in {least:.1} ms on the GPU, {clock:.1} on the clock; bounds of a mixed position {:.4} hp apart at most", g.went.1, g.apart());
        spent += least;
        most = most.max(least);
        // positions that really come up after `to` ticks, worked out again from the tick after; and the same search without leaving anything out
        for to in tos.iter().copied().filter(|_| check > 0) {
            g.search(&now, to).unwrap();
            let settled = now.arms.iter().map(|a| a.waits.iter().copied().max().unwrap().max(a.power)).max().unwrap() as usize;
            let arms = |j: usize| now.arms.map(|a| a.after(j as i32));
            let mut at = Vec::new();
            for _ in 0..check / tos.len() / boards {
                let ([mut a, mut b], [mut wa, mut wb]) = (now.tiles, now.waits);
                for _ in 0..to {
                    let some = |t: u16, w: usize, d: &mut Dice| { let v: Vec<usize> = (0..GOS).filter(|g| m.may(t, w, *g).is_some()).collect(); v[d.below(v.len())] };
                    let (ga, gb) = (some(a, wa, &mut dice), some(b, wb, &mut dice));
                    let (na, nb) = (m.may(a, wa, ga).unwrap(), m.may(b, wb, gb).unwrap());
                    (a, b) = m.after(a, b, ga, gb);
                    (wa, wb) = (na, nb);
                }
                at.push((a, b, wa, wb, g.worth(a, b, wa, wb)));
            }
            g.search(&now, to + 1).unwrap();
            for (a, b, wa, wb, v) in at.iter().copied() {
                let game: Vec<Vec<f64>> = (0..GOS).filter_map(|ga| Some((ga, m.may(a, wa, ga)?))).map(|(ga, wa2)| {
                    (0..GOS).filter_map(|gb| Some((gb, m.may(b, wb, gb)?))).map(|(gb, wb2)| {
                        let (a2, b2) = m.after(a, b, ga, gb);
                        g.worth(a2, b2, wa2, wb2) as f64 / HP as f64
                    }).collect()
                }).collect();
                let [ours, theirs] = g.asks(arms(to), wa, wb);
                let win = |a: u16, b: u16, q: u64| pack.best(a as usize, b as usize, q).map(|o| pack.win(o).net as f64).filter(|n| *n > 0.0);
                let x = solve(&game).0;
                let want = match (win(a, b, ours), win(b, a, theirs)) {
                    (Some(g), Some(h)) => x.clamp(-h, g),
                    (Some(g), None) => x.max(g),
                    (None, Some(h)) => x.min(-h),
                    _ => x,
                };
                let off = (want - v as f64 / HP as f64).abs();
                checked += 1;
                worst = worst.max(off);
                wrong += (off > 0.01) as usize;
                if off > 0.01 && wrong <= 12 {
                    println!("  wrong: {now:?} after {to}: {a} {b}, waits {wa} {wb}: {:.4}, by trying every pair of moves {want:.4} (setups {:?} {:?}, bounds {:.4} {:.4})", v as f64 / HP as f64, win(a, b, ours), win(b, a, theirs),
                        game.iter().map(|r| r.iter().copied().fold(f64::MAX, f64::min)).fold(f64::MIN, f64::max), (0..game[0].len()).map(|j| game.iter().map(|r| r[j]).fold(f64::MIN, f64::max)).fold(f64::MAX, f64::min));
                }
            }
            g.whole(&now, settled.max(to + 1) + far, to).unwrap();
            let whole = g.values();
            let mut odd = None;
            for (a, b, wa, wb, v) in at {
                let p = g.place(a, b, wa, wb);
                let d = (whole[p] as i32 - v as i32).abs();
                furthest = furthest.max(d);
                apart += d as f64;
                other += (d > 2) as usize;
                if d > 2 {
                    odd = Some((a, b, wa, wb));
                }
            }
            if let (Some(at), true) = (odd, has("--trace")) {
                trace(&pack, &m, &mut g, &now, to, settled.max(to + 1) + far, at);
            }
        }
    }
    println!("{boards} boards: {:.1} ms on average, the longest {most:.1}", spent / boards as f64);
    if check > 0 {
        println!("{wrong} of {checked} wrong against trying every pair of moves on the CPU (largest difference {worst:.4} hp); {other} unlike the search of all positions (largest difference {:.4} hp, {:.4} on average)", furthest as f32 / HP, apart / checked as f64 / HP as f64);
    }
    println!("all done");
    std::thread::sleep(std::time::Duration::from_secs(flag("--linger", 0) as u64));
}

/// From a position that came out unlike in the search of all positions on to one after it that did too, till there is none.
fn trace(pack: &Pack, m: &MoveMap, g: &mut MoveGpu, now: &Now, mut to: usize, deep: usize, mut at: (u16, u16, usize, usize)) {
    println!("  {now:?}");
    loop {
        let (a, b, wa, wb) = at;
        println!("  after {to}: {a} {b}, waits {wa} {:?} {wb} {:?}", m.waits[wa], m.waits[wb]);
        to += 1;
        let next: Vec<_> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).flat_map(|(x, wa2)| (0..GOS).filter_map(move |y| Some((y, m.may(b, wb, y)?))).map(move |(y, wb2)| {
            let (a2, b2) = m.after(a, b, x, y);
            ((a2, b2, wa2, wb2), x, y)
        })).collect();
        g.search(now, to).unwrap();
        let is: Vec<i16> = next.iter().map(|x| g.worth(x.0 .0, x.0 .1, x.0 .2, x.0 .3)).collect();
        g.whole(now, deep, to).unwrap();
        let off: Vec<_> = next.iter().zip(is).filter(|(x, is)| (g.values()[g.place(x.0 .0, x.0 .1, x.0 .2, x.0 .3)] as i32 - *is as i32).abs() > 2).collect();
        println!("    {} of {} after it unlike: {:?}", off.len(), next.len(), off.iter().take(4).map(|(x, is)| (x.1, x.2, x.0, *is, g.values()[g.place(x.0 .0, x.0 .1, x.0 .2, x.0 .3)])).collect::<Vec<_>>());
        match off.first() {
            Some((x, _)) => at = x.0,
            None => break,
        }
    }
    // the last one: its worth in each tick from here on, and what its goes give there
    let (a, b, wa, wb) = at;
    let ours: Vec<_> = (0..GOS).filter_map(|x| Some((x, m.may(a, wa, x)?))).collect();
    let theirs: Vec<_> = (0..GOS).filter_map(|x| Some((x, m.may(b, wb, x)?))).collect();
    for t in to - 1..to + 5 {
        g.search(now, t).unwrap();
        let is = g.worth(a, b, wa, wb);
        g.search(now, t + 1).unwrap();
        let game: Vec<Vec<f64>> = ours.iter().map(|(x, wa2)| theirs.iter().map(|(y, wb2)| {
            let (a2, b2) = m.after(a, b, *x, *y);
            g.worth(a2, b2, *wa2, *wb2) as f64
        }).collect()).collect();
        let [x, y] = g.asks(now.arms.map(|a| a.after(t as i32)), wa, wb);
        let on = |a: u16, b: u16, q: u64| pack.best(a as usize, b as usize, q).map(|o| pack.win(o).net * HP);
        g.whole(now, deep, t).unwrap();
        let whole = g.values()[g.place(a, b, wa, wb)];
        println!("    tick {t}: {is}, in the search of all {whole}, by the tick after {:.1}, setups {:?} {:?}, arms {:?}", solve(&game).0, on(a, b, x), on(b, a, y), now.arms.map(|a| a.after(t as i32)));
        if t == to - 1 {
            game.iter().for_each(|r| println!("      {r:?}"));
        }
    }
}

fn games(e: &Engine, m: &MoveMap, g: &mut MoveGpu, dir: &str, each: usize, again: usize, spread: bool, powers: bool, whole: usize, dice: &mut Dice) {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    let kinds = weapons(e);
    let (mut all, mut refused, mut full) = (Vec::new(), 0, (0f64, 0));
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        let mut at: Vec<usize> = (0..each).map(|_| 5 + dice.below(r.ticks.len() - 6)).collect();
        at.sort_unstable();
        let mut s = r.engine.new_match(r.seed);
        for (t, turn) in r.ticks.iter().enumerate() {
            for _ in at.iter().filter(|x| **x == t) {
                let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
                let ([Some(wa), Some(wb)], [a, b]) = (feet, [0, 1].map(|i| { let (w, power) = waits(&s, i, &kinds); Arms { waits: [w[3] as i32, w[4] as i32, w[5] as i32], power } })) else {
                    refused += 1;
                    continue;
                };
                let now = Now { tiles: [0, 1].map(|i| m.tile_at(s.fighters[i].pos)), waits: [wa, wb], arms: [a, b] };
                let (mut ms, mut clock) = (f64::MAX, f64::MAX);
                for _ in 0..again {
                    let t = Instant::now();
                    ms = ms.min(g.search(&now, 1).unwrap());
                    clock = clock.min(t.elapsed().as_secs_f64() * 1e3);
                }
                full = (full.0.max(g.used().0), full.1.max(g.used().1));
                all.push((ms, clock, g.went, now, f.file_stem().unwrap().to_string_lossy().to_string(), t));
            }
            r.engine.step(&mut s, &turn.turns);
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |share: f64| &all[((all.len() - 1) as f64 * share) as usize];
    println!("{} real boards ({refused} with a fighter stunned or slowed left out), the best of {again}:", all.len());
    for (name, share) in [("one in ten under", 0.1), ("half under", 0.5), ("one in ten over", 0.9), ("one in a hundred over", 0.99), ("slowest", 1.0)] {
        println!("  {name}: {:.1} ms on the GPU, {:.1} on the clock", at(share).0, at(share).1);
    }
    println!("the fullest list: {:.3} of all positions of its kind; the most blocks written: {}", full.0, full.1);
    println!("on average {:.1} ms on the GPU", all.iter().map(|x| x.0).sum::<f64>() / all.len() as f64);
    for k in 0..=14 {
        let v: Vec<_> = all.iter().filter(|x| x.2 .1 == k).collect();
        if !v.is_empty() {
            println!("  {k:>2} ticks live: {:>4} boards, {:>5.1} ms on average, the slowest {:>5.1}, {:>5.1} million positions", v.len(), v.iter().map(|x| x.0).sum::<f64>() / v.len() as f64, v.last().unwrap().0, v.iter().map(|x| x.2 .0 as f64).sum::<f64>() / v.len() as f64 / 1e6);
        }
    }
    for x in all.iter().rev().take(5).chain(all.iter().filter(|x| x.2 .1 == 6).take(1)) {
        println!("  {:.1} ms: {} ticks live, {:.1} million positions, {} tick {}, {:?}", x.0, x.2 .1, x.2 .0 as f64 / 1e6, x.4, x.5, x.3);
    }
    if whole > 0 {
        let (mut entries, mut wrong, mut boards, mut most) = (0, 0, 0, 0f64);
        for (now, game, tick) in all.iter().map(|x| (&x.3, &x.4, x.5)) {
            let y = g.turn(now).unwrap();
            let settled = now.arms.iter().map(|a| a.waits.iter().copied().max().unwrap().max(a.power)).max().unwrap() as usize;
            g.whole(now, settled.max(2) + whole, 1).unwrap();
            let ([a, b], [wa, wb]) = (now.tiles, now.waits);
            let mut off = 0f64;
            for (i, ga) in y.goes[0].iter().enumerate() {
                for (j, gb) in y.goes[1].iter().enumerate() {
                    let (a2, b2) = m.after(a, b, *ga, *gb);
                    let v = g.values()[g.place(a2, b2, m.may(a, wa, *ga).unwrap(), m.may(b, wb, *gb).unwrap())] as f64 / HP as f64;
                    let d = (v - y.worth[i][j]).abs();
                    (entries, wrong, off) = (entries + 1, wrong + (d > 0.01) as usize, off.max(d));
                }
            }
            if off > 0.01 {
                boards += 1;
                println!("  unlike by {off:.3}: {game} tick {tick}, {now:?}");
            }
            most = most.max(off);
        }
        println!("  against the search of all positions: {wrong} of {entries} entries of the first turn unlike, in {boards} of {} boards, by {most:.4} hp at most", all.len());
        return;
    }
    if powers {
        // the first turn with power-ups counted as there for good earlier, against the slowest way
        let powered: Vec<_> = all.iter().filter(|x| x.3.arms.iter().any(|a| a.power > 0)).collect();
        g.lasts = 99;
        let right: Vec<_> = powered.iter().map(|x| g.turn(&x.3).unwrap()).collect();
        for lasts in [1, 2, 3, 4, 5, 6, 8] {
            g.lasts = lasts;
            let (mut most, mut sum, mut some, mut worst, mut ms, mut slowest) = (0f64, 0.0, 0, 0f64, 0.0, 0f64);
            for (x, y) in powered.iter().zip(&right) {
                let t = Instant::now();
                let z = g.turn(&x.3).unwrap();
                let t = t.elapsed().as_secs_f64() * 1e3;
                (ms, slowest) = (ms + t, slowest.max(t));
                let off = z.worth.iter().flatten().zip(y.worth.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                (most, sum, some, worst) = (most.max(off), sum + (z.value - y.value).abs(), some + (off > 0.02) as usize, worst.max((z.value - y.value).abs()));
            }
            println!("  power-ups that last {lasts} ticks longer count as there for good: {some} of {} boards with one have a wrong entry in the first turn (by {most:.2} hp at most), the turn's worth off by {worst:.2} at most and {:.4} on average; {:.1} ms on the clock on average, {slowest:.1} at most", powered.len(), sum / powered.len() as f64, ms / powered.len() as f64);
        }
        return;
    }
    if spread {
        for x in all.iter().rev().take(6).chain(all.iter().filter(|x| x.2 .1 == 8).take(3)) {
            g.each();
            g.search(&x.3, 1).unwrap();
            let e = g.each();
            println!("  {:.1} ms, {} ticks, {:.2} million, {:.2} looked at in full: hot {:.2}, reply {:.2}, plan {:.2}, try {:.2}, look {:.2}, mix {:.2}, put {:.2}, small {:.2}; {} blocks", x.0, x.2 .1, x.2 .0 as f64 / 1e6, g.in_full() as f64 / 1e6, e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7], g.used().1);
        }
        return;
    }
    let x = &all[all.len() / 2];
    println!("the turn of the middle one ({} tick {}): {:.2?}", x.4, x.5, g.turn(&x.3).unwrap());
}
