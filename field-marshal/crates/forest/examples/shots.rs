//! shots MAP NET LEAST LINES A.own..: the positions of lesson games with at least LEAST shots in the air (or, EVERY=N, every Nth with two frosts lying), each
//! searched in a forest on this processor, and how many positions of those searches had a shot or a frost more than the chip has room for ("bad" in what the forest says of itself).
use std::sync::atomic::Ordering::Relaxed;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{on_ground, PvConfig, Search};
use victris_engine::Engine;
use victris_forest::forest::{alone, How};
use victris_forest::Tables;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, mut net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    net.one_ages();
    let (least, lines): (u8, u32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let cfg = PvConfig { even_root: 0.25, lead_at: 256, lanes: [true; 2], odds: [2; 2], corner: [3; 2], reach: true, whole: true, dodge: true, dodge_into: true, sum_aims: 2, ..PvConfig::default() };
    let how = How { store: 1 << 28, trees: 16, streams: 1, lines: 256, ring: 1 << 16, ..How::default() };
    let f = alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even);
    let mind = f.mind(&net).unwrap();
    on_ground(Some(mind.ground(0)));
    let mut was = 0;
    let mut by = std::collections::BTreeMap::<u8, (u32, u32, u64)>::new();
    let every: Option<usize> = std::env::var("EVERY").ok().map(|v| v.parse().unwrap());
    let mut seen = 0;
    for p in &a[4..] {
        for g in Game::read_all(&std::fs::read(p).unwrap()) {
            for r in g.recs.iter().filter(|r| r.s.result.is_none()) {
                match every {
                    Some(n) => { seen += (r.s.n_areas == 2) as usize; if r.s.n_areas != 2 || seen % n != 0 { continue; } }
                    None => if r.s.n_projectiles < least { continue; },
                }
                let mut s = Search::new(&e, &net, cfg);
                s.iterate(&r.s, lines);
                drop(s);
                let bad = f.did.iter().map(|d| d.bad.load(Relaxed)).sum::<u64>();
                let b = by.entry(r.s.n_projectiles).or_default();
                *b = (b.0 + 1, b.1 + (bad > was) as u32, b.2 + bad - was);
                was = bad;
            }
        }
    }
    by.iter().for_each(|(n, b)| println!("{n} shots in the air: {} searches, {} of them with positions that did not fit, {} such positions", b.0, b.1, b.2));
    on_ground(None);
    f.close();
}
