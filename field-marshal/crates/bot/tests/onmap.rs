//! `"maps"` in a playbook: one map's own settings, laid over the others when a match is played there. And
//! `tree_pv_carry`: the guesses at a hidden opponent go on while we can't act.

use marshal::arena::play;
use marshal::policy::{Playbook, PV_GUESS_STATS};
use serde_json::json;
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::Engine;

#[test]
fn a_map_has_settings_of_its_own() {
    let v = json!({ "tree_ms": 450, "tree_pv_fog_ticks": 10, "tree_pv_dir": "all", "maps": { "columns-21": { "tree_pv_fog_ticks": 1000, "tree_pv_dir": "one", "tree_pv_open": true } } });
    let all = Playbook::from_json("test", &v);
    let (one, other) = (all.on_map("columns-21"), all.on_map("pillars-21"));
    assert_eq!((one.name.as_str(), one.tree_ms, one.tree_pv_fog_ticks, one.tree_pv_dir.as_str(), one.tree_pv_open), ("test", 450, 1000, "one", true));
    for p in [&all, &other] {
        assert_eq!((p.tree_ms, p.tree_pv_fog_ticks, p.tree_pv_dir.as_str(), p.tree_pv_open), (450, 10, "all", false));
    }
    // (asked for a second time, as the arena does with a match's own playbook, nothing changes)
    assert_eq!(one.on_map("columns-21").tree_pv_fog_ticks, 1000);
}

#[test]
fn guesses_go_on_while_we_cannot_act() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let book = |carry: bool| Playbook::from_json("test", &json!({ "tree_ms": 5000, "tree_iters": 400, "tree_pv_dir": dir.to_str().unwrap(), "tree_pv_fog_ticks": 1000, "tree_pv_open": true, "tree_pv_lead": 64, "tree_pv_unseen_lead": true, "tree_pv_carry": carry, "track_unseen": true }));
    assert!(!Playbook::from_json("test", &json!({})).tree_pv_carry, "the switch must be off unless asked for");
    let e = Engine::shipped("columns-21");
    let guesses = |carry: bool| {
        let before = PV_GUESS_STATS[0].load(Relaxed);
        let b = book(carry);
        let g = play(&e, 5, [&b, &b]);
        assert_eq!(g.mismatches, 0, "the tracker lost the game");
        (PV_GUESS_STATS[0].load(Relaxed) - before) as f64 / g.ticks as f64
    };
    let (with, without) = (guesses(true), guesses(false));
    println!("decisions over guesses a tick: {with:.2} with the switch, {without:.2} without");
    assert!(with > without, "no guess was searched on the ticks we cannot act");
}
