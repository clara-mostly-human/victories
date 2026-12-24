//! What the mind does in whole games of it against itself: it goes on with its search through turns that aren't its own, and out of sight it goes by the rule for
//! what the other's shots cost (`marshal::dark`).

use marshal::dark::{begin, in_the_air, risks, work_out};
use marshal::mind::{open, Mind, On, Thought, Till};
use marshal::tracker::Tracker;
use victris_engine::events::visible_events;
use victris_engine::movemap::GOS;
use victris_engine::observe::View;
use victris_engine::state::FState;
use victris_engine::stayout::go_of;
use victris_engine::turn::DirIn;
use victris_engine::{Engine, RawTurn, State};

fn mind() -> Mind {
    let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    Mind::new(open(&nets, On::Processor(1), 20_000).unwrap(), None, 1)
}

/// A game on `map` of two minds with 300 lines a turn. `sent`: is told of every thought, and gives the turn to send.
fn game(map: &str, seed: i64, ticks: i32, mut sent: impl FnMut(usize, &Tracker, &State, Thought) -> RawTurn) {
    let e = Engine::shipped(map);
    let mut minds = [mind(), mind()];
    let mut trackers = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, seed));
    let (mut s, mut last, mut events) = (e.new_match(seed), [None; 2], Vec::new());
    while s.result.is_none() && s.tick < ticks {
        for i in 0..2 {
            let told: Vec<_> = visible_events(&e, &s, i, &events).iter().map(|v| v.to_json(&e)).collect();
            trackers[i].observe(&View::from_state(&e, &s, i), &told, last[i]);
            let thought = minds[i].think(&trackers[i], Till::Lines(300), None).expect("a thought");
            let turn = sent(i, &trackers[i], &s, thought);
            minds[i].sent(&turn);
            last[i] = Some(turn);
        }
        e.step_events(&mut s, &last.map(Option::unwrap), &mut events);
    }
}

/// A turn that the rules take from us, after a dash or while stunned, is no turn off for the search: it goes on with its tree then, and the next turn goes on
/// from there.
#[test]
fn the_search_goes_on_through_a_turn_that_is_not_ours() {
    // (whose last turn the rules took, with the other in sight)
    let mut was_blocked = [false; 2];
    let (mut blocked, mut after) = (0, 0);
    // (on the open map both see each other nearly all the time)
    game("arena-21", 7, 60, |i, t, s, h| {
        let ours = &s.fighters[i];
        let was = std::mem::replace(&mut was_blocked[i], ours.state != FState::Idle && t.enemy_visible);
        if was_blocked[i] {
            blocked += 1;
            assert_eq!(h.turn, RawTurn::IDLE, "tick {}: fighter {i} is {} and can do nothing", s.tick, ours.state.name());
            assert!(h.lines > 0, "tick {}: fighter {i} is {}, and nothing was searched", s.tick, ours.state.name());
        } else if was && t.enemy_visible {
            after += 1;
            assert!(h.kept > 0, "tick {}: fighter {i} was held up a turn ago, and its tree is gone", s.tick);
        }
        // a dash as soon as there is one, the one most lines took
        let dash = h.lists[i].iter().filter(|a| a.0.dash != DirIn::None && a.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1));
        dash.filter(|_| ours.cd_dash == 0 && ours.state == FState::Idle).map_or(h.turn, |a| a.0)
    });
    assert!(blocked >= 4 && after >= 3, "{blocked} turns that were not ours, {after} after one");
}

/// (While a file had to name the rule, it won its games and no live bot played by it.)
#[test]
fn it_plays_by_the_rule_for_turns_out_of_sight() {
    // (there is no picture of the other on the open map, where it is hardly ever out of sight)
    for (map, knows) in [("columns-21", true), ("pillars-21", true), ("arena-21", false)] {
        let e = Engine::shipped(map);
        work_out(&e);
        assert_eq!(begin(&e).is_some(), knows, "{map}");
    }
    // on each turn out of sight one side also thinks without the rule
    for map in ["columns-21", "pillars-21"] {
        let (mut hidden, mut changed, mut saved, mut held) = (0, 0, 0.0, 0);
        let mut other = mind();
        game(map, 5, 120, |i, t, s, h| {
            if i == 0 && !t.enemy_visible {
                let hp = risks(t).expect("no price of the moves");
                if (0..GOS).filter(|g| hp[*g] < 1000.0).count() == 1 {
                    // (a dash or a stun holds us: where we stand is priced all the same)
                    held += 1;
                    assert_eq!(hp[0], 0.0, "{map}, tick {}", s.tick);
                }
                let mut bare = t.clone();
                bare.dark = None;
                other.forget();
                let (ours, without) = (go_of(&h.turn), go_of(&other.think(&bare, Till::Lines(300), None).unwrap().turn));
                let air = in_the_air(t, s);
                hidden += 1;
                changed += (ours != without) as i32;
                saved += hp[without] + air[without] as f32 - hp[ours] - air[ours] as f32;
            }
            h.turn
        });
        println!("{map}: {hidden} turns out of sight, {changed} with another move than without the rule, {saved:.1} hp saved; held on {held}");
        assert!(hidden > 30 && changed > 0 && held > 0, "{map}: {hidden} hidden turns, {changed} changed, held on {held}");
        assert!(saved > 0.0, "{map}: the moves by the rule save {saved:.1} hp");
    }
}
