//! The match's clock: what the ladder charges for a turn, and how long the next one may take.

use marshal::tracker::Tracker;
use marshal::mind::{open, Mind, On};
use marshal::session::{Config, Pace, Session};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use victris_engine::observe::View;
use victris_engine::{shipped, Engine};

/// Time on the way is what was charged less the time from the observation's arrival to our answer, however little of that we were thinking: an observation
/// that waits behind others is answered at once, and its wait is none of the connection's.
#[test]
fn the_wait_behind_other_frames_is_not_time_on_the_way() {
    let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let mind = Mind::new(open(&nets, On::Processor(1), 1000).unwrap(), None, 1);
    let mut s = Session::new(Config {
        bot: "clock".into(),
        version: "v1".into(),
        ladder_id: None,
        plays: "test".into(),
        pace: Pace::Lines(1),
        log_dir: None,
        max_matches: None,
        listener: None,
        requeue_delay: Duration::ZERO,
    }, mind);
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

/// Plays a match of 600 ticks by the clock alone, with a bot that would think for 450 ms: `trip` is what each tick costs on top. Gives what each tick was
/// thought for, and what was left at the end.
fn played(trip: impl Fn(i32) -> i64) -> (Vec<i64>, i64) {
    let e = Engine::shipped("columns-21");
    let mut t = Tracker::for_engine(e.clone(), 0, 1);
    let mut state = e.new_match(1);
    let mut left = 300_000;
    let mut thought = Vec::new();
    for tick in 0..e.rules.max_ticks {
        state.tick = tick;
        t.belief = Some(state);
        t.note_budget_left(left);
        let think = t.think_cap_ms(450) as i64;
        thought.push(think);
        left -= think + trip(tick);
        assert!(left > 0, "out of time at tick {tick}");
        t.note_trip(trip(tick) as u32);
    }
    (thought, left)
}

/// Nearly a third of the ladder's games go past tick 400: there is time for them, and it is used.
#[test]
fn a_long_match_thinks_on_and_ends_in_time() {
    let (thought, left) = played(|_| 100);
    assert!(thought[..430].iter().all(|ms| *ms == 450), "{:?}", &thought[..430]);
    assert!(thought[480] > 340 && thought[500] > 280 && thought[550] > 140, "{:?}", &thought[430..]);
    assert!((3_000..=8_000).contains(&left), "{left} ms left");
    // a lost turn now and then
    played(|tick| if tick % 40 == 0 { 1000 } else { 90 });
    // a connection that gets three times as slow half way
    played(|tick| if tick < 300 { 100 } else { 300 });
}
