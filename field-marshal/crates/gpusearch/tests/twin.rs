//! Two whole trees that tell each other what they know near the root (`twin`, `tops`): every line counts in both and none twice, whoever comes first, also in trees
//! that go on from tick to tick, and one goes on where the other falls silent.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{self, Flow, FlowHow, Lead};
use victris_gpusearch::tops::TopsHow;
use victris_gpusearch::twin::Twin;
use victris_gpusearch::wave::{self, WaveHow, Waves};
use victris_gpusearch::Tables;

type Both<'a> = Twin<flow::Slow<'a>, wave::Slow<'a>>;

fn twin<'a>(e: &Engine, net: &'a PvNet, silent: Option<&'a AtomicBool>, how: TopsHow) -> Both<'a> {
    let (one, many) = (FlowHow { most: 256, ..FlowHow::with_room(60_000) }, WaveHow { width: 512, ..WaveHow::with_room(60_000) });
    let tables = || vec![(net, Tables::new(e, true).unwrap())];
    let mut chip = flow::Slow::new(tables(), &one, 128, 2);
    chip.silent = silent;
    Twin::new(Flow::new(chip, &one), Waves::new(wave::Slow::new(tables(), &many), &many), 2, Some(how))
}
fn game(map: &str) -> (Engine, PvNet, PvConfig, Vec<(State, [RawTurn; 2])>) {
    let (e, net) = (Engine::shipped(map), PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../models/pv/{map}.json"))).unwrap().widened());
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let game = victris_gpusearch::game::game(&e, &net, cfg, 24);
    (e, net, cfg, game)
}

/// Both trees have the same at the root: so many lines in all, and the same lines and results for every turn that had one, which are all of its lines.
fn same(t: &mut Both, lines: u32, at: &str) {
    assert_eq!((t.waves.visits(), t.flow.visits(), t.visits()), (lines, lines, lines), "{at}");
    let (a, b) = (t.waves.root(), t.flow.root());
    for x in 0..2 {
        for l in [&a[x], &b[x]] { assert_eq!(l.iter().map(|t| t.1).sum::<u32>(), lines, "{at}: fighter {x}'s turns have other lines than the root"); }
        for t in a[x].iter().filter(|t| t.1 > 0) {
            let u = b[x].iter().find(|u| u.0 == t.0).unwrap_or_else(|| panic!("{at}: the core does not have {:?}", t.0));
            assert!(t.1 == u.1 && (t.2 - u.2).abs() < 1e-5, "{at}: {t:?} and {u:?}");
        }
    }
}

#[test]
fn every_line_counts_in_both_trees_and_none_twice() {
    for map in ["columns-21", "pillars-21"] {
        let (e, net, cfg, game) = game(map);
        let mut t = twin(&e, &net, None, TopsHow { least: 32, ..TopsHow::default() });
        let (mut went_on, mut places) = (0, 0);
        t.plant_by(0, &game[0].0, &cfg, None).unwrap();
        for k in 0..game.len() {
            let s = &game[k].0;
            if k > 0 {
                if t.advance_to(&e, &game[k - 1].0, s, &cfg) { went_on += 1; } else { t.plant_by(0, s, &cfg, None).unwrap(); }
                t.aim(s, &cfg);
            }
            let had = t.visits();
            // (where only one came to this turn of the game the other one is planted when the search begins)
            if t.agree() { same(&mut t, had, &format!("{map} tick {k} before its search")); }
            let lead = Lead { e: &e, cfg: &cfg, root: s, net: None };
            // (one far ahead of the other too)
            let did = t.run_each([[3000, 1500], [600, 4000]][k % 2], None, 2, &lead).unwrap();
            assert_eq!(did, t.did[0] + t.did[1]);
            same(&mut t, had + did, &format!("{map} tick {k}"));
            places = places.max(t.waves.tops.as_ref().unwrap().places.min(t.flow.tops.as_ref().unwrap().places));
            // in the wait only lines after the turn that was played, and they count too
            let most = t.root()[0].iter().max_by_key(|t| t.1).unwrap().0;
            let more = t.ponder(0, &most, 700, None, 2).unwrap().unwrap();
            same(&mut t, had + did + more, &format!("{map} tick {k} after the wait"));
        }
        println!("{map}: {went_on} of 23 trees went on, up to {places} positions on the board that both have");
        assert!(went_on > 12 && places > 20, "{map}: {went_on} {places}");
    }
}

#[test]
fn nobody_waits_by_the_clock() {
    let (e, net, cfg, game) = game("columns-21");
    let mut t = twin(&e, &net, None, TopsHow { least: 32, apart: 0.001, ..TopsHow::default() });
    t.plant_by(0, &game[0].0, &cfg, None).unwrap();
    let (mut both, mut times) = (0, [0; 2]);
    for k in 0..12 {
        let s = &game[k].0;
        if k > 0 {
            if !t.advance_to(&e, &game[k - 1].0, s, &cfg) { t.plant_by(0, s, &cfg, None).unwrap(); }
            t.aim(s, &cfg);
        }
        let had = t.visits();
        let did = t.run(u32::MAX, Some(Instant::now() + Duration::from_millis(80)), 2, &Lead { e: &e, cfg: &cfg, root: s, net: None }).unwrap();
        // (on a busy machine answers may still be missing when the time is up: those lines are in the tree, but nobody says that they are done)
        let open = t.flow.told().2 as u32;
        same(&mut t, had + did + open, &format!("tick {k}"));
        both += (t.did[0] > 0 && t.did[1] > 0) as u32;
        times = [t.waves.tops.as_ref().unwrap().times, t.flow.tops.as_ref().unwrap().times];
    }
    println!("both did lines in {both} of 12 searches, and came by the board {times:?} times");
    assert!(both >= 10 && times.iter().all(|n| *n > 60), "{both} {times:?}");
}

#[test]
fn one_goes_on_where_the_other_falls_silent() {
    let (e, net, cfg, game) = game("pillars-21");
    let silent = AtomicBool::new(false);
    let mut t = twin(&e, &net, Some(&silent), TopsHow { least: 32, ..TopsHow::default() });
    let s = &game[5].0;
    let lead = Lead { e: &e, cfg: &cfg, root: s, net: None };
    t.plant_by(0, s, &cfg, None).unwrap();
    let first = t.run_each([2000, 1000], None, 2, &lead).unwrap();
    same(&mut t, first, "before");
    silent.store(true, Relaxed);
    let more = t.run_each([2000, 1000], None, 2, &lead).unwrap();
    assert!(!t.lost() && t.did[1] == 0 && more == t.did[0] && more >= 2000, "{:?}", t.did);
    // (what the core had told stays, and its answers that never came do not count)
    let had = t.visits();
    assert!(had >= first + more, "{had} of {first} and {more}");
    assert!(t.root()[0].iter().map(|t| t.1).sum::<u32>() == had);
    silent.store(false, Relaxed);
    // it comes back with a tree of its own, and has all lines from the board
    let more = t.run_each([2000, 1000], None, 2, &lead).unwrap();
    assert!(t.did.iter().all(|n| *n >= 1000), "{:?}", t.did);
    same(&mut t, had + more, "after it came back");
}
