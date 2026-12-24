//! The work at the end of a line on the GPU, against the Rust engine, and how long each part takes:
//!   leafcheck MAP NET.json [POSITIONS]
#[cfg(not(gpu))]
fn main() { eprintln!("this check needs a Mac"); }

#[cfg(gpu)]
fn main() {
    use victris_engine::pvnet::{class_of, encode, turns_full, Inputs, Pass, PvNet};
    use victris_engine::pvsearch::Rng;
    use victris_engine::{Engine, RawTurn, State};
    use victris_gpusearch::{gpu::*, GAims, GPos, Tables, CAPIN, LISTS, OUT};
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the network does not load"));
    let total: usize = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(65536);
    const V: usize = 4096;
    let mut t = Tables::new(&e, true).unwrap();
    let names = ["sizes", "leaf_step", "leaf_encode", "first", "second", "third", "leaf_lists"];
    let g = Gpu::open(&[HEAD, GS, NET, LEAF], &[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", V), ("ROWS", t.n_rows())], &names).expect("the kernels do not compile");
    println!("{}, network {}x{}, {}", g.name(), net.h1, net.h2, a[0]);
    for n in names { if g.threads(g.k(n)) < 1024 { println!("  {n}: at most {} threads a group", g.threads(g.k(n))); } }
    g.tables(&t);
    let (blind, corner) = ([[Some([10, 10]), None, None], [None; 3]], [2u8, 1]);
    g.hold(9, &[GAims::new(&blind, corner)]);
    let mut n = g.shared::<u32>(10, 1);
    let (mut from, mut turns, to) = (g.shared::<GPos>(11, V / 2), g.shared::<[u32; 2]>(12, V / 2), g.shared::<GPos>(13, V / 2));
    let (codes, priors, len) = (g.shared::<u32>(14, V * LISTS), g.shared::<f32>(15, V * LISTS), g.shared::<u16>(16, V));
    let (idx, val, cnt, out) = g.net(&net, &t, V);
    g.go(&[Cmd::new(0, [1, 1, 1], [1, 1, 1])], 1);
    g.wait();
    let z: Vec<u32> = turns.iter().take(4).flatten().copied().collect();
    use std::mem::size_of;
    use victris_gpusearch::{GArea, GRules, GShot, GSweep, GF};
    assert!(z[..7] == [size_of::<GPos>(), size_of::<GF>(), size_of::<GShot>(), size_of::<GArea>(), size_of::<GRules>(), size_of::<GAims>(), size_of::<GSweep>()].map(|z| z as u32), "a struct is laid out otherwise in Metal: {z:?}");
    let steps = |p: usize| {
        let v = 2 * p as u32;
        [Cmd::new(1, [(p as u32).div_ceil(32), 1, 1], [32, 1, 1]), Cmd { value: 1, ..Cmd::new(2, [v.div_ceil(32), 1, 1], [32, 1, 1]) }, Cmd::new(3, [net.h1 as u32 / 128, v.div_ceil(4), 1], [32, 4, 1]), Cmd::new(4, [net.h2 as u32 / 32, v.div_ceil(32), 1], [32, 1, 1]), Cmd::new(5, [OUT as u32 / 24, v.div_ceil(32), 1], [32, 1, 1]), Cmd::new(6, [v, 1, 1], [32, 1, 1])]
    };
    // positions of random play: the step first, then inputs, network and lists of a copy of where it leads
    let mut rng = Rng::new(5);
    let floor: Vec<_> = e.map.floor_tiles().collect();
    let (mut s, mut games, mut done, mut bad) = (e.new_match(1), 1i64, 0usize, [0usize; 5]);
    let (mut x, mut p, mut buf) = (Inputs::default(), Pass::default(), Vec::new());
    let (mut far, mut swaps) = ([0f32; 2], 0usize);
    let mut say = 0;
    while done < total {
        let mut was: Vec<(State, [RawTurn; 2])> = Vec::with_capacity(V / 2);
        for i in 0..V / 2 {
            if s.result.is_some() {
                games += 1;
                s = e.new_match(games);
                if games % 3 > 0 {
                    for f in 0..2 { s.fighters[f].pos = floor[rng.below(floor.len())]; s.fighters[f].hp = 1 + rng.below(130) as i32; }
                    if s.fighters[0].pos == s.fighters[1].pos { s.fighters[1].pos = e.new_match(1).fighters[1].pos; s.fighters[0].pos = e.new_match(1).fighters[0].pos; }
                    if games % 3 == 2 { s.tick = 150 + rng.below(440) as i32; s.zone_radius = victris_engine::step::zone_radius_at(&e.rules, &e.map, s.tick - 1); }
                }
            }
            let mut pair = [RawTurn::IDLE; 2];
            for f in 0..2 {
                turns_full(&e, &s, f, &blind[f], corner[f], &mut buf);
                let armed: Vec<usize> = (0..buf.len()).filter(|&i| buf[i].attack != RawTurn::IDLE.attack).collect();
                pair[f] = if !armed.is_empty() && games % 2 == 0 { buf[armed[rng.below(armed.len())]] } else { buf[rng.below(buf.len())] };
            }
            from[i] = t.pack(&s).unwrap();
            turns[i] = [pair[0].pack().unwrap(), pair[1].pack().unwrap()];
            was.push((s, pair));
            e.step(&mut s, &pair);
        }
        n[0] = V as u32 / 2;
        let c = steps(V / 2);
        g.go(&c[..1], 1);
        g.wait();
        for i in 0..V / 2 {
            let mut now = was[i].0;
            e.step(&mut now, &was[i].1);
            if let Err(w) = t.same(&to[i], &now) { bad[0] += 1; if say < 5 { say += 1; println!("step: {w}"); } }
        }
        // the inputs one by one, to compare; then as the network gets them, with the added-up rows
        g.go(&[Cmd { value: 0, ..c[1] }], 1);
        g.wait();
        let (idx0, val0, cnt0) = (idx.to_vec(), val.to_vec(), cnt.to_vec());
        g.go(&c[1..], 1);
        g.wait();
        for v in 0..V {
            let (s, f) = (&was[v / 2].0, v & 1);
            encode(&e, s, f, &mut x);
            let k = cnt0[v] as usize;
            let same = k == x.n && idx0[v * CAPIN..][..k] == x.idx[..k] && val0[v * CAPIN..][..k].iter().zip(&x.val[..k]).all(|(a, b)| (a - b).abs() < 1e-5);
            if !same { bad[1] += 1; if say < 5 { say += 1; println!("inputs of view {v}: {k} not {}\n {:?}\n {:?}", x.n, &idx0[v * CAPIN..][..k], &x.idx[..x.n]); } }
            net.forward(&x, &mut p);
            let o = &out[v * OUT..][..OUT];
            let off = p.logits.iter().zip(&o[1..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            far = [far[0].max((p.g - o[0]).abs()), far[1].max(off)];
            if (p.g - o[0]).abs() > 0.05 || off > 0.1 { bad[2] += 1; if say < 5 { say += 1; println!("network, view {v}: score {} not {}, a turn's number off by {off}", o[0], p.g); } }
            turns_full(&e, s, f, &blind[f], corner[f], &mut buf);
            let kinds: Vec<usize> = buf.iter().map(class_of).collect();
            let num: Vec<f32> = kinds.iter().map(|k| o[1 + k] - (kinds.iter().filter(|x| *x == k).count() as f32).ln()).collect();
            let top = num.iter().copied().fold(f32::MIN, f32::max);
            let raw: Vec<f32> = num.iter().map(|v| (v - top).exp()).collect();
            let sum: f32 = raw.iter().sum();
            let mut list: Vec<(u32, f32)> = buf.iter().zip(&raw).map(|(t, r)| (t.pack().unwrap(), 0.95 * r / sum + 0.05 / buf.len() as f32)).collect();
            let l = len[v] as usize;
            let mut mine: Vec<(u32, f32)> = (0..l).map(|i| (codes[v * LISTS + i], priors[v * LISTS + i])).collect();
            let order = mine.windows(2).all(|w| w[0].1 >= w[1].1);
            list.sort_by_key(|t| t.0);
            mine.sort_by_key(|t| t.0);
            if !order || l != list.len() || !list.iter().zip(&mine).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-3) { bad[3] += 1; if say < 5 { say += 1; println!("list of view {v} ({l} turns, not {}; in order: {order})", list.len()); } }
            swaps += (l > 1) as usize;
        }
        done += V / 2;
    }
    println!("{done} positions, {games} games, against the Rust engine. Wrong: {} turns played, {} views' inputs, {} views through the network, {} lists of turns ({swaps} with a choice)", bad[0], bad[1], bad[2], bad[3]);
    println!("network off by at most {:.4} (score) and {:.4} (a turn's number), half floats against whole ones", far[0], far[1]);
    println!("microseconds a step of the work, by positions at once (about 5 ms handed over at a time), and nanoseconds a position");
    let what = ["game step", "inputs", "network 1", "network 2", "network 3", "lists", "all six"];
    for q in [256usize, 512, 1024, 2048] {
        n[0] = q as u32;
        let c = steps(q);
        let mut line = format!("  {q:5}:");
        let mut sum = 0.0;
        for k in 0..7 {
            let part = if k < 6 { &c[k..k + 1] } else { &c[..] };
            g.go(part, 20);
            let times = ((0.005 / (g.wait() / 20.0)).ceil() as usize).clamp(20, 2000);
            let mut best = f64::MAX;
            for _ in 0..12 { g.go(part, times); best = best.min(g.wait() / times as f64); }
            if k < 6 { sum += best; }
            line += &format!("  {} {:.1} ({:.0})", what[k], best * 1e6, best * 1e9 / q as f64);
        }
        println!("{line}  | parts added up {:.1}", sum * 1e6);
    }
    let _ = std::io::Write::flush(&mut std::io::stdout());
}
