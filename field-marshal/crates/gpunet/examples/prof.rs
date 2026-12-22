//! One core and the GPU, as the live bot searches, for a profiler to look at:  prof MAP NET.json SECONDS FLIGHT PAIRS
//! A game goes on, its tree kept from tick to tick, 450 ms a tick. Prints lines a second.
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{Batching, PvConfig, Search};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (secs, flight, pairs) = (n(3) as u64, n(4), n(5) > 0);
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let begun = Instant::now();
    let (mut lines, mut spent, mut waits, mut idle, mut k) = (0u64, 0.0, 0u64, 0.0, 0);
    println!("searching");
    while begun.elapsed() < Duration::from_secs(secs) {
        k += 1;
        let mut s = e.new_match(k);
        let mut q = Search::new(&e, &net, PvConfig { max_nodes: 400_000, ..Default::default() });
        while s.result.is_none() && begun.elapsed() < Duration::from_secs(secs) {
            while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
            let t = Instant::now();
            let r = q.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(450)), &g, Batching { flight, least: flight / 4, loss: 0.0, by_pair: pairs, again: pairs, cap: pairs as u32 as f32, grace: Duration::ZERO, ..Default::default() });
            spent += t.elapsed().as_secs_f64();
            idle += r.waited.as_secs_f64();
            (lines, waits) = (lines + r.lines as u64, waits + r.waits as u64);
            let was = s;
            let turns = [q.best(0), q.best(1)];
            e.step(&mut s, &turns);
            if s.result.is_none() && !q.advance_to(&was, &s) { q = Search::new(&e, &net, PvConfig { max_nodes: 400_000, ..Default::default() }); }
        }
    }
    println!("{} {flight} under way, by pair {pairs}: {:.0} lines a second, {:.0} ns a line, {:.2} waits a line, the core waits {:.0}% of the time", a[1], lines as f64 / spent, 1e9 * spent / lines as f64, waits as f64 / lines as f64, 100.0 * idle / spent);
}
