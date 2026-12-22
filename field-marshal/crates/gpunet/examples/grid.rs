//! What sets the speed with few lines under way:
//!   grid MAP NET.json ROUNDS MS SETTING...      SETTING: FLIGHT:LEAST:DEEP:CORES[:PAIRS]
//! (`Batching`; PAIRS 1: `by_pair`, `again` and `cap` 1; 2: without `cap`; 3: `by_pair` alone; 4: without `again`)
//! First the round trip of one batch by its size, alone on the GPU and with a second one behind it, then lines a second
//! of whole moves, every setting once a round on the same position, in an order that turns.
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, PvNet};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::Engine;

fn mid(mut v: Vec<f64>, at: f64) -> f64 { v.sort_by(f64::total_cmp); v[((v.len() - 1) as f64 * at) as usize] }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let (rounds, ms): (usize, u64) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let sets: Vec<[usize; 5]> = a[5..].iter().map(|s| { let v: Vec<usize> = s.split(':').map(|x| x.parse().unwrap()).collect(); [v[0], v[1], v[2], v[3], v.get(4).copied().unwrap_or(0)] }).collect();
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let mut rng = Rng::new(7);
    for k in 0..2 {
        for v in 0..512 {
            let mut x = Inputs::default();
            let step = net.n_in / 64;
            for i in 0..60 { x.idx[i] = (i * step + rng.below(step)) as u16; x.val[i] = rng.unit() as f32; }
            (x.n, x.n0, x.n1) = (60, 60, 60);
            g.put(k, v, &x);
        }
    }
    let us = |t: Instant| t.elapsed().as_secs_f64() * 1e6;
    println!("round trip in microseconds, the middle one of 300 (and the shortest)");
    for n in [16, 32, 64, 128, 256] {
        let (mut give, mut one, mut both) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..300 {
            // (a little apart, as when a processor core prepares the next batch)
            let t = Instant::now(); while us(t) < 20.0 { std::hint::spin_loop(); }
            let t = Instant::now();
            g.go(0, 2 * n);
            give.push(us(t));
            if i % 2 == 0 { while !g.done(0) { std::hint::spin_loop(); } one.push(us(t)); }
            else { g.go(1, 2 * n); while !(g.done(0) && g.done(1)) { std::hint::spin_loop(); } both.push(us(t)); }
        }
        println!("  {n:>3} positions: handing over {:.0} ({:.0}), back after {:.0} ({:.0}), two in a row {:.0} ({:.0})", mid(give.clone(), 0.5), mid(give, 0.0), mid(one.clone(), 0.5), mid(one, 0.0), mid(both.clone(), 0.5), mid(both, 0.0));
    }
    let mut s = e.new_match(1);
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut idle = vec![0.0; sets.len()];
    let mut size = vec![0.0; sets.len()];
    let mut waits = vec![0.0; sets.len()];
    for k in 0..rounds {
        let mut row = vec![0.0; sets.len()];
        for i in 0..sets.len() {
            let w = (i + k) % sets.len();
            let [flight, least, deep, cores, pairs] = sets[w];
            while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
            let mut q = Search::new(&e, &net, PvConfig { max_nodes: 600_000, ..Default::default() });
            let t = Instant::now();
            let r = q.iterate_batched(&s, u32::MAX, cores, Some(t + Duration::from_millis(ms)), &g, Batching { flight, least, deep, loss: 0.0, by_pair: pairs > 0, again: pairs == 1 || pairs == 2, cap: if pairs == 1 || pairs == 4 { 1.0 } else { 0.0 }, grace: Duration::ZERO, ..Default::default() });
            row[w] = r.lines as f64 / t.elapsed().as_secs_f64();
            size[w] += r.lines as f64 / r.batches.max(1) as f64 / rounds as f64;
            waits[w] += r.waits as f64 / r.lines.max(1) as f64 / rounds as f64;
            idle[w] += r.waited.as_secs_f64() / t.elapsed().as_secs_f64() / rounds as f64;
        }
        rows.push(row);
        for _ in 0..3 {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 60);
            let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            e.step(&mut s, &pair);
            if s.result.is_some() { s = e.new_match(k as i64 + 2); }
        }
    }
    println!("{} {rounds} moves of {ms} ms a setting (under way : batch : out at once : cores : by pair)", a[1]);
    for (w, set) in a[5..].iter().enumerate() {
        let col: Vec<f64> = rows.iter().map(|r| r[w]).collect();
        let by: Vec<f64> = rows.iter().map(|r| r[w] / r[0]).collect();
        println!("  {set:>14}: {:>7.0} lines a second, best {:>7.0}; {:.2} times {} (middle one); the choosing core waits {:.0}% of the time; {:.0} lines a batch, {:.2} waits a line", mid(col.clone(), 0.5), mid(col, 1.0), mid(by, 0.5), a[5], 100.0 * idle[w], size[w], waits[w]);
    }
}
