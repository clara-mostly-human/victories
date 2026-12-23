//! samesearch MAP NET LINES: `Search::attack` against a copy of the same network must search as the plain search does (NOEVEN=1: its shares of the known side are not cut).
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{Engine, RawTurn};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    victris_engine::pvnet::SHORT.store(true, std::sync::atomic::Ordering::Relaxed);
    let e = Engine::shipped(&a[0]);
    let load = || PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let (n, m) = (load(), load());
    let lines: u32 = a[2].parse().unwrap();
    let cfg = PvConfig { corner: [2; 2], reach: true, whole: true, lead_at: 256, ..Default::default() };
    let mut s = e.new_match(5);
    for t in 0..60 {
        let mut p = Search::new(&e, &n, cfg);
        p.iterate(&s, lines);
        for seat in 0..2 {
            let mut q = Search::new(&e, &n, cfg);
            q.attack(&m, seat, 0.0, 1.0);
            q.iterate(&s, lines);
            if t % 10 == 0 || p.best(0) != q.best(0) || p.best(1) != q.best(1) {
                let top = |x: [Vec<(RawTurn, u32, f32)>; 2]| x.map(|l| { let b = l.iter().max_by_key(|a| a.1).unwrap(); (b.1, b.2) });
                println!("{t} seat {seat} value {:.4} {:.4} net {:.4} {:.4} top {:?} {:?}", p.value(), q.value(), p.net_value(), q.net_value(), top(p.root()), top(q.root()));
            }
        }
        e.step(&mut s, &[p.best(0), p.best(1)]);
        if s.result.is_some() { break }
    }
}
