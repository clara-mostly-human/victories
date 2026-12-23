//! `tree_pv_flow`: the learned search with everything but its tree on the GPU, here with this processor
//! in the GPU's place. Whole games on every map with walls in the way, both seats from stores that hold
//! about two ticks' positions: the tree goes from tick to tick, grows while the bot waits, the search
//! decides over guesses while the opponent hides, and when the GPU falls silent the search without
//! the setting takes over until it is back.
//!
//! It does not use a real GPU, and all searches go by a number of lines. (Only when a store is moved
//! together still goes by the clock, so on a busy machine some runs play other games than the rest.)
//! One test, because the counters and the stand-in are the process's.

use marshal::arena::play;
use marshal::gpuflow::{wait, COUNTS, SILENT, STAND_IN, STORES};
use marshal::policy::{pv_forget, pv_kept, Playbook, PV_GUESS_STATS, PV_MIX_STATS};
use serde_json::json;
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::Engine;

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
    let book = |flow: bool| Playbook::from_json("test", &json!({ "tree_ms": 5000, "hard_ms": 60_000, "tree_iters": 200, "tree_pv_dir": nets, "tree_pv_gpu_dir": dir, "tree_pv_fog_ticks": 10, "tree_pv_lead": 64, "tree_pv_ponder": 520, "tree_pv_nodes": 2000, "tree_pv_flight": 64, "tree_pv_flow": flow, "tree_pv_flow_nodes": 10_000, "tree_pv_flow_waiting": 64, "tree_pv_flow_out": 3, "tree_pv_flow_least": 0.0 }));
    let (with, without) = (book(true), book(false));
    STAND_IN.store(true, Relaxed);
    STORES.store(2, Relaxed);

    // off, as it is unless the playbook says otherwise
    assert!(!Playbook::default().tree_pv_flow);
    let g = play(&Engine::shipped("columns-21"), 11, [&without, &without]);
    assert_eq!((g.mismatches, counts()), (0, [0; 5]), "the setting is off");
    pv_forget();
    assert_eq!(wait(dir, book(true).flow_ways()), 3, "a network for each map");
    std::fs::remove_dir_all(&gpu).unwrap();

    let hidden = PV_GUESS_STATS[0].load(Relaxed);
    for (map, seed) in [("columns-21", 11), ("pillars-21", 12), ("arena-21", 13)] {
        let before = counts();
        // (on one map with all ways to a position sharing it, and every attack there is at a fighter out of sight)
        let joined = Playbook { tree_pv_flow_join: 1, tree_pv_corner_shots: true, tree_pv_wall_shots: true, tree_pv_unseen_frost: true, tree_pv_unseen_lead: true, tree_pv_unseen_lanes: true, ..with.clone() };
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
    let own = Playbook { tree_pv_open: true, tree_pv_carry: true, tree_pv_unseen_lead: true, tree_pv_fog_ticks: 1000, tree_pv_corner_shots: true, tree_pv_wall_shots: true, tree_pv_unseen_lanes: true, tree_pv_unseen_odds: 2, tree_pv_frost_reach: true, tree_pv_whole_list: true, tree_pv_dodge: true, track_unseen: true, tree_pv_flow_out: 1, ..with.clone() };
    for (map, seed) in [("columns-21", 15), ("arena-21", 16)] {
        let before = counts();
        let g = play(&Engine::shipped(map), seed, [&own, &own]);
        let searches = counts()[0] - before[0];
        println!("every tick, {map}: {} ticks, {searches} searches", g.ticks);
        assert!(g.mismatches == 0 && counts()[4] == before[4] && searches as i32 > 2 * g.ticks, "{map}: not every tick was decided by this search");
    }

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
