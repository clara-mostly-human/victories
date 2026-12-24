//! Ways to choose lines in batches, on one core and the GPU, as the live bot searches: every way searches every position of
//! the same games for MS milliseconds, one after the other, each with its own tree kept from tick to tick.
//!   ways5 MAP NET.json GAMES TICKS MS WAY...      WAY: name:FLIGHT:PAIRS:AGAIN:CAP:WAVES (AGAIN 1 from the root, 2 from the last position)
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::Engine;

fn cycles() -> [u64; 2] {
    extern "C" { fn proc_pid_rusage(pid: i32, flavor: i32, to: *mut u64) -> i32; }
    let mut b = [0u64; 80];
    unsafe { proc_pid_rusage(std::process::id() as i32, 6, b.as_mut_ptr()); }
    [b[2 + 30], b[2 + 29]]
}
fn main() {
    #[cfg(target_os = "macos")]
    { extern "C" { fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32; } unsafe { pthread_set_qos_class_self_np(0x21, 0); } }
    let a: Vec<String> = std::env::args().collect();
    let (e, net) = (Engine::shipped(&a[1]), PvNet::load(std::path::Path::new(&a[2])).unwrap());
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (games, ticks, ms) = (n(3), n(4), n(5) as u64);
    let ways: Vec<(String, Batching)> = a[6..].iter().map(|w| {
        let p: Vec<&str> = w.split(':').collect();
        let f = |i: usize| p[i].parse::<f32>().unwrap();
        (p[0].to_string(), Batching { flight: f(1) as usize, least: f(1) as usize / 4, loss: 0.0, by_pair: f(2) > 0.0, again: f(3) > 0.0, near: f(3) == 2.0, cap: f(4), waves: f(5) as usize, grace: Duration::ZERO, ..Default::default() })
    }).collect();
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    let new = || Search::new(&e, &net, PvConfig { max_nodes: 400_000, ..Default::default() });
    // by way, a row a tick: lines, core waits, a batch out, batches, stops a line, cycles, instructions
    let mut got: Vec<Vec<[f64; 7]>> = vec![Vec::new(); ways.len()];
    let mut turn = 0;
    // (the GPU's first batches are slow, and not any way's fault)
    { let mut q = new(); q.iterate_batched(&e.new_match(1), u32::MAX, 1, Some(Instant::now() + Duration::from_secs(2)), &g, ways[0].1); }
    for k in 0..games {
        let mut rng = Rng::new(40 + k as u64);
        let mut s = e.new_match(700 + k as i64);
        for _ in 0..12 + 17 * k {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let pair = [0, 1].map(|x| pick(&q.root()[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut m = s;
            e.step(&mut m, &pair);
            if m.result.is_some() { break; }
            s = m;
        }
        let mut by: Vec<Search> = ways.iter().map(|_| new()).collect();
        // (the first move of a game is left out: its tree is empty, and its memory is new to the process)
        for tick in 0..=ticks {
            for i in 0..ways.len() {
                let w = (i + turn) % ways.len();
                while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
                let (c, t) = (cycles(), Instant::now());
                let r = by[w].iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(ms)), &g, ways[w].1);
                let (d, z) = (t.elapsed().as_secs_f64(), cycles());
                if r.gave_up { println!("the GPU did not answer in time"); }
                let l = r.lines.max(1) as f64;
                if tick > 0 { got[w].push([l * ms as f64 / 1000.0 / d, r.waited.as_secs_f64() / d, r.had[0].as_secs_f64() / d, l / r.batches.max(1) as f64, r.waits as f64 / l, (z[0] - c[0]) as f64 / l, (z[1] - c[1]) as f64 / l]); }
            }
            turn += 1;
            let was = s;
            let pair = [by[0].best(0), by[0].best(1)];
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
            for q in by.iter_mut() { if !q.advance_to(&was, &s) { *q = new(); } }
        }
    }
    let first: Vec<f64> = got[0].iter().map(|r| r[0]).collect();
    println!("{}, {} positions, {ms} ms each", a[1], first.len());
    for ((name, _), rows) in ways.iter().zip(&got) {
        let c = rows.len() as f64;
        let m = |i: usize| rows.iter().map(|r| r[i]).sum::<f64>() / c;
        let (sum, all) = (rows.iter().map(|r| r[0]).sum::<f64>(), first.iter().sum::<f64>());
        let p = sum / all;
        let off = 1.96 * (rows.iter().zip(&first).map(|(r, f)| (r[0] - p * f).powi(2)).sum::<f64>() * c / (c - 1.0).max(1.0)).sqrt() / all;
        println!("{name:>10}: {:6.0} lines a move, x{p:.3} +-{off:.3} of the first; a batch out {:3.0}% of the time, {:3.0} lines a batch, the core waits {:2.0}%; {:.2} stops a line, {:.0} cycles, {:.0} instructions a line", m(0), 100.0 * m(2), m(3), 100.0 * m(1), m(4), m(5), m(6));
    }
}
