//! Today's search (one core, the network on the GPU) on the very positions the GPU search kit's `flowrun` times:
//!   same MAP NET.json POSITIONS SECONDS ROUNDS FLIGHT...
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let own = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let (e, net) = (Engine::shipped(&a[0]), own.widened());
    let (count, secs, rounds): (usize, f64, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut rng = Rng::new(4000);
    let mut starts: Vec<State> = Vec::new();
    while starts.len() < count {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { starts.push(s); }
    }
    println!("{}, starts (tick, hit points): {:?}", a[0], starts.iter().map(|s| (s.tick, s.fighters[0].hp, s.fighters[1].hp)).collect::<Vec<_>>());
    let g = victris_gpunet::GpuNet::open(&own, 10).unwrap();
    for f in &a[5..] {
        let flight: usize = f.parse().unwrap();
        let mut by = vec![Vec::<f64>::new(); starts.len()];
        let mut took = 0f64;
        for _ in 0..rounds { for (i, s) in starts.iter().enumerate() {
            while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
            let mut q = Search::new(&e, &own, PvConfig { max_nodes: 600_000, ..Default::default() });
            let t = Instant::now();
            let r = q.iterate_batched(s, u32::MAX, 1, Some(t + Duration::from_secs_f64(secs)), &g, Batching { flight, least: flight / 4, loss: 0.0, grace: Duration::ZERO, ..Default::default() });
            took = took.max(t.elapsed().as_secs_f64());
            by[i].push(r.lines as f64);
        } }
        let mean: Vec<f64> = by.iter().map(|v| v.iter().sum::<f64>() / v.len() as f64).collect();
        println!("  {flight:5} under way: {:.0}k lines in {:.0} ms, mean of {rounds} rounds; by position {}; longest {:.0} ms", mean.iter().sum::<f64>() / mean.len() as f64 / 1e3, secs * 1e3, mean.iter().map(|v| format!("{:.0}k", v / 1e3)).collect::<Vec<_>>().join(" "), took * 1e3);
    }
}
