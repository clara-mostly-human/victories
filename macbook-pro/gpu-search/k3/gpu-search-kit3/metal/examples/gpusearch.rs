//! The whole search on the GPU, against the same steps as C++, and how many lines a move it makes:
//!   gpusearch MAP NET.json [POSITIONS] [SECONDS A MOVE]
#[cfg(not(gpu))]
fn main() { eprintln!("this check needs a Mac"); }

#[cfg(gpu)]
fn main() {
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
    use victris_engine::state::FState;
    use victris_engine::{Engine, State};
    use victris_gpusearch::waves::{adds_up, by_path, on_gpu::OnGpu, How, OnCpu};
    use victris_gpusearch::{gpu::*, Tables, CAPIN, OUT};
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the network does not load").widened());
    let count: usize = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(4);
    let move_time: f64 = a.get(3).and_then(|n| n.parse().ok()).unwrap_or(0.45);
    let mut rng = Rng::new(4000);
    let mut starts: Vec<State> = Vec::new();
    while starts.len() < count {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(&e, &net, PvConfig::default());
            q.iterate(&s, 40);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { starts.push(s); }
    }

    // 1. the same tree as the C++ steps make when the GPU reads their positions too
    const W: usize = 256;
    let how = How { width: W, max_nodes: 60_000, ..How::default() };
    let views = 2 * W;
    let mut tables = Tables::new(&e, false).unwrap();
    tables.sums = true;
    let reader = Gpu::open(&[HEAD, GS, NET], &[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", views), ("ROWS", tables.n_rows())], &["first", "second", "third"]).expect("the network's kernels do not compile");
    let (mut idx, mut val, mut cnt, out) = reader.net(&net, &tables, views);
    let mut c = OnCpu::new(&net, tables, &how);
    let (h1, h2) = (net.h1 as u32, net.h2 as u32);
    c.reader = Some(Box::new(move |i, x, n, v, o| {
        idx[..v * CAPIN].copy_from_slice(&i[..v * CAPIN]);
        val[..v * CAPIN].copy_from_slice(&x[..v * CAPIN]);
        cnt[..v].copy_from_slice(&n[..v]);
        let v32 = v as u32;
        reader.go(&[Cmd::new(0, [h1 / 128, v32.div_ceil(4), 1], [32, 4, 1]), Cmd::new(1, [h2 / 32, v32.div_ceil(32), 1], [32, 1, 1]), Cmd::new(2, [OUT as u32 / 24, v32.div_ceil(32), 1], [32, 1, 1])], 1);
        reader.done();
        o[..v * OUT].copy_from_slice(&out[..v * OUT]);
    }));
    let mut g = OnGpu::open(&net, Tables::new(&e, true).unwrap(), &how).expect("the kernels do not compile");
    println!("{}, network {}x{}, {}", g.g.name(), net.h1, net.h2, a[0]);
    for (k, n) in victris_gpusearch::waves::on_gpu::NAMES.iter().enumerate() { if g.g.threads(k) < 1024 { println!("  {n}: at most {} threads a group", g.g.threads(k)); } }
    println!("Trees after 1, 2, 4... waves of up to {W} lines, the GPU's against the C++ one: positions, positions with another count of lines, largest gap in a value");
    let (mut broken, mut parted) = (0, 0);
    for (p, s) in starts.iter().enumerate() {
        g.plant(s).unwrap();
        c.plant(s).unwrap();
        let mut line = format!("  position {p}:");
        let (mut done, mut first) = (0usize, None);
        for k in 0..9 {
            let to = 1usize << k;
            let levels = g.how.depth as usize;
            g.g.go(&g.steps(levels).concat(), to - done);
            g.g.done();
            for _ in done..to { c.wave(); }
            done = to;
            let n = g.count[0].n_nodes as usize;
            if let Err(w) = adds_up(&g.nodes, &g.acts, n) { broken += 1; line += &format!(" THE GPU'S TREE DOES NOT ADD UP after {to} waves: {w}"); break; }
            if g.count[0].bad > 0 { broken += 1; line += &format!(" {} POSITIONS DID NOT FIT", g.count[0].bad); break; }
            let (mine, real) = (by_path(&g.nodes, &g.acts, n), by_path(&c.nodes, &c.acts, c.count.n_nodes as usize));
            let other = real.iter().filter(|(k, r)| mine.get(k).map_or(true, |m| m.0 != r.0)).count() + mine.keys().filter(|k| !real.contains_key(k)).count();
            let gap = real.iter().filter_map(|(k, r)| mine.get(k).map(|m| (m.2 - r.2).abs())).fold(0.0, f32::max);
            line += &format!(" {}/{}/{:.0e}", real.len(), other, gap);
            if other > 0 && first.is_none() { first = Some(to); }
        }
        let (x, y) = (g.root(), c.root());
        let off: f64 = (0..2).map(|f| x[f].iter().zip(&y[f]).map(|(m, r)| { assert!(m.0 == r.0, "the root's turns are in another order"); (m.1 as f64 / g.count[0].lines as f64 - r.1 as f64 / c.count.lines as f64).abs() }).sum::<f64>()).sum::<f64>() / 4.0;
        parted += first.is_some() as usize;
        println!("{line}; {} and {} lines, {} and {} met, {} and {} stopped by the limit; visits at the root {:.2}% off", g.count[0].lines, c.count.lines, g.count[0].met, c.count.met, g.count[0].capped, c.count.capped, 100.0 * off);
    }
    println!("{count} searches: {broken} broken, {} the same to the last position, {parted} that part somewhere (a tie decided the other way is no fault)", count - parted - broken);
    drop((g, c));

    // 2. lines a move
    println!("Lines a move of {:.0} ms from an empty tree, two hand-overs out at once:", move_time * 1e3);
    for width in [256usize, 512, 1024, 2048] {
        let how = How { width, max_nodes: 1_200_000, ..How::default() };
        let mut g = OnGpu::open(&net, Tables::new(&e, true).unwrap(), &how).unwrap();
        for each in [0.005, 0.002] {
            let mut t = [0f64; 12];
            for s in &starts {
                let t0 = std::time::Instant::now();
                g.plant(s).unwrap();
                let planted = t0.elapsed().as_secs_f64();
                let (t0, c0) = (std::time::Instant::now(), cpu_time());
                let worked = g.run(u32::MAX, move_time, each);
                let (took, cpu) = (t0.elapsed().as_secs_f64(), cpu_time() - c0);
                let c = g.count[0];
                let sent = (c.lines + c.capped + c.met + c.too_deep) as f64;
                for (t, v) in t.iter_mut().zip([c.lines as f64, c.waves as f64, worked / took, took, cpu, c.n_nodes as f64, c.capped as f64 / sent, c.met as f64 / sent, c.too_deep as f64 / sent, c.deep as f64, planted, c.n_acts as f64 / c.n_nodes as f64]) { *t += v / count as f64; }
                if c.bad > 0 { println!("  {} POSITIONS DID NOT FIT", c.bad); }
            }
            println!("  waves of {width:4}, {:.0} ms a hand-over: {:7.0} lines in {:.0} ms ({:.0} ns a line), {:.0} waves of {:.0} us; GPU busy {:.0}%, processor {:.0} ms; {:.0} positions, {:.1} turns each; {:.1}% stopped by the limit, {:.1}% met, {:.2}% too deep; longest line {:.0}; a new tree {:.1} ms", each * 1e3, t[0], t[3] * 1e3, t[3] / t[0] * 1e9, t[1], t[3] / t[1] * 1e6, t[2] * 100.0, t[4] * 1e3, t[5], t[11], t[6] * 100.0, t[7] * 100.0, t[8] * 100.0, t[9], t[10] * 1e3);
        }
        // the parts of a wave, each handed over by itself, in a tree that has this search in it
        let levels = g.levels();
        let (parts, mut t, n0) = (g.steps(levels), [0f64; 4], g.count[0]);
        for _ in 0..200 { for (t, p) in t.iter_mut().zip(&parts) { g.g.go(p, 1); *t += g.g.wait() * 1e6 / 200.0; } }
        let n = g.count[0];
        if let Err(w) = adds_up(&g.nodes, &g.acts, n.n_nodes as usize) { println!("  THE TREE DOES NOT ADD UP: {w}"); }
        println!("    a wave at {} lines: down {:.0} us ({levels} levels, {:.0} positions met), new positions {:.0} us ({:.0} read), network {:.0} us, lists and results {:.0} us", n0.lines, t[0], (n.fills - n0.fills) as f64 / 200.0, t[1], (n.n_nodes - n0.n_nodes) as f64 / 200.0, t[2], t[3]);
    }
    fn cpu_time() -> f64 {
        let mut r = [0i64; 32];
        extern "C" { fn getrusage(who: i32, r: *mut i64) -> i32; }
        unsafe { getrusage(0, r.as_mut_ptr()) };
        (r[0] + r[2]) as f64 + ((r[1] as i32 as f64) + (r[3] as i32 as f64)) * 1e-6
    }
}
