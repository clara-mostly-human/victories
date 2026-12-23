//! A fighter reads only what it knows (`pvnet::Known`, `encode_known`): out of sight nothing of
//! where the other is, how it is, or what it has fired reaches the network's inputs, in the
//! lessons (`GameLog::samples_known`) or in the search (`PvConfig::known`).

use victris_engine::azdata::{GameLog, TickLog};
use victris_engine::observe::can_see;
use victris_engine::pvnet::{encode, encode_known, Inputs, Known, PvNet, CLASSES};
use victris_engine::pvsearch::{outcome, PvConfig, Search};
use victris_engine::rules::AttackKind;
use victris_engine::{Engine, RawTurn};

fn open_tiles(e: &Engine) -> Vec<[i32; 2]> {
    (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).filter(|p| !e.map.is_wall(*p)).collect()
}

fn same(a: &Inputs, b: &Inputs) -> bool {
    a.n == b.n && a.idx[..a.n] == b.idx[..b.n] && a.val[..a.n] == b.val[..b.n]
}

#[test]
fn in_sight_it_is_the_plain_reading() {
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let open = open_tiles(&e);
        let mut s = e.new_match(3);
        let a = s.fighters[0].pos;
        let b = *open.iter().find(|b| **b != a && can_see(&e.rules, &e.map, a, **b)).unwrap();
        s.fighters[1].pos = b;
        let k = Known::start(&e, &s);
        assert_eq!(k.age, 0);
        for x in 0..2 {
            let (mut plain, mut known) = (Inputs::default(), Inputs::default());
            encode(&e, &s, x, &mut plain);
            encode_known(&e, &s, x, &k, &mut known);
            assert!(same(&plain, &known), "{map}: fighter {x}");
        }
    }
}

/// Wherever a hidden opponent stands, whatever its health, and whether or not it has fired a
/// shot we cannot see, our inputs are the same; and they do change with what we last saw.
#[test]
fn a_hidden_opponent_changes_nothing() {
    for map in ["columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap() as u8;
        let open = open_tiles(&e);
        let start = e.new_match(5);
        let a = start.fighters[0].pos;
        let hidden: Vec<[i32; 2]> = open.iter().copied().filter(|b| *b != a && !can_see(&e.rules, &e.map, a, *b)).collect();
        assert!(hidden.len() > 50);
        let mut seen = start.fighters;
        seen[1].pos = hidden[7];
        let k = Known { seen, age: 5, believed: false };
        let mut first = Inputs::default();
        let (mut tried, mut shots) = (0, 0);
        for (n, b) in hidden.iter().enumerate().step_by(9) {
            let mut s = start;
            s.fighters[1].pos = *b;
            s.fighters[1].hp -= (n % 60) as i32;
            if n % 2 == 1 {
                // a shot of theirs, fired where we do not see it leave or fly
                let away = [b[0] + (b[0] - a[0]).signum() * 30, b[1] + (b[1] - a[1]).signum() * 30];
                let mut t = s;
                e.step(&mut t, &[RawTurn::IDLE, RawTurn::IDLE.with_attack(gun, away)]);
                let unseen = t.projectiles().iter().all(|p| !can_see(&e.rules, &e.map, a, p.pos));
                if t.fighters[0].pos == a && t.fighters[1].pos == *b && unseen {
                    t.tick = s.tick;
                    s = t;
                    shots += 1;
                }
            }
            let mut x = Inputs::default();
            encode_known(&e, &s, 0, &k, &mut x);
            if tried == 0 {
                first = Inputs { n: x.n, n0: x.n0, n1: x.n1, n2: x.n2, idx: x.idx, val: x.val };
            }
            assert!(same(&first, &x), "{map}: the inputs changed with the hidden opponent on {b:?}");
            tried += 1;
        }
        assert!(tried > 5 && shots > 0, "{map}: {tried} tiles tried, {shots} with an unseen shot");
        // what was last seen, and how long ago, does reach the inputs
        let mut s = start;
        s.fighters[1].pos = hidden[0];
        let mut other = Inputs::default();
        encode_known(&e, &s, 0, &Known { seen, age: 9, believed: false }, &mut other);
        assert!(!same(&first, &other), "{map}: the ticks since the last sighting are an input");
        let mut moved = seen;
        moved[1].pos = hidden[40];
        encode_known(&e, &s, 0, &Known { seen: moved, age: 5, believed: false }, &mut other);
        assert!(!same(&first, &other), "{map}: where the opponent was last seen is an input");
    }
}

/// The lessons carry what was known: from the start the fighters have not met, and every
/// hidden tick is one tick older; a tick in sight is age 0 with the fighters as they are.
#[test]
fn lessons_carry_what_was_known() {
    let e = Engine::shipped("columns-21");
    let mut s = e.new_match(11);
    let mut ticks = Vec::new();
    while s.result.is_none() {
        ticks.push(TickLog { turns: [RawTurn::IDLE; 2], q: None, pol: Some([[1u8; CLASSES]; 2]), guess: [None; 2] });
        e.step(&mut s, &[RawTurn::IDLE; 2]);
    }
    let z = outcome(&s).unwrap() as i8;
    let log = GameLog { seed: 11, z, ticks };
    let mut out = Vec::new();
    assert!(log.samples_known(&e, &mut out));
    assert!(out.len() > 20);
    for (t, r) in out.iter().enumerate() {
        let k = r.known.unwrap();
        let sees = can_see(&e.rules, &e.map, r.s.fighters[0].pos, r.s.fighters[1].pos);
        assert_eq!(k.age == 0, sees);
        if sees {
            assert_eq!(k.seen, r.s.fighters);
        } else if t > 0 {
            let before = out[t - 1].known.unwrap();
            assert_eq!(k.age, before.age + 1);
            assert_eq!(k.seen, before.seen);
        } else {
            assert_eq!(k.age, 1);
        }
    }
    let mut plain = Vec::new();
    assert!(log.samples(&e, &mut plain));
    assert!(plain.iter().all(|r| r.known.is_none()));
}

/// The search runs from a hidden root on what is known there, and with the switch off it is
/// the search it was.
#[test]
fn the_search_runs_on_what_is_known() {
    let e = Engine::shipped("columns-21");
    let net = PvNet::blank("columns-21", 64, 32, 7);
    let s = e.new_match(2);
    assert!(!can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos));
    let mut plain = Search::new(&e, &net, PvConfig::default());
    plain.iterate(&s, 300);
    let mut again = Search::new(&e, &net, PvConfig { known: false, ..PvConfig::default() });
    again.iterate(&s, 300);
    assert_eq!(plain.root(), again.root());
    let mut known = Search::new(&e, &net, PvConfig { known: true, ..PvConfig::default() });
    known.root_known = Some(Known { seen: s.fighters, age: 3, believed: false });
    known.iterate(&s, 300);
    assert_eq!(known.root()[0].iter().map(|a| a.1).sum::<u32>(), 300);
}

/// A fighter's guess at the hidden other is kept in the lesson file, and the lessons on what
/// was believed put the other there, read as a position; the lessons on what was known do not.
#[test]
fn lessons_on_what_was_believed_stand_the_other_on_the_guess() {
    let e = Engine::shipped("columns-21");
    let mut s = e.new_match(11);
    let open = open_tiles(&e);
    let mut ticks = Vec::new();
    while s.result.is_none() {
        // fighter 0 guesses a tile it cannot see; fighter 1 has no guess
        let a = s.fighters[0].pos;
        let sees = can_see(&e.rules, &e.map, a, s.fighters[1].pos);
        let guess = if sees { None } else { open.iter().copied().find(|b| *b != a && !can_see(&e.rules, &e.map, a, *b)) };
        ticks.push(TickLog { turns: [RawTurn::IDLE; 2], q: None, pol: Some([[1u8; CLASSES]; 2]), guess: [guess, None] });
        e.step(&mut s, &[RawTurn::IDLE; 2]);
    }
    let log = GameLog { seed: 11, z: outcome(&s).unwrap() as i8, ticks };
    let mut bytes = Vec::new();
    log.write(&mut bytes);
    let back = GameLog::read_all(&bytes);
    assert_eq!(back.len(), 1);
    assert!(back[0].ticks.iter().zip(log.ticks.iter()).all(|(a, b)| a.guess == b.guess && a.turns == b.turns));
    assert!(log.ticks.iter().any(|t| t.guess[0].is_some()));
    let (mut believed, mut known) = (Vec::new(), Vec::new());
    assert!(back[0].samples_believed(&e, &mut believed));
    assert!(back[0].samples_known(&e, &mut known));
    let mut checked = 0;
    for ((b, k), t) in believed.iter().zip(known.iter()).zip(log.ticks.iter()) {
        let (b, k) = (b.known.unwrap(), k.known.unwrap());
        assert!(!k.believed);
        assert_eq!(b.age, k.age);
        if let Some(p) = t.guess[0] {
            assert!(b.believed);
            assert_eq!(b.seen[1].pos, p);
            assert_eq!(b.seen[0].pos, k.seen[0].pos);
            checked += 1;
        }
    }
    assert!(checked > 20);
}
