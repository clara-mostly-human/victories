//! Where a batch's time goes on this Mac's GPU, on positions of a real search:
//!   steps NETS_FOLDER [MAP]
//! (GPUSEARCH_SIDE=1: batches side by side.) Three quarters of a minute. The GPU is best otherwise idle.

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
    use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, PATIENT, SLOTS};
    use victris_gpusearch::gpu::Metal;
    use victris_gpusearch::tree::list;
    use victris_gpusearch::Tables;

    let a: Vec<String> = std::env::args().skip(1).collect();
    let map = a.get(1).map_or("arena-21", |m| m.as_str());
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened();
    let e = Engine::shipped(map);
    let side = std::env::var_os("GPUSEARCH_SIDE").is_some();
    let how = FlowHow::with_room(400_000);
    let mut f = Flow::new(Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 2048, side).unwrap(), &how);
    // positions from the middle of a game's search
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
    println!("{map}, network {}x{}, positions of a search of {held}, batches {}", net.h1, net.h2, if side { "side by side" } else { "one after another" });

    // from here on lists are written past the tree's, which is not used any more
    let sizes = [64usize, 128, 256, 512, 1024, 2048];
    println!("microseconds of the GPU a step by positions at once (and nanoseconds a position), after half a second of work");
    let names = ["game step", "inputs", "network 1", "network 2", "network 3", "lists"];
    let warm = |chip: &mut Metal, ms: u64| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(ms) {
            chip.clear();
            chip.time(0..6, 512, 8).unwrap();
        }
    };
    warm(chip, 500);
    for n in sizes {
        let mut line = format!("  {n:5}:");
        for k in 0..=names.len() {
            let which = if k < names.len() { k..k + 1 } else { 0..names.len() };
            let times = (4096 / n).clamp(2, 32);
            let mut best = [f64::MAX; 2];
            for _ in 0..8 {
                // (the first layer by turns, its inputs shared among the views and each view by itself)
                for (shared, best) in [true, false].into_iter().zip(&mut best) {
                    if k != 2 && !shared {
                        continue;
                    }
                    chip.shared = shared;
                    chip.clear();
                    *best = best.min(chip.time(which.clone(), n, times).unwrap() / times as f64);
                }
            }
            chip.shared = true;
            line += &format!("  {} {:.0} ({:.0})", names.get(k).unwrap_or(&"all"), best[0] * 1e6, best[0] * 1e9 / n as f64);
            if k == 2 {
                line += &format!(", each view by itself {:.0}", best[1] * 1e6);
            }
        }
        println!("{line}");
    }
    if std::env::var_os("QUICK").is_some() {
        return;
    }

    println!("microseconds a batch, and positions a second, with 1 to {SLOTS} out at once, right after full load");
    for n in [128usize, 256, 512, 1024, 2048] {
        let mut line = format!("  {n:5}:");
        for out in 1..=SLOTS {
            warm(chip, 100);
            let batches = 300;
            let mut t = Instant::now();
            for i in 0..batches + out {
                // (the lists' parts are full after a while)
                if i % 60 == 0 {
                    for _ in 0..if i == 0 { 0 } else { out } {
                        chip.done(0, PATIENT).unwrap();
                    }
                    let took = t.elapsed();
                    chip.clear();
                    t = Instant::now() - took;
                    for k in 0..out {
                        chip.start((i + k) % SLOTS, n);
                    }
                }
                chip.done(0, PATIENT).unwrap();
                chip.start((i + out) % SLOTS, n);
            }
            for _ in 0..out {
                chip.done(0, PATIENT).unwrap();
            }
            let each = t.elapsed().as_secs_f64() / batches as f64;
            line += &format!("  {:.0} ({:.2}M)", each * 1e6, n as f64 / each / 1e6);
        }
        println!("{line}");
    }

    println!("where the time of one batch goes, nothing else out: microseconds (middle of 200) to write it down, to commit, until it starts, its work, until the core knows; in all from the core's word");
    for (n, armed) in [(64usize, false), (64, true), (512, false), (512, true)] {
        let mut all: Vec<[f64; 6]> = Vec::new();
        for i in 0..200 {
            if i % 50 == 0 {
                chip.clear();
            }
            all.push(chip.trip(n, armed).unwrap());
        }
        let middle = |k: usize| {
            let mut v: Vec<f64> = all.iter().map(|t| t[k] * 1e6).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        println!("  {n} positions, {}: {:.0} + {:.0} + {:.0} + {:.0} + {:.0}, in all {:.0}", if armed { "with the GPU before the core's word" } else { "as in a search" }, middle(0), middle(1), middle(2), middle(3), middle(4), middle(5));
    }

    println!("microseconds a batch by the time since the GPU was idle for a second:");
    for (n, out) in [(256usize, 2usize), (256, 3), (256, 4), (512, 1), (512, 2), (512, 3), (512, 4), (1024, 2), (1024, 3)] {
        std::thread::sleep(Duration::from_secs(1));
        chip.clear();
        let t0 = Instant::now();
        let ends = [10u64, 50, 200, 450, 700];
        let mut line = format!("  {n} positions, {out} out:");
        let mut at = Instant::now();
        let mut i = 0;
        for k in 0..out {
            chip.start(k, n);
        }
        for (k, end) in ends.iter().enumerate() {
            let mut done = 0;
            while t0.elapsed() < Duration::from_millis(*end) {
                chip.done(0, PATIENT).unwrap();
                (i, done) = (i + 1, done + 1);
                // (the lists' parts are full after a while: all are waited for, and they start again)
                if i % 60 == 0 {
                    for _ in 1..out {
                        chip.done(0, PATIENT).unwrap();
                    }
                    chip.clear();
                    for k in 0..out - 1 {
                        chip.start((i + k) % SLOTS, n);
                    }
                }
                chip.start((i + out - 1) % SLOTS, n);
            }
            line += &format!("  {} to {end} ms: {:.0} ", if k == 0 { 0 } else { ends[k - 1] }, at.elapsed().as_secs_f64() * 1e6 / done.max(1) as f64);
            at = Instant::now();
        }
        for _ in 0..out {
            chip.done(0, PATIENT).unwrap();
        }
        println!("{line}");
    }
}
