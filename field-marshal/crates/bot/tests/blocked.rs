//! A turn that the rules take from us, after a dash or while stunned, is no turn off for the search: it goes on
//! with its tree then, and the next turn goes on from there.

use marshal::policy::{decide, pv_forget, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::json;
use victris_engine::events::visible_events;
use victris_engine::observe::View;
use victris_engine::state::FState;
use victris_engine::turn::DirIn;
use victris_engine::{Engine, RawTurn};

#[test]
fn the_search_goes_on_through_a_turn_that_is_not_ours() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let book = Playbook::from_json("test", &json!({ "tree_ms": 5000, "tree_iters": 400, "tree_pv_dir": dir.to_str().unwrap(), "tree_pv_nodes": 4000 }));
    // (on the open map both see each other nearly all the time)
    let e = Engine::shipped("arena-21");
    let seed = 7;
    pv_forget();
    let mut s = e.new_match(seed);
    let mut trackers = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, seed));
    let mut prev: [Option<RawTurn>; 2] = [None, None];
    let mut events = Vec::new();
    // (whose last turn the rules took, with the other in sight)
    let mut was_blocked = [false; 2];
    let (mut blocked, mut after) = (0, 0);
    for tick in 0..60 {
        if s.result.is_some() {
            break;
        }
        let mut turns = [RawTurn::IDLE; 2];
        for i in 0..2 {
            let view = View::from_state(&e, &s, i);
            let told: Vec<serde_json::Value> = visible_events(&e, &s, i, &events).iter().map(|ev| ev.to_json(&e)).collect();
            trackers[i].observe(&view, &told, prev[i]);
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            let d = decide(&trackers[i], &view, &book);
            turns[i] = d.turn;
            let root = LAST_ROOT.with(|l| l.borrow_mut().take());
            let ours = &s.fighters[i];
            let blocked_now = ours.state != FState::Idle && view.enemy.is_some();
            if blocked_now {
                blocked += 1;
                assert_eq!(d.turn, RawTurn::IDLE, "tick {tick}: fighter {i} is {} and can do nothing", ours.state.name());
                assert!(root.is_some_and(|r| r.sims > 0), "tick {tick}: fighter {i} is {}, and nothing was searched", ours.state.name());
            } else if let Some(r) = root {
                if was_blocked[i] && view.enemy.is_some() {
                    after += 1;
                    assert!(r.reused > 0, "tick {tick}: fighter {i} was held up a turn ago, and its tree is gone");
                }
                // a dash as soon as there is one, the one most lines took
                if ours.cd_dash == 0 {
                    let dash = r.acts[i].iter().filter(|a| a.0.dash != DirIn::None && a.1 > 0).max_by_key(|a| a.1);
                    turns[i] = dash.map_or(d.turn, |a| a.0);
                }
            }
            was_blocked[i] = blocked_now;
            prev[i] = Some(turns[i]);
        }
        e.step_events(&mut s, &turns, &mut events);
    }
    assert!(blocked >= 4 && after >= 3, "{blocked} turns that were not ours, {after} after one");
}
