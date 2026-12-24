//! How long the first batch takes after the GPU stood still: cold NETS_FOLDER ROUNDS SECONDS.. (each pause ROUNDS times)
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;
use victris_gpusearch::flow::{Chip, FlowHow};
use victris_gpusearch::{gpu::Metal, Tables};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&format!("{}/columns-21.json", a[0]))).unwrap().widened();
    let e = Engine::shipped("columns-21");
    let mut chip = Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &FlowHow::with_room(1_200_000), 1024, false).unwrap();
    // (the memory is touched, as a search does)
    let (n, p, k, t) = chip.tree();
    n.iter_mut().for_each(|x| x.n = 1);
    p.iter_mut().for_each(|x| *x = p_of());
    k.iter_mut().for_each(|x| x.n = 0);
    t.iter_mut().for_each(|x| *x = Default::default());
    chip.clear();
    for r in 0..a[1].parse::<usize>().unwrap() {
        for s in &a[2..] {
            std::thread::sleep(Duration::from_secs_f64(s.parse().unwrap()));
            let mut ms = Vec::new();
            for i in 0..4 {
                let from = Instant::now();
                chip.start((r * 4 + i) % 4, 1);
                let good = chip.done((r * 4 + i) % 4, 20.0);
                ms.push(format!("{:.1}{}", from.elapsed().as_secs_f64() * 1e3, if good == Ok(true) { "" } else { " LOST" }));
                if good != Ok(true) { std::thread::sleep(Duration::from_secs(2)); chip.back(); }
            }
            println!("after {s} s: the next four batches {} ms", ms.join(", "));
        }
    }
}
fn p_of() -> victris_gpusearch::GPos { Default::default() }
