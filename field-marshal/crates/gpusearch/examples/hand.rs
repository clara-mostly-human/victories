//! What handing a batch to the GPU costs the core, in the search's own chip:
//!   hand NETS_FOLDER BATCHES OUT [MICROSECONDS]
//! The batches hold 1 to 300 empty positions, OUT are out at once, and between two of them the core is busy for so many
//! microseconds (60), as with its tree. GPUSEARCH_AHEAD=0: the core writes every batch down itself when it is wanted.

#[cfg(not(gpusearch))]
fn main() {
    println!("this needs a Mac with Metal 4");
}

/// instructions and processor cycles of this thread so far
#[cfg(gpusearch)]
fn work() -> [u64; 2] {
    extern "C" {
        fn thread_selfcounts(kind: u32, to: *mut u64, size: usize) -> i32;
    }
    let mut b = [0u64; 2];
    unsafe { thread_selfcounts(1, b.as_mut_ptr(), 16) };
    b
}

#[cfg(gpusearch)]
fn main() {
    use std::time::Instant;
    use victris_engine::pvnet::PvNet;
    use victris_engine::Engine;
    use victris_gpusearch::flow::{Chip, FlowHow, SLOTS};
    use victris_gpusearch::gpu::Metal;
    use victris_gpusearch::Tables;
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (batches, out, pause) = (a[1].parse::<usize>().unwrap(), a[2].parse::<usize>().unwrap(), a.get(3).map_or(60.0, |v| v.parse::<f64>().unwrap()) * 1e-6);
    let net = PvNet::load(std::path::Path::new(&format!("{}/columns-21.json", a[0]))).unwrap().widened();
    let e = Engine::shipped("columns-21");
    let mut chip = Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &FlowHow { armed: 12, ..FlowHow::with_room(100_000) }, 1024, false).unwrap();
    chip.clear();
    let (mut start, mut look, mut looks, mut idle) = ([0u64; 2], 0u64, 0u64, 0f64);
    let from = Instant::now();
    for i in 0..batches {
        if i >= out {
            // (every place its turn; looked at now and then, as in a search)
            let t = Instant::now();
            loop {
                let c = work()[1];
                let there = chip.done((i - out) % SLOTS, 0.0).expect("a batch is lost");
                (look, looks) = (look + work()[1] - c, looks + 1);
                if there { break; }
                let w = Instant::now();
                while w.elapsed().as_secs_f64() < 3e-6 {}
                if t.elapsed().as_secs_f64() > 2.0 { panic!("no answer") }
            }
            idle += t.elapsed().as_secs_f64();
        }
        let w = Instant::now();
        while w.elapsed().as_secs_f64() < pause {}
        let c = work();
        chip.start(i % SLOTS, 1 + i * 37 % 300);
        let d = work();
        start = [start[0] + d[0] - c[0], start[1] + d[1] - c[1]];
    }
    let took = from.elapsed().as_secs_f64();
    println!("{out} out: {:.0} cycles and {:.0} instructions to hand a batch over; {:.0} cycles a look; {:.0} us a batch, {:.0} of them waiting", start[1] as f64 / batches as f64, start[0] as f64 / batches as f64, look as f64 / looks as f64, took / batches as f64 * 1e6, idle / batches as f64 * 1e6);
}
