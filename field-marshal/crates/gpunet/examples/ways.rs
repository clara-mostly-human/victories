//! Lines a second of the search on the GPU, lines under way counted turn by turn and by pair (`Batching::by_pair`,
//! `again` and `cap` 1), one move after the other on the same position, in turns:
//!   ways MAP NET.json MOVES MS FLIGHT CORES
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (moves, ms, flight, cores) = (n(3), n(4) as u64, n(5), n(6));
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let mut rng = Rng::new(7);
    let mut s = e.new_match(1);
    let (mut rates, mut waits) = (Vec::new(), [0.0; 2]);
    for k in 0..moves {
        let mut row = [0.0; 2];
        for i in 0..2 {
            let new = (i + k) % 2 == 1;
            while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
            let mut q = Search::new(&e, &net, PvConfig { max_nodes: 600_000, ..Default::default() });
            let t = Instant::now();
            let r = q.iterate_batched(&s, u32::MAX, cores, Some(t + Duration::from_millis(ms)), &g, Batching { flight, least: flight / 4, loss: 0.0, by_pair: new, again: new, cap: new as u32 as f32, grace: Duration::ZERO, ..Default::default() });
            row[new as usize] = r.lines as f64 / t.elapsed().as_secs_f64();
            waits[new as usize] += r.waits as f64 / r.lines.max(1) as f64 / moves as f64;
            if r.gave_up { println!("move {k}: gave up"); }
        }
        rates.push(row);
        // some ticks on in a game
        for _ in 0..3 {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 100);
            let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            e.step(&mut s, &pair);
            if s.result.is_some() { s = e.new_match(k as i64 + 2); }
        }
    }
    let mid = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
    let logs: Vec<f64> = rates.iter().map(|r| (r[1] / r[0]).ln()).collect();
    let mean = logs.iter().sum::<f64>() / logs.len() as f64;
    let off = 1.96 * (logs.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / logs.len() as f64 / logs.len() as f64).sqrt();
    println!("{} {moves} moves of {ms} ms, {flight} under way, {cores} cores: turn by turn {:.0} lines a second (median), {:.2} waits a line; by pair {:.0}, {:.2}; by pair / turn by turn {:.3} (middle one {:.3}), {:.3} to {:.3}",
        a[1], mid(rates.iter().map(|r| r[0]).collect()), waits[0], mid(rates.iter().map(|r| r[1]).collect()), waits[1], mean.exp(), mid(logs).exp(), (mean - off).exp(), (mean + off).exp());
}
