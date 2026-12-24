//! Lines a second of the search in batches on the GPU, one thread, by setting: speed MAP NET MS POSITIONS FLIGHT:LOSS...
use std::time::{Duration, Instant};
use victris_engine::{pvnet::PvNet, pvsearch::{pick, Batching, PvConfig, Rng, Search}, Engine, State};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let (ms, n): (u64, u64) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let mut tot = vec![(0u64, 0u64, 0u64, 0.0f64, 0.0f64); a.len() - 5];
    for p in 0..n {
        let mut rng = Rng::new(500 + p);
        let mut s: State = e.new_match(p as i64 + 1);
        for _ in 0..8 + rng.below(60) {
            let mut se = Search::new(&e, &net, PvConfig::default());
            se.iterate(&s, 60);
            let pair = [0, 1].map(|x| pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut m = s; e.step(&mut m, &pair);
            if m.result.is_some() { break; }
            s = m;
        }
        for (k, set) in a[5..].iter().enumerate() {
            let (f, l) = set.split_once(':').unwrap(); let f: usize = f.parse().unwrap();
            while !g.rested() { std::thread::sleep(Duration::from_micros(200)); }
            let mut se = Search::new(&e, &net, PvConfig { max_nodes: 300_000, ..Default::default() });
            let t = Instant::now();
            let r = se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(ms)), &g, Batching { flight: f, least: f / 4, loss: l.parse().unwrap(), grace: Duration::ZERO, ..Default::default() });
            let d = t.elapsed().as_secs_f64();
            let q = &mut tot[k]; q.0 += r.lines as u64; q.1 += se.nodes() as u64; q.2 += r.batches as u64; q.3 += d; q.4 = q.4.max(d * 1e3);
        }
    }
    for (set, q) in a[5..].iter().zip(&tot) { println!("{set:>9}: {:>4.0}k lines/s, {:.2} new positions a line, {:>4.0} positions a batch, longest {:.1} ms", q.0 as f64 / q.3 / 1e3, q.1 as f64 / q.0 as f64, q.1 as f64 / q.2 as f64, q.4); }
}
