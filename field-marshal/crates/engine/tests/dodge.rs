//! `dodge::ways_past`: which ways of using its feet get a fighter past the shots it sees, against the engine played out.

use victris_engine::dice::Rng;
use victris_engine::dodge::{feet, ways_out, ways_past};
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};

const DEEP: usize = 9;

/// Is fighter `f` hit from `s` on, its first turn being `t` and then standing, the other standing?
fn hit(e: &Engine, s: &State, f: usize, t: RawTurn) -> bool {
    let (mut v, mut events) = (*s, Vec::new());
    for k in 0..DEEP {
        let mut pair = [RawTurn::IDLE; 2];
        pair[f] = if k == 0 { t } else { RawTurn::IDLE };
        e.step_events(&mut v, &pair, &mut events);
        if events.iter().any(|v| matches!(v, Event::Hit { target, .. } if *target as usize == f + 1)) {
            return true;
        }
        if v.result.is_some() || v.n_projectiles == 0 {
            break;
        }
    }
    false
}

/// Can it stay unhurt from `s` on, standing until it makes one step or one dash at most?
fn stays_unhurt(e: &Engine, s: &State, f: usize) -> bool {
    let (mut v, mut events) = (*s, Vec::new());
    for _ in 0..DEEP {
        if !hit(e, &v, f, RawTurn::IDLE) || (0..8).any(|d| !hit(e, &v, f, RawTurn::step(d)) || !hit(e, &v, f, RawTurn { dash: DirIn::Dir(d), ..RawTurn::IDLE })) {
            return true;
        }
        e.step_events(&mut v, &[RawTurn::IDLE; 2], &mut events);
        if events.iter().any(|v| matches!(v, Event::Hit { target, .. } if *target as usize == f + 1)) {
            return false;
        }
    }
    true
}

#[test]
fn the_ways_past_a_shot_are_the_engines() {
    let mut rng = Rng::new(5);
    for map in ["columns-21", "pillars-21", "arena-21"] {
        let e = Engine::shipped(map);
        let gun = e.rules.attack_index("ranged").unwrap();
        let floor: Vec<[i32; 2]> = e.map.floor_tiles().collect();
        let (mut asked, mut wrong, mut into, mut shut, mut free) = (0, 0, 0, 0, 0);
        while asked < 400 {
            // a shot on its way for a tick or two at one that stands somewhere near its line, its step and dash ready or not
            let mut s = e.new_match(3);
            (s.fighters[0].pos, s.fighters[1].pos) = (floor[rng.below(floor.len())], floor[rng.below(floor.len())]);
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            if a == b || (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) > 7 {
                continue;
            }
            let aim = [b[0] + rng.below(5) as i32 - 2, b[1] + rng.below(5) as i32 - 2];
            if aim == a {
                continue;
            }
            s.fighters[1].cd_move = rng.below(3) as i32;
            s.fighters[1].cd_dash = [0, rng.below(12) as i32][rng.below(2)];
            let fire = RawTurn { attack: AttackIn::Named { attack: gun, target: TargetIn::Tile(aim) }, ..RawTurn::IDLE };
            e.step(&mut s, &[fire, RawTurn::IDLE]);
            if rng.below(2) == 1 {
                e.step(&mut s, &[RawTurn::IDLE; 2]);
            }
            let me = s.fighters[1];
            if s.fighters[1].hp < e.rules.max_hp || !s.projectiles().iter().any(|p| can_see(&e.rules, &e.map, me.pos, p.pos)) {
                continue;
            }
            asked += 1;
            let said = ways_past(&e, &s, 1, true);
            let turns: Vec<RawTurn> = std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(|d| RawTurn { dash: DirIn::Dir(d), ..RawTurn::IDLE })).collect();
            let real: Vec<bool> = turns.iter().map(|t| {
                let (mut v, mut events) = (s, Vec::new());
                e.step_events(&mut v, &[RawTurn::IDLE, *t], &mut events);
                !events.iter().any(|v| matches!(v, Event::Hit { target: 2, .. })) && stays_unhurt(&e, &v, 1)
            }).collect();
            assert!(turns.iter().enumerate().all(|(i, t)| feet(t) == i));
            // (none: all of them get it past, or none does)
            let same = match said {
                Some(out) => out[..] == real[..],
                None => real.iter().all(|r| *r) || real.iter().all(|r| !*r),
            };
            wrong += !same as u32;
            shut += real.iter().any(|r| !*r) as u32;
            free += said.is_none() as u32;
            // where it is missed as it stands, the older rule says nothing
            if !hit(&e, &s, 1, RawTurn::IDLE) {
                assert_eq!(ways_out(&e, &s, 1), None);
                into += said.is_some() as u32;
            }
        }
        println!("{map}: {asked} positions, {wrong} not as the engine; in {shut} some ways are hit, {into} of them only by moving into the line; {free} with nothing to say");
        assert!(wrong * 100 <= asked, "{map}: {wrong} of {asked} not as the engine plays them");
        assert!(into > 20, "{map}: only {into} times a line to stay out of");
    }
}
