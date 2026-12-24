//! The search in waves, as C++, against the live search on the same positions:
//!   treecheck MAP NET.json POSITIONS LINES
//! With waves of one line it must be the one-line-at-a-time search, count for count.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};
use victris_gpusearch::waves::{adds_up, How, OnCpu};
use victris_gpusearch::Tables;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    let (count, lines) = (a[2].parse::<usize>().unwrap(), a[3].parse::<u32>().unwrap());
    let mut rng = Rng::new(4000);
    let start = |rng: &mut Rng| -> State {
        loop {
            let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
            while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
                let mut q = Search::new(&e, &net, PvConfig::default());
                q.iterate(&s, 40);
                let r = q.root();
                let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, rng));
                e.step(&mut s, &pair);
            }
            if s.result.is_none() { return s; }
        }
    };
    let how = |width: usize| How { width, first: if width == 1 { 1 } else { 32 }, max_nodes: 2 * lines as usize + 5000, ..How::default() };
    let widths = [1usize, 16, 84, 512];
    let mut by: Vec<OnCpu> = widths.iter().map(|w| OnCpu::new(&net, Tables::new(&e, false).unwrap(), &how(*w))).collect();
    let (mut same, mut near) = (0, vec![0f64; widths.len()]);
    let mut told = vec![[0f64; 6]; widths.len()];
    for p in 0..count {
        let s = start(&mut rng);
        let mut q = Search::new(&e, &net, PvConfig::default());
        q.iterate(&s, lines);
        let real = q.root();
        for (k, b) in by.iter_mut().enumerate() {
            b.plant(&s).unwrap();
            let t0 = std::time::Instant::now();
            b.run(lines);
            let took = t0.elapsed().as_secs_f64();
            if let Err(w) = adds_up(&b.nodes, &b.acts, b.count.n_nodes as usize) { panic!("position {p}, waves of {}: {w}", widths[k]); }
            let c = b.count;
            assert!(c.bad == 0);
            let mine = b.root();
            let mut all = true;
            for x in 0..2 {
                let total: f64 = real[x].iter().map(|t| t.1 as f64).sum();
                for t in &real[x] {
                    let m = mine[x].iter().find(|m| m.0 == t.0).expect("a turn is missing");
                    all &= m.1 == t.1;
                    near[k] += (m.1 as f64 / c.lines as f64 - t.1 as f64 / total).abs() / 2.0 / 2.0;
                }
            }
            if k == 0 { same += all as usize; }
            for (t, v) in told[k].iter_mut().zip([c.waves as f64, c.lines as f64, c.capped as f64, c.met as f64, c.deep as f64, took / c.lines as f64 * 1e6]) { *t += v; }
        }
    }
    println!("{}: {count} positions, {lines} lines. Waves of 1: {same} of {count} searches the same as one line at a time, every count at the root", a[0]);
    for (k, w) in widths.iter().enumerate() {
        let t = told[k].map(|v| v / count as f64);
        println!("  waves of {w:4}: {:5.0} waves, {:.1} lines read of each {w}, {:.1}% stopped by the limit, {:.1}% met; longest line {:.1}; visits at the root off by {:.1}% from one at a time; {:.1} us a line", t[0], t[1] / t[0], 100.0 * t[2] / (t[1] + t[2] + t[3]), 100.0 * t[3] / (t[1] + t[2] + t[3]), t[4], 100.0 * near[k] / count as f64, t[5]);
    }
}
