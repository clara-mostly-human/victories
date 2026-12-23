//! linebench NET [LINES] [short]: microseconds a line of the search takes, over the same positions, with the network's second layer plain or in 16 bits.
use std::time::Instant;
use victris_engine::pvnet::{turns, PvNet, SHORT};
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{turn::RawTurn, Engine};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let lines: u32 = a.get(1).map_or(3200, |v| v.parse().unwrap());
    SHORT.store(a.get(2).is_some(), std::sync::atomic::Ordering::Relaxed);
    let net = PvNet::load(std::path::Path::new(&a[0])).unwrap();
    let e = Engine::shipped(&net.map);
    let (mut at, mut list, mut r) = (Vec::new(), Vec::new(), 1u64);
    for g in 0..12 {
        let mut s = e.new_match(g);
        for t in 0..200 {
            if s.result.is_some() { break; }
            if t % 40 == 25 { at.push(s); }
            let mut pair = [RawTurn::IDLE; 2];
            for f in 0..2 {
                turns(&e, &s, f, &mut list);
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                pair[f] = list[(r >> 33) as usize % list.len()];
            }
            e.step(&mut s, &pair);
        }
    }
    for turn in 0..12 {
        let t = Instant::now();
        for s in &at {
            let mut x = Search::new(&e, &net, PvConfig { lead_at: 256, corner: [2; 2], ..Default::default() });
            x.iterate(s, lines);
            std::hint::black_box(x.root()[0].len());
        }
        println!("{} positions, round {turn}: {:.2} us a line", at.len(), t.elapsed().as_secs_f64() * 1e6 / (at.len() as f64 * lines as f64));
    }
}
