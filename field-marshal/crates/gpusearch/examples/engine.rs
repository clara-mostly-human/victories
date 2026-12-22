//! Batches with the network on the Neural Engine beside batches that stay on the GPU, on positions of a real search:
//!   engine NETS_FOLDER MODELS_FOLDER MAP tail|whole [SPIN_US] [THREADS] [SIZES]
//! Prints as it goes, about 3 seconds a size. The GPU is best otherwise idle.

#[cfg(not(gpusearch))]
fn main() {
    println!("this needs a Mac with Metal 4");
}

#[cfg(gpusearch)]
fn main() {
    use std::time::{Duration, Instant};
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::PvConfig;
    use victris_engine::{Engine, RawTurn};
    use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, SLOTS};
    use victris_gpusearch::gpu::{ane::EngineHow, Metal};
    use victris_gpusearch::tree::list;
    use victris_gpusearch::Tables;

    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, whole) = (a[2].as_str(), a[3] == "whole");
    let spin = a.get(4).map_or(0.0, |s| s.parse::<f64>().unwrap() * 1e-6);
    let threads = a.get(5).map_or(2, |s| s.parse().unwrap());
    let sizes: Vec<usize> = a.get(6).map_or("256,512", |s| s.as_str()).split(',').map(|n| n.parse().unwrap()).collect();
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened();
    let e = Engine::shipped(map);
    let how = FlowHow::with_room(400_000);
    let mut chip = Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 1024, std::env::var_os("GPUSEARCH_SIDE").is_some()).unwrap();
    let t = Instant::now();
    chip.engine(0, &EngineHow { path: &format!("{}/{map}.{}", a[1], a[3]), views: &[512, 1024, 2048], whole, threads, spin }).unwrap();
    println!("{map}, {} on the Neural Engine, ready after {:.0} ms; {threads} threads, each looks for {:.0} us before it sleeps", if whole { "the whole network" } else { "the last two layers" }, t.elapsed().as_secs_f64() * 1e3, spin * 1e6);
    let mut f = Flow::new(chip, &how);
    let mut s = e.new_match(3);
    for _ in 0..40 {
        f.plant(0, &s, &PvConfig::default()).unwrap();
        f.run(3000, None, 2, None).unwrap();
        let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
        e.step(&mut s, &best);
        if s.result.is_some() {
            s = e.new_match(4);
        }
    }
    f.plant(0, &s, &PvConfig::default()).unwrap();
    f.run(60_000, None, 2, None).unwrap();
    let held = f.told().1;
    let chip = &mut *f.chip;
    let size = chip.batch();
    let asks: Vec<GAsk> = {
        let (nodes, _, acts, _) = chip.tree();
        (0..size).map(|i| 1 + i * (held - 1) / size).map(|i| {
            let (d, up) = (&nodes[i], &nodes[nodes[i].parent as usize]);
            GAsk { id: i as u32, from: d.parent, code: [list(up, acts, 0)[(d.pair >> 16) as usize].code, list(up, acts, 1)[(d.pair & 0xffff) as usize].code] }
        }).collect()
    };
    for slot in 0..SLOTS {
        chip.asks(slot)[..size].copy_from_slice(&asks);
    }
    // batches of `n` with `out` out at once, `first` of `of` with the Neural Engine: microseconds a batch, and from a
    // batch's start until its answers were seen, for the ones that stay on the GPU and the others
    let mut go = |n: usize, out: usize, first: u32, of: u32| {
        let ms = 350;
        let (mut wait, mut count) = ([0f64; 2], [0usize; 2]);
        let (mut done, mut took) = (0, 0f64);
        for warm in [true, false] {
            let (t0, end) = (Instant::now(), Duration::from_millis(if warm { 100 } else { ms }));
            (wait, count, done, took) = ([0.0; 2], [0; 2], 0, 0.0);
            while t0.elapsed() < end {
                // (the lists' parts are full after a while)
                chip.clear();
                chip.engine_share(first, of);
                let mut began = std::collections::VecDeque::new();
                let t = Instant::now();
                for i in 0..60 {
                    if i >= out {
                        chip.done(0, 1e9).unwrap();
                        let (at, k): (Instant, usize) = began.pop_front().unwrap();
                        wait[k] += at.elapsed().as_secs_f64();
                        count[k] += 1;
                    }
                    began.push_back((Instant::now(), ((i as u32 % of) < first) as usize));
                    chip.start(i % SLOTS, n);
                }
                while let Some((at, k)) = began.pop_front() {
                    chip.done(0, 1e9).unwrap();
                    wait[k] += at.elapsed().as_secs_f64();
                    count[k] += 1;
                }
                took += t.elapsed().as_secs_f64();
                done += 60;
            }
        }
        let us = |k: usize| if count[k] == 0 { "-".into() } else { format!("{:.0}", wait[k] / count[k] as f64 * 1e6) };
        let (did, core_ml) = chip.engine_did();
        format!("{:.0} us a batch ({:.2}M positions/s), start to answer {} / {}{}", took / done as f64 * 1e6, n as f64 * done as f64 / took / 1e6, us(0), us(1), if did > 0 { format!(", in Core ML {:.0}", core_ml / did as f64 * 1e6) } else { String::new() })
    };
    println!("start to answer: a batch that stays on the GPU / one with the Neural Engine, microseconds");
    for n in sizes {
        for (what, first, of) in [("GPU alone", 0, 1), ("all with the Neural Engine", 1, 1), ("2 of 3", 2, 3), ("1 of 2", 1, 2), ("1 of 3", 1, 3)] {
            for out in 1..=SLOTS {
                if out > 1 || of == 1 {
                    println!("  {n:4} positions, {out} out, {what}: {}", go(n, out, first, of));
                }
            }
        }
    }
}
