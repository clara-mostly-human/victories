//! mixlook NET MAP LINES EVERY FILE.own ..: how many lines the mixed final move needs in the lesson games. Turns in sight, searched anew with LINES lines; then its table with 50, 100, 250 and 1,000
//! lines for every pair: the gain a reader would have at each, and what it takes in lines. One line a turn.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::mixturn::{How, Table};
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{Engine, FState};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap().widened();
    net.one_ages();
    let (lines, every): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (mut q, mut n) = (Vec::new(), 0);
    for f in &a[4..] {
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            g.with_since(&e);
            for r in g.recs.iter().filter(|r| r.kind == SEEN && r.tick >= 12 && r.s.fighters[r.me as usize].state == FState::Idle) {
                n += 1;
                if n % every == 0 { q.push(r.clone()) }
            }
        }
    }
    let (next, out) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| while let Some(r) = q.get(next.fetch_add(1, Relaxed)) {
        let me = r.me as usize;
        let cfg = PvConfig { lead_at: 256, max_nodes: 400_000, corner: [2; 2], reach: true, whole: true, dodge: true, dodge_into: true, odds: [2; 2], sum_aims: 2, even_root: 0.25, ..Default::default() };
        let mut s = Search::new(&e, &net, cfg);
        s.iterate(&r.s, lines);
        let root = s.root();
        let how = How::default();
        let Some(t) = Table::of(&e, &r.s, &root, me, &how, &|i, j| s.pair(i, j)) else { println!("none"); continue };
        let mut line = format!("{}", t.pairs().len());
        let mut done = 0;
        for f in [50, 100, 250, 1000] {
            done += s.fill_pairs(&r.s, &t.pairs(), f, 1_000_000, None);
            let m = t.solve(&How { floor: 1, ..how }, &|i, j| s.pair(i, j));
            line += &format!(" {done} {:.4} {:.3}", m.as_ref().map_or(-1.0, |m| m.gain), m.as_ref().and_then(|m| m.shares.first()).map_or(1.0, |s| if s.0 == t.ours[0] { s.1 } else { 0.0 }));
        }
        let _one = out.lock().unwrap();
        println!("{line}");
    }); });
}
