//! The exact solver while the opponent is out of sight (`guide::start_round`): what it refuses is what costs too much over the tiles
//! the opponent may be on, by their likelihoods, counted here turn by turn; and a whole game with it.

use marshal::guide::{start_round, How};
use marshal::storeplay::solver::{lasting, Live};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{shares, Keep, PvConfig};
use victris_engine::{Engine, RawTurn, State};

#[test]
fn a_turn_is_refused_for_what_it_costs_over_all_likely_tiles() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let (mut refused, mut stood, mut only_one) = (0, 0, 0);
    for (map, us, tiles, me) in [("columns-21", [7, 9], [([10, 9], 0.85), ([7, 12], 0.15)], 0), ("arena-21", [8, 8], [([10, 9], 0.5), ([6, 7], 0.5)], 1), ("pillars-21", [9, 6], [([11, 8], 0.4), ([12, 6], 0.6)], 0)] {
        let e = lasting(&Engine::shipped(map));
        let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened();
        let at: Vec<(State, f32)> = tiles
            .iter()
            .map(|(t, odds)| {
                let mut s = e.new_match(7);
                s.fighters[me].pos = us;
                s.fighters[1 - me].pos = *t;
                (s, *odds)
            })
            .collect();
        let (from, d, margin) = (Instant::now(), 3, 2.0);
        let how = How { saver: None, threads: 1, ticks: d, further: 0, margin, fine: 0.0, alone: 0, alone_on: false, least: 32, line: 0, ahead: false, busy: false, twice: false, own: false, ends: 0.0, among: None, shelf: None, started: from, end: from + Duration::from_secs(20) };
        let round = start_round(e, &at, me, how);
        let lists: Vec<[Vec<RawTurn>; 2]> = at.iter().map(|(s, _)| shares(e, &net, &PvConfig::default(), s).map(|l| l.iter().map(|a| a.0).collect())).collect();
        // (the second search begins when the first has been told something)
        let mut words: Vec<Option<victris_engine::pvsearch::Told>> = (0..2).map(|_| None).collect();
        for (i, b) in round.iter().enumerate() {
            b.guide.show(lists[i].clone());
            let mut quiet = Instant::now();
            while quiet.elapsed() < Duration::from_millis(700) || words[i].is_none() {
                assert!(from.elapsed() < Duration::from_secs(19), "{map}: the solver says nothing");
                for (w, b) in words.iter_mut().zip(&round) {
                    if let Some(t) = b.guide.heard().pop() {
                        (*w, quiet) = (Some(t), Instant::now());
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        // the same by hand: what each turn gives up against the other's best mix on each tile
        let mut all: Vec<RawTurn> = Vec::new();
        let mut solved = Vec::new();
        for (i, (s, odds)) in at.iter().enumerate() {
            let mut live = Live::new(e, s, me, 60.0, None, false);
            let v = live.worth(d).unwrap();
            let [ours, theirs] = live.best(d).unwrap();
            lists[i][me].iter().chain(ours.iter().map(|m| &m.0)).for_each(|t| if !all.contains(t) { all.push(*t) });
            solved.push((*s, *odds as f64, v, theirs));
        }
        let lead = |s: &State| (s.fighters[me].hp - s.fighters[1 - me].hp) as f64;
        let cost = |t: &RawTurn, (s, _, v, theirs): &(State, f64, f64, Vec<(RawTurn, f32)>)| -> f64 {
            let sum: f64 = theirs.iter().map(|m| m.1 as f64).sum();
            let got: f64 = theirs
                .iter()
                .map(|(u, odds)| {
                    let (mut next, mut pair) = (*s, [RawTurn::IDLE; 2]);
                    (pair[me], pair[1 - me]) = (*t, *u);
                    e.step(&mut next, &pair);
                    assert!(next.result.is_none());
                    *odds as f64 / sum * (lead(&next) - lead(s) + Live::new(e, &next, me, 60.0, None, false).worth(d - 1).unwrap())
                })
                .sum();
            v - got
        };
        let sums: Vec<(f64, Vec<f64>)> = all.iter().map(|t| { let by: Vec<f64> = solved.iter().map(|p| cost(t, p)).collect(); (by.iter().zip(&solved).map(|(c, p)| c * p.1).sum(), by) }).collect();
        let best = sums.iter().map(|s| s.0).fold(f64::MAX, f64::min);
        for (i, w) in words.iter().enumerate() {
            let Keep::Open(open, more) = &w.as_ref().unwrap().keep[me] else { panic!("nothing said of our turns") };
            assert_eq!(open.len(), lists[i][me].len());
            for (t, ok) in lists[i][me].iter().zip(open).chain(more.iter().map(|t| (t, &true))) {
                let (sum, by) = &sums[all.iter().position(|q| q == t).unwrap()];
                assert!(*ok || *sum >= best + margin - 0.01, "{map}: {t:?} refused at {sum:.2} hp ({by:?}), the best costs {best:.2}");
                assert!(!*ok || *sum < best + 12.0, "{map}: {t:?} stands at {sum:.2} hp ({by:?}), the best costs {best:.2}");
                (refused, stood) = (refused + !*ok as u32, stood + *ok as u32);
                only_one += (!*ok && by.iter().any(|c| *c <= margin)) as u32;
            }
        }
        println!("{map}: best {best:.2} hp, {} turns, {refused} refused and {stood} standing so far, words after {:.0?}", all.len(), from.elapsed());
    }
    assert!(refused > 20 && stood > 20 && only_one > 0, "{refused} refused, {stood} standing, {only_one} refused that cost next to nothing on one tile");
}

#[test]
fn a_refused_turn_that_answers_one_of_theirs_is_searched_but_not_played() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    // made up: pillars-21 at tick 40, both with all hp and every move ready, corner to corner. Standing still is refused, but it is the answer to
    // one of their turns
    let e = lasting(&Engine::shipped("pillars-21"));
    let (mut s, me) = (e.new_match(7), 0);
    s.tick = 40;
    (s.fighters[me].pos, s.fighters[1 - me].pos) = ([8, 3], [9, 4]);
    s.pads.iter_mut().take(e.map.pads.len()).for_each(|p| p.available = true);
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/pillars-21.json")).unwrap().widened();
    let lists: [Vec<RawTurn>; 2] = shares(e, &net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
    let idle = lists[me].iter().position(|t| *t == RawTurn::IDLE).unwrap();
    let from = Instant::now();
    let how = |end: u64| How { saver: None, threads: 1, ticks: 3, further: 0, margin: 2.0, fine: 0.0, alone: 0, alone_on: false, least: 32, line: 0, ahead: false, busy: false, twice: false, own: false, ends: 0.0, among: None, shelf: None, started: from, end: from + Duration::from_secs(end) };
    let one = marshal::guide::start(e, &s, me, None, Box::leak(Box::new(net)), PvConfig::default(), how(20));
    let round = start_round(e, &[(s, 1.0)], me, how(20)).remove(0);
    for (b, name) in [(one, "in sight"), (round, "hidden")] {
        b.guide.show(lists.clone());
        let word = loop {
            assert!(from.elapsed() < Duration::from_secs(19), "{name}: the solver says nothing");
            if let Some(w) = b.guide.heard().pop() {
                break w;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        std::thread::sleep(Duration::from_millis(20));
        let Keep::Open(open, _) = &word.keep[me] else { panic!("{name}: nothing said of our turns") };
        assert!(open[idle], "{name}: the search has to know of it");
        assert!(b.said().only.contains(&RawTurn::IDLE), "{name}: {:?}", b.said().only);
        assert!(lists[me].iter().zip(open).any(|(t, o)| *o && !b.said().only.contains(t)), "{name}: something is left to play");
    }
}

/// A made-up position: arena-21 at tick 40, all pads there, the second fighter with 60 hp three tiles from the lower health pad and the
/// first six tiles north of it, both a few ticks from their next shot. Over 3 ticks a step south costs 8 hp and more, over 4 and 5 nothing;
/// other turns cost 8 hp over 3 and over 4 ticks; and one costs nothing over 3 and 4 hp or more over 4.
fn by_the_pad(e: &Engine) -> State {
    let mut s = e.new_match(7);
    s.tick = 40;
    (s.fighters[0].pos, s.fighters[0].hp, s.fighters[0].cd_attack[0]) = ([11, 9], 90, 3);
    (s.fighters[1].pos, s.fighters[1].hp, s.fighters[1].cd_attack[0]) = ([11, 15], 60, 6);
    s.pads.iter_mut().take(e.map.pads.len()).for_each(|p| p.available = true);
    s
}

/// `by_the_pad`: what a step south costs over 3 ticks is gone a tick later.
#[test]
fn a_turn_whose_cost_is_gone_a_tick_later_is_not_refused() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let e = lasting(&Engine::shipped("arena-21"));
    let s = by_the_pad(e);
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/arena-21.json")).unwrap().widened();
    let me = 1;
    let list: [Vec<RawTurn>; 2] = shares(e, &net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
    let south = list[me].iter().position(|t| *t == RawTurn::step(4)).expect("a step south");
    // what it costs by the solver itself
    let mut live = Live::new(e, &s, me, 60.0, None, false);
    let by: Vec<f64> = (3..=5).map(|d| { let v = live.worth(d).unwrap(); live.at_least(d, v, &list[me][south..=south], &[1.0, 8.0], false).unwrap()[0] }).collect();
    assert_eq!(by, [8.0, 0.0, 0.0]);
    let net: &'static PvNet = Box::leak(Box::new(net));
    for (twice, round) in [(false, false), (true, false), (false, true), (true, true)] {
        let from = Instant::now();
        let how = How { saver: None, threads: 1, ticks: 5, further: 0, margin: 8.0, fine: 0.0, alone: 0, alone_on: false, least: u32::MAX, line: 0, ahead: false, busy: false, twice, own: false, ends: 0.0, among: None, shelf: None, started: from, end: from + Duration::from_secs(60) };
        let b = if round { start_round(e, &[(s, 1.0)], me, how).pop().unwrap() } else { marshal::guide::start(e, &s, me, None, net, PvConfig::default(), how) };
        b.guide.show(list.clone());
        // what was said over 3, 4 and 5 ticks (on a busy machine a word may be gone before it is read: the next one stands in its place)
        let mut says: Vec<(u32, bool, usize)> = Vec::new();
        while says.last().is_none_or(|l| l.0 < 5) {
            for t in b.guide.heard() {
                let Keep::Open(open, _) = &t.keep[me] else { panic!("nothing said of our turns") };
                says.push((t.ticks, open[south] && !b.said().only.contains(&list[me][south]), open.iter().filter(|o| **o).count()));
            }
            assert!(from.elapsed() < Duration::from_secs(59), "not solved in time: {says:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
        let stands: Vec<bool> = says.iter().map(|l| l.1).collect();
        if twice {
            assert!(stands.iter().all(|s| *s), "round {round}: {says:?}");
        } else {
            // (without it the word over 3 ticks stands, but for turns the solver plays itself a tick later)
            assert!(says[0].0 > 3 || !stands[0], "round {round}: {says:?}");
            assert!(round || stands.iter().all(|s| !s), "{says:?}");
        }
        // (after 3 ticks nothing is refused with it, and later still something is)
        assert!(!twice || (says[0].0 > 3 || says[0].2 == list[me].len()) && says.last().unwrap().2 < list[me].len(), "{says:?}");
    }
}

/// With the rule of two depths a turn that joins the search's list only once 4 ticks are solved is refused at once, for what it costs over
/// 3 and over 4, in sight and on a guess: it is not left standing until 5 are solved, nor because no more ticks are to be solved.
#[test]
fn a_turn_that_comes_up_late_is_refused_too() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let e = lasting(&Engine::shipped("arena-21"));
    let s = by_the_pad(e);
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/arena-21.json")).unwrap().widened();
    let me = 1;
    let list: [Vec<RawTurn>; 2] = shares(e, &net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
    let mut live = Live::new(e, &s, me, 60.0, None, false);
    let by: Vec<Vec<f64>> = (3..=4).map(|d| { let v = live.worth(d).unwrap(); live.at_least(d, v, &list[me], &[8.0], false).unwrap() }).collect();
    let bad = (0..list[me].len()).find(|i| by.iter().all(|l| l[*i] >= 8.0)).expect("a turn that costs 8 hp over 3 and over 4 ticks");
    let net: &'static PvNet = Box::leak(Box::new(net));
    for round in [false, true] {
        let from = Instant::now();
        let how = How { saver: None, threads: 1, ticks: 4, further: 0, margin: 8.0, fine: 0.0, alone: 0, alone_on: false, least: u32::MAX, line: 0, ahead: false, busy: false, twice: true, own: true, ends: 0.0, among: None, shelf: None, started: from, end: from + Duration::from_secs(60) };
        let b = if round { start_round(e, &[(s, 1.0)], me, how).pop().unwrap() } else { marshal::guide::start(e, &s, me, None, net, PvConfig::default(), how) };
        let mut l = list.clone();
        l[me].remove(bad);
        b.guide.show(l.clone());
        let word = |at_least: usize| loop {
            if let Some(Keep::Open(open, _)) = b.guide.heard().into_iter().filter(|t| t.ticks == 4).map(|t| t.keep[me].clone()).next_back().filter(|k| matches!(k, Keep::Open(o, _) if o.len() >= at_least)) {
                return open;
            }
            assert!(from.elapsed() < Duration::from_secs(50), "round {round}: nothing said");
            std::thread::sleep(Duration::from_millis(1));
        };
        word(l[me].len());
        l[me].push(list[me][bad]);
        b.guide.show(l.clone());
        let open = word(l[me].len());
        assert!(!open[l[me].len() - 1] || b.said().only.contains(&list[me][bad]), "round {round}: {:?} stands", list[me][bad]);
    }
}

/// A loss that only shows over 4 ticks: the rule of two depths lets the turn through where no fifth is reached, with `alone` 4 it is refused, by
/// one thread or by more, on one likely position or two; and one that costs a little less than twice the limit is refused with finer steps.
#[test]
fn four_ticks_count_by_themselves() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let e = lasting(&Engine::shipped("arena-21"));
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/arena-21.json")).unwrap().widened();
    let (s, me) = (by_the_pad(e), 1);
    let list: [Vec<RawTurn>; 2] = shares(e, &net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
    let mut live = Live::new(e, &s, me, 60.0, None, false);
    let by: Vec<Vec<f64>> = (3..=4).map(|d| { let v = live.worth(d).unwrap(); live.at_least(d, v, &list[me], &[0.5, 4.0], false).unwrap() }).collect();
    assert_eq!(by[1].iter().copied().fold(f64::MAX, f64::min), 0.0);
    let bad = (0..list[me].len()).find(|i| by[0][*i] == 0.0 && by[1][*i] >= 4.0).expect("a turn that costs nothing over 3 ticks and 4 hp or more over 4");
    for (alone, threads, places) in [(0, 1, 1), (4, 1, 1), (4, 2, 2), (4, 3, 2), (0, 2, 2)] {
        let from = Instant::now();
        let how = How { saver: None, threads, ticks: 4, further: 0, margin: 2.0, fine: 0.5, alone, alone_on: false, least: u32::MAX, line: 0, ahead: false, busy: false, twice: true, own: true, ends: 0.0, among: None, shelf: None, started: from, end: from + Duration::from_secs(60) };
        let at = vec![(s, 1.0); places];
        let all = start_round(e, &at, me, how);
        all.iter().for_each(|b| b.guide.show(list.clone()));
        // the last word: said when each position was asked about over 4 ticks
        let mut stands = None;
        while all.iter().any(|b| b.said().root.last().is_none_or(|r| r.ticks < 4)) {
            assert!(from.elapsed() < Duration::from_secs(50), "nothing said over 4 ticks");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(300));
        for t in all[0].guide.heard() {
            let Keep::Open(open, _) = &t.keep[me] else { panic!("nothing said of our turns") };
            stands = Some(open[bad] && !all[0].said().only.contains(&list[me][bad]));
        }
        // what it gives up is in the log as it was reckoned: 2 hp and more where that refused it
        let gives = all[0].said().gives.iter().find(|g| g.0 == list[me][bad]).expect("asked about").1;
        assert_eq!(gives >= 2.0 - 1e-6, alone == 4, "alone {alone}: gives up {gives}");
        assert_eq!(stands, Some(alone == 0), "alone {alone}, {threads} threads, {places} positions, tick {}: {:?}", s.tick, list[me][bad]);
    }
}

/// A shot that joined the search's list after the solver's last question can be played, a refused turn cannot.
#[test]
fn a_turn_nobody_asked_about_stands() {
    use victris_engine::pvsearch::{Act, Ruled, Told};
    let act = |d: u8| Act::of(RawTurn::step(d).pack().unwrap(), 0.25, 0, 0.0);
    for among in [false, true] {
        let mut acts = [vec![act(0), act(1), act(2)], vec![act(0)]];
        let mut ruled = Ruled::default();
        assert_eq!(ruled.settled(0, 3), None);
        let keep = if among { Keep::Among(vec![RawTurn::step(0), RawTurn::step(2)]) } else { Keep::Open(vec![true, false, true], Vec::new()) };
        assert!(ruled.hold(&mut acts, &Told { node: 0, ticks: 4, keep: [keep, Keep::All], further: Vec::new() }));
        acts[0].push(act(3));
        // (turns the store left are all there are to be)
        assert_eq!(ruled.settled(0, 4), Some(vec![true, false, true, !among]));
        assert_eq!((ruled.asked(0), ruled.settled(1, 1)), (3, None));
    }
}

/// Same position: what a turn leaves behind in pads and spent moves, and that the opponent's turns can be left alone.
#[test]
fn the_way_to_a_pad_counts_for_a_turn() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let e = lasting(&Engine::shipped("arena-21"));
    let s = by_the_pad(e);
    let me = 1;
    let mut live = Live::new(e, &s, me, 60.0, None, false);
    live.worth(3).unwrap();
    let mixes = live.best(3).unwrap();
    let steps: Vec<RawTurn> = (0..8).map(RawTurn::step).chain([RawTurn::IDLE]).collect();
    let left = live.ends(3, 0, &steps).unwrap();
    let pads: Vec<_> = e.map.pads.iter().zip(&s.pads).map(|(p, n)| (p.pos, p.kind, n.available, n.respawn_tick)).collect();
    println!("at {:?}, hp {:?}, pads {pads:?}: {left:.1?}, best mix {:?}", s.fighters.map(|f| f.pos), s.fighters.map(|f| f.hp), mixes[0]);
    // staying, or a step toward the near health pad, can have it within the ticks: its hp are in the answer. After a step away it is
    // still to come
    assert!(left[0] > left[8] && left[0] > left[4], "{left:?}");
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/arena-21.json")).unwrap().widened();
    let net: &'static PvNet = Box::leak(Box::new(net));
    let list: [Vec<RawTurn>; 2] = shares(e, net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
    // turns left standing for us after 3 ticks, without and with what the ticks do not count
    let left = |own: bool, ends: f64, round: bool| -> usize {
        let from = Instant::now();
        let how = How { saver: None, threads: 1, ticks: 3, further: 0, margin: 8.0, fine: 0.0, alone: 0, alone_on: false, least: u32::MAX, line: 0, ahead: false, busy: false, twice: false, own, ends, among: None, shelf: None, started: from, end: from + Duration::from_secs(60) };
        let b = if round { start_round(e, &[(s, 1.0)], me, how).pop().unwrap() } else { marshal::guide::start(e, &s, me, None, net, PvConfig::default(), how) };
        b.guide.show(list.clone());
        loop {
            if let Some(t) = b.guide.heard().last() {
                assert_eq!(matches!(t.keep[1 - me], Keep::All), own);
                let Keep::Open(open, _) = &t.keep[me] else { panic!("nothing said of our turns") };
                let only = b.said().only;
                return open.iter().zip(&list[me]).filter(|(o, t)| **o && !only.contains(t)).count();
            }
            assert!(from.elapsed() < Duration::from_secs(59), "not solved in time");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    for round in [false, true] {
        let (plain, own, ends) = (left(false, 0.0, round), left(true, 0.0, round), left(true, 1.0, round));
        println!("round {round}: of {} turns {plain} stand, {own} with ours alone refused, {ends} with the pads counted", list[me].len());
        assert!(plain == own && ends >= own && own < list[me].len());
    }
}

/// `store_guide_fog`: the solver keeps to the first ticks after the opponent was last seen; without it, to none.
#[test]
fn the_solver_is_quiet_long_after_the_opponent_was_seen() {
    let book = |more: &str| marshal::policy::Playbook::from_json("t", &serde_json::from_str(&format!(r#"{{ "store_guide": 1, "store_guide_hidden": true{more} }}"#)).unwrap());
    let says = |more: &str| [Some(1), Some(10), Some(11), None].map(|n| book(more).guided_unseen(n));
    assert_eq!(says(""), [true; 4]);
    assert_eq!(says(r#", "store_guide_fog": 10"#), [true, true, false, false]);
    assert_eq!(says(r#", "store_guide_fog": 10, "store_guide_hidden": false"#), [false; 4]);
}
