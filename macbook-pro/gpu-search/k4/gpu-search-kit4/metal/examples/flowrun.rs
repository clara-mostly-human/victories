//! The steady flow on this Mac: one core on the tree, the GPU on new positions. Checked against the C++ steps, then timed:
//!   flowrun MAP NET.json [POSITIONS] [SECONDS A MOVE]
#[cfg(not(gpu))]
fn main() { eprintln!("this needs a Mac"); }

#[cfg(gpu)]
fn main() {
    use victris_engine::pvnet::{Inputs, Pass, PvNet};
    use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
    use victris_engine::state::FState;
    use victris_engine::{Engine, State};
    use victris_gpusearch::flow::{on_gpu::Metal, Chip, Flow, FlowHow};
    use victris_gpusearch::waves::{sums, NONE};
    use victris_gpusearch::{cpu, Tables, CAPIN, LISTS, OUT};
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
    let mut check = Tables::new(&e, true).unwrap();

    // 1. every position of a tree against the C++ steps
    let how = FlowHow { max_nodes: 60_000, max_acts: 60_000 * 48, ..FlowHow::default() };
    let mut f = Flow::new(Metal::open(&net, Tables::new(&e, true).unwrap(), &how, 512).expect("the kernels do not compile"), &how);
    println!("{}, network {}x{}, {}", f.chip.g.name(), net.h1, net.h2, a[0]);
    let (mut wrong, mut looked, mut far, mut x, mut p, mut said) = ([0usize; 4], 0, [0f32; 2], Inputs::default(), Pass::default(), 0);
    for s in &starts {
        f.plant(s).unwrap();
        f.run(20_000, 1e9, 2);
        let (t, n, waiting) = f.told();
        let _ = check.pack(s).unwrap();
        let aim = f.chip.aim[0];
        let (nodes, pos, acts, _) = f.chip.tree();
        if let Err(w) = sums(nodes, acts, n, true) { println!("THE TREE DOES NOT ADD UP: {w}"); }
        if t.bad > 0 || waiting > 0 { println!("{} POSITIONS DID NOT FIT, {waiting} LINES LEFT WAITING", t.bad); }
        for i in (0..n).step_by(7) {
            let d = &nodes[i];
            looked += 1;
            if d.parent != NONE {
                let up = &nodes[d.parent as usize];
                let codes = [acts[(up.acts[0] + (d.pair >> 16)) as usize].code, acts[(up.acts[1] + (d.pair & 0xffff)) as usize].code];
                if cpu::step(&check, &[pos[d.parent as usize]], &[codes])[0] != pos[i] { wrong[0] += 1; if said < 5 { said += 1; println!("position {i}: the step"); } continue; }
            }
            if d.result != 0 { if d.result != pos[i].result as u32 { wrong[3] += 1; } continue; }
            let (idx, val, cnt) = cpu::encode(&check, &[pos[i]]);
            let mut out = vec![0f32; 2 * OUT];
            for v in 0..2 {
                let k = cnt[v] as usize;
                (x.n, x.n0, x.n1) = (k, k, k);
                x.idx[..k].copy_from_slice(&idx[v * CAPIN..][..k]);
                x.val[..k].copy_from_slice(&val[v * CAPIN..][..k]);
                net.forward(&x, &mut p);
                out[v * OUT] = p.g;
                out[v * OUT + 1..][..68].copy_from_slice(&p.logits);
            }
            let v = ((out[0] - out[OUT]) * 0.5).tanh();
            far[0] = far[0].max((v - d.v).abs());
            if (v - d.v).abs() > 0.02 { wrong[1] += 1; if said < 5 { said += 1; println!("position {i}: value {} not {v}", d.v); } }
            let (codes, priors, len) = cpu::lists(&check, &[pos[i]], &aim, &out, 0.05);
            for v in 0..2 {
                let l = len[v] as usize;
                let mine = &acts[d.acts[v] as usize..][..(d.len >> (16 * v) & 0xffff) as usize];
                let mut want: Vec<(u32, f32)> = (0..l).map(|k| (codes[v * LISTS + k], priors[v * LISTS + k])).collect();
                let mut have: Vec<(u32, f32)> = mine.iter().map(|a| (a.code, a.prior)).collect();
                let order = have.windows(2).all(|w| w[0].1 >= w[1].1);
                want.sort_by_key(|t| t.0);
                have.sort_by_key(|t| t.0);
                let off = want.iter().zip(&have).map(|(a, b)| (a.1 - b.1).abs()).fold(0.0, f32::max);
                far[1] = far[1].max(off);
                if !order || want.len() != have.len() || off > 0.01 || want.iter().zip(&have).any(|(a, b)| a.0 != b.0) { wrong[2] += 1; if said < 5 { said += 1; println!("position {i}: fighter {v}'s list ({} turns, not {l}; in order: {order}; off by {off})", mine.len()); } }
            }
        }
    }
    println!("{looked} positions of {count} trees against the C++ steps. Wrong: {} turns played, {} values (off by at most {:.4}), {} lists (off by at most {:.4}), {} ends", wrong[0], wrong[1], far[0], wrong[2], far[1], wrong[3]);

    // 2. a round trip: from handing a batch over to seeing its answers
    println!("Microseconds from handing a batch over to seeing its answers, by positions (the best and the middle of 200; and with two out at once, a batch):");
    let some: Vec<_> = { let n = f.told().1; let (nodes, _, acts, _) = f.chip.tree(); (1..n).filter(|i| nodes[*i].result == 0).map(|i| { let (d, up) = (&nodes[i], &nodes[nodes[i].parent as usize]); victris_gpusearch::flow::GAsk { id: i as u32, from: d.parent, code: [acts[(up.acts[0] + (d.pair >> 16)) as usize].code, acts[(up.acts[1] + (d.pair & 0xffff)) as usize].code] } }).take(512).collect() };
    let mut line = String::new();
    for n in [16usize, 32, 64, 128, 256, 512] {
        for s in 0..2 { f.chip.asks(s)[..n].copy_from_slice(&some[..n]); }
        let mut t: Vec<f64> = (0..200).map(|_| { f.chip.clear(); let t0 = std::time::Instant::now(); f.chip.start(0, n); f.chip.done(0, true); t0.elapsed().as_secs_f64() * 1e6 }).collect();
        t.sort_by(f64::total_cmp);
        f.chip.clear();
        let t0 = std::time::Instant::now();
        f.chip.start(0, n);
        for k in 0..200 { f.chip.start(1 - k % 2, n); f.chip.done(k % 2, true); if k % 32 == 0 { f.chip.clear(); } }
        f.chip.done(0, true);
        line += &format!("  {n}: {:.0} {:.0} ({:.0})", t[0], t[100], t0.elapsed().as_secs_f64() * 1e6 / 201.0);
    }
    println!("{line}");
    let c = f.chip.steps(0, 128);
    let mut line = String::new();
    for (k, what) in ["game step", "inputs", "network 1", "network 2", "network 3", "lists"].iter().enumerate() {
        let mut best = [0f64; 3];
        for (b, n) in best.iter_mut().zip([64usize, 128, 512]) { f.chip.asks(0)[..n].copy_from_slice(&some[..n]); let c = f.chip.steps(0, n); f.chip.clear(); f.chip.g.go(&c, 1); f.chip.g.wait(); *b = (0..5).map(|_| { f.chip.clear(); f.chip.g.go(&c[k..k + 1], 40); f.chip.g.wait() / 40.0 * 1e6 }).fold(f64::MAX, f64::min); }
        line += &format!("  {what} {:.0} / {:.0} / {:.0}", best[0], best[1], best[2]);
    }
    let _ = c;
    let (mut split, mut fits) = (vec![String::new(); 4], [(f64::MAX, 32u32); 4]);
    for t in [1u32, 2, 4, 8, 16, 32] {
        f.chip.together = [t, t];
        f.chip.tile = [t.max(8), t.max(16)];
        for (k, line) in split.iter_mut().enumerate() {
            if k >= 2 && t < 8 || k == 3 && t < 16 { continue; }
            *line += &format!("  {t}:");
            let at = [0, 1, 3, 4][k];
            for n in [64usize, 128, 256, 512] { f.chip.asks(0)[..n].copy_from_slice(&some[..n]); let c = f.chip.steps(0, n); let best = (0..5).map(|_| { f.chip.g.go(&c[at..at + 1], 40); f.chip.g.wait() / 40.0 * 1e6 }).fold(f64::MAX, f64::min); *line += &format!(" {best:.0}"); if n == 256 && best < fits[k].0 { fits[k] = (best, t); } }
        }
    }
    println!("  each step alone, microseconds at 64 / 128 / 512 positions:{line}");
    println!("  the same with fewer positions or views a SIMD group (1: to 32:), microseconds at 64 128 256 512 positions:");
    for (what, line) in ["game step", "inputs", "network 2", "network 3"].iter().zip(&split) { println!("    {what:9}{line}"); }
    // the whole of it with the quickest settings at 256
    let quick = ([fits[0].1, fits[1].1], [fits[2].1, fits[3].1]);
    for (what, (together, tile)) in [("all at 32", ([32, 32], [32, 32])), ("the quickest", quick)] {
        (f.chip.together, f.chip.tile) = (together, tile);
        let mut line = String::new();
        for n in [64usize, 128, 256, 512] {
            for s in 0..3 { f.chip.asks(s)[..n].copy_from_slice(&some[..n]); }
            for out in 1..=3usize {
                f.chip.clear();
                for k in 0..out { f.chip.start(k, n); }
                let t0 = std::time::Instant::now();
                for k in 0..300 { f.chip.done(k % out, true); if k % 32 == 0 { f.chip.clear(); } f.chip.start(k % out, n); }
                line += &format!("{}{:.0}", if out == 1 { format!("  {n}: ") } else { " / ".into() }, t0.elapsed().as_secs_f64() * 1e6 / 300.0);
                for k in 0..out { f.chip.done(k, true); }
            }
        }
        println!("  microseconds a batch with 1 / 2 / 3 out at once, {what} ({together:?} {tile:?}):{line}");
    }
    drop(f);

    // 3. lines a move
    println!("Lines in {:.0} ms from an empty tree, one core on the tree:", move_time * 1e3);
    let how = FlowHow { max_nodes: 1_500_000, max_acts: 1_500_000 * 40, ..FlowHow::default() };
    let mut metal = Some(Metal::open(&net, Tables::new(&e, true).unwrap(), &how, 1024).unwrap());
    for (kids, ahead, walkers, cap, tuned) in [(1u32, 2usize, 1u32, 0.25f32, false), (1, 2, 6, 0.25, false), (1, 2, 6, 0.25, true), (1, 3, 6, 0.25, true), (1, 4, 6, 0.25, true), (0, 3, 6, 0.25, true), (3, 2, 6, 0.25, true), (1, 2, 12, 0.25, true), (1, 2, 6, 1.0, true)] {
        let how = FlowHow { kids, walkers, cap, ..how };
        let mut f = Flow::new(metal.take().unwrap(), &how);
        (f.chip.together, f.chip.tile) = if tuned { quick } else { ([32, 32], [32, 32]) };
        let mut t = [0f64; 12];
        for s in &starts {
            f.plant(s).unwrap();
            f.chip.g.worked();
            let t0 = std::time::Instant::now();
            f.run(u32::MAX, move_time, ahead);
            let took = t0.elapsed().as_secs_f64();
            let worked = f.chip.g.worked();
            let (c, n, _) = f.told();
            if c.bad > 0 { println!("  {} POSITIONS DID NOT FIT", c.bad); }
            for (t, v) in t.iter_mut().zip([c.lines as f64, took, f.batches as f64, f.worked as f64 / f.batches as f64, c.walks as f64 / c.lines as f64, c.at_once as f64 / c.lines as f64, f.idle / took, worked / took, (took - f.idle) / c.walks as f64 * 1e9, c.lines as f64 / n as f64, c.deep as f64]) { *t += v / count as f64; }
            print!(" {}k", c.lines / 1000);
        }
        println!("  | {kids} worked out ahead, {ahead} batches out, {walkers} lines on their way at once, entry limit {cap}, GPU steps {}: {:.0} lines in {:.0} ms ({:.0}k a second), {:.0} batches of {:.0} positions, {:.0} us each; {:.2} walks a line, {:.0} ns a walk, {:.0}% of the lines at once, {:.0}% of the positions used; core waits {:.0}%, GPU busy {:.0}%; longest line {:.0}", if tuned { "split finer" } else { "as in kit 3" }, t[0], t[1] * 1e3, t[0] / t[1] / 1e3, t[2], t[3], t[1] / t[2] * 1e6, t[4], t[8], t[5] * 100.0, t[9] * 100.0, t[6] * 100.0, t[7] * 100.0, t[10]);
        metal = Some(f.into_chip());
    }
}
