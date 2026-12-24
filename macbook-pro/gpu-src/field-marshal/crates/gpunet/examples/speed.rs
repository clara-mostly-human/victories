//! Lines a second of one live search on the GPU, one thread, the time of a move:
//!   speed MAP NET.json MS SECONDS FLIGHT:LOSS...
//! The settings take turns over the same positions (games played with 150 lines a move, to a tick of their own),
//! so a slow stretch of the machine falls on all of them.
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::{Engine, State};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let ms: u64 = a[3].parse().unwrap();
    let secs: f64 = a[4].parse().unwrap();
    let sets: Vec<(usize, f32)> = a[5..].iter().map(|s| s.split_once(':').map(|(f, l)| (f.parse().unwrap(), l.parse().unwrap())).unwrap()).collect();
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let moves = (secs * 1000.0 / ms as f64 / sets.len() as f64).ceil() as usize;
    let mut positions: Vec<State> = Vec::new();
    let mut k = 0u64;
    while positions.len() < moves {
        k += 1;
        let mut rng = Rng::new(1000 + k);
        let mut s: State = e.new_match(k as i64);
        let stop = 6 + rng.below(60) as u32;
        while (s.tick as u32) < stop && s.result.is_none() {
            let mut se = Search::new(&e, &net, PvConfig::default());
            se.iterate(&s, 60);
            let pair = [0, 1].map(|x| pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() {
            positions.push(s);
        }
    }
    // by setting: each move's lines a second, batches, longest move
    let mut all = vec![(Vec::<f64>::new(), 0usize, 0u32, Duration::ZERO, 0u32); sets.len()];
    for (i, s) in positions.iter().enumerate() {
        for j in 0..sets.len() {
            let n = (i + j) % sets.len();
            let (flight, loss) = sets[n];
            while !g.rested() {
                std::thread::sleep(Duration::from_micros(50));
            }
            let mut q = Search::new(&e, &net, PvConfig { max_nodes: 300_000, ..Default::default() });
            let t = Instant::now();
            let r = q.iterate_batched(s, u32::MAX, 1, Some(t + Duration::from_millis(ms)), &g, Batching { flight, least: flight / 4, loss, grace: Duration::ZERO, ..Default::default() });
            let took = t.elapsed();
            let o = &mut all[n];
            o.0.push(r.lines as f64 / took.as_secs_f64());
            o.1 += r.batches;
            o.2 += r.lines;
            o.3 = o.3.max(took);
            o.4 += r.gave_up as u32;
        }
    }
    for (n, (flight, loss)) in sets.iter().enumerate() {
        let o = &all[n];
        let mut v = o.0.clone();
        v.sort_by(f64::total_cmp);
        println!(
            "  {flight:5} under way, loss {loss}: {:.0}k lines/s (middle {:.0}k, {:.0}k to {:.0}k), {} moves, {:.0} lines a batch, longest {:.1} ms, gave up {}",
            v.iter().sum::<f64>() / v.len() as f64 / 1e3, v[v.len() / 2] / 1e3, v[0] / 1e3, v[v.len() - 1] / 1e3, v.len(), o.2 as f64 / o.1.max(1) as f64, o.3.as_secs_f64() * 1e3, o.4
        );
    }
}
