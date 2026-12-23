//! `tree_pv_flow`: the learned search with everything but its tree on the GPU, here with this processor
//! in the GPU's place. Whole games on every map with walls in the way, both seats from stores that hold
//! about two ticks' positions: the tree goes from tick to tick, grows while the bot waits, the search
//! decides over guesses while the opponent hides, and when the GPU falls silent the search without
//! the setting takes over until it is back.
//!
//! It does not use a real GPU, and all searches go by a number of lines. (Only when a store is moved
//! together still goes by the clock, so on a busy machine some runs play other games than the rest.)
//! One test, because the counters and the stand-in are the process's.

use marshal::arena::{play, think_report};
use marshal::gpuflow::{wait, COUNTS, SILENT, STAND_IN, STORES};
use marshal::policy::{pv_forget, pv_kept, Playbook, PV_GUESS_STATS, PV_MIX_STATS};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::Engine;
use victris_gpusearch::turns::Turns;

fn counts() -> [u64; 5] {
    [0, 1, 2, 3, 4].map(|i| COUNTS[i].load(Relaxed))
}

#[test]
fn whole_games_with_the_tree_on_the_processor_and_the_rest_on_the_gpu() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let nets = dir.to_str().unwrap();
    // The GPU's networks in a folder of their own that is still empty when the reader of a real GPU
    // (`marshal::gpu`) looks into it: on a Mac it would play the ticks without this search.
    let gpu = std::env::temp_dir().join(format!("pvflow-{}", std::process::id()));
    std::fs::create_dir_all(&gpu).unwrap();
    let dir = gpu.to_str().unwrap();
    assert_eq!(marshal::gpu::wait(dir), 0);
    for map in ["columns-21", "pillars-21", "arena-21"] {
        std::fs::copy(format!("{nets}/{map}.json"), gpu.join(format!("{map}.json"))).unwrap();
    }
    // (while it waits for the next tick the bot runs up to 512 lines in slices of 5 ms, more by their number;
    // `hard_ms` is for the rules that play when the opponent has been out of sight for long)
    let book = |flow: bool| Playbook::from_json("test", &json!({ "tree_ms": 5000, "hard_ms": 60_000, "tree_iters": 200, "tree_pv_dir": nets, "tree_pv_gpu_dir": dir, "tree_pv_fog_ticks": 10, "tree_pv_lead": 64, "tree_pv_ponder": 520, "tree_pv_nodes": 2000, "tree_pv_flight": 64, "tree_pv_flow": flow, "tree_pv_flow_nodes": 10_000, "tree_pv_flow_waiting": 64, "tree_pv_flow_out": 3, "tree_pv_flow_least": 0.0, "tree_pv_flow_together": 4, "tree_pv_flow_heavy": 4, "tree_pv_flow_armed": 12 }));
    let (with, without) = (book(true), book(false));
    STAND_IN.store(true, Relaxed);
    STORES.store(2, Relaxed);

    // off, as it is unless the playbook says otherwise
    assert!(!Playbook::default().tree_pv_flow && Playbook::default().tree_pv_flow_weigh == 0);
    let g = play(&Engine::shipped("columns-21"), 11, [&without, &without]);
    assert_eq!((g.mismatches, counts()), (0, [0; 5]), "the setting is off");
    pv_forget();
    assert_eq!(wait(dir, book(true).flow_ways()), 3, "a network for each map");
    std::fs::remove_dir_all(&gpu).unwrap();

    let hidden = PV_GUESS_STATS[0].load(Relaxed);
    for (map, seed) in [("columns-21", 11), ("pillars-21", 12), ("arena-21", 13)] {
        let before = counts();
        // (on one map with all ways to a position sharing it, and every attack there is at a fighter out of sight)
        let joined = Playbook { tree_pv_flow_weigh: 50, tree_pv_flow_join: 1, tree_pv_corner_shots: true, tree_pv_wall_shots: true, tree_pv_unseen_frost: true, tree_pv_unseen_lead: true, tree_pv_unseen_lanes: true, ..with.clone() };
        assert_eq!((joined.corner_for(0, map), with.corner_for(0, map)), ([3; 2], [0; 2]));
        let with = if map == "pillars-21" { &joined } else { &with };
        let g = play(&Engine::shipped(map), seed, [with, with]);
        let after = counts();
        let [searches, kept, lines, waiting, lost] = [0, 1, 2, 3, 4].map(|i| after[i] - before[i]);
        println!("{map}: {} ticks, winner {:?}; {searches} searches, {kept} went on from a kept tree, {lines} lines and {waiting} while waiting", g.ticks, g.winner);
        assert_eq!((g.mismatches, lost), (0, 0));
        assert!(searches as i32 > g.ticks / 2 && kept > 10 && waiting >= 520 * kept, "{map}: the games were not played by this search, or it kept no tree");
        // (a guess with next to none of the weight gets a line or two)
        assert!(lines <= 200 * searches && lines > 50 * searches, "{map}: {lines} lines in {searches} searches of up to 200");
        assert!(pv_kept().0 + pv_kept().1 <= 4 && pv_kept().0 + pv_kept().1 > 0);
    }
    assert!(PV_GUESS_STATS[0].load(Relaxed) > hidden + 50, "hardly a tick was decided over guesses");
    assert_eq!(PV_GUESS_STATS[7].load(Relaxed), 0, "a guess put the opponent on a tile we could see");

    // another of the machine's bots is on the clock with more at stake: every search holds back, and none does when that is over
    let file = std::env::temp_dir().join(format!("victris-pvflow-turns-{}", std::process::id()));
    let sharing = Playbook { tree_pv_flow_turns: file.to_str().unwrap().into(), tree_pv_flow_turns_wait: [1, 16], tree_pv_flow_turns_less: [1, 16], ..with.clone() };
    let other = Turns::open(&file).unwrap();
    let held = || [5, 6].map(|i| COUNTS[i].load(Relaxed));
    let (was, over) = (held(), AtomicBool::new(false));
    std::thread::scope(|t| {
        t.spawn(|| {
            while !over.load(Relaxed) {
                other.on_clock(1000, Instant::now() + Duration::from_millis(900));
                std::thread::sleep(Duration::from_millis(50));
            }
            other.off();
        });
        std::thread::sleep(Duration::from_millis(100));
        let g = play(&Engine::shipped("columns-21"), 15, [&sharing, &sharing]);
        over.store(true, Relaxed);
        assert_eq!(g.mismatches, 0);
    });
    let then = held();
    println!("held back for another: {} of {} batches", then[1] - was[1], then[0] - was[0]);
    assert!(then[0] > was[0] + 100 && then[1] - was[1] == then[0] - was[0], "a search did not hold back");
    let g = play(&Engine::shipped("columns-21"), 15, [&sharing, &sharing]);
    assert!(g.mismatches == 0 && held()[0] > then[0] + 100 && held()[1] == then[1], "a search held back for nobody");
    let _ = std::fs::remove_file(file);

    // the GPU falls silent: the bot plays on without it, and with it again once it is back
    SILENT.store(true, Relaxed);
    let before = counts();
    let g = play(&Engine::shipped("columns-21"), 14, [&with, &with]);
    let after = counts();
    println!("silent: {} ticks, {} searches here, given up {} times", g.ticks, after[0] - before[0], after[4] - before[4]);
    assert!(g.mismatches == 0 && g.ticks > 20 && after[0] == before[0] && after[4] > before[4]);
    SILENT.store(false, Relaxed);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let g = play(&Engine::shipped("columns-21"), 14, [&with, &with]);
    assert!(g.mismatches == 0 && counts()[0] > after[0] + 20 && counts()[4] == after[4], "it was not used again after the silence");

    // a network that decides every tick out of sight: from the first one on, with all the shots, and while we can't act too
    let own = Playbook { tree_pv_open: true, tree_pv_carry: true, tree_pv_unseen_lead: true, tree_pv_fog_ticks: 1000, tree_pv_corner_shots: true, tree_pv_wall_shots: true, tree_pv_unseen_lanes: true, tree_pv_unseen_odds: 2, tree_pv_frost_reach: true, tree_pv_whole_list: true, tree_pv_dodge: true, tree_pv_dodge_into: true, track_unseen: true, tree_pv_flow_out: 1, ..with.clone() };
    for (map, seed) in [("columns-21", 15), ("arena-21", 16)] {
        let before = counts();
        let g = play(&Engine::shipped(map), seed, [&own, &own]);
        let searches = counts()[0] - before[0];
        println!("every tick, {map}: {} ticks, {searches} searches", g.ticks);
        assert!(g.mismatches == 0 && counts()[4] == before[4] && searches as i32 > 2 * g.ticks, "{map}: not every tick was decided by this search");
    }

    // with the Neural Engine's order of things: a batch's values come before its lists of turns; and with threads of their own that make the batches
    for cores in [0, 3] {
        let beside = std::env::temp_dir().join(format!("pvflow-beside-{}-{cores}", std::process::id()));
        std::fs::create_dir_all(&beside).unwrap();
        std::fs::copy(format!("{nets}/pillars-21.json"), beside.join("pillars-21.json")).unwrap();
        let engine = Playbook { tree_pv_flow_engine: true, tree_pv_flow_spare: 2, tree_pv_flow_cores: cores, tree_pv_flow_together: if cores > 0 { 8 } else { 1 }, tree_pv_flow_out: 3, tree_pv_gpu_dir: beside.to_str().unwrap().into(), tree_pv_flow_known: 1 << 14, ..with.clone() };
        assert!(!Playbook::default().tree_pv_flow_engine && Playbook::default().tree_pv_flow_spare == 0 && Playbook::default().tree_pv_flow_cores == 0);
        assert_eq!(wait(beside.to_str().unwrap(), engine.flow_ways()), 1);
        std::fs::remove_dir_all(&beside).unwrap();
        let before = counts();
        let g = play(&Engine::shipped("pillars-21"), 16, [&engine, &engine]);
        let after = counts();
        println!("values first, {cores} threads: {} ticks, {} searches, {} lines", g.ticks, after[0] - before[0], after[2] - before[2]);
        assert!(g.mismatches == 0 && after[4] == before[4] && (after[0] - before[0]) as i32 > g.ticks / 2 && after[1] > before[1] + 10);
        if cores == 0 { continue; }
        // another program takes the cores from those threads for a while, again and again: every turn comes on time all the same, most by the tree that is there
        let held_up = Playbook { name: "held up".into(), tree_iters: 0, tree_ms: 60, ..engine.clone() };
        let over = AtomicBool::new(false);
        std::env::set_var("ARENA_THINK", "1");
        let g = std::thread::scope(|t| {
            t.spawn(|| {
                for k in 0.. {
                    if over.load(Relaxed) { break; }
                    SILENT.store(k % 2 == 1, Relaxed);
                    std::thread::sleep(Duration::from_millis(250));
                }
                SILENT.store(false, Relaxed);
            });
            let g = play(&Engine::shipped("pillars-21"), 16, [&held_up, &held_up]);
            over.store(true, Relaxed);
            g
        });
        std::env::remove_var("ARENA_THINK");
        let said = think_report();
        println!("held up: {} ticks, given up {} times\n{said}", g.ticks, counts()[4] - after[4]);
        let longest = |note: &str| said.lines().filter(|l| l.starts_with(&format!("held up {note}"))).map(|l| l.split("longest ").nth(1).unwrap().split(' ').next().unwrap().parse::<f64>().unwrap()).fold(0.0, f64::max);
        // (without a tree the processor's own search takes over, after a quarter of a second where the threads had slept: a move has 450 ms)
        let (kept, others) = (longest("pv-gpu-flow"), longest("pv"));
        assert!(g.mismatches == 0 && kept > 60.0 && kept < 60.0 + 60.0 && others < 60.0 + 260.0, "a turn took {kept} ms by the tree, {others} ms without");
    }

    // no more than so many lines from turn to turn, those of the wait for the next tick among them
    let few = Playbook { tree_pv_flow_lines: 300, tree_pv_fog_ticks: 0, ..with.clone() };
    let before = counts();
    let g = play(&Engine::shipped("columns-21"), 17, [&few, &few]);
    let after = counts();
    let did = [0, 2, 3].map(|i| after[i] - before[i]);
    println!("300 lines at most: {} ticks, {} searches, {} lines and {} in the wait", g.ticks, did[0], did[1], did[2]);
    assert!(g.mismatches == 0 && Playbook::default().tree_pv_flow_lines == 0);
    // (200 a search and 520 a wait without it)
    assert!(did[1] == 200 * did[0] && did[2] > 80 * did[0] && did[2] <= 100 * did[0], "{did:?}");

    // the last choice as a game (`tree_pv_mix`): turns are drawn in sight, by this search, and the engine takes them all; without the setting none is
    assert_eq!(PV_MIX_STATS[0].load(Relaxed), 0);
    let mix = Playbook { tree_pv_mix: 0.3, tree_pv_mix_gain: 0.01, tree_pv_mix_lines: 4, ..own };
    for (map, seed) in [("columns-21", 17), ("pillars-21", 18)] {
        let before = (counts(), [0, 1].map(|i| PV_MIX_STATS[i].load(Relaxed)));
        let g = play(&Engine::shipped(map), seed, [&mix, &mix]);
        let [drawn, other] = [0, 1].map(|i| PV_MIX_STATS[i].load(Relaxed) - before.1[i]);
        println!("mixed, {map}: {} ticks, {drawn} turns drawn, {other} of them not the most visited one", g.ticks);
        assert!(g.mismatches == 0 && counts()[4] == before.0[4] && counts()[0] > before.0[0] && drawn > 0, "{map}: no turn was drawn by this search");
    }
    pv_forget();
    assert_eq!(pv_kept(), (0, 0));
}
