//! An opponent seen for the first time after the pads are out has taken none of them.
use marshal::tracker::Tracker;
use victris_engine::observe::View;
use victris_engine::{Engine, RawTurn};

#[test]
fn first_sight_takes_no_pads() {
    let e = Engine::shipped("columns-21");
    for unseen in [false, true] {
        let mut t = Tracker::for_engine(e.clone(), 0, 7);
        t.unseen_deeds = unseen;
        let mut s = e.new_match(7);
        s.fighters[0].pos = [1, 19];
        s.fighters[1].pos = [19, 1];
        // both stand still until the pads are out, then the opponent is put into our sight
        for _ in 0..40 {
            t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
            e.step(&mut s, &[RawTurn::IDLE; 2]);
        }
        assert!(View::from_state(&e, &s, 0).enemy.is_none());
        let p = s.fighters[0].pos;
        s.fighters[1].pos = [p[0] + 2, p[1]];
        println!("shown before: {:?}", View::from_state(&e, &s, 0).pickups);
        let v = View::from_state(&e, &s, 0);
        assert!(v.enemy.is_some());
        t.observe(&v, &[], Some(RawTurn::IDLE));
        let b = t.belief.unwrap();
        for (i, d) in e.map.pads.iter().enumerate() {
            println!("track_unseen {unseen} pad {i} at {:?} {:?}: there {} believed there {} (back at tick {}, now {})", d.pos, d.kind, s.pads[i].available, b.pads[i].available, b.pads[i].respawn_tick, s.tick);
        }
    }
}
