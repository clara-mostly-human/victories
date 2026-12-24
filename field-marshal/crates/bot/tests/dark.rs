//! The rule for turns out of the other's sight (`marshal::dark`) belongs to the bot: no playbook has to name it. (While one had to, it won its games and no live bot played by it.)

use marshal::dark::{begin, in_the_air, risks};
use marshal::policy::{decide, pv_forget, ready, watch, Playbook};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use victris_engine::events::visible_events;
use victris_engine::movemap::GOS;
use victris_engine::observe::View;
use victris_engine::stayout::go_of;
use victris_engine::turn::RawTurn;
use victris_engine::Engine;

#[test]
fn a_bot_with_a_network_plays_by_it_unasked() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let book = Playbook::from_json("test", &json!({ "tree_ms": 5000, "tree_iters": 300, "tree_pv_dir": dir.to_str().unwrap(), "tree_pv_fog_ticks": 1000 }));
    // (there is no picture of the other on the open map, where it is hardly ever out of sight)
    for (map, knows) in [("columns-21", true), ("pillars-21", true), ("arena-21", false)] {
        ready(&book, &[map.to_string()]);
        assert_eq!(begin(&Engine::shipped(map)).is_some(), knows, "{map}");
    }

    // a game of the bot against itself; on each turn out of sight one side also thinks without the rule
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let mut t = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, 5).with(&book));
        let (mut s, mut events, mut last) = (e.new_match(5), Vec::new(), [None; 2]);
        let (mut hidden, mut changed, mut saved, mut held) = (0, 0, 0.0, 0);
        while s.result.is_none() && s.tick < 120 {
            let views = [0, 1].map(|i| View::from_state(&e, &s, i));
            for i in 0..2 {
                let told: Vec<Value> = visible_events(&e, &s, i, &events).iter().map(|v| v.to_json(&e)).collect();
                t[i].observe(&views[i], &told, last[i]);
            }
            let plays = |t: &Tracker, i: usize| {
                pv_forget();
                watch(t, &views[i], &book);
                decide(t, &views[i], &book).turn
            };
            let both: [RawTurn; 2] = [plays(&t[0], 0), plays(&t[1], 1)];
            if views[0].enemy.is_none() {
                let hp = risks(&t[0]).expect("no price of the moves");
                let may = (0..GOS).filter(|g| hp[*g] < 1000.0).count();
                if may == 1 {
                    // (a dash or a stun holds us: where we stand is priced all the same)
                    held += 1;
                    assert_eq!(hp[0], 0.0, "{map}, tick {}", s.tick);
                }
                let mut bare = t[0].clone();
                bare.dark = None;
                let (ours, without) = (go_of(&both[0]), go_of(&plays(&bare, 0)));
                let air = in_the_air(&t[0], &s);
                hidden += 1;
                changed += (ours != without) as i32;
                saved += hp[without] + air[without] as f32 - hp[ours] - air[ours] as f32;
            }
            last = both.map(Some);
            e.step_events(&mut s, &both, &mut events);
        }
        println!("{map}: {hidden} turns out of sight, {changed} with another move than without the rule, {saved:.1} hp saved; held on {held}");
        assert!(hidden > 30 && changed > 0 && held > 0, "{map}: {hidden} hidden turns, {changed} changed, held on {held}");
        assert!(saved > 0.0, "{map}: the moves by the rule save {saved:.1} hp");
    }
}
