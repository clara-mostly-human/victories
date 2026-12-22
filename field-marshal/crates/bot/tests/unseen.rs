//! `Tracker::unseen_deeds`: what the tracker makes of an opponent that comes into view.

use marshal::tracker::Tracker;
use serde_json::Value;
use victris_engine::events::visible_events;
use victris_engine::map::PadKind;
use victris_engine::observe::View;
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::{Engine, State};

const N: u8 = 0;
const E: u8 = 2;

/// Plays both fighters' given steps from tick `from` on, fighter 0's tracker watching: the state
/// when it first sees the other, and the tracker.
fn until_seen(e: &Engine, from: i32, steps: [&[u8]; 2]) -> (State, Tracker) {
    let mut t = Tracker::for_engine(e.clone(), 0, 1);
    t.unseen_deeds = true;
    let mut s = e.new_match(1);
    let (mut events, mut last, mut next) = (Vec::new(), None, [0usize; 2]);
    loop {
        let view = View::from_state(e, &s, 0);
        let told: Vec<Value> = visible_events(e, &s, 0, &events).iter().map(|v| v.to_json(e)).collect();
        t.observe(&view, &told, last);
        if view.enemy.is_some() {
            return (s, t);
        }
        assert!(s.tick < 200, "never in view");
        let turns = [0, 1].map(|x| match steps[x].get(next[x]) {
            Some(d) if s.tick >= from && s.fighters[x].cd_move == 0 => {
                next[x] += 1;
                RawTurn { mv: DirIn::Dir(*d), ..RawTurn::IDLE }
            }
            _ => RawTurn::IDLE,
        });
        last = Some(turns[0]);
        e.step_events(&mut s, &turns, &mut events);
    }
}

#[test]
fn a_first_sighting_at_full_hp_takes_no_health_pads() {
    let e = Engine::shipped("columns-21");
    // both stay behind the pillars until the pads are out, then walk towards each other along row 9
    let (s, t) = until_seen(&e, 24, [&[N], &[N, E, E, E, E, E, E, E, E, E]]);
    assert!(s.tick > 24, "in view at tick {}, before the pads were out", s.tick);
    let b = t.belief.unwrap();
    assert_eq!(b.fighters[1].hp, e.rules.max_hp);
    for (i, p) in e.map.pads.iter().enumerate().filter(|(_, p)| p.kind == PadKind::Health) {
        assert!(s.pads[i].available, "nobody went near the pad at {:?}", p.pos);
        assert!(b.pads[i].available, "the pad at {:?} is believed taken", p.pos);
    }
}

#[test]
fn a_first_sighting_from_a_corner_takes_no_pads() {
    let e = Engine::shipped("columns-21");
    let mut t = Tracker::for_engine(e.clone(), 0, 7);
    t.unseen_deeds = true;
    let mut s = e.new_match(7);
    // all four pads out of sight, none taken; at tick 40 the other comes into view
    (s.fighters[0].pos, s.fighters[1].pos) = ([1, 19], [19, 1]);
    for _ in 0..40 {
        t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
        e.step(&mut s, &[RawTurn::IDLE; 2]);
    }
    s.fighters[1].pos = [3, 19];
    t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
    let b = t.belief.unwrap();
    assert!((0..4).all(|i| b.pads[i].available == s.pads[i].available));
}

#[test]
fn the_zone_damage_shown_says_how_long_it_has_been_outside() {
    let e = Engine::shipped("columns-21");
    let mut t = Tracker::for_engine(e.clone(), 0, 7);
    t.unseen_deeds = true;
    let mut s = e.new_match(7);
    // out of sight and in the zone's way, and not where the tracker believes it
    (s.fighters[0].pos, s.fighters[1].pos) = ([1, 19], [19, 1]);
    let (mut events, mut last, mut steps) = (Vec::new(), None, [0; 2]);
    while s.result.is_none() {
        let view = View::from_state(&e, &s, 0);
        let told: Vec<Value> = visible_events(&e, &s, 0, &events).iter().map(|v| v.to_json(&e)).collect();
        t.observe(&view, &told, last);
        assert!(view.enemy.is_none(), "in view at tick {}", s.tick);
        let (is, held) = (s.fighters[1].ticks_outside, t.belief.unwrap().fighters[1].ticks_outside);
        if is > 0 {
            let on = |ticks: i32| (ticks - 1).div_euclid(e.rules.zone.damage_step_ticks);
            assert_eq!(on(is), on(held), "tick {}: {is} ticks outside, believed {held}", s.tick);
            steps[on(is) as usize] += 1;
        }
        last = Some(RawTurn::IDLE);
        e.step_events(&mut s, &[RawTurn::IDLE; 2], &mut events);
    }
    assert!(steps[0] == 20 && steps[1] > 0, "{steps:?}");
}
