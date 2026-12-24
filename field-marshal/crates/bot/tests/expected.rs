//! The three layers play the turns with the opponent in sight, the learned search those without. What the layers expect
//! of the opponent is where the search's guesses start once it is gone, as its own tree is after a turn it searched.

use marshal::policy::{decide, pv_expected, Playbook, PV_GUESS_LAST, PV_TRUTH};
use marshal::tracker::Tracker;
use serde_json::json;
use victris_engine::observe::View;
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::Engine;

/// How much of the guesses' weight is on the opponent's true tile on the tick after it steps out of sight, with the
/// layers' odds of that step handed over (None: with nothing handed over).
fn on_the_true_tile(odds: Option<f32>) -> f32 {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let book = Playbook::from_json("test", &json!({ "tree_ms": 5000, "tree_iters": 50, "tree_pv_dir": dir.to_str().unwrap(), "tree_pv_fog_ticks": 10 }));
    let e = Engine::shipped("columns-21");
    let mut t = Tracker::for_engine(e.clone(), 0, 1);
    let mut s = e.new_match(1);
    (s.fighters[0].pos, s.fighters[1].pos) = ([5, 7], [8, 8]);
    t.observe(&View::from_state(&e, &s, 0), &[], None);
    let seen = t.belief.unwrap();
    assert_eq!(seen.fighters[1].pos, [8, 8], "in sight");
    // northeast is behind the pillar, southwest stays in view
    let step = |d: u8| RawTurn { mv: DirIn::Dir(d), ..RawTurn::IDLE };
    if let Some(p) = odds {
        pv_expected(&t, &seen, RawTurn::IDLE, &[(step(1), p), (step(5), 1.0 - p)]);
    }
    e.step(&mut s, &[RawTurn::IDLE, step(1)]);
    let view = View::from_state(&e, &s, 0);
    assert!(view.enemy.is_none(), "out of sight");
    t.observe(&view, &[], Some(RawTurn::IDLE));
    PV_TRUTH.with(|o| *o.borrow_mut() = Some(s));
    PV_GUESS_LAST.with(|l| l.set(None));
    decide(&t, &view, &book);
    PV_TRUTH.with(|o| *o.borrow_mut() = None);
    PV_GUESS_LAST.with(|l| l.get()).expect("decided over guesses").on_truth
}

#[test]
fn guesses_start_from_what_the_layers_expected() {
    assert_eq!(on_the_true_tile(None), 0.0, "with nothing handed over it is the last tile it was seen on");
    // (the step that would leave it in view is ruled out by its not being there)
    assert_eq!(on_the_true_tile(Some(0.4)), 1.0);
}
