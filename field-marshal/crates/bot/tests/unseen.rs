//! `Tracker::unseen_deeds`: what the tracker makes of an opponent that comes into view.

use marshal::tracker::{Sync, Tracker};
use serde_json::Value;
use victris_engine::events::visible_events;
use victris_engine::map::PadKind;
use victris_engine::observe::View;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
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

/// `healing`: the other, hurt, steps onto a health pad and out of our sight with the same step. The pad must not be believed
/// used up with nothing gained from it; and when we see the pad empty, it has healed.
#[test]
fn what_a_pad_gives_out_of_sight_is_not_lost() {
    use victris_engine::geom::{add, DIR_VEC};
    use victris_engine::observe::can_see;
    for map in ["columns-21", "pillars-21", "arena-21"] {
        let e = Engine::shipped(map);
        let sees = |a, b| can_see(&e.rules, &e.map, a, b);
        let floor: Vec<_> = e.map.floor_tiles().collect();
        let (n, pad) = e.map.pads.iter().enumerate().find(|(_, p)| p.kind == PadKind::Health).map(|(n, p)| (n, p.pos)).unwrap();
        // a tile next to the pad, and one of ours that sees it but not the pad
        let Some((from, me)) = (0..8).map(|d| add(pad, DIR_VEC[d])).filter(|f| floor.contains(f))
            .find_map(|f| floor.iter().find(|m| sees(**m, f) && !sees(**m, pad)).map(|m| (f, *m))) else { continue };
        let onto = (0..8u8).find(|d| add(from, DIR_VEC[*d as usize]) == pad).unwrap();
        let mut t = Tracker::for_engine(e.clone(), 0, 3);
        (t.unseen_deeds, t.healing) = (true, true);
        let mut s = e.new_match(3);
        while s.tick < 40 {
            t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
            e.step(&mut s, &[RawTurn::IDLE; 2]);
        }
        (s.fighters[0].pos, s.fighters[1].pos, s.fighters[1].hp) = (me, from, 59);
        t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
        assert_eq!(t.belief.unwrap().fighters[1].hp, 59, "{map}");
        let mut events = Vec::new();
        e.step_events(&mut s, &[RawTurn::IDLE, RawTurn { mv: DirIn::Dir(onto), ..RawTurn::IDLE }], &mut events);
        assert_eq!((s.fighters[1].hp, s.pads[n].available), (91, false), "{map}: it did not take the pad");
        let view = View::from_state(&e, &s, 0);
        assert!(view.enemy.is_none(), "{map}");
        let told: Vec<Value> = visible_events(&e, &s, 0, &events).iter().map(|v| v.to_json(&e)).collect();
        t.observe(&view, &told, Some(RawTurn::IDLE));
        let b = t.belief.unwrap();
        assert!(b.pads[n].available || b.fighters[1].hp == 91, "{map}: the pad is gone and it has {} hp", b.fighters[1].hp);
        // we come to where the pad is in view and the other is not
        e.step(&mut s, &[RawTurn::IDLE; 2]);
        let look = floor.iter().find(|m| sees(**m, pad) && !sees(**m, s.fighters[1].pos)).copied();
        s.fighters[1].pos = floor.iter().copied().find(|p| look.is_none() && !sees(pad, *p) && *p != me).unwrap_or(s.fighters[1].pos);
        s.fighters[0].pos = look.unwrap_or(add(pad, DIR_VEC[(0..8).find(|d| floor.contains(&add(pad, DIR_VEC[*d])) && !sees(add(pad, DIR_VEC[*d]), s.fighters[1].pos)).unwrap()]));
        t.observe(&View::from_state(&e, &s, 0), &[], Some(RawTurn::IDLE));
        let b = t.belief.unwrap();
        assert_eq!((b.fighters[1].hp, b.pads[n].available), (91, false), "{map}: a pad seen empty");
    }
}

/// The opponent steps into view and fires in the same tick, and a pillar covers the shot: we are told of the attack, so
/// the hit a tick later is no surprise. (Training game 995032, tick 9.)
#[test]
fn a_shot_heard_but_not_seen_flies_on() {
    const S: u8 = 4;
    const SW: u8 = 5;
    let e = Engine::shipped("pillars-21");
    let gun = e.rules.attack_index("ranged").unwrap();
    for heard in [false, true] {
        let mut t = Tracker::for_engine(e.clone(), 1, 7);
        t.heard_shot = heard;
        let mut s = e.new_match(7);
        s.fighters[0].pos = [11, 12];
        s.fighters[1].pos = [9, 8];
        let (mut events, mut last, mut found) = (Vec::new(), None, Vec::new());
        let plan = [
            [RawTurn::step(SW).with_attack(gun, [9, 8]), RawTurn::step(S)],
            [RawTurn::IDLE; 2],
        ];
        for k in 0..=plan.len() {
            let view = View::from_state(&e, &s, 1);
            let told: Vec<Value> = visible_events(&e, &s, 1, &events).iter().map(|v| v.to_json(&e)).collect();
            found.push(t.observe(&view, &told, last));
            if k == 1 {
                assert!(view.enemy.is_some() && view.projectiles.is_empty(), "the shot is to be out of sight");
                assert_eq!(t.belief.unwrap().projectiles(), if heard { s.projectiles() } else { &[] });
            }
            if let Some(turns) = plan.get(k) {
                last = Some(turns[1]);
                e.step_events(&mut s, turns, &mut events);
            }
        }
        assert!(s.fighters[1].hp < e.rules.max_hp, "the shot is to hit");
        // (a hit is made out from the damage alone as well, but only once it has happened)
        assert_eq!(found[2], if heard { Sync::Exact } else { Sync::Relaxed });
    }
}

#[test]
fn a_shot_that_met_a_wall_tells_where_it_was_fired() {
    // songbird's step to [9, 12] with a shot past the corner at [7, 10], foot-soldier's loss of Dec 23 on columns at tick 498:
    // the shot came into view when it had turned at that wall, and the bot still put the other a tile or two away
    let e = Engine::shipped("columns-21");
    let mut t = Tracker::for_engine(e.clone(), 0, 1);
    t.shot_origin = true;
    let mut s = e.new_match(1);
    s.tick = 30;
    (s.fighters[0].pos, s.fighters[1].pos) = ([11, 9], [10, 12]);
    let stay = RawTurn::IDLE;
    let gun = e.rules.attack_index("ranged").unwrap();
    let shot = RawTurn { mv: DirIn::Dir(6), attack: AttackIn::Named { attack: gun, target: TargetIn::Tile([5, 7]) }, ..stay };
    let (mut events, mut last) = (Vec::new(), None);
    for turns in [[RawTurn { mv: DirIn::Dir(7), ..stay }, stay], [stay, shot], [stay; 2]] {
        let view = View::from_state(&e, &s, 0);
        let told: Vec<Value> = visible_events(&e, &s, 0, &events).iter().map(|v| v.to_json(&e)).collect();
        t.observe(&view, &told, last);
        assert_eq!(view.enemy.is_some(), s.tick == 30, "tick {}", s.tick);
        if s.tick == 32 {
            assert_eq!((view.projectiles[0].origin, view.projectiles[0].bounces_left), ([8, 10], 0));
            let open: Vec<_> = (0..e.map.w * e.map.h).filter(|i| t.possible[*i as usize]).map(|i| [i % e.map.w, i / e.map.w]).collect();
            assert_eq!(open, [[9, 12]]);
            assert_eq!(t.belief.unwrap().fighters[1].pos, [9, 12]);
        }
        last = Some(turns[0]);
        e.step_events(&mut s, &turns, &mut events);
    }
    assert_eq!(s.tick, 33);
}

#[test]
fn a_hit_by_a_shot_we_never_saw_is_no_mismatch() {
    // the other fired from behind a pillar and stepped out: its shot turned at a wall and hit us within a tick, never in view when a tick began
    let e = Engine::shipped("pillars-21");
    let gun = e.rules.attack_index("ranged").unwrap();
    let mut before = e.new_match(1);
    before.tick = 30;
    (before.fighters[0].pos, before.fighters[1].pos) = ([11, 16], [9, 9]);
    let stay = [RawTurn::IDLE; 2];
    // the shot as it would be a tick after it was fired from [x, y] at each tile there is: the first one that we can't see and that hits us next
    let tiles = || (0..e.map.w * e.map.h).map(|i| [i % e.map.w, i / e.map.w]).filter(|p| !e.map.is_wall(*p));
    let (seen, events) = tiles().flat_map(|from| tiles().map(move |at| (from, at))).filter(|(from, at)| from != at).find_map(|(from, at)| {
        let mut s = before;
        s.fighters[1].pos = from;
        let shot = RawTurn { attack: AttackIn::Named { attack: gun, target: TargetIn::Tile(at) }, ..RawTurn::IDLE };
        e.step(&mut s, &[RawTurn::IDLE, shot]);
        s.fighters[1].pos = [9, 9];
        let hidden = View::from_state(&e, &s, 0);
        if s.fighters[0].hp < 100 || s.n_projectiles == 0 || !hidden.projectiles.is_empty() || hidden.enemy.is_none() { return None; }
        let (mut next, mut events) = (s, Vec::new());
        e.step_events(&mut next, &stay, &mut events);
        (next.fighters[0].hp < s.fighters[0].hp).then_some((s, events))
    }).expect("a shot round a corner");
    let mut t = Tracker::for_engine(e.clone(), 0, 1);
    t.observe(&View::from_state(&e, &seen, 0), &[], None);
    let mut next = seen;
    e.step(&mut next, &stay);
    let view = View::from_state(&e, &next, 0);
    let told: Vec<Value> = visible_events(&e, &next, 0, &events).iter().map(|v| v.to_json(&e)).collect();
    assert_eq!((t.observe(&view, &told, Some(RawTurn::IDLE)), t.belief.unwrap().fighters[0].hp), (Sync::Relaxed, next.fighters[0].hp));
}
