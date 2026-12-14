//! `tree_pv_known`: what the bot holds of the last sighting, tick by tick, is what the lessons
//! say was known (`pvnet::Known` followed through the true game, as `GameLog::samples_known`
//! does), on ticks it decides and on ticks it only watches (`policy::watch`).

use marshal::policy::{pv_known, watch, Playbook};
use marshal::tracker::Tracker;
use victris_engine::events::visible_events;
use victris_engine::observe::{can_see, View};
use victris_engine::pvnet::Known;
use victris_engine::{Engine, RawTurn, State};

/// Where a step in each direction takes a fighter standing on `p` (itself where it is blocked).
fn steps(e: &Engine, s: &State, p: [i32; 2]) -> Vec<(u8, [i32; 2])> {
    (0..8u8)
        .map(|dir| {
            let mut t = *s;
            t.fighters[0].pos = p;
            t.fighters[0].cd_move = 0;
            t.fighters[1].pos = [-9, -9];
            e.step(&mut t, &[RawTurn::step(dir), RawTurn::IDLE]);
            (dir, t.fighters[0].pos)
        })
        .collect()
}

/// Steps to `to` from every tile (steps go both ways).
fn distances(e: &Engine, s: &State, to: [i32; 2]) -> Vec<i32> {
    let at = |p: [i32; 2]| (p[1] * e.map.w + p[0]) as usize;
    let mut d = vec![i32::MAX; (e.map.w * e.map.h) as usize];
    d[at(to)] = 0;
    let mut queue = std::collections::VecDeque::from([to]);
    while let Some(p) = queue.pop_front() {
        for (_, q) in steps(e, s, p) {
            if e.map.in_bounds(q) && d[at(q)] == i32::MAX {
                d[at(q)] = d[at(p)] + 1;
                queue.push_back(q);
            }
        }
    }
    d
}

/// The step that brings a fighter on `from` nearest to where `d` counts from.
fn toward(e: &Engine, s: &State, from: [i32; 2], d: &[i32]) -> RawTurn {
    let at = |p: [i32; 2]| (p[1] * e.map.w + p[0]) as usize;
    let mut best = (d[at(from)], RawTurn::IDLE);
    for (dir, q) in steps(e, s, from) {
        if e.map.in_bounds(q) && d[at(q)] < best.0 {
            best = (d[at(q)], RawTurn::step(dir));
        }
    }
    best.1
}

#[test]
fn the_bot_knows_what_the_lessons_say_it_knew() {
    let pb = Playbook { tree_pv_known: true, ..Playbook::default() };
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let seed = 21;
        let mut s = e.new_match(seed);
        let spawn = [s.fighters[0].pos, s.fighters[1].pos];
        // fighter 1 walks to fighter 0's spawn until they have met for a while, then home again
        let there = distances(&e, &s, spawn[0]);
        let back = distances(&e, &s, spawn[1]);
        let mut trackers = [Tracker::for_engine(e.clone(), 0, seed), Tracker::for_engine(e.clone(), 1, seed)];
        let mut prev: [Option<RawTurn>; 2] = [None, None];
        let mut events = Vec::new();
        let mut known = Known::start(&e, &s);
        let (mut met, mut hidden_after) = (0, 0);
        for tick in 0..200 {
            if s.result.is_some() {
                break;
            }
            let home = met >= 6;
            let mut turns = [RawTurn::IDLE; 2];
            for i in 0..2 {
                let view = View::from_state(&e, &s, i);
                let told: Vec<serde_json::Value> = visible_events(&e, &s, i, &events).iter().map(|ev| ev.to_json(&e)).collect();
                trackers[i].observe(&view, &told, prev[i]);
                watch(&trackers[i], &view, &pb);
                let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                assert_eq!(view.enemy.is_some(), sees);
                if !sees {
                    let belief = trackers[i].belief.unwrap();
                    let k = pv_known(&trackers[i], &pb, &belief).unwrap();
                    assert_eq!(k.age, known.age, "{map} tick {tick} fighter {i}: ticks since the last sighting");
                    for f in 0..2 {
                        assert_eq!(k.seen[f].pos, known.seen[f].pos, "{map} tick {tick} fighter {i}: where fighter {f} was last seen");
                        assert_eq!(k.seen[f].hp, known.seen[f].hp, "{map} tick {tick} fighter {i}: fighter {f}'s health when last seen");
                    }
                }
                if i == 1 {
                    turns[i] = toward(&e, &s, s.fighters[1].pos, if home { &back } else { &there });
                }
                prev[i] = Some(turns[i]);
            }
            if known.age == 0 {
                met += 1;
            } else if met > 0 {
                hidden_after += 1;
            }
            e.step_events(&mut s, &turns, &mut events);
            known = known.next(&e, &s);
        }
        assert!(met >= 6 && hidden_after >= 10, "{map}: in sight {met} ticks, hidden again {hidden_after}");
    }
}
