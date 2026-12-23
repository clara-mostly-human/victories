//! How long the GPU keeps small batches waiting on this machine, with no search at all:
//!   trips NET.json SECONDS
//! Two batches of 256 positions stay out, as in a search with 1,024 lines under way. A trip counts as long only
//! by the time this thread was looking: its own pauses (no look for more than 1 ms) are taken off and shown apart.
use std::time::{Duration, Instant};
use victris_engine::pvnet::{encode, Inputs, PvNet};
use victris_engine::pvsearch::Reader;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let e = Engine::shipped(&net.map);
    let g = victris_gpunet::GpuNet::open(&net, 2).unwrap();
    let mut x = Inputs::default();
    let s = e.new_match(1);
    for k in 0..2 {
        for v in 0..512 {
            encode(&e, &s, v % 2, &mut x);
            g.put(k, v, &x);
        }
    }
    let end = Instant::now() + Duration::from_secs(a[2].parse().unwrap());
    let (mut trips, mut pauses, mut long_pauses) = (Vec::new(), Duration::ZERO, 0);
    // by batch out: when it went, and how much of this thread's own pauses fell in its time
    let mut out = [(Instant::now(), Duration::ZERO); 2];
    for (k, o) in out.iter_mut().enumerate() {
        g.go(k, 512);
        o.0 = Instant::now();
    }
    let mut last = Instant::now();
    while last < end {
        let now = Instant::now();
        let gap = now - last;
        last = now;
        if gap > Duration::from_millis(1) {
            pauses += gap;
            long_pauses += (gap > Duration::from_millis(60)) as u32;
            for o in &mut out {
                o.1 += gap;
            }
        }
        for (k, o) in out.iter_mut().enumerate() {
            if g.done(k) {
                trips.push((now - o.0).saturating_sub(o.1).as_secs_f64() * 1e3);
                g.go(k, 512);
                *o = (Instant::now(), Duration::ZERO);
            }
        }
    }
    trips.sort_by(f64::total_cmp);
    let at = |q: f64| trips[((trips.len() - 1) as f64 * q) as usize];
    let over = |ms: f64| trips.iter().filter(|t| **t > ms).count();
    println!(
        "{} trips: middle {:.2} ms, 99% {:.2}, longest {:.1}; over 20 ms {}, over 40 {}, over 60 {}; this thread's own pauses {:.2} s in all, {} over 60 ms",
        trips.len(), at(0.5), at(0.99), at(1.0), over(20.0), over(40.0), over(60.0), pauses.as_secs_f64(), long_pauses
    );
}
