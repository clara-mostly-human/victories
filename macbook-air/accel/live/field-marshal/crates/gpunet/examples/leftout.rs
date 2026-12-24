//! After a search that ends on time: is a batch still out, and how long until the GPU is free? leftout MAP NET MS TIMES
use std::time::{Duration, Instant};
use victris_engine::{pvnet::PvNet, pvsearch::{Batching, PvConfig, Search}, Engine};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let (ms, n): (u64, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let (mut out, mut wait) = (0, Vec::new());
    for p in 0..n {
        let s = e.new_match(p as i64 + 1);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(ms)), &g, Batching { flight: 512, least: 128, loss: 0.0, grace: Duration::ZERO, ..Default::default() });
        let t = Instant::now();
        out += !g.rested() as usize;
        while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
        wait.push(t.elapsed().as_secs_f64() * 1e3);
    }
    wait.sort_by(f64::total_cmp);
    println!("{n} searches of {ms} ms: a batch still out after {out}; free again after {:.2} ms (middle), {:.2} (95 of 100), {:.2} (longest)", wait[n / 2], wait[n * 95 / 100], wait[n - 1]);
}
