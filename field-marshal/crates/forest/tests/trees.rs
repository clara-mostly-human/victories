//! Searches whose trees are in a forest against the same searches in `pvsearch`: over drawn games, with one line at a time in a tree the
//! same turns must get the same lines, also after lead shots and after the tree has moved on with the game. (Not to the line: the chip keeps
//! the network's numbers in half precision, and turns as good as each other then share the lines otherwise. The yardstick is `pvsearch`
//! itself with every weight of the network off by up to a part in two thousand, which is what half precision does to a number.)

use std::sync::Arc;
use victris_engine::mixturn::{How as How2, Table};
use victris_engine::pvnet::{turns_full, PvNet};
use victris_engine::pvsearch::{on_ground, PvConfig, Rng, Search, Tree};
use victris_engine::state::Since;
use victris_engine::{Engine, RawTurn, State};
use victris_forest::forest::{alone, How};
use victris_forest::{open, Tables};

/// FOREST_NETS: a folder with 512x256 networks as MAP.json. The trees are on this machine's GPU then, if it has one.
fn net_of(map: &str) -> PvNet {
    let dir = std::env::var("FOREST_NETS").map_or(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv"), |d| d.into());
    let mut n = PvNet::load(&dir.join(format!("{map}.json"))).unwrap().widened();
    n.one_ages();
    n
}
/// For looking, not for the check: `LINES` a search and `MOST` of a tree at a time, as in the training games (6400 and 8).
fn number(name: &str, or: usize) -> usize { std::env::var(name).map_or(or, |v| v.parse().unwrap()) }
/// The settings of the training games.
fn config(map: &str) -> PvConfig {
    let wide = map != "arena-21";
    PvConfig { even_root: 0.25, lead_at: 256, lanes: [true; 2], odds: [if wide { 2 } else { 0 }; 2], corner: [if wide { 3 } else { 0 }; 2], reach: true, whole: true, dodge: wide, dodge_into: wide, sum_aims: number("SUMS", 0) as u8, ..PvConfig::default() }
}
/// Both fighters' turns with their lines.
type Root = [Vec<(RawTurn, u32, f32)>; 2];
/// The part of the lines that went to other turns, by fighter. (Turns of the same share may stand in either order, and which lead shots there are
/// hangs on where the lines went.)
fn apart(a: &Root, b: &Root) -> f32 {
    let mut worst = 0f32;
    for x in 0..2 {
        let part = |l: &[(RawTurn, u32, f32)], t: &RawTurn| l.iter().filter(|a| a.0 == *t).map(|a| a.1).sum::<u32>() as f32 / l.iter().map(|a| a.1).sum::<u32>().max(1) as f32;
        worst = worst.max(a[x].iter().map(|t| (part(&a[x], &t.0) - part(&b[x], &t.0)).max(0.0)).sum::<f32>());
    }
    worst
}

fn as_one_by_one(map: &str) {
    let (e, net) = (Engine::shipped(map), Arc::new(net_of(map)));
    let (cfg, lines, most) = (config(map), number("LINES", 900) as u32, number("MOST", 1));
    let how = How { store: 1 << 28, trees: 64, streams: 2, lines: 256, most, waves: 2, out: 2, ring: 1 << 16, ..How::default() };
    let f = if std::env::var("FOREST_NETS").is_ok() { open(how, &e, cfg.c, cfg.fpu, cfg.even).unwrap() } else { alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even) };
    // HALF: the forest gets the network as the Mac's GPU holds it, to see here what that alone does
    let halved = |n: &PvNet| { let mut n = n.widened(); n.w.iter_mut().for_each(|w| *w = f32::from_bits((w.to_bits() + 0x1000) & !0x1fff)); n.widened() };
    let mind = f.mind(&if std::env::var("HALF").is_ok() { halved(&net) } else { (*net).clone() }).unwrap();
    let (mut same, mut all, mut worst, mut sum, mut kept, mut yard) = (0, 0, 0f32, 0f32, 0, 0f32);
    // first choices that are the same as `pvsearch`'s own: in the forest, and by the yardstick; and what part of the lines the first choice has in each
    let (mut first, mut tops) = ([0; 2], [0f32; 3]);
    let mut had = true;
    let mut rng = Rng::new(3);
    let mut near = net.widened();
    // YARD: another draw of the yardstick
    let mut off = Rng::new(number("YARD", 0) as u64);
    near.w.iter_mut().for_each(|w| *w *= 1.0 + ({ let a = rng.unit(); if std::env::var("YARD").is_ok() { off.unit() } else { a } } as f32 - 0.5) / 1024.0);
    let near = near.widened();
    for g in 0..6 {
        let mut s: State = e.new_match(g);
        if g % 3 > 0 { s.since = Since::new(g as usize % 2); }
        let (mut buf, mut trees, mut last): (Vec<RawTurn>, [Option<Tree>; 3], State) = (Vec::new(), [None, None, None], s);
        for t in 0..40 {
            if s.result.is_some() { break; }
            // (every tenth tick is searched, and the one after it with the tree kept)
            if t % 10 < 2 {
                let now = |kept: Option<Tree>, how: usize| {
                    on_ground(if how == 1 { Some(mind.ground(g as usize)) } else { None });
                    let mut a = Search::new(&e, if how == 2 { &near } else { &net }, cfg);
                    a.ahead = lines;
                    let moved = kept.is_some_and(|t| { a.start_from(t); a.advance_to(&last, &s) });
                    a.iterate(&s, lines);
                    on_ground(None);
                    (moved, a.root(), a.value(), a.visits(), a.into_tree())
                };
                let [a, b, c] = [0, 1, 2].map(|how| now(trees[how].take(), how));
                // (the turn played may be a lead shot that only one of them has)
                if most > 1 && a.0 != b.0 { println!("{map} game {g} tick {t}: only one tree went on, {} had the turns played", if had { "both" } else { "not both" }); }
                assert!(most > 1 || a.0 == b.0 && a.0 == (t % 10 == 1), "{map} game {g} tick {t}: only one tree went on");
                kept += a.0 as u32;
                let (d, y) = (apart(&a.1, &b.1), apart(&a.1, &c.1));
                (all, same) = (all + 1, same + (d == 0.0) as u32);
                (worst, sum, yard) = (worst.max(d), sum + d, yard + y);
                if std::env::var("SAY").is_ok() { println!("{map} game {g} tick {t}: lines {} {}, value {:.4} {:.4}, apart {d:.4}, yardstick {y:.4}", a.3, b.3, a.2, b.2); }
                if std::env::var("SAY").is_ok_and(|v| v == "all") && d > 0.05 {
                    for x in 0..2 {
                        let n = |r: &Root, t: &RawTurn| r[x].iter().filter(|a| a.0 == *t).map(|a| a.1).sum::<u32>();
                        let mut l: Vec<(RawTurn, u32, u32, u32, f32)> = a.1[x].iter().chain(&b.1[x]).map(|t| (t.0, n(&a.1, &t.0), n(&b.1, &t.0), n(&c.1, &t.0), t.2)).collect();
                        l.sort_by_key(|t| std::cmp::Reverse(t.1.abs_diff(t.2)));
                        l.dedup_by(|a, b| a.0 == b.0);
                        l.iter().take(8).for_each(|t| println!("   fighter {x} {:?}: {} in pvsearch, {} in the forest, {} by the yardstick, {:.3}", t.0, t.1, t.2, t.3, t.4));
                    }
                }
                assert!(most > 1 || (a.2 - b.2).abs() < 0.05, "{map} game {g} tick {t}: value {} v {}", a.2, b.2);
                let top = |r: &Root, x: usize| *r[x].iter().max_by_key(|a| a.1).unwrap();
                for x in 0..2 {
                    for (i, r) in [&b.1, &c.1].into_iter().enumerate() { first[i] += (top(r, x).0 == top(&a.1, x).0) as u32; }
                    for (i, r) in [&a.1, &b.1, &c.1].into_iter().enumerate() { tops[i] += top(r, x).1 as f32 / r[x].iter().map(|a| a.1).sum::<u32>() as f32; }
                }
                last = s;
                let pair = [0, 1].map(|x| a.1[x].iter().max_by_key(|a| a.1).unwrap().0);
                had = (0..2).all(|x| b.1[x].iter().any(|a| a.0 == pair[x] && a.1 > 0));
                if t % 10 == 0 { trees = [Some(a.4), Some(b.4), Some(c.4)]; }
                e.step(&mut s, &pair);
                continue;
            }
            let pair = [0, 1].map(|x| { turns_full(&e, &s, x, &[None; 3], 0, &mut buf); buf[rng.below(buf.len())] });
            e.step(&mut s, &pair);
        }
    }
    f.close();
    println!("{map}: {all} searches, {same} the very same, apart by {:.4} of their lines in the middle, {worst:.4} at worst; the yardstick {:.4}; {kept} went on from a kept tree; {:?} bytes", sum / all as f32, yard / all as f32, f.used());
    println!("{map}: same first choice in {:?} of {} (the yardstick last); its part of the lines {:.3}, in the forest {:.3}, by the yardstick {:.3}", first, 2 * all, tops[0] / 2.0 / all as f32, tops[1] / 2.0 / all as f32, tops[2] / 2.0 / all as f32);
    if most > 1 { return; }
    assert!(kept > 5 && sum < 1.5 * yard + 0.01 * all as f32);
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}

#[test]
fn trees_grow_on_columns_as_in_pvsearch() { as_one_by_one("columns-21"); }
#[test]
fn trees_grow_on_pillars_as_in_pvsearch() { as_one_by_one("pillars-21"); }
#[test]
fn trees_grow_on_arena_as_in_pvsearch() { as_one_by_one("arena-21"); }

/// Lines asked for by pairs of the root's turns (`Search::fill_pairs`, the mixed final move): each pair gets as many as it is to have, no more, and says
/// the same of itself as in `pvsearch`, as nearly as the yardstick does. The tree goes on with the game afterwards.
fn pairs_as_one_by_one(map: &str) {
    let (e, net) = (Engine::shipped(map), Arc::new(net_of(map)));
    let (cfg, lines, most) = (config(map), number("LINES", 900) as u32, number("MOST", 8));
    let how = How { store: 1 << 28, trees: 64, streams: 2, lines: 256, most, waves: 2, out: 2, ring: 1 << 16, ..How::default() };
    let f = if std::env::var("FOREST_NETS").is_ok() { open(how, &e, cfg.c, cfg.fpu, cfg.even).unwrap() } else { alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even) };
    let mind = f.mind(&net).unwrap();
    let mut rng = Rng::new(5);
    let mut near = net.widened();
    near.w.iter_mut().for_each(|w| *w *= 1.0 + (rng.unit() as f32 - 0.5) / 1024.0);
    let near = near.widened();
    // by floor: tables, pairs, how far they were off in the forest and by the yardstick, and the table's gain likewise
    let mut off = [(0u32, 0u32, 0f64, 0f64, 0f64, 0f64); 2];
    let mut went_on = 0;
    // the root solved as a table (`Search::root_settled`): how far its worth is off, in the forest and by the yardstick, and how far it is from the mean of the lines
    let mut worth = [0f64; 3];
    for g in 0..100 {
        if off[0].0 >= 6 { break; }
        let mut s: State = e.new_match(g);
        let mut buf: Vec<RawTurn> = Vec::new();
        for t in 0..40 {
            if s.result.is_some() { break; }
            if t % 5 == 4 && victris_engine::observe::can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
                let me = t as usize / 5 % 2;
                let mut all = [0, 1, 2].map(|how| {
                    on_ground(if how == 1 { Some(mind.ground(g as usize)) } else { None });
                    let mut a = Search::new(&e, if how == 2 { &near } else { &net }, cfg);
                    // (in every other one the tree has to move to where there is room)
                    a.extra = if t % 2 == 0 { 6000 } else { 0 };
                    a.iterate(&s, lines);
                    on_ground(None);
                    a
                });
                let lists = [0, 1, 2].map(|k| all[k].root());
                let how = How2::default();
                let Some(table) = Table::of(&e, &s, &lists[0], me, &how, &|i, j| all[0].pair(i, j)) else { continue };
                let turns: Vec<[RawTurn; 2]> = table.pairs().iter().map(|p| [lists[0][0][p.0].0, lists[0][1][p.1].0]).collect();
                // (which lead shots there are hangs on where the lines went)
                let at = |k: usize, p: &[RawTurn; 2]| Some((lists[k][0].iter().position(|a| a.0 == p[0])?, lists[k][1].iter().position(|a| a.0 == p[1])?));
                let turns: Vec<_> = turns.into_iter().filter(|p| (0..3).all(|k| at(k, p).is_some())).collect();
                if turns.is_empty() { continue; }
                for (o, floor) in off.iter_mut().zip([50, 400]) {
                    let said = [0, 1, 2].map(|k| {
                        let pairs: Vec<(usize, usize)> = turns.iter().map(|p| at(k, p).unwrap()).collect();
                        let (was, had): (Vec<u32>, u32) = (pairs.iter().map(|p| all[k].pair(p.0, p.1).1).collect(), all[k].visits());
                        let did = all[k].fill_pairs(&s, &pairs, floor, 100_000, None);
                        assert_eq!(did, was.iter().map(|n| floor.saturating_sub(*n)).sum::<u32>(), "{map} game {g} tick {t}");
                        assert_eq!(all[k].visits(), had + did);
                        pairs.iter().zip(&was).map(|(p, was)| {
                            let c = all[k].pair(p.0, p.1);
                            assert_eq!(c.1, floor.max(*was), "{map} game {g} tick {t} search {k}");
                            c.0
                        }).collect::<Vec<f32>>()
                    });
                    let apart = |k: usize| said[0].iter().zip(&said[k]).map(|(a, b)| (a - b).abs() as f64).sum::<f64>();
                    let gain = [0, 1, 2].map(|k| {
                        let find = |i: usize, j: usize| -> Option<(f32, u32)> { Some(all[k].pair(lists[k][0].iter().position(|a| a.0 == lists[0][0][i].0)?, lists[k][1].iter().position(|a| a.0 == lists[0][1][j].0)?)) };
                        table.solve(&How2 { floor: 1, ..how }, &|i, j| find(i, j).unwrap_or((0.0, 0))).map(|m| m.gain as f64)
                    });
                    *o = (o.0 + 1, o.1 + turns.len() as u32, o.2 + apart(1), o.3 + apart(2), o.4, o.5);
                    if let [Some(a), Some(b), Some(c)] = gain { (o.4, o.5) = (o.4 + (a - b).abs(), o.5 + (a - c).abs()); }
                }
                let w = [0, 1, 2].map(|k| all[k].root_settled(&s).1);
                worth.iter_mut().zip([w[0] - w[1], w[0] - w[2], w[0] - all[0].value()]).for_each(|(a, b)| *a += b.abs() as f64);
                let last = s;
                let pair = [0, 1].map(|x| lists[0][x].iter().max_by_key(|a| a.1).unwrap().0);
                e.step(&mut s, &pair);
                if at(1, &pair).is_some() && s.result.is_none() && all[1].advance_to(&last, &s) {
                    went_on += 1;
                    let n = all[1].visits();
                    on_ground(Some(mind.ground(g as usize)));
                    all[1].iterate(&s, 100);
                    on_ground(None);
                    assert_eq!(all[1].visits(), n + 100);
                }
                continue;
            }
            let pair = [0, 1].map(|x| { turns_full(&e, &s, x, &[None; 3], 0, &mut buf); buf[rng.below(buf.len())] });
            e.step(&mut s, &pair);
        }
    }
    f.close();
    let n = off[0].0 as f64;
    println!("{map}: the root solved as a table is {:.4} off its worth in pvsearch, by the yardstick {:.4}; from the mean of the lines {:.4}", worth[0] / n, worth[1] / n, worth[2] / n);
    assert!(worth[0] < 2.0 * worth[1] + 0.005 * n);
    for (o, floor) in off.iter().zip([50, 400]) {
        println!("{map}: {} tables, {} pairs up to {floor} lines: a pair is {:.4} off its result in pvsearch, by the yardstick {:.4}; the gain of the mix {:.4} and {:.4}; {went_on} went on",
            o.0, o.1, o.2 / o.1.max(1) as f64, o.3 / o.1.max(1) as f64, o.4 / o.0.max(1) as f64, o.5 / o.0.max(1) as f64);
        assert!(o.0 > 3 && went_on > 3, "{map}: too few to say");
        assert!(o.2 < 2.0 * o.3 + 0.01 * o.1 as f64);
    }
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}
#[test]
fn pairs_get_their_lines_on_columns() { pairs_as_one_by_one("columns-21"); }
#[test]
fn pairs_get_their_lines_on_pillars() { pairs_as_one_by_one("pillars-21"); }
#[test]
fn pairs_get_their_lines_on_arena() { pairs_as_one_by_one("arena-21"); }

/// Trees of several networks at once, in the same waves: each search and each reading must be, to the last bit, what it is with nothing else
/// under way.
#[test]
fn networks_side_by_side() {
    let map = "pillars-21";
    let (e, cfg, lines) = (Engine::shipped(map), config(map), number("LINES", 900) as u32);
    let mut rng = Rng::new(11);
    let nets: Vec<Arc<PvNet>> = (0..6).map(|k| {
        let mut n = net_of(map);
        n.w.iter_mut().for_each(|w| *w *= 1.0 + k as f32 * (rng.unit() as f32 - 0.5) / 8.0);
        Arc::new(n.widened())
    }).collect();
    let mut at: Vec<State> = Vec::new();
    for g in 0..8 {
        let (mut s, mut buf) = (e.new_match(g), Vec::new());
        for _ in 0..4 * g {
            if s.result.is_some() { break; }
            let pair = [0, 1].map(|x| { turns_full(&e, &s, x, &[None; 3], 0, &mut buf); buf[rng.below(buf.len())] });
            let was = s;
            e.step(&mut s, &pair);
            if s.result.is_some() { s = was; }
        }
        at.push(s);
    }
    let how = How { store: 1 << 28, trees: 64, streams: 2, lines: 1024, most: 8, waves: 2, out: 2, ring: 1 << 16, ..How::default() };
    let f = if std::env::var("FOREST_NETS").is_ok() { open(how, &e, cfg.c, cfg.fpu, cfg.even).unwrap() } else { alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even) };
    // (with six networks new places are taken, and used again)
    let mut last: Option<Vec<_>> = None;
    for together in [true, false, true] {
        let minds: Vec<_> = nets.iter().map(|n| f.mind(n).unwrap()).collect();
        let one = |i: usize| {
            let (s, net) = (&at[i / nets.len()], i % nets.len());
            let ground = minds[net].ground(i);
            let read = ground.read(&[(*s, 0), (*s, 1)]).unwrap();
            on_ground(Some(ground));
            let mut a = Search::new(&e, &nets[net], cfg);
            a.iterate(s, lines);
            on_ground(None);
            (a.root(), a.value().to_bits(), a.visits(), read.concat().iter().map(|v| v.to_bits()).collect::<Vec<u32>>())
        };
        let all = nets.len() * at.len();
        let start = std::sync::Barrier::new(all);
        let now: Vec<_> = if together {
            std::thread::scope(|t| {
                let on: Vec<_> = (0..all).map(|i| { let (one, start) = (&one, &start); t.spawn(move || { start.wait(); one(i) }) }).collect();
                on.into_iter().map(|h| h.join().unwrap()).collect()
            })
        } else { (0..all).map(one).collect() };
        for (i, a) in now.iter().enumerate() {
            assert!(a.2 >= lines);
            if i % nets.len() > 0 { assert!(a.0 != now[i - 1].0 && a.3 != now[i - 1].3, "position {}: networks {} and {} say the same", i / nets.len(), i % nets.len() - 1, i % nets.len()); }
            if let Some(l) = &last { assert!(*a == l[i], "position {}, network {}: another tree beside others than alone", i / nets.len(), i % nets.len()); }
        }
        last = Some(now);
    }
    f.close();
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}

/// The same position with the two fighters in each other's place.
fn swapped(s: &State) -> State {
    let mut o = *s;
    o.fighters.swap(0, 1);
    let n = s.n_projectiles as usize;
    o.projectiles[..n].iter_mut().for_each(|p| p.owner = 1 - p.owner);
    let n = s.n_areas as usize;
    o.areas[..n].iter_mut().for_each(|a| a.owner = 1 - a.owner);
    if o.since.who < 2 { o.since.who = 1 - o.since.who; }
    o
}
/// Neither fighter is better off for being the first of the two, with lines under way (eight in a tree) or one at a time: with the fighters in each other's place all
/// values are the exact opposite, and every turn gets the same lines. (Not where shots ahead of a moving target are looked for: each fighter draws the other's ways by
/// chance, and not the same ones. Then it must hold on average.)
fn no_side_is_favored(map: &str) {
    let (e, net) = (Engine::shipped(map), Arc::new(net_of(map)));
    let (lines, chip) = (number("LINES", 1500) as u32, std::env::var("FOREST_NETS").is_ok());
    for (most, lead_at) in [(1, 0), (8, 0), (8, 256)] {
        let cfg = PvConfig { lead_at, ..config(map) };
        let how = How { store: 1 << 28, trees: 64, streams: 2, lines: 256, most, waves: 2, out: 2, ring: 1 << 16, ..How::default() };
        let f = if chip { open(how, &e, cfg.c, cfg.fpu, cfg.even).unwrap() } else { alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even) };
        let mind = f.mind(&net).unwrap();
        let (mut rng, mut buf, mut all, mut same, mut off) = (Rng::new(5), Vec::new(), 0, 0, 0f64);
        for g in 0..8 {
            let mut s: State = e.new_match(g);
            if g % 3 > 0 { s.since = Since::new(g as usize % 2); }
            for t in 0..40 {
                if s.result.is_some() { break; }
                if t % 8 == 3 {
                    let look = |s: &State| {
                        on_ground(Some(mind.ground(g as usize)));
                        let mut a = Search::new(&e, &net, cfg);
                        a.ahead = lines;
                        a.iterate(s, lines);
                        on_ground(None);
                        (a.root(), a.value())
                    };
                    let (a, b) = (look(&s), look(&swapped(&s)));
                    all += 1;
                    same += (a.1 == -b.1 && (0..2).all(|x| a.0[x] == b.0[1 - x])) as u32;
                    off += (a.1 + b.1) as f64 / 2.0;
                }
                let pair = [0, 1].map(|x| { turns_full(&e, &s, x, &[None; 3], 0, &mut buf); buf[rng.below(buf.len())] });
                e.step(&mut s, &pair);
            }
        }
        f.close();
        let off = off / all as f64;
        println!("{map}, {most} lines of a tree at a time, lead shots at {lead_at}: {same} of {all} searches the exact opposite with the fighters swapped, fighter 0 better off by {off:+.6}");
        // (two shots of the same tick stand in the order of the fighters, which now and then decides which one of too many is left out)
        assert!(chip || lead_at != 0 || same + 2 >= all, "{same} of {all}");
        assert!(off.abs() < 5e-4, "{off}");
    }
}
#[test]
fn no_side_is_favored_on_columns() { no_side_is_favored("columns-21"); }
#[test]
fn no_side_is_favored_on_pillars() { no_side_is_favored("pillars-21"); }
#[test]
fn no_side_is_favored_on_arena() { no_side_is_favored("arena-21"); }
