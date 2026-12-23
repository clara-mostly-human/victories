//! The match's clock: what the ladder charges for a turn, and how long the next one may take.

use marshal::session::{Config, Playbooks, Session};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use victris_engine::observe::View;
use victris_engine::{shipped, Engine};

/// Time on the way is what was charged less the time from the observation's arrival to our answer, however little of that we were thinking: an observation
/// that waits behind others is answered at once, and its wait is none of the connection's.
#[test]
fn the_wait_behind_other_frames_is_not_time_on_the_way() {
    let mut s = Session::new(Config {
        bot: "clock".into(),
        version: "v1".into(),
        ladder_id: None,
        playbooks: Playbooks::from_json(&json!({ "default": { "search": false } })),
        log_dir: None,
        max_matches: None,
        strategist: None,
        requeue_delay: Duration::ZERO,
    });
    let e = Engine::shipped("columns-21");
    let map: Value = shipped::MAPS_JSON.iter().map(|m| serde_json::from_str(m).unwrap()).find(|m: &Value| m["name"] == "columns-21").unwrap();
    let hello = json!({ "type": "hello", "match_id": "clock", "bot_id": 1, "opponent": { "bot_id": 2, "name": "other" }, "map": map["tiles"], "map_name": map["name"], "pickups": [],
        "seed_public": 1, "rules": serde_json::from_str::<Value>(shipped::RULES_JSON).unwrap() });
    s.handle(&hello.to_string(), Instant::now());
    let mut observe = |tick: i32, left: i32, waited: u64| {
        let mut state = e.new_match(1);
        state.tick = tick;
        let mut frame = View::from_state(&e, &state, 0).to_json(&e);
        frame["self"]["budget_ms_left"] = json!(left);
        s.frame_wait_ms = if waited > 0 { u64::MAX } else { 0 };
        s.handle(&frame.to_string(), Instant::now() - Duration::from_millis(waited));
        s.worst_trip_ms()
    };
    assert_eq!(observe(0, 300_000, 457), None);
    // (577 ms charged for a turn that waited 457 and took none to think of)
    let trip = observe(1, 300_000 - 577, 0).unwrap();
    assert!((60..=120).contains(&trip), "{trip} ms on the way");
}
