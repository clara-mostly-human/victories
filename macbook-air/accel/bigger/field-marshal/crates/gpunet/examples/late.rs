//! How long batches take to come back, one thread: late NET.json SECONDS VIEWS
use std::time::{Duration, Instant};
use victris_engine::{pvnet::{Inputs, PvNet}, pvsearch::Reader};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let (secs, views): (u64, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let g = victris_gpunet::GpuNet::open(&net, 4).unwrap();
    let mut x = Inputs::default();
    for i in 0..60 { x.idx[i] = i as u16 * 10; x.val[i] = 0.5; }
    x.n = 60;
    for k in 0..4 { for v in 0..views { g.put(k, v, &x); } }
    let (t0, mut all, mut gap) = (Instant::now(), Vec::new(), 0.0f64);
    let mut k = 0;
    while t0.elapsed() < Duration::from_secs(secs) {
        let t = Instant::now();
        g.go(k, views);
        let mut last = Instant::now();
        while !g.done(k) { std::hint::spin_loop(); let n = Instant::now(); gap = gap.max((n - last).as_secs_f64()); last = n; }
        all.push(t.elapsed().as_secs_f64() * 1e3);
        k = (k + 1) % 4;
    }
    all.sort_by(f64::total_cmp);
    let p = |q: f64| all[((all.len() - 1) as f64 * q) as usize];
    println!("{} batches: median {:.3} ms, 99% {:.2}, 99.9% {:.2}, longest {:.1}; over 60 ms: {}; my own thread kept waiting at most {:.1} ms", all.len(), p(0.5), p(0.99), p(0.999), p(1.0), all.iter().filter(|t| **t > 60.0).count(), gap * 1e3);
}
