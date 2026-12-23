//! Several trees side by side (`many`) with this processor in the GPU's place: each does what it would do alone, and the root says what they say together.

use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{Flow, FlowHow, Lead, Slow};
use victris_gpusearch::many::{pulls, Guess, Many};
use victris_gpusearch::tops::TopsHow;
use victris_gpusearch::Tables;

fn net(map: &str) -> PvNet {
    PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened()
}
fn how() -> FlowHow { FlowHow { most: 256, ..FlowHow::with_room(60_000) } }
fn trees<'a>(e: &Engine, net: &'a PvNet, n: usize, apart: f32, early: bool) -> Vec<Flow<Slow<'a>>> {
    pulls(n, apart).into_iter().enumerate().map(|(k, pull)| {
        let mut slow = Slow::new(vec![(net, Tables::new(e, true).unwrap())], &how(), 64, 2);
        // (the last as the Neural Engine does it)
        slow.early = early && k + 1 == n;
        let mut f = Flow::new(slow, &how());
        f.pulling(PvConfig::default().c * pull);
        f
    }).collect()
}
type Root = [Vec<(RawTurn, u32, f32)>; 2];
fn lines_of(r: &Root, x: usize, t: &RawTurn) -> (u32, f64) { r[x].iter().find(|a| a.0 == *t).map_or((0, 0.0), |a| (a.1, a.1 as f64 * a.2 as f64)) }

/// Some ticks of a game with the trees kept from one to the next, the wait for the next tick and lines for pairs of turns, beside single trees that do the same.
#[test]
fn together_they_say_what_each_says_alone() {
    let cfg = PvConfig { lead_at: 256, corner: [2; 2], ..PvConfig::default() };
    for (map, n, apart, early) in [("columns-21", 1, 0.0, false), ("pillars-21", 3, 0.1, false), ("arena-21", 4, 0.1, true)] {
        let (e, net) = (Engine::shipped(map), net(map));
        let mut many = Many::new(trees(&e, &net, n, apart, early));
        let mut alone = trees(&e, &net, n, apart, early);
        let mut s: State = e.new_match(5);
        let mut old: Option<State> = None;
        let mut kept = 0;
        while s.tick < 24 {
            let lead = Lead { e: &e, cfg: &cfg, root: &s, net: Some(&net) };
            let on = old.is_some_and(|o| many.advance_to(&e, &o, &s, &cfg));
            let each: Vec<bool> = alone.iter_mut().map(|f| old.is_some_and(|o| f.advance_to(&e, &o, &s, &cfg))).collect();
            assert_eq!(on, each.contains(&true));
            kept += on as u32;
            if on { many.aim(&s, &cfg) } else { many.plant_by(0, &s, &cfg, None).unwrap() }
            for (f, on) in alone.iter_mut().zip(&each) { if *on { f.aim(&s, &cfg) } else { f.plant(0, &s, &cfg).unwrap() } }
            // (one line more for the first ones where it doesn't come out even)
            let all = 402;
            assert_eq!(many.run(all, None, 2, &lead).unwrap(), all);
            for (k, f) in alone.iter_mut().enumerate() { f.run(all / n as u32 + (k < all as usize % n) as u32, None, 2, Some(&lead)).unwrap(); }
            let agree = |many: &mut Many<Slow>, alone: &mut [Flow<Slow>]| {
                let (r, of) = (many.root(), alone.iter_mut().map(|f| f.root()).collect::<Vec<_>>());
                assert_eq!(many.visits(), alone.iter_mut().map(|f| f.visits()).sum::<u32>());
                for x in 0..2 {
                    for t in &r[x] {
                        let sum = of.iter().map(|o| lines_of(o, x, &t.0)).fold((0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
                        assert_eq!(t.1, sum.0, "{map} tick {}", s.tick);
                        assert!((t.1 as f64 * t.2 as f64 - sum.1).abs() < 1e-3 * (1.0 + sum.0 as f64), "{map} tick {}: {t:?} {sum:?}", s.tick);
                    }
                    assert_eq!(r[x].iter().map(|t| t.1).sum::<u32>(), of.iter().flat_map(|o| &o[x]).map(|t| t.1).sum::<u32>());
                }
                r
            };
            let r = agree(&mut many, &mut alone);
            // lines for the pairs of the two most searched turns of each
            let best = |x: usize| { let mut v: Vec<usize> = (0..r[x].len()).collect(); v.sort_by_key(|i| std::cmp::Reverse(r[x][*i].1)); v.truncate(2); v };
            let pairs: Vec<(usize, usize)> = best(0).iter().flat_map(|i| best(1).into_iter().map(|j| (*i, j))).collect();
            many.fill_pairs(&pairs, 40, u32::MAX, None, 2).unwrap();
            for p in &pairs {
                let (mean, got) = many.pair(p.0, p.1);
                assert!(got >= 40 && mean.abs() <= 1.01, "{map} tick {}: {got} lines of 40, {mean}", s.tick);
            }
            for f in alone.iter_mut() {
                let own = f.root();
                let at = |x: usize, i: usize| own[x].iter().position(|a| a.0 == r[x][i].0);
                let own: Vec<_> = pairs.iter().filter_map(|p| Some((at(0, p.0)?, at(1, p.1)?))).collect();
                f.fill_pairs(&own, 40u32.div_ceil(n as u32), u32::MAX, None, 2).unwrap();
            }
            agree(&mut many, &mut alone);
            let turns = [0, 1].map(|x| r[x].iter().max_by_key(|t| t.1).unwrap().0);
            assert_eq!(many.ponder(0, &turns[0], 100, None, 2).unwrap(), Some(100));
            for (k, f) in alone.iter_mut().enumerate() { f.ponder(0, &turns[0], 100 / n as u32 + (k < 100 % n) as u32, None, 2).unwrap(); }
            agree(&mut many, &mut alone);
            assert!(many.sound() && !many.lost());
            old = Some(s);
            e.step(&mut s, &turns);
        }
        assert!(kept > 15, "{map}: {kept}");
    }
}

/// Guesses at the root: every one is searched, with about its part of the lines, and by the clock they end on time.
#[test]
fn guesses_are_dealt_out() {
    let (e, net) = (Engine::shipped("columns-21"), net("columns-21"));
    let mut many = Many::new(trees(&e, &net, 3, 0.1, false));
    let of: Vec<Guess> = [0.4, 0.3, 0.2, 0.1].into_iter().enumerate().map(|(k, weight)| Guess { root: e.new_match(k as i64), cfg: PvConfig::default(), weight }).collect();
    let said = many.guesses(0, &e, Some(&net), &of, 2000, None, 2);
    for (s, g) in said.iter().zip(&of) {
        let s = s.as_ref().unwrap();
        assert_eq!(s.lines, (2000.0 * g.weight) as u32);
        assert_eq!(s.root[0].iter().map(|t| t.1).sum::<u32>(), s.lines);
    }
    // one guess for all three trees
    let said = many.guesses(0, &e, Some(&net), &of[..1], 3000, None, 2);
    assert_eq!(said[0].as_ref().unwrap().root[1].iter().map(|t| t.1).sum::<u32>(), said[0].as_ref().unwrap().lines);
    let until = Instant::now() + Duration::from_millis(300);
    let said = many.guesses(0, &e, Some(&net), &of, u32::MAX, Some(until), 2);
    assert!(said.iter().all(|s| s.as_ref().is_some_and(|s| s.lines > 0)));
    let late = Instant::now().saturating_duration_since(until);
    assert!(late < Duration::from_millis(150), "{late:?} late");
    // and the next search starts anew
    let s = e.new_match(9);
    let cfg = PvConfig::default();
    assert!(!many.advance_to(&e, &of[0].root, &s, &cfg));
    many.plant_by(0, &s, &cfg, None).unwrap();
    many.run(300, None, 2, &Lead { e: &e, cfg: &cfg, root: &s, net: Some(&net) }).unwrap();
    assert_eq!(many.visits(), 300);
}

/// Trees that tell each other near the root: every line counts in all of them and none twice, in trees that go on from tick to tick, and the lines for pairs of turns too.
#[test]
fn told_of_each_other_they_all_say_the_same() {
    let cfg = PvConfig { lead_at: 256, corner: [2; 2], ..PvConfig::default() };
    for (map, n) in [("columns-21", 3), ("pillars-21", 4)] {
        let (e, net) = (Engine::shipped(map), net(map));
        let mut many = Many::new(trees(&e, &net, n, 0.1, false));
        many.telling(Some(TopsHow { least: 32, ..TopsHow::default() }));
        let mut s: State = e.new_match(5);
        let mut old: Option<State> = None;
        let (mut kept, mut places) = (0, 0);
        let same = |many: &mut Many<Slow>, lines: u32, at: String| {
            let r = many.root();
            assert_eq!(many.visits(), lines, "{at}");
            for (k, f) in many.trees.iter_mut().enumerate() {
                let own = f.root();
                for x in 0..2 {
                    assert_eq!(own[x].iter().map(|t| t.1).sum::<u32>(), lines, "{at}: tree {k}");
                    for t in &r[x] {
                        let o = lines_of(&own, x, &t.0);
                        assert!(o.0 == t.1 && (o.1 - t.1 as f64 * t.2 as f64).abs() < 1e-3 * (1.0 + t.1 as f64), "{at}: tree {k}, {t:?} and {o:?}");
                    }
                }
            }
            r
        };
        while s.tick < 24 {
            let on = old.is_some_and(|o| many.advance_to(&e, &o, &s, &cfg));
            if on { many.aim(&s, &cfg) } else { many.plant_by(0, &s, &cfg, None).unwrap() }
            kept += on as u32;
            let whole = many.trees.iter_mut().all(|f| f.visits() > 0);
            let had = many.visits();
            let did = many.run(1500, None, 2, &Lead { e: &e, cfg: &cfg, root: &s, net: Some(&net) }).unwrap();
            assert_eq!(did, 1500);
            let all = if whole || !on { had + did } else { many.visits() };
            let r = same(&mut many, all, format!("{map} tick {}", s.tick));
            places = places.max(many.trees[0].tops.as_ref().unwrap().places);
            // the pairs of the two most searched turns of each have their part of the lines, and no more than those turns
            let best = |x: usize| { let mut v: Vec<usize> = (0..r[x].len()).collect(); v.sort_by_key(|i| std::cmp::Reverse(r[x][*i].1)); v.truncate(2); v };
            let pairs: Vec<(usize, usize)> = best(0).iter().flat_map(|i| best(1).into_iter().map(|j| (*i, j))).collect();
            let was: Vec<_> = pairs.iter().map(|p| many.pair(p.0, p.1)).collect();
            for (p, w) in pairs.iter().zip(&was) { assert!(w.1 <= r[0][p.0].1.min(r[1][p.1].1) + n as u32, "{map} tick {}: {w:?} for {:?} and {:?}", s.tick, r[0][p.0], r[1][p.1]); }
            let more = many.fill_pairs(&pairs, 300, u32::MAX, None, 2).unwrap();
            let now: Vec<_> = pairs.iter().map(|p| many.pair(p.0, p.1)).collect();
            assert!(now.iter().all(|w| w.1 >= 300 && w.0.abs() <= 1.01), "{map} tick {}: {was:?} {now:?}", s.tick);
            let gave: u32 = now.iter().zip(&was).map(|(a, b)| a.1 - b.1).sum();
            assert!(gave.abs_diff(more) <= (n * pairs.len()) as u32, "{map} tick {}: {more} lines, {gave} came to the pairs", s.tick);
            let turns = [0, 1].map(|x| r[x].iter().max_by_key(|t| t.1).unwrap().0);
            assert_eq!(many.ponder(0, &turns[0], 100, None, 2).unwrap(), Some(100));
            assert!(many.sound() && !many.lost());
            old = Some(s);
            e.step(&mut s, &turns);
        }
        assert!(kept > 15 && places > 10, "{map}: {kept} {places}");
    }
}
