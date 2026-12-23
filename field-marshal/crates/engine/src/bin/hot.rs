//! hot HP USED OUT: puts what gun, push and frost bring a ready tick and how often they are used then (f32 each by [ours, theirs][gun, push, frost]
//! [shooter's tile][the other's][the other's wait], counted on the GPU) into the file the bot reads (`onepass::hot`).

use victris_engine::crossing::onepass::hot::Hot;
use victris_engine::movemap::facts::Facts;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (e, read) = (Engine::shipped("columns-21"), |k: usize| std::fs::read(&args[k]).unwrap());
    let m = Facts::of(&e).m;
    let bytes = Hot::from_tables(&e, m, &read(0), &read(1)).unwrap().bytes();
    let back = Hot::read(&e, m, &bytes).unwrap();
    assert!(back.bytes() == bytes);
    let n = m.tiles.len();
    for side in 0..2 {
        let mean = |f: &dyn Fn(usize) -> f32| (0..n * n * m.n_waits()).map(f).sum::<f32>() / (n * n * m.n_waits()) as f32;
        println!("{}: a tick on average {:.3} hp; ready {:.3?}, used then {:.3?}", ["ours", "theirs"][side], mean(&|k| back.mean(side, k)), [0, 1, 2].map(|i| mean(&|k| back.of(side, i, k).hp)), [0, 1, 2].map(|i| mean(&|k| back.of(side, i, k).used)));
    }
    std::fs::write(&args[2], bytes).unwrap();
}
