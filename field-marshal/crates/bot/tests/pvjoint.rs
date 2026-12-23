//! `tree_pv_waves_core`: the learned search in two halves, the core's and the GPU's in waves (`victris_gpusearch::joint`), here with this
//! processor in the GPU's place. Whole games on every map, both seats from stores of their own: the tree goes from tick to tick and grows while the bot waits, the search decides
//! over guesses while the opponent hides, some boards are with a made-up Neural Engine, and when the GPU falls silent the search
//! without the setting takes over until it is back.
//!
//! One test, because the counters and the stand-in are the process's.

use marshal::arena::play;
use marshal::gpuflow::{wait, COUNTS, SILENT, STAND_IN, STORES};
use marshal::policy::{pv_forget, pv_kept, Playbook, PV_GUESS_STATS};
use serde_json::json;
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::Engine;

fn counts() -> [u64; 6] {
    [0, 1, 2, 3, 4, 5].map(|i| COUNTS[i].load(Relaxed))
}

#[test]
fn whole_games_in_two_halves() {
    let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let nets = nets.to_str().unwrap();
    // (a folder that is still empty when the reader of a real GPU looks into it, as in pvflow.rs)
    let gpu = std::env::temp_dir().join(format!("pvjoint-{}", std::process::id()));
    std::fs::create_dir_all(&gpu).unwrap();
    let dir = gpu.to_str().unwrap();
    assert_eq!(marshal::gpu::wait(dir), 0);
    for map in ["columns-21", "pillars-21", "arena-21"] {
        std::fs::copy(format!("{nets}/{map}.json"), gpu.join(format!("{map}.json"))).unwrap();
    }
    let with = Playbook::from_json("test", &json!({ "tree_ms": 5000, "hard_ms": 60_000, "tree_iters": 200, "tree_pv_dir": nets, "tree_pv_gpu_dir": dir, "tree_pv_fog_ticks": 10, "tree_pv_lead": 64, "tree_pv_ponder": 520, "tree_pv_nodes": 2000, "tree_pv_flight": 64, "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_flow": true, "tree_pv_flow_nodes": 100_000, "tree_pv_flow_known": 1 << 17, "tree_pv_waves": 32, "tree_pv_waves_core": true, "tree_pv_waves_nodes": 150_000, "tree_pv_waves_beside": 3, "tree_pv_carry": true }));
    assert_eq!((Playbook::default().tree_pv_waves_core, with.tree_pv_waves_core, with.tree_pv_waves_nodes), (false, true, 150_000));
    STAND_IN.store(true, Relaxed);
    STORES.store(2, Relaxed);
    assert_eq!(wait(dir, with.flow_ways()), 3, "a network for each map");
    std::fs::remove_dir_all(&gpu).unwrap();

    // (and with threads that make the core's batches, so that the GPU has the waves alone: a folder of its own, for a search is opened once a folder)
    let own = std::env::temp_dir().join(format!("pvjoint-cores-{}", std::process::id()));
    std::fs::create_dir_all(&own).unwrap();
    std::fs::copy(format!("{nets}/pillars-21.json"), own.join("pillars-21.json")).unwrap();
    let threads = Playbook { tree_pv_flow_cores: 3, tree_pv_gpu_dir: own.to_str().unwrap().into(), ..with.clone() };
    assert_eq!(wait(own.to_str().unwrap(), threads.flow_ways()), 1);
    std::fs::remove_dir_all(&own).unwrap();

    let hidden = PV_GUESS_STATS[0].load(Relaxed);
    for (map, seed, with) in [("columns-21", 11, &with), ("pillars-21", 12, &with), ("arena-21", 13, &with), ("pillars-21", 15, &threads)] {
        let before = counts();
        let g = play(&Engine::shipped(map), seed, [with, with]);
        let after = counts();
        let [searches, kept, lines, waiting, lost, waves] = [0, 1, 2, 3, 4, 5].map(|i| after[i] - before[i]);
        println!("{map}: {} ticks, winner {:?}; {searches} searches, {kept} went on from a kept tree, {lines} lines and {waiting} while waiting, {waves} waves", g.ticks, g.winner);
        assert_eq!((g.mismatches, lost), (0, 0));
        assert!(searches as i32 > g.ticks / 2 && kept > 10 && waiting >= 100 * kept, "{map}: the games were not played by this search, or it kept no tree");
        assert!(lines <= 400 * searches && lines > 50 * searches, "{map}: {lines} lines in {searches} searches of about 200");
        assert!(waves > searches && waves < lines + waiting, "{map}: {waves} waves");
        assert!(pv_kept().0 + pv_kept().1 <= 4 && pv_kept().0 + pv_kept().1 > 0);
    }
    assert!(PV_GUESS_STATS[0].load(Relaxed) > hidden + 50, "hardly a tick was decided over guesses");
    assert_eq!(PV_GUESS_STATS[7].load(Relaxed), 0, "a guess put the opponent on a tile we could see");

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
    pv_forget();
    assert_eq!(pv_kept(), (0, 0));
}
