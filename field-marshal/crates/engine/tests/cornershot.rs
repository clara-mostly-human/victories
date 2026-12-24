//! Shots past a corner: a fighter that cannot be seen can still be hit, `MapData::shot_aim`
//! names the aim that does it, and the learned search's turn list offers that shot when asked
//! to (`pvnet::turns_full`).

use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::pvnet::{turns_full, turns_with};
use victris_engine::rules::AttackKind;
use victris_engine::turn::AttackIn;
use victris_engine::{Engine, RawTurn};

fn open_tiles(e: &Engine) -> Vec<[i32; 2]> {
    (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).filter(|p| !e.map.is_wall(*p)).collect()
}

/// Every aim `shot_aim` gives for a tile out of sight lands, in the engine itself, on a fighter
/// standing there; and a tile in sight is aimed at directly.
#[test]
fn the_aim_past_a_corner_hits_in_the_engine() {
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap() as u8;
        let open = open_tiles(&e);
        let (mut past, mut hit) = (0, 0);
        for a in open.iter() {
            for b in open.iter().filter(|b| *b != a && chebyshev(*a, **b) <= e.rules.sight_radius) {
                let seen = can_see(&e.rules, &e.map, *a, *b);
                let aim = e.map.shot_aim(*a, *b);
                if seen {
                    assert_eq!(aim, Some(*b), "{map}: {a:?} sees {b:?}, so the aim is the tile itself");
                    continue;
                }
                let Some(aim) = aim else { continue };
                assert_ne!(aim, *b, "{map}: {a:?} cannot see {b:?}, so the aim is off its centre");
                past += 1;
                // every 7th pair is played out in the engine (all of them takes minutes)
                if past % 7 != 0 {
                    continue;
                }
                let mut s = e.new_match(1);
                s.fighters[0].pos = *a;
                s.fighters[1].pos = *b;
                let before = s.fighters[1].hp;
                e.step(&mut s, &[RawTurn::IDLE.with_attack(gun, aim), RawTurn::IDLE]);
                for _ in 0..8 {
                    if s.fighters[1].hp < before || s.result.is_some() {
                        break;
                    }
                    e.step(&mut s, &[RawTurn::IDLE; 2]);
                }
                assert!(s.fighters[1].hp < before, "{map}: the shot from {a:?} aimed at {aim:?} did not hit the fighter on {b:?}");
                hit += 1;
            }
        }
        assert!(past > 1000 && hit > 100, "{map}: {past} pairs past a corner, {hit} played");
    }
}

/// Every aim `shot_aim_off_wall` gives lands, in the engine itself, on a fighter standing on a
/// tile no straight shot reaches.
#[test]
fn the_aim_off_a_wall_hits_in_the_engine() {
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap() as u8;
        let open = open_tiles(&e);
        let (mut off_wall, mut hit) = (0, 0);
        for a in open.iter() {
            for b in open.iter().filter(|b| *b != a && chebyshev(*a, **b) <= e.rules.sight_radius) {
                if e.map.shot_aim(*a, *b).is_some() {
                    continue;
                }
                let Some(aim) = e.map.shot_aim_off_wall(*a, *b, 2) else { continue };
                off_wall += 1;
                // every 11th pair is played out in the engine
                if off_wall % 11 != 0 {
                    continue;
                }
                let mut s = e.new_match(1);
                s.fighters[0].pos = *a;
                s.fighters[1].pos = *b;
                let before = s.fighters[1].hp;
                e.step(&mut s, &[RawTurn::IDLE.with_attack(gun, aim), RawTurn::IDLE]);
                for _ in 0..40 {
                    if s.fighters[1].hp < before || s.result.is_some() {
                        break;
                    }
                    e.step(&mut s, &[RawTurn::IDLE; 2]);
                }
                assert!(s.fighters[1].hp < before, "{map}: the shot from {a:?} aimed at {aim:?} did not come off a wall onto the fighter on {b:?}");
                hit += 1;
            }
        }
        assert!(off_wall > 1000 && hit > 100, "{map}: {off_wall} pairs off a wall, {hit} played");
    }
}

/// The turn list offers the shot past a corner only when asked to, standing or after a step,
/// and never without a ray that reaches.
#[test]
fn the_turn_list_offers_it_only_when_asked() {
    let e = Engine::shipped("columns-21");
    let open = open_tiles(&e);
    let (mut buf, mut plain) = (Vec::new(), Vec::new());
    // aimed attacks (the repulsor after a dash, which has no aim, is on offer from farther off)
    let shots = |list: &Vec<RawTurn>| list.iter().filter(|t| matches!(t.attack, AttackIn::Named { target: victris_engine::turn::TargetIn::Tile(_), .. })).count();
    let (mut offered, mut stepped, mut walled) = (0, 0, 0);
    for a in open.iter().step_by(3) {
        for b in open.iter().filter(|b| *b != a && chebyshev(*a, **b) <= e.rules.sight_radius) {
            if can_see(&e.rules, &e.map, *a, *b) {
                continue;
            }
            let mut s = e.new_match(1);
            s.fighters[0].pos = *a;
            s.fighters[1].pos = *b;
            turns_with(&e, &s, 0, &[None; 3], &mut plain);
            assert_eq!(shots(&plain), 0, "out of sight: no aimed attack without the switch");
            turns_full(&e, &s, 0, &[None; 3], 1, &mut buf);
            for t in buf.iter() {
                let AttackIn::Named { target: victris_engine::turn::TargetIn::Tile(aim), .. } = t.attack else { continue };
                // the tile the shot is fired from: the fighter's own, or the one its step reaches
                let mut next = s;
                e.step(&mut next, &[RawTurn { attack: AttackIn::None, ..*t }, RawTurn::IDLE]);
                let from = next.fighters[0].pos;
                assert_eq!(e.map.shot_aim(from, *b), Some(aim), "the aim offered from {from:?} at {b:?}");
                offered += 1;
                stepped += (from != *a) as u32;
            }
            let standing = |list: &Vec<RawTurn>| list.iter().find_map(|t| match t.attack {
                AttackIn::Named { target: victris_engine::turn::TargetIn::Tile(aim), .. } if t.mv == RawTurn::IDLE.mv && t.dash == RawTurn::IDLE.dash => Some(aim),
                _ => None,
            });
            if e.map.shot_aim(*a, *b).is_some() {
                assert!(standing(&buf).is_some(), "a standing shot from {a:?} at {b:?}");
            } else {
                // no straight ray: the standing shot comes only with the shots off a wall, and is that aim
                assert_eq!(standing(&buf), None, "no straight ray from {a:?} to {b:?}");
                turns_full(&e, &s, 0, &[None; 3], 2, &mut buf);
                let aim = e.map.shot_aim_off_wall(*a, *b, 2);
                assert_eq!(standing(&buf), aim, "the shot off a wall from {a:?} at {b:?}");
                walled += aim.is_some() as u32;
            }
        }
    }
    assert!(offered > 500 && stepped > 100 && walled > 100, "{offered} shots offered, {stepped} after a step, {walled} off a wall");
}

/// With `corner` 3 the list also has the frost burst at a fighter out of sight, at most one for each
/// tile it is thrown from: the rules take it, and its blast takes in the fighter.
#[test]
fn a_frost_burst_beside_a_fighter_out_of_sight_takes_it_in() {
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let open = open_tiles(&e);
        let (mut more, mut fewer) = (Vec::new(), Vec::new());
        let (mut standing, mut stepped, mut beside) = (0, 0, 0);
        for a in open.iter().step_by(3) {
            for b in open.iter().filter(|b| *b != a && chebyshev(*a, **b) <= 9) {
                let mut s = e.new_match(1);
                (s.fighters[0].pos, s.fighters[1].pos) = (*a, *b);
                turns_full(&e, &s, 0, &[None; 3], 3, &mut more);
                turns_full(&e, &s, 0, &[None; 3], 2, &mut fewer);
                let thrown: Vec<RawTurn> = more.iter().filter(|t| !fewer.contains(t)).copied().collect();
                assert_eq!(more.len(), fewer.len() + thrown.len());
                if can_see(&e.rules, &e.map, *a, *b) {
                    assert!(thrown.is_empty(), "{map}: {a:?} sees {b:?}");
                    continue;
                }
                let mut from_all = Vec::new();
                for t in thrown {
                    let AttackIn::Named { attack, target: victris_engine::turn::TargetIn::Tile(aim) } = t.attack else { panic!("{t:?} has no aim") };
                    assert!(matches!(e.rules.attacks[attack as usize].kind, AttackKind::Area { .. }));
                    let mut next = s;
                    e.step(&mut next, &[t, RawTurn::IDLE]);
                    let from = next.fighters[0].pos;
                    assert!(next.n_areas == 1 && next.areas[0].pos == aim, "{map}: the engine does not take {t:?} at {b:?}");
                    assert!(e.map.has_line_of_sight(from, aim) && e.map.in_blast(aim, 1, *b), "{map}: from {from:?} at {aim:?} for {b:?}");
                    assert!(aim == *b || !e.map.has_line_of_sight(from, *b) || chebyshev(from, *b) > 7, "{map}: {b:?} itself is in view from {from:?}");
                    assert!(!from_all.contains(&from));
                    from_all.push(from);
                    if from == *a { standing += 1 } else { stepped += 1 }
                    beside += (aim != *b) as u32;
                }
            }
        }
        println!("{map}: {standing} thrown standing, {stepped} after a step, {beside} beside the other's tile");
        assert!(standing > 300 && stepped > 300 && beside > 300);
    }
}

/// Every step, dash and standing still, each with every attack, at drawn positions: with `REACH` and `WHOLE` the list has a turn
/// with the frost at the other's tile exactly where the engine takes it, a dash has attacks at one out of sight exactly where it
/// brings that one into view, all of them ones the engine takes and that reach its tile, and the step onto the other's tile finds it with the repulsor whether it leaves or stays.
#[test]
fn the_whole_list_is_what_the_engine_takes() {
    use victris_engine::pvnet::{REACH, WHOLE};
    use victris_engine::turn::{DirIn, TargetIn};
    for map in ["columns-21", "pillars-21", "arena-21"] {
        let e = Engine::shipped(map);
        let kind = |want: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| want(&a.kind)).unwrap() as u8;
        let (frost, ring) = (kind(|k| matches!(k, AttackKind::Area { .. })), kind(|k| matches!(k, AttackKind::Burst { .. })));
        let open = open_tiles(&e);
        let mut list = Vec::new();
        let (mut thrown, mut nearer, mut dashed, mut followed, mut stayed) = (0u32, 0u32, 0u32, 0u32, 0u32);
        for a in open.iter().step_by(5) {
            for b in open.iter().step_by(2).filter(|b| *b != a && chebyshev(*a, **b) <= 11) {
                let mut s = e.new_match(1);
                (s.fighters[0].pos, s.fighters[1].pos) = (*a, *b);
                let sees = can_see(&e.rules, &e.map, *a, *b);
                turns_full(&e, &s, 0, &[None; 3], 3 + REACH + WHOLE, &mut list);
                assert!((1..list.len()).all(|i| !list[..i].contains(&list[i])), "{map}: {a:?} {b:?}: a turn twice on the list");
                for k in 0..17u8 {
                    let go = match k { 0 => RawTurn::IDLE, 1..=8 => RawTurn::step(k - 1), _ => RawTurn::dash(k - 9) };
                    if (1..=8).contains(&k) && e.map.step_blocked(*a, k - 1) {
                        continue;
                    }
                    let mut next = s;
                    e.step(&mut next, &[go, RawTurn::IDLE]);
                    let from = next.fighters[0].pos;
                    if sees {
                        let throw = go.with_attack(frost, *b);
                        let mut next = s;
                        e.step(&mut next, &[throw, RawTurn::IDLE]);
                        // (the step onto its tile leaves us where we are if it stays: the throw then is the one without a step)
                        let onto = go.mv != DirIn::None && chebyshev(*a, *b) == 1 && from == *a;
                        assert_eq!(next.n_areas == 1, list.contains(&throw) || onto, "{map}: {throw:?} from {a:?} at {b:?}");
                        (thrown, nearer) = (thrown + next.n_areas as u32, nearer + (next.n_areas == 1 && chebyshev(*a, *b) > 7) as u32);
                    } else if go.dash != DirIn::None {
                        let shot = list.iter().any(|t| t.dash == go.dash && matches!(t.attack, AttackIn::Named { attack, target: TargetIn::Tile(_) } if attack != frost));
                        assert_eq!(shot, can_see(&e.rules, &e.map, from, *b), "{map}: {go:?} from {a:?} at {b:?}");
                        for t in list.iter().filter(|t| t.dash == go.dash) {
                            let AttackIn::Named { attack, target: TargetIn::Tile(aim) } = t.attack else { continue };
                            let mut next = s;
                            e.step(&mut next, &[*t, RawTurn::IDLE]);
                            assert!(next.fighters[0].cd_attack[attack as usize] > 0, "{map}: the engine does not take {t:?} from {a:?} at {b:?}");
                            if attack != frost {
                                assert_eq!(e.map.shot_aim(from, *b).or_else(|| e.map.shot_aim_off_wall(from, *b, 2)), Some(aim), "{map}: from {from:?} at {b:?}");
                            }
                            assert!(shot, "{map}: {t:?} from {a:?} at {b:?}, which stays out of view");
                            dashed += 1;
                        }
                    }
                }
                if chebyshev(*a, *b) == 1 {
                    let Some(dir) = (0..8u8).find(|d| victris_engine::geom::add(*a, victris_engine::geom::DIR_VEC[*d as usize]) == *b && !e.map.step_blocked(*a, *d)) else { continue };
                    let push = RawTurn::step(dir).with_burst(ring);
                    assert!(list.contains(&push) && list.contains(&RawTurn::step(dir)), "{map}: the step from {a:?} onto {b:?}");
                    for away in (0..8u8).filter(|d| !e.map.step_blocked(*b, *d) && victris_engine::geom::add(*b, victris_engine::geom::DIR_VEC[*d as usize]) != *a).map(RawTurn::step).chain([RawTurn::IDLE]) {
                        let mut next = s;
                        e.step(&mut next, &[push, away]);
                        assert!(next.fighters[1].hp < s.fighters[1].hp, "{map}: {push:?} from {a:?} misses {b:?}, which plays {away:?}");
                        if away == RawTurn::IDLE { stayed += 1 } else { followed += 1 }
                    }
                }
            }
        }
        println!("{map}: {thrown} throws, {nearer} of them only by the turn's own way; {dashed} attacks with a dash at one out of sight; {followed} pushes of one that leaves, {stayed} of one that stays");
        assert!(thrown > 1000 && nearer > 100 && followed > 100 && stayed > 20 && (dashed > 200 || map == "arena-21"));
    }
}

/// Where to aim, from every seventh tile at all others, straight and off a wall: the same as on the day the tables were first right, however they are worked out.
#[test]
fn the_aims_stay_what_they_are() {
    let sums = ["arena-21", "columns-21", "pillars-21"].map(|map| {
        let e = Engine::shipped(map);
        let at = |i: i32| [i % e.map.w, i / e.map.w];
        let n = e.map.w * e.map.h;
        let mut sum = 0xcbf2_9ce4_8422_2325u64;
        for (a, b) in (0..n).step_by(7).flat_map(|i| (0..n).map(move |j| (at(i), at(j)))) {
            for aim in [e.map.shot_aim(a, b), e.map.shot_aim_off_wall(a, b, 2)] {
                let aim = aim.map_or(0, |p| (p[0] + 100) as u64 * 1000 + (p[1] + 100) as u64);
                sum = (sum ^ aim).wrapping_mul(0x100_0000_01b3);
            }
        }
        sum
    });
    assert_eq!(sums, [9583838858057407375, 10628553583247549478, 3024884291987180788]);
}
