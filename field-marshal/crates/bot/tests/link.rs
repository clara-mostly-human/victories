//! The link's rules: whose turn goes out, when, and what the brains are told.

use marshal::link::{Desk, Link, Who, SICK_AFTER};
use marshal::session::{turn_from_json, turn_json};
use serde_json::json;
use std::time::{Duration, Instant};
use victris_engine::Engine;

fn ms(t: Instant, n: u64) -> Instant {
    t + Duration::from_millis(n)
}

fn desk() -> Desk {
    let mut d = Desk::new(600);
    d.far_there = true;
    d.far_ready = true;
    d
}

const N: &str = r#"{"tick":7,"move":"N"}"#;
const S: &str = r#"{"tick":7,"move":"S"}"#;

#[test]
fn the_far_turn_goes_out_as_it_comes_and_the_local_brain_hears_of_it() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(7, t);
    let x = d.turn(Who::Near, 7, N, ms(t, 450));
    assert!(x.gateway.is_none(), "the local turn waits");
    assert_eq!(d.due(), Some(ms(t, 600)));
    let x = d.turn(Who::Far, 7, S, ms(t, 480));
    assert_eq!(x.gateway.as_deref(), Some(S));
    assert!(x.near.unwrap().contains("played"));
    assert!(d.clock(ms(t, 700)).gateway.is_none(), "one turn a tick");
}

#[test]
fn a_local_turn_after_the_far_one_is_told_only_if_they_differ() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(7, t);
    assert!(d.turn(Who::Far, 7, S, ms(t, 400)).near.is_none(), "it has not answered yet");
    assert!(d.turn(Who::Near, 7, N, ms(t, 450)).near.is_some());
    d.observation(8, t);
    let same = r#"{"tick":8,"move":"E"}"#;
    d.turn(Who::Far, 8, same, ms(t, 400));
    let x = d.turn(Who::Near, 8, same, ms(t, 450));
    assert!(x.near.is_none() && x.gateway.is_none());
}

#[test]
fn a_late_far_turn_is_replaced_and_it_hears_what_was_played() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(7, t);
    d.turn(Who::Near, 7, N, ms(t, 450));
    assert!(d.clock(ms(t, 599)).gateway.is_none());
    assert_eq!(d.clock(ms(t, 600)).gateway.as_deref(), Some(N));
    let x = d.turn(Who::Far, 7, S, ms(t, 650));
    assert!(x.gateway.is_none() && x.far.unwrap().contains("played"));
}

#[test]
fn a_slow_local_turn_goes_out_at_once_when_the_wait_is_over() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(7, t);
    assert_eq!(d.due(), None);
    assert_eq!(d.turn(Who::Near, 7, N, ms(t, 640)).gateway.as_deref(), Some(N));
}

#[test]
fn without_the_other_mac_the_local_turn_does_not_wait() {
    for (there, ready) in [(false, false), (true, false)] {
        let (t, mut d) = (Instant::now(), Desk::new(600));
        d.far_there = there;
        d.far_ready = ready;
        d.observation(7, t);
        assert!(d.turn(Who::Far, 7, S, ms(t, 10)).gateway.is_none(), "not ready for this match");
        assert_eq!(d.turn(Who::Near, 7, N, ms(t, 20)).gateway.as_deref(), Some(N));
    }
}

#[test]
fn losing_the_other_mac_in_the_middle_of_a_tick_sends_the_waiting_turn() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(7, t);
    d.turn(Who::Near, 7, N, ms(t, 450));
    d.far_there = false;
    assert_eq!(d.clock(ms(t, 460)).gateway.as_deref(), Some(N));
}

#[test]
fn late_several_times_in_a_row_it_is_not_waited_for_until_it_is_in_time_again() {
    let (t, mut d) = (Instant::now(), desk());
    let turn = |k: i64| format!(r#"{{"tick":{k}}}"#);
    for k in 0..SICK_AFTER as i64 {
        d.observation(k, t);
        d.turn(Who::Near, k, &turn(k), ms(t, 450));
        assert!(d.clock(ms(t, 600)).gateway.is_some());
    }
    d.observation(50, t);
    assert!(d.turn(Who::Near, 50, &turn(50), ms(t, 450)).gateway.is_some(), "no more waiting");
    d.observation(51, t);
    assert!(d.turn(Who::Far, 51, &turn(51), ms(t, 440)).gateway.is_some());
    d.observation(52, t);
    assert!(d.turn(Who::Near, 52, &turn(52), ms(t, 450)).gateway.is_none(), "waited for again");
}

#[test]
fn a_turn_for_another_tick_is_not_sent() {
    let (t, mut d) = (Instant::now(), desk());
    d.observation(8, t);
    let x = d.turn(Who::Far, 7, S, ms(t, 5));
    assert!(x.gateway.is_none() && x.far.is_none());
}

#[test]
fn the_file_names_the_other_mac() {
    assert_eq!(Link::from_json(&json!({ "networks": "here" })), None);
    assert_eq!(Link::from_json(&json!({ "link": { "address": "a:1" } })), Some(Link { address: "a:1".into(), wait_ms: 620 }));
}

#[test]
fn a_turn_read_back_is_the_turn_written() {
    let e = Engine::shipped("columns-21");
    for line in [r#"{"tick":3}"#, r#"{"tick":3,"move":"NE"}"#, r#"{"tick":3,"dash":"W"}"#, r#"{"tick":3,"move":"S","attack":{"name":"ranged","target":[4,17]}}"#, r#"{"tick":3,"attack":{"name":"repulsor"}}"#] {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(turn_json(3, &turn_from_json(&v, &e), &e), v);
    }
}
