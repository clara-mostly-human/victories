//! not for keeping: made-up positions where a turn of the list is refused but stays to be searched
use marshal::guide::{start, start_round, How};
use marshal::storeplay::solver::lasting;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{shares, Keep, PvConfig};
use victris_engine::{Engine, RawTurn};
#[test]
#[ignore]
fn find() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let part: u64 = std::env::var("PART").unwrap().parse().unwrap();
    let e = lasting(&Engine::shipped("pillars-21"));
    let net: &'static PvNet = Box::leak(Box::new(PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/pillars-21.json")).unwrap().widened()));
    let mut x: u64 = 0x9E3779B97F4A7C15 ^ (part + 1).wrapping_mul(0xD1342543DE82EF95);
    let mut r = |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; ((x >> 20) % n) as i32 };
    let from = Instant::now();
    let mut n = 0;
    while from.elapsed().as_secs() < 70 {
        let us = [8 + r(5), 1 + r(5)];
        let them = [us[0] - 3 + r(7), us[1] + 1 + r(4)];
        if e.map.is_wall(them) || e.map.is_wall(us) || us == them { continue; }
        let mut s = e.new_match(7);
        s.tick = 40;
        let (a, b) = (r(2) * 5, r(2) * 4);
        (s.fighters[0].pos, s.fighters[0].cd_attack[1]) = (us, a);
        (s.fighters[1].pos, s.fighters[1].cd_attack[1]) = (them, b);
        s.pads.iter_mut().take(e.map.pads.len()).for_each(|p| p.available = true);
        n += 1;
        let me = 0;
        let lists: [Vec<RawTurn>; 2] = shares(e, net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
        let mut hits = Vec::new();
        for round in [false, true] {
            let t0 = Instant::now();
            let how = How { saver: None, threads: 1, ticks: 3, further: 0, margin: 2.0, fine: 0.0, alone: 0, alone_on: false, least: 32, line: 0, ahead: false, busy: false, twice: false, own: false, ends: 0.0, among: None, shelf: None, started: t0, end: t0 + Duration::from_secs(4) };
            let b = if round { start_round(e, &[(s, 1.0)], me, how).remove(0) } else { start(e, &s, me, None, net, PvConfig::default(), how) };
            b.guide.show(lists.clone());
            let word = loop {
                if let Some(w) = b.guide.heard().pop() { break Some(w); }
                if t0.elapsed() > Duration::from_secs(4) { break None; }
                std::thread::sleep(Duration::from_millis(1));
            };
            std::thread::sleep(Duration::from_millis(20));
            let Some(w) = word else { break };
            let Keep::Open(open, _) = &w.keep[me] else { break };
            let only = b.said().only;
            hits.push(lists[me].iter().zip(open).filter(|(t, o)| **o && only.contains(t)).map(|(t, _)| *t).collect::<Vec<_>>());
        }
        if hits.len() == 2 { if let Some(t) = hits[0].iter().find(|t| hits[1].contains(t)) {
            println!("FOUND {t:?} us {us:?} them {them:?} cd {a} {b} of {} turns", lists[me].len());
        } }
    }
    println!("looked at {n}");
}
