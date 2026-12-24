//! The bot's mind against the program that the live bots ran before it: in whole games, with the same lines a turn, it sends the same turns.
//! (Not to the last bit: it keeps the network's shares with 11 digits, the old one with 24.)

use marshal::dark;
use marshal::gpuflow::{STAND_IN, STORES};
use marshal::mind::{open, Mind, On, Till};
use marshal::policy::{decide, pv_forget, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::{Engine, RawTurn};

const LINES: u32 = 1200;

/// How a playbook of the live scouts looks, with everything on the processor.
fn live(map: &str, nets: &str) -> Playbook {
    let taught = map != "arena-21";
    Playbook::from_json("live", &json!({
        "tree_ms": 5000, "hard_ms": 60_000, "tree_iters": LINES, "tree_pv_dir": nets, "tree_pv_gpu_dir": nets, "tree_pv_lead": 256,
        "tree_pv_flow": true, "tree_pv_flow_engine": true, "tree_pv_flow_cores": 1, "tree_pv_flow_out": 2, "tree_pv_flow_side": false, "tree_pv_flow_nodes": 40_000,
        "tree_pv_flow_waiting": 2048, "tree_pv_flow_together": 8, "tree_pv_flow_heavy": 128, "tree_pv_flow_least": 0.0, "tree_pv_flow_ahead": 0,
        "tree_pv_fog_ticks": 1000, "tree_pv_fog_timers": true, "tree_pv_carry": true, "tree_pv_open": true, "track_unseen": true, "track_healing": true,
        "track_shot_origin": true, "track_heard_shot": true, "tree_pv_corner_shots": taught, "tree_pv_wall_shots": taught, "tree_pv_unseen_lead": true,
        "tree_pv_unseen_frost": true, "tree_pv_unseen_lanes": true, "tree_pv_frost_reach": true, "tree_pv_whole_list": true, "tree_pv_dodge": taught,
        "tree_pv_mix": 0.07, "tree_pv_mix_read": 0.7,
    }))
}

/// The part of the lines that went elsewhere at the root.
fn apart(a: &[(RawTurn, f32)], b: &[(RawTurn, f32)]) -> f32 {
    let shares = |l: &[(RawTurn, f32)]| {
        let all = l.iter().map(|a| a.1).sum::<f32>().max(1.0);
        l.iter().map(|a| (a.0.pack().unwrap(), a.1 / all)).collect::<HashMap<_, _>>()
    };
    let (a, b) = (shares(a), shares(b));
    a.iter().map(|(t, n)| (n - b.get(t).unwrap_or(&0.0)).max(0.0)).sum()
}

/// Turns asked about, those of them where another turn was sent, and how far apart the lines were, added up.
type Said = (u32, u32, f32);

/// A game of the old program against itself with two minds asked beside it at every turn. In sight and out of sight: the first mind against the old program,
/// and against the second mind. (The threads that make a mind's batches are never at the same place twice, so no two of them do quite the same.)
fn beside(map: &str, seed: i64, ticks: i32) -> [[Said; 2]; 2] {
    let nets = nets();
    let pb = live(map, nets.to_str().unwrap());
    let e = Engine::shipped(map);
    pv_forget();
    dark::work_out(&e);
    let mut minds = [0, 1].map(|_| [0, 1].map(|_| Mind::new(open(&nets, On::Processor(1), 40_000).unwrap(), None, 0)));
    let mut trackers = [0, 1].map(|i| {
        let mut t = Tracker::for_engine(e.clone(), i, seed);
        minds[0][i].begin(&mut t);
        t
    });
    let (mut s, mut prev, mut events) = (e.new_match(seed), [None, None], Vec::new());
    let mut said = [[(0, 0, 0.0); 2]; 2];
    for _ in 0..ticks {
        if s.result.is_some() { break; }
        let mut turns = [RawTurn::IDLE; 2];
        for i in 0..2 {
            let view = View::from_state(&e, &s, i);
            let told: Vec<_> = visible_events(&e, &s, i, &events).iter().map(|v| v.to_json(&e)).collect();
            trackers[i].observe(&view, &told, prev[i]);
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            let old = decide(&trackers[i], &view, &pb);
            let root = LAST_ROOT.with(|l| l.borrow_mut().take());
            let [a, b] = minds[i].each_mut().map(|m| {
                let thought = m.think(&trackers[i], Till::Lines(LINES), None).unwrap();
                m.sent(&old.turn);
                (thought.turn, thought.lists[i].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>())
            });
            if let Some(r) = root.filter(|_| old.note != "cannot act") {
                let was = (old.turn, r.acts[i].iter().map(|a| (a.0, a.1 as f32)).collect::<Vec<_>>());
                for (k, other) in said[view.enemy.is_none() as usize].iter_mut().zip([&was, &b]) {
                    *k = (k.0 + 1, k.1 + (a.0 != other.0) as u32, k.2 + apart(&a.1, &other.1));
                }
            }
            turns[i] = old.turn;
            prev[i] = Some(old.turn);
        }
        e.step_events(&mut s, &turns, &mut events);
    }
    said
}

fn nets() -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv") }

#[test]
fn it_sends_the_turns_of_the_program_before_it() {
    STAND_IN.store(true, Relaxed);
    STORES.store(2, Relaxed);
    let nets = nets();
    marshal::gpuflow::wait(nets.to_str().unwrap(), live("columns-21", nets.to_str().unwrap()).flow_ways());
    let mut all = [(0, 0, 0.0); 2];
    for (map, seed) in [("columns-21", 3), ("pillars-21", 5), ("arena-21", 4)] {
        for (where_, said) in ["in sight", "out of sight"].into_iter().zip(beside(map, seed, 45)) {
            for ((who, k), sum) in [("the old program", said[0]), ("itself", said[1])].into_iter().zip(&mut all) {
                println!("{map}, {where_}: of {} turns {} are others than those of {who}, {:.3} apart", k.0, k.1, k.2 / k.0.max(1) as f32);
                *sum = (sum.0 + k.0, sum.1 + k.1, sum.2 + k.2);
            }
        }
    }
    // (no closer than it is to itself, but not much further off either)
    let [old, own] = all;
    assert!(old.0 > 200 && old.1 <= 2 * own.1 + 5 && old.2 <= 1.3 * own.2 + 3.0, "against the old program {old:?}, against itself {own:?}");
}
