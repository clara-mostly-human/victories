//! Batches that threads on the processor's cores make for a network somewhere else (`cores`): against the same work done one position
//! after another, in whole searches, and where the network stays silent or fails. Here the network is on the threads' own cores.

mod common;
use common::{adds_up, answered, best, net, tables, MAPS};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::offers::Offers;
use victris_engine::{Engine, State};
use victris_gpusearch::chip::{first_shares, Chip, GAsk, Lost, Room, Slow, NONE, SLOTS};
use victris_gpusearch::cores::{Cores, Nets};
use victris_gpusearch::lines::{Lines, Not, Rules};

/// Positions, how the game stands, turns: the same. Values and shares: as near as half floats go.
#[test]
fn many_threads_say_what_one_says() {
    let room = Room { known: 1 << 18, ..Room::new(20_000) };
    let (nets, engines) = (MAPS.map(net), MAPS.map(Engine::shipped));
    let all = || nets.iter().zip(&engines).map(|(n, e)| (n, tables(e))).collect::<Vec<_>>();
    let (mut one, mut many) = (Slow::new(all(), &room, 256, 0), Cores::new(all(), &room, 256, Box::new(Nets::new(&nets, 256)), 4, 0).unwrap());
    let mut seen = 0;
    for m in [0, 1, 2, 1] {
        let chips: [&mut dyn Chip; 2] = [&mut one, &mut many];
        // (both have the same asked of them: turns of nearly the same share may stand in another order in a list)
        let mut batches: Vec<Vec<GAsk>> = Vec::new();
        let said = chips.map(|c| {
            c.turn_to(m);
            let mut at = c.tables().pack(&engines[m].new_match(3)).unwrap();
            // (as after some 60 ticks, side by side: shots and blasts in the air come from the turns below)
            (at.f[0].px, at.f[0].py, at.f[1].px, at.f[1].py) = (at.f[0].px, at.f[0].py, at.f[0].px + 1, at.f[0].py);
            c.store().0[0] = at;
            c.clear();
            // the root, 256 after it, and 256 after some of these, one place after another
            let mut out = answered(c, 0, &[GAsk { id: 0, from: NONE, code: [0; 2] }]);
            let mut from = 0..1usize;
            for slot in 1..SLOTS {
                let first = out.len();
                let asks: Vec<GAsk> = if batches.len() == SLOTS - 1 { batches[slot - 1].clone() } else { (0..256 - slot * 7).map(|k| {
                    let p = from.start + k * 5 % from.len();
                    let turn = |x: usize| { let l = &out[p].2[x]; l[(k * 31 + x * 17) % l.len()].0 };
                    GAsk { id: (first + k) as u32, from: p as u32, code: [turn(0), turn(1)] }
                }).collect() };
                if batches.len() < slot { batches.push(asks.clone()); }
                let next = answered(c, slot, &asks);
                // (every answer has the shares that its lists begin with)
                let got = c.answers(slot).1[..asks.len()].to_vec();
                for g in got.iter().filter(|g| g.result == 0) { assert_eq!(g.first, first_shares(g, c.store().1), "{g:?}"); }
                from = first..first + next.iter().take_while(|a| a.1 == 0 && !a.2[0].is_empty() && !a.2[1].is_empty()).count().max(1);
                out.extend(next);
            }
            out
        });
        assert_eq!(said[0].len(), said[1].len());
        for (a, b) in said[0].iter().zip(&said[1]) {
            assert_eq!((a.1, a.3), (b.1, b.3));
            assert!((a.0 - b.0).abs() < 4e-3, "{} and {}", a.0, b.0);
            for x in 0..2 {
                assert_eq!(a.2[x].len(), b.2[x].len());
                let mut both = [a.2[x].clone(), b.2[x].clone()];
                both.iter_mut().for_each(|l| l.sort_by_key(|t| t.0));
                for (t, u) in both[0].iter().zip(&both[1]) { assert!(t.0 == u.0 && (t.1 - u.1).abs() < 4e-3, "{t:?} and {u:?}"); }
            }
            seen += 1;
        }
        // the second time on one map every board is known, and nothing that is said of it has changed (above)
        let spared = many.spared();
        println!("{}: {:.0}% of the boards were known", MAPS[m], 100.0 * spared);
        assert!(if seen > 2500 { spared > 0.97 } else { spared < 0.9 }, "{spared}");
    }
    // a chip that keeps none reads every board
    let mut none = Cores::new(all(), &Room::new(20_000), 256, Box::new(Nets::new(&nets, 256)), 4, 0).unwrap();
    for _ in 0..2 { common::first(&mut none, 1, &engines[1].new_match(3)); }
    assert_eq!(none.spared(), 0.0);
}

/// Whole searches: no line is lost, and the lines go where they go when one works alone. Several maps in one store.
#[test]
fn whole_searches() {
    let room = Room { known: 1 << 16, ..Room::new(120_000) };
    let (nets, engines, offers) = (MAPS.map(net), MAPS.map(Engine::shipped), Offers::default());
    let mut nets_there = Nets::new(&nets, 128);
    nets_there.at_once = 128;
    let rules = Rules::new(256, room.positions, room.turns);
    let mut l = Lines::new(Cores::new(nets.iter().zip(&engines).map(|(n, e)| (n, tables(e))).collect(), &room, 128, Box::new(nets_there), 3, 0).unwrap(), &rules);
    for m in [0, 1, 2, 1] {
        let s = engines[m].new_match(7);
        let mut alone = Lines::new(Slow::new(vec![(&nets[m], tables(&engines[m]))], &room, 128, 2), &rules);
        alone.plant(0, &s, &offers).unwrap();
        alone.run(30_000, None, 2, None).unwrap();
        l.plant(m, &s, &offers).unwrap();
        assert_eq!((l.run(30_000, later(), 3, None), l.visits()), (Ok(30_000), 30_000));
        adds_up(&l);
        println!("{}: worth {:.4} and {:.4}, {} positions", MAPS[m], alone.value(), l.value(), l.positions());
        assert!((alone.value() - l.value()).abs() < 0.03);
        // and it goes on after a turn
        let (old, mut s) = (s, s);
        engines[m].step(&mut s, &best(&l.root()));
        assert!(l.advance_to(&engines[m], &old, &s, &offers));
        assert_eq!(l.run(5_000, later(), 3, None), Ok(5_000));
        adds_up(&l);
    }
}

/// A time to end by that is far away, for the runs whose answers do come. Without one the search gives up after 60 ms without an answer, and beside the live bots, at the
/// release's low priority, a thread sometimes waits longer than that for a core. The runs that must be given up have none.
fn later() -> Option<Instant> {
    Some(Instant::now() + Duration::from_secs(20))
}

fn planted_by(f: &mut Lines<Cores>, s: &State, offers: &Offers, by: Option<Instant>) -> Result<(), Not> {
    f.due(by);
    let r = f.plant(0, s, offers);
    f.due(None);
    r
}
/// A tree planted at `s`. Its first batch always has the 60 ms alone, so it is asked for again when they ran out.
fn planted(f: &mut Lines<Cores>, s: &State, offers: &Offers) {
    for _ in 0..20 {
        match planted_by(f, s, offers, None) {
            Ok(()) => return,
            Err(why) => assert!(f.recover(), "{why:?}"),
        }
    }
    panic!("no tree in 20 tries");
}

/// A network that is silent, or fails, ends the search with a word and nothing else; it goes on as before once it is back.
#[test]
fn it_comes_back_after_a_silence_and_after_a_failure() {
    static SILENT: AtomicBool = AtomicBool::new(false);
    static FAILS: AtomicBool = AtomicBool::new(false);
    let (room, waiting) = (Room { known: 1 << 12, ..Room::new(40_000) }, 128);
    let (net, e, offers) = (net("columns-21"), Engine::shipped("columns-21"), Offers::default());
    let mut nets = Nets::new([&net], 64);
    nets.fails = Some(&FAILS);
    let mut f = Lines::new(Cores::new(vec![(&net, tables(&e))], &room, 64, Box::new(nets), 3, 0).unwrap().silent_while(&SILENT), &Rules::new(waiting, room.positions, room.turns));
    let s = e.new_match(5);
    for flag in [&SILENT, &FAILS, &SILENT, &FAILS] {
        planted(&mut f, &s, &offers);
        assert_eq!(f.run(3_000, later(), 3, None), Ok(3_000));
        flag.store(true, Relaxed);
        assert_eq!(f.run(20_000, None, 3, None), Err(Lost));
        assert!(f.visits() >= 3_000 && f.root()[0].len() > 1);
        flag.store(false, Relaxed);
        assert!(f.recover());
    }
    planted(&mut f, &s, &offers);
    assert_eq!(f.run(3_000, later(), 3, None), Ok(3_000));
}

/// The threads get no core, or the Neural Engine never answers: a move ends on time with the tree it has, and so does the next one. What comes in the end is taken in, and
/// nothing is lost by it.
#[test]
fn a_move_ends_on_time_when_no_answer_comes() {
    static SILENT: AtomicBool = AtomicBool::new(false);
    let (room, waiting) = (Room { known: 1 << 12, ..Room::new(60_000) }, 512);
    let (net, e, offers) = (net("columns-21"), Engine::shipped("columns-21"), Offers::default());
    let mut f = Lines::new(Cores::new(vec![(&net, tables(&e))], &room, 64, Box::new(Nets::new([&net], 64)), 2, 0).unwrap().silent_while(&SILENT), &Rules::new(waiting, room.positions, room.turns));
    let s = e.new_match(5);
    let ms = Duration::from_millis;
    for long in [false, true] {
        planted(&mut f, &s, &offers);
        assert_eq!(f.run(8_000, later(), 4, None), Ok(8_000));
        let begun = Instant::now();
        std::thread::scope(|t| {
            t.spawn(|| {
                std::thread::sleep(ms(20));
                SILENT.store(true, Relaxed);
            });
            let n = f.run(u32::MAX, Some(begun + ms(250)), 4, None);
            let took = begun.elapsed();
            assert!(n.is_ok() && took >= ms(250) && took < ms(250 + 60), "{n:?} after {took:?}");
        });
        let (visits, best) = (f.visits(), best(&f.root()));
        assert!(visits >= 8_000);
        let mut next = s;
        e.step(&mut next, &best);
        if !long { SILENT.store(false, Relaxed); }
        let begun = Instant::now();
        f.due(Some(begun + ms(250)));
        // (what was out came after all, or it is given up at the end of the move and the tree with it: another search has to answer)
        assert_eq!(f.advance_to(&e, &s, &next, &offers), !long);
        let n = f.run(u32::MAX, Some(begun + ms(250)), 4, None);
        let took = begun.elapsed();
        assert!(took < ms(250 + 60), "{took:?}");
        assert_eq!(n.is_ok(), !long);
        if !long { assert!(f.visits() > 100 && f.root()[0].len() > 1 && f.root()[1].iter().any(|t| t.1 > 0)); }
        SILENT.store(false, Relaxed);
        assert!(f.recover());
    }
    // where the game went on to a position that the tree does not have, the move is not spent on waiting for it
    planted(&mut f, &s, &offers);
    assert_eq!(f.run(3_000, later(), 4, None), Ok(3_000));
    SILENT.store(true, Relaxed);
    f.run(u32::MAX, Some(Instant::now() + ms(30)), 4, None).unwrap();
    let begun = Instant::now();
    f.due(Some(begun + ms(250)));
    assert!(!f.advance_to(&e, &s, &e.new_match(6), &offers) && begun.elapsed() < ms(120), "{:?}", begun.elapsed());
    // and without a tree the search says that nothing comes when its part of the move is over
    assert!(planted_by(&mut f, &s, &offers, Some(begun + ms(300))).is_err() && begun.elapsed() < ms(300 + 60), "{:?}", begun.elapsed());
    SILENT.store(false, Relaxed);
    assert!(f.recover());
    planted(&mut f, &s, &offers);
    assert_eq!(f.run(3_000, later(), 3, None), Ok(3_000));
}

/// One answer comes 150 ms late, as on a Mac whose cores other programs want: that costs its own lines and nothing else. (On December 23 quarter-master gave up 81 times
/// in 63 games over such answers, and played one turn in eight without the Neural Engine for it.)
#[test]
fn a_late_answer_costs_only_its_own_batch() {
    static LATE: AtomicU32 = AtomicU32::new(0);
    // (it keeps no values: the network has to be asked about every position, the first one too)
    let (room, waiting) = (Room { known: 0, ..Room::new(60_000) }, 512);
    let (net, e, offers) = (net("columns-21"), Engine::shipped("columns-21"), Offers::default());
    let mut nets = Nets::new([&net], 64);
    nets.late = Some(&LATE);
    let mut f = Lines::new(Cores::new(vec![(&net, tables(&e))], &room, 64, Box::new(nets), 3, 0).unwrap(), &Rules::new(waiting, room.positions, room.turns));
    let (s, ms) = (e.new_match(5), Duration::from_millis);
    f.plant(0, &s, &offers).unwrap();
    assert_eq!(f.run(2_000, None, 4, None), Ok(2_000));
    // the first answer about a new position
    LATE.store(150, Relaxed);
    let begun = Instant::now();
    let r = planted_by(&mut f, &s, &offers, Some(begun + ms(450)));
    assert!(r.is_ok() && begun.elapsed() >= ms(150), "{r:?} after {:?}", begun.elapsed());
    assert!(f.run(u32::MAX, Some(begun + ms(450)), 4, None).unwrap() > 0);
    // one in the middle of a move
    f.plant(0, &s, &offers).unwrap();
    LATE.store(150, Relaxed);
    let n = f.run(4_000, Some(Instant::now() + ms(5_000)), 4, None);
    assert_eq!((n, LATE.load(Relaxed)), (Ok(4_000), 0));
    // the last one of a move: it ends on time, and the next goes on in the same tree
    let begun = Instant::now();
    std::thread::scope(|t| {
        t.spawn(|| {
            std::thread::sleep(ms(90));
            LATE.store(150, Relaxed);
        });
        assert!(f.run(u32::MAX, Some(begun + ms(120)), 4, None).is_ok() && begun.elapsed() < ms(120 + 60), "{:?}", begun.elapsed());
    });
    let (best, mut next) = (best(&f.root()), s);
    e.step(&mut next, &best);
    let begun = Instant::now();
    f.due(Some(begun + ms(450)));
    assert!(f.advance_to(&e, &s, &next, &offers));
    let had = f.visits();
    assert!(had > 100 && f.run(u32::MAX, Some(begun + ms(450)), 4, None).unwrap() > 0);
}

/// A search on the slow cores that is not done by its time goes before the others from then on; one that is, does not.
#[test]
fn a_late_search_goes_first() {
    use victris_gpusearch::rank;
    let ms = Duration::from_millis;
    let was = rank::late();
    for _ in 0..20 { drop(rank::spare_until(2, Some(Instant::now() + ms(200)))); }
    std::thread::sleep(ms(260));
    assert_eq!(rank::late(), was);
    let held = rank::spare_until(2, Some(Instant::now() + ms(20)));
    rank::say("a line that another thread writes".into());
    // (the thread that watches the clock may wait for a core itself)
    let begun = Instant::now();
    while rank::late() == was && begun.elapsed() < ms(5_000) { std::thread::sleep(ms(20)); }
    assert_eq!(rank::late(), was + 1);
    drop(held);
    assert!(rank::spare_until(0, Some(Instant::now())).is_none());
}
