//! Searches whose trees are in a forest against the same searches in `pvsearch`: over drawn games, with one line at a time in a tree the
//! same turns must get the same lines, also after lead shots and after the tree has moved on with the game. (Not to the line: the chip keeps
//! the network's numbers in half precision, and turns as good as each other then share the lines otherwise. The yardstick is `pvsearch`
//! itself with every weight of the network off by up to a part in two thousand, which is what half precision does to a number.)

use std::sync::Arc;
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
    PvConfig { even_root: 0.25, lead_at: 256, lanes: [true; 2], odds: [if wide { 2 } else { 0 }; 2], corner: [if wide { 3 } else { 0 }; 2], reach: true, whole: true, dodge: wide, dodge_into: wide, sum_aims: std::env::var("SUMS").is_ok(), ..PvConfig::default() }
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
