//! azseats FILE.az: per game, ticks whose lesson shares are non-empty for seat 0 and seat 1.
use victris_engine::azdata::GameLog;
fn main() {
    let f = std::env::args().nth(1).expect("FILE.az");
    let (mut both, mut one) = (0, 0);
    for (i, g) in GameLog::read_all(&std::fs::read(&f).unwrap()).iter().enumerate() {
        let mut n = [0usize; 2];
        for t in &g.ticks { if let Some(p) = t.pol { for s in 0..2 { if p[s].iter().any(|&v| v > 0) { n[s] += 1; } } } }
        println!("game {i}: seat0 {} seat1 {} of {} ticks", n[0], n[1], g.ticks.len());
        if n[0] > 0 && n[1] > 0 { both += 1 } else { one += 1 }
    }
    println!("games with lessons for one seat only: {one}; for both: {both}");
}
