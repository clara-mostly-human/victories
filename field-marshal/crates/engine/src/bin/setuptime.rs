//! setuptime MAP SETUPS NET FILES.own...: what a look for setups costs in every new position of a search, beside the network's own work.
use std::time::Instant;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::setupbook::Book;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let (book, _) = Book::read(&e, &std::fs::read_to_string(&a[1]).unwrap());
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let mut s: Vec<_> = a[3..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).flat_map(|g| g.recs.into_iter().map(|r| r.s)).collect();
    // (in no order, as a search meets them)
    let n = s.len();
    let mut h = 7u64;
    for i in (1..n).rev() { h = h.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); s.swap(i, (h >> 33) as usize % (i + 1)); }
    for _ in 0..2 {
        let t = Instant::now();
        let on: usize = s.iter().map(|s| if can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) { (0..2).filter(|i| book.on(s, *i).is_some()).count() } else { 0 }).sum();
        let look = t.elapsed().as_secs_f64() * 1e6 / n as f64;
        let t = Instant::now();
        let sum: f32 = s.iter().map(|s| net.eval(&e, s).v0).sum();
        println!("{n} positions: a look {look:.2} microseconds ({on} setups on), the network {:.2} ({sum:.0})", t.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}
