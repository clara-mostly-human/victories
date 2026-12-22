//! What a line costs the GPU that ends at a new position, and what one that is dropped on its way (`ocean`): the same trees, with
//! waves that drop many lines, few and none in turns.
//!   cost NETS_FOLDER MAPS POSITIONS LINES,LINES..
//! For each position and each LINES a tree of so many lines, then ways of `WAYS` in turns on it, some waves each. Prints what a wave of each way did
//! and took, and a fit over all of them: us a wave = always + new lines + lines over a turn's or a pair's limit + others that stop.

#[cfg(not(target_os = "macos"))]
fn main() { println!("this needs the GPU of a Mac"); }

#[cfg(target_os = "macos")]
fn main() {
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::PvConfig;
    use victris_engine::Engine;
    use victris_gpusearch::game::game;
    use victris_gpusearch::ocean::Ocean;
    use victris_gpusearch::wave::{Sea, WaveHow, Waves};
    use victris_gpusearch::Tables;

    // name, lines of a wave at most, `cap`, `grow`, `fill`
    const WAYS: [(&str, u32, f32, f32, u32); 9] = [
        ("8192 left out", 8192, 1.0, 1.0, 2), ("8192 left out, 5 times", 8192, 4.0, 4.0, 2), ("8192 no limit", 8192, 1e3, 1e3, 2),
        ("8192 to other turns", 8192, 1.0, 1.0, 0), ("8192 to other pairs", 8192, 1.0, 1.0, 1), ("4096 left out", 4096, 1.0, 1.0, 2),
        ("4096 no limit", 4096, 1e3, 1e3, 2), ("2048 left out", 2048, 1.0, 1.0, 2), ("16384 left out", 16384, 1.0, 1.0, 2),
    ];
    const ROUNDS: usize = 6;
    let a: Vec<String> = std::env::args().skip(1).collect();
    let many: usize = a[2].parse().unwrap();
    let sizes: Vec<u32> = a[3].split(',').map(|v| v.parse().unwrap()).collect();
    let how = WaveHow { width: 8192, several: 2, ..WaveHow::with_room(3_000_000) };
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    // us a wave, and what a wave did: new positions, lines with a result, over the limit, stopped, met, steps
    let mut all: Vec<(usize, usize, usize, f64, [f64; 6], f64, u32)> = Vec::new();
    let mut spot = 0;
    for map in a[1].split(',') {
        let (e, net) = (Engine::shipped(map), PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened());
        let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
        let line = game(&e, &net, cfg, 12 * many);
        let mut w = Waves::new(Ocean::open(vec![(&net, Tables::new(&e, true).unwrap())], &how).expect("the GPU"), &how);
        for (p, &lines) in (0..many).flat_map(|p| sizes.iter().map(move |l| (p, l))) {
            let set = |w: &mut Waves<Ocean>, k: usize| {
                assert!(w.quiet());
                let c = w.sea.store().cfg;
                (c.cap, c.grow, c.fill) = (WAYS[k].2, WAYS[k].3, WAYS[k].4);
                w.set_width(WAYS[k].1);
            };
            set(&mut w, 0);
            w.plant(0, &line[12 * p].0, &cfg).unwrap();
            w.run(lines, None, 2, None).unwrap();
            for r in 0..ROUNDS {
                for i in 0..WAYS.len() {
                    let k = (i * 4 + r * 5 + p) % WAYS.len();
                    set(&mut w, k);
                    w.sea.worked();
                    let was = w.told();
                    w.run(5 * WAYS[k].1 / 2, Some(std::time::Instant::now() + std::time::Duration::from_millis(100)), 2, None).unwrap();
                    assert!(w.quiet());
                    let (us, t) = (w.sea.worked() * 1e6, w.told());
                    let n = (t.waves - was.waves) as f64;
                    if t.full != 0 || t.nodes < was.nodes || n < 1.0 { continue; }
                    all.push((spot, k, r, us / n, [t.nodes - was.nodes, t.lines - was.lines, t.capped - was.capped, t.stopped - was.stopped, t.met - was.met, t.steps - was.steps].map(|v| v as f64 / n), n, lines));
                }
            }
            w.quiet();
            if let Err(v) = w.adds_up() { println!("{map} position {p}: {v}"); }
            spot += 1;
        }
    }
    for &size in &sizes {
        println!("a tree of {size} lines and more, {} positions\n{:>24}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}", spot / sizes.len(), "a wave", "us", "new", "result", "over", "stopped", "met", "steps");
        for (k, way) in WAYS.iter().enumerate() {
            let of: Vec<_> = all.iter().filter(|x| x.1 == k && x.6 == size).collect();
            let mean = |f: &dyn Fn(&(usize, usize, usize, f64, [f64; 6], f64, u32)) -> f64| of.iter().map(|x| f(x)).sum::<f64>() / of.len().max(1) as f64;
            println!("{:>24}{:9.0}{}", way.0, mean(&|x| x.3), (0..6).map(|i| format!("{:9.0}", mean(&|x| x.4[i]))).collect::<String>());
        }
    }
    for x in &all { println!("RUN {} {} {} {:.1} {} {}", x.0, x.1, x.2, x.3, x.6, x.4.iter().chain([&x.5]).map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(" ")); }
}
