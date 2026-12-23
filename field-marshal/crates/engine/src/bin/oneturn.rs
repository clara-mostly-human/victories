//! oneturn PACK HABITS TABLES LIST [--rates FILE] [--goes-on-us HP --goes-on-them HP] [--guard SHARE] [--deep TICKS] [--check N]: turns of real games by the one pass
//! (`crossing::onepass::oneturn`): every way to play them, what we get and what they get, and the time it takes.
//! LIST: group, replay, tick, our seat, the move played. --check N: on N random positions with nothing on the board the
//! pass gone through for a few ticks has to say what the settled table says.

use std::time::Instant;
use victris_engine::crossing::{onepass::{first, more, oneturn::Way, hot::Hot, settled::{Running, Settled}, First, OnePass, Paid}, Crossing};
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::Engine;

fn best(ways: &[Way]) -> &Way {
    ways.iter().reduce(|a, b| if b.ours - b.theirs > a.ours - a.theirs { b } else { a }).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: f32| all(n).first().map_or(or, |v| v.parse().unwrap());
    let start = std::time::Instant::now();
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let weights = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let now = weights("all, now");
    let mean = [number("--mean-us", 0.0), number("--mean-them", 0.0)];
    let facts = Facts::of(&e);
    let mut c = Crossing::new(&e, facts, &pack, weights(all("--weights").first().map_or("weapons, now", |w| w)));
    c.real = number("--deep", 10.0) as usize;
    eprintln!("the setups crossed in {:.1} s", start.elapsed().as_secs_f32());
    let file = |n: &str| all(n).first().map(|p| std::fs::read(p).unwrap());
    let mut hot = Hot::read(&e, c.m, &file("--hot").expect("--hot")).unwrap();
    hot.counted = file("--mean").map(|b| Hot::mean_of(&b));
    let mut o = OnePass::new(&e, &c, hot);
    o.paid = habits.get("paid").map_or(o.paid, |p| Paid::read(p).unwrap());
    o.guard = number("--guard", o.guard);
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    o.settled = Settled::read(&std::fs::read(&args[2]).unwrap(), c.m.homes.len() * n * w * w, mean, habits.get("running").map(|r| Running::read(r).unwrap())).unwrap();
    eprintln!("read in {:.1} s", start.elapsed().as_secs_f32());
    let replies = |s: &State, x: usize, w: &[f32], part: Part| -> Vec<(usize, f32)> {
        let moves = marks(facts, &e, s, 1 - x, s.fighters[x].pos, part);
        moves.iter().map(|m| m.0).zip(odds(w, &moves)).collect()
    };
    // one position by hand: our tile, our step and dash wait, theirs
    for p in all("--place") {
        println!("{p}");
        let v: Vec<i32> = p.split(',').map(|x| x.parse().unwrap()).collect();
        let mut s = e.new_match(0);
        s.tick = 20;
        s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 900));
        for i in 0..2 {
            let f = &mut s.fighters[i];
            (f.pos, f.cd_move, f.cd_dash) = ([v[4 * i], v[4 * i + 1]], v[4 * i + 2], v[4 * i + 3]);
        }
        let r = replies(&s, 0, &weights(all("--weights").first().map_or("weapons, now", |w| w)), Part::Weapons);
        let (a, b) = (c.m.place(c.m.tile_at(s.fighters[0].pos)), c.m.place(c.m.tile_at(s.fighters[1].pos)));
        let can = (v[6] == 0) as usize | ((v[7] == 0) as usize) << 1;
        for (g, q) in &r {
            println!("{:<9} {q:.4} {:.4}", go_name(*g), o.odds[(v[3] == 0) as usize].of(a, can, *g)[b]);
        }
        for (go, after) in o.leads(&e, &s, 0, None, 0) {
            for x in after {
                let mut n = s;
                e.step(&mut n, &[victris_engine::movemap::turn_of(go), victris_engine::movemap::turn_of(x.go)]);
                let on = |i: usize| pack.on(&n, i).map_or(0.0, |on| pack.win(on).net);
                println!("  {} v {:<9} often {:.2}, we get {:.2}, they {:.2}; at {:?} {:?}, on {:.1} {:.1}", go_name(go), go_name(x.go), x.often, x.ours, x.theirs, n.fighters[0].pos, n.fighters[1].pos, on(0), on(1));
            }
        }
        for w in o.ways(&e, &s, 0, &r, &[], 1).iter().filter(|w| w.attack.is_none()) {
            println!("{} {:.2} {:.2}", go_name(w.go), w.ours, w.theirs);
        }
    }
    if let Some(n_check) = all("--check").first() {
        let (map, mut rng) = (weights(all("--weights").first().map_or("weapons, now", |w| w)), 7u64);
        let mut pick = |n: usize| { rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (rng >> 33) as usize % n };
        let mut by: [Vec<(f32, i32, i32)>; 4] = Default::default();
        let mut by_power: [Vec<[f32; 2]>; 4] = Default::default();
        let (mut off, mut most, mut done) = (0.0f64, 0.0f32, 0);
        let calm = args.iter().any(|a| a == "--nobody");
        while done < n_check.parse::<usize>().unwrap() {
            let mut s = e.new_match(0);
            s.tick = 20;
            s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 900));
            let (a, b, wa, wb) = (pick(n), pick(n), pick(w), pick(w));
            if a == b {
                continue;
            }
            for (i, t, x) in [(0, a, wa), (1, b, wb)] {
                let f = &mut s.fighters[i];
                let x = c.m.waits[x];
                (f.pos, f.cd_move, f.cd_dash) = (c.m.tile(c.m.tiles[t]), x.step, x.dash);
                if x.held > 0 {
                    (f.state, f.state_end) = (victris_engine::state::FState::Recovering, s.tick + x.held - 1);
                }
            }
            // (as many ticks as this on the board, the weapons as in the table)
            let ticks = 1 + pick(4);
            o.steady = Some(ticks);
            // (the power-ups as in one of the tables)
            let power = [0, 1].map(|_| if o.settled.running() && !calm && pick(2) == 1 { 10 + 10 * pick(5) as i32 } else { 0 });
            power.iter().enumerate().for_each(|(i, p)| s.fighters[i].power_until = s.tick + p - 1);
            let ways = o.ways(&e, &s, 0, &replies(&s, 0, &map, Part::Weapons), &[], 1);
            let none: Vec<Way> = ways.into_iter().filter(|w| w.attack.is_none()).collect();
            let w1 = best(&none);
            let on = [0, 1].map(|x| pack.on(&s, x).map_or(0.0, |on| pack.win(on).net));
            let ([g, l], played) = first(on, [w1.ours, w1.theirs], o.mean_now(&e, &s, 0), &o.paid, o.started_now(&e, &s, 0));
            let pay = power.map(|p| more(&e, p > 0));
            let pay = if played == First::None { pay } else { [0.0; 2] };
            let (g, l) = (g + pay[0] * o.hot.mean(0, (a * n + b) * w + wb), l + pay[1] * o.hot.mean(1, (b * n + a) * w + wa));
            let (tg, tl) = o.settled(&o.settled.mix(power), a, wa, b, wb);
            let d = (g - tg).abs().max((l - tl).abs());
            if d > 0.2 {
                println!("{:?} {:?} waits {:?} {:?}, power-ups {power:?}, {ticks} ticks, on {on:?} {played:?}, best {} : {g:.2} {l:.2}, the table {tg:.2} {tl:.2}", s.fighters[0].pos, s.fighters[1].pos, c.m.waits[wa], c.m.waits[wb], go_name(w1.go));
            }
            by[ticks - 1].push(((g - l) - (tg - tl), c.m.waits[wa].dash, c.m.waits[wb].dash));
            by_power[(power[0] > 0) as usize + 2 * (power[1] > 0) as usize].push([g - tg, l - tl]);
            (off, most, done) = (off + d as f64, most.max(d), done + 1);
        }
        for (k, v) in by.iter().enumerate() {
            let mut v = v.clone();
            v.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
            println!("{} ticks: {} positions, the difference of the two off by {:.4} on average; most {:?}", k + 1, v.len(), v.iter().map(|x| x.0.abs()).sum::<f32>() / v.len() as f32, &v[..v.len().min(8)]);
        }
        for (k, v) in by_power.iter().enumerate().filter(|x| !x.1.is_empty()) {
            let of = |f: &dyn Fn(f32) -> f32| [0, 1].map(|i| v.iter().map(|x| f(x[i])).sum::<f32>() / v.len() as f32);
            println!("{}: {} positions, live less table for us and them {:.3?}, off by {:.3?} on average, {:.3} at most", ["nobody powered", "we", "they", "both"][k], v.len(), of(&|x| x), of(&f32::abs), v.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs())));
        }
        println!("{done} positions: off by {:.3} hp on average, {most:.3} at most", off / done as f64);
        return;
    }
    if !all("--place").is_empty() {
        return;
    }
    let mut took = Vec::new();
    for line in std::fs::read_to_string(&args[3]).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (tick, us): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            e.step(&mut s, &turns.next().unwrap());
        }
        let first = replies(&s, us, &now, Part::All);
        let t0 = Instant::now();
        let ways = o.ways(&e, &s, us, &first, &replies(&s, 1 - us, &now, Part::All), 1);
        took.push(t0.elapsed().as_secs_f32() * 1e3);
        let name = |w: &Way| format!("{}{}", go_name(w.go), w.attack.map_or(String::new(), |a| format!(" + {}", e.rules.attacks[a].name)));
        let b = best(&ways);
        let played = ways.iter().filter(|w| go_name(w.go) == f[4]).cloned().collect::<Vec<_>>();
        let was = if played.is_empty() { (f32::NAN, f32::NAN) } else { let p = best(&played); (p.ours, p.theirs) };
        println!("{}\t{}\t{tick}\t{us}\t{}\t{:.2}\t{:.2}\t{}\t{:.2}\t{:.2}\t{:.1}", f[0], f[1].rsplit('/').next().unwrap(), f[4], was.0, was.1, name(b), b.ours, b.theirs, took.last().unwrap());
    }
    took.sort_by(f32::total_cmp);
    eprintln!("{} turns: {:.1} ms on average, {:.1} in the middle, {:.1} at most", took.len(), took.iter().sum::<f32>() / took.len() as f32, took[took.len() / 2], took.last().unwrap());
}
