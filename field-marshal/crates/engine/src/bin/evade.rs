//! evade PACK HABITS SURE DIR LIST [--of NAME] [--turns N] [--every K] [--deep K]: how strongly bots steer clear of a setup on them.
//!
//! For real turns of the bot NAME (default songbird) in sight of the other: how likely each of its moves is by habit
//! (`habits`, "map, after") and what the other can be sure of after it (`crossing`, both at their best). The odds of a move are
//! taken as habit * exp(-a, where a setup is on right after it, - b * hp the other is sure of); a and b are fitted on half
//! of the games, and what habit alone and habit with them expect is set beside what was done in the other half.
//!
//! --by-hp: only whether it steers clear of a setup by what the setup gains the other: a number like a for each group of hp.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::Crossing;
use victris_engine::habits::{marks, odds, Part};
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::turn_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

struct Row {
    game: usize,
    /// by move: how likely by habit, what the other is sure of after it, the hp of the setup that is on then (0: none)
    moves: Vec<(f32, f32, f32)>,
    made: usize,
    /// the other made one of the moves by which habit alone makes a setup on the next turn likeliest
    seeks: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: usize| all(n).first().map_or(or, |v| v.parse().unwrap());
    let of = all("--of").first().cloned().unwrap_or("songbird".into());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w = |k: &str| -> Vec<f32> { serde_json::from_value(habits["weights"][k].clone()).unwrap() };
    let facts = Facts::of(&e);
    let after = w("map, after");
    let mut c = Crossing::new(&e, facts, &pack, after.clone());
    c.read_sure(&std::fs::read(&args[2]).unwrap()).unwrap();
    c.real = number("--deep", 6);
    let by_hp = args.iter().any(|a| a == "--by-hp");
    let games: Vec<String> = std::fs::read_to_string(&args[4]).unwrap().lines().map(String::from).collect();
    let (next, rows, most, every) = (AtomicUsize::new(0), Mutex::new(Vec::new()), number("--turns", 2000), number("--every", 11));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(line) = games.get(k).filter(|_| rows.lock().unwrap().len() < most) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let Some(i) = f[2].split('|').position(|n| n.starts_with(&of)) else { continue };
                let Some(r) = std::fs::read_to_string(format!("{}/{}.jsonl", args[3], f[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut s = r.engine.new_match(r.seed);
                let mut mine = Vec::new();
                for (t, turn) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    let mut n = s;
                    e.step(&mut n, &turn.turns);
                    if (t + 3 * k) % every == 0 && can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) && n.fighters[1 - i].pos != s.fighters[i].pos {
                        let moves = marks(facts, &e, &s, i, n.fighters[1 - i].pos, Part::Map);
                        let made = moves.iter().position(|m| m.0 == go_of(&turn.turns[i])).filter(|_| moves.len() > 1);
                        let look = if by_hp { None } else { c.look(&e, &s, 1 - i, true) };
                        if let Some(made) = made.filter(|_| by_hp || look.is_some()) {
                            let ours = go_of(&turn.turns[1 - i]);
                            let p = odds(&after, &moves);
                            let on = |ours: usize, g: usize| {
                                let mut both = turn.turns;
                                both[i] = turn_of(g);
                                if ours != go_of(&both[1 - i]) {
                                    both[1 - i] = turn_of(ours);
                                }
                                let mut n = s;
                                e.step(&mut n, &both);
                                pack.on(&n, 1 - i).map_or(0.0, |on| if by_hp { pack.win(on).gain } else { pack.win(on).net })
                            };
                            let share = |ours: usize| moves.iter().zip(&p).filter(|x| on(ours, x.0 .0) > 0.0).map(|x| x.1).sum::<f32>();
                            if by_hp {
                                mine.push(Row { game: k, moves: moves.iter().zip(&p).map(|(m, p)| (*p, 0.0, on(ours, m.0))).collect(), made, seeks: false });
                                s = n;
                                continue;
                            }
                            let look = look.unwrap();
                            let most = (0..victris_engine::movemap::GOS).filter(|g| victris_engine::habits::may(&e, &s, 1 - i, *g)).map(share).fold(0.0, f32::max);
                            let seeks = most > 0.0 && share(ours) >= 0.99 * most;
                            mine.push(Row { game: k, moves: moves.iter().zip(&p).map(|(m, p)| (*p, c.after(&look, ours, m.0), on(ours, m.0))).collect(), made, seeks });
                        }
                    }
                    s = n;
                }
                rows.lock().unwrap().extend(mine);
            });
        }
    });
    let rows = rows.into_inner().unwrap();
    if by_hp {
        by_groups(&rows);
        return;
    }
    // by a and b: how likely the moves made were and the share that ended in a setup
    let tell = |a: f32, b: f32, part: &dyn Fn(&Row) -> bool| {
        let (mut log, mut on, mut left, mut n) = (0.0f64, 0.0f64, 0.0f64, 0.0);
        for r in rows.iter().filter(|r| part(r)) {
            let p: Vec<f32> = r.moves.iter().map(|m| m.0 * (-a * (m.2 > 0.0) as usize as f32 - b * m.1).exp()).collect();
            let all: f32 = p.iter().sum();
            log -= (p[r.made] / all).max(1e-6).ln() as f64;
            on += p.iter().zip(&r.moves).filter(|x| x.1 .2 > 0.0).map(|(p, _)| (p / all) as f64).sum::<f64>();
            left += p.iter().zip(&r.moves).map(|(p, m)| (p / all * m.1) as f64).sum::<f64>();
            n += 1.0;
        }
        (log / n, 100.0 * on / n, left / n)
    };
    let half = |k: usize| move |r: &Row| r.game % 2 == k;
    let grid = |to: f32| (0..=20).map(|x| x as f32 * to / 20.0).collect::<Vec<_>>();
    let best = |k: usize, a: &[f32], b: &[f32]| a.iter().flat_map(|a| b.iter().map(move |b| (*a, *b))).min_by(|x, y| tell(x.0, x.1, &half(k)).0.total_cmp(&tell(y.0, y.1, &half(k)).0)).unwrap();
    let fits = [("a alone", best(0, &grid(3.0), &[0.0]), best(1, &grid(3.0), &[0.0])), ("b alone", best(0, &[0.0], &grid(0.4)), best(1, &[0.0], &grid(0.4))), ("both", best(0, &grid(3.0), &grid(0.4)), best(1, &grid(3.0), &grid(0.4)))];
    println!("fitted on even games, on odd games: {fits:?}");
    let could = |r: &Row| r.moves.iter().any(|m| m.2 > 0.0);
    let likely = |r: &Row| r.moves.iter().filter(|m| m.2 > 0.0).map(|m| m.0).sum::<f32>() > 0.1;
    for (name, part) in [("all turns", &(|_: &Row| true) as &dyn Fn(&Row) -> bool), ("where some move ends in a setup", &could), ("where the other went for a setup right away", &|r: &Row| r.seeks), ("where a setup is likelier than 1 in 10 by habit", &likely)] {
        let done: Vec<_> = rows.iter().filter(|r| part(r)).map(|r| r.moves[r.made]).collect();
        let n = done.len() as f64;
        let on = done.iter().filter(|m| m.2 > 0.0).count() as f64 / n;
        println!("{name}: {n} turns; what was done ended in a setup in {:.2}% +-{:.2}, left the other {:.2} hp for sure", 100.0 * on, 196.0 * (on * (1.0 - on) / n).sqrt(), done.iter().map(|m| m.1 as f64).sum::<f64>() / n);
        for (what, by) in [("habit alone", [(0.0, 0.0); 2]), (fits[0].0, [fits[0].1, fits[0].2]), (fits[1].0, [fits[1].1, fits[1].2]), (fits[2].0, [fits[2].1, fits[2].2])] {
            // (each half by what was fitted on the other)
            let mut sum = [0.0; 4];
            for k in 0..2 {
                let here = |r: &Row| r.game % 2 == 1 - k && part(r);
                let m = rows.iter().filter(|r| here(r)).count() as f64;
                let (log, on, left) = tell(by[k].0, by[k].1, &here);
                [log, on, left, 1.0].iter().enumerate().for_each(|(i, x)| sum[i] += x * m);
            }
            println!("  {what:<12} as good as choosing between {:.3} moves; would end in a setup in {:.2}%, leave {:.2} hp", (sum[0] / sum[3]).exp(), sum[1] / sum[3], sum[2] / sum[3]);
        }
    }
}

/// The share of what habit says that is left of a move into a setup, by the hp it gains the other: fitted on the even and on
/// the odd games, and what each half's numbers expect of the other half.
fn by_groups(rows: &[Row]) {
    const ENDS: [f32; 6] = [0.5, 8.0, 12.0, 15.0, 20.0, 27.0];
    let group = |hp: f32| ENDS.iter().rposition(|e| hp >= *e);
    let odds = |r: &Row, a: &[f32; 6]| -> Vec<f32> {
        let p: Vec<f32> = r.moves.iter().map(|m| m.0 * group(m.2).map_or(1.0, |g| (-a[g]).exp())).collect();
        let all: f32 = p.iter().sum();
        p.iter().map(|p| p / all).collect()
    };
    let expect = |half: usize, a: &[f32; 6]| {
        let (mut said, mut done) = ([0.0f64; 6], [0usize; 6]);
        for r in rows.iter().filter(|r| r.game % 2 == half) {
            odds(r, a).iter().zip(&r.moves).filter_map(|(p, m)| Some((group(m.2)?, *p))).for_each(|(g, p)| said[g] += p as f64);
            if let Some(g) = group(r.moves[r.made].2) {
                done[g] += 1;
            }
        }
        (said, done)
    };
    // (each number raised until as many end there as really did)
    let fit = |half: usize| {
        let mut a = [0.0f32; 6];
        for _ in 0..60 {
            let (said, done) = expect(half, &a);
            (0..6).for_each(|g| a[g] += (said[g].max(0.5) / (done[g] as f64).max(0.5)).ln() as f32);
        }
        a
    };
    let by = [fit(0), fit(1)];
    let could: Vec<usize> = (0..6).map(|g| rows.iter().filter(|r| r.moves.iter().any(|m| group(m.2) == Some(g))).count()).collect();
    println!("{} turns", rows.len());
    let sums = |a: [&[f32; 6]; 2]| (0..2).map(|h| expect(h, a[h])).fold(([0.0; 6], [0; 6]), |s, x| (std::array::from_fn(|g| s.0[g] + x.0[g]), std::array::from_fn(|g| s.1[g] + x.1[g])));
    let (habit, done) = sums([&[0.0; 6]; 2]);
    let (mended, _) = sums([&by[1], &by[0]]);
    for g in 0..6 {
        let to = ENDS.get(g + 1).map_or("more".into(), |e| format!("{e}"));
        println!("  gains {:>4} to {to:<4} turns where a move ends in one {:>6}; ended in one {:>5} (+-{:.0}), habit says {:>7.1}, with the other half's numbers {:>7.1}; share left {:.2} (even games {:.2}, odd {:.2})", ENDS[g], could[g], done[g], 1.96 * (done[g] as f64).sqrt(), habit[g], mended[g], (-(by[0][g] + by[1][g]) / 2.0).exp(), (-by[0][g]).exp(), (-by[1][g]).exp());
    }
}
