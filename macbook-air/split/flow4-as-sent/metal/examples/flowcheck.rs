//! The steady flow, as C++, against the live search on the same positions:
//!   flowcheck MAP NET.json POSITIONS LINES [FIRST]
//! With one line waiting at a time it must be the one-line-at-a-time search, count for count.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{Flow, FlowHow, Slow};
use victris_gpusearch::waves::sums;
use victris_gpusearch::Tables;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    let (count, lines, first) = (a[2].parse::<usize>().unwrap(), a[3].parse::<u32>().unwrap(), a.get(4).map_or(4000, |v| v.parse::<u64>().unwrap()));
    let mut rng = Rng::new(first);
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
    // (lines waiting, worked out ahead, walks a round trip / 8, lines on their way down at once)
    let ways = [(1u32, 0u32, 1usize, 1u32), (1, 3, 1, 1)];
    let how = |w: &(u32, u32, usize, u32)| FlowHow { most: w.0, kids: w.1, walkers: w.3, max_nodes: 6 * lines + 5000, max_acts: (6 * lines + 5000) * 48, ..FlowHow::default() };
    let mut by: Vec<Flow<Slow>> = ways.iter().map(|w| Flow::new(Slow::new(&net, Tables::new(&e, false).unwrap(), &how(w), 512, w.2), &how(w))).collect();
    let mut told = vec![[0f64; 7]; ways.len()];
    let mut same = [0; 2];
    for p in 0..count {
        let s = start(&mut rng);
        let mut q = Search::new(&e, &net, PvConfig::default());
        q.iterate(&s, lines);
        let real = q.root();
        for (k, b) in by.iter_mut().enumerate() {
            b.plant(&s).unwrap();
            b.run(lines, 1e9, 1);
            let (t, n, waiting) = b.told();
            assert!(t.bad == 0 && waiting == 0);
            let tree = victris_gpusearch::flow::Chip::tree(&mut *b.chip);
            if let Err(w) = sums(tree.0, tree.2, n, true) { panic!("position {p}, way {:?}: {w}", ways[k]); }
            let mine = b.root();
            let (mut all, mut off) = (true, 0.0);
            for x in 0..2 {
                let total: f64 = real[x].iter().map(|t| t.1 as f64).sum();
                for r in &real[x] {
                    let m = mine[x].iter().find(|m| m.0 == r.0).expect("a turn is missing");
                    all &= m.1 == r.1;
                    off += (m.1 as f64 / t.lines as f64 - r.1 as f64 / total).abs() / 4.0;
                }
            }
            if k < 2 { same[k] += all as usize; }
            for (t, v) in told[k].iter_mut().zip([off, t.lines as f64 / b.batches as f64, b.worked as f64 / b.batches as f64, t.walks as f64 / t.lines as f64, t.at_once as f64 / t.lines as f64, t.lines as f64 / n as f64, t.deep as f64]) { *t += v / count as f64; }
        }
    }
    println!("{}: {count} positions, {lines} lines. One line waiting: {} and, with positions worked out ahead, {} of {count} searches the same as one line at a time, every count at the root", a[0], same[0], same[1]);
    for (w, t) in ways.iter().zip(&told) {
        println!("  {:4} waiting, {} worked out ahead, {:3} walks a round trip, {} at once: {:.0} lines a batch of {:.0} positions, {:.2} walks a line, {:.0}% of the lines at once, {:.0}% of the positions used, longest line {:.0}; visits at the root off by {:.1}%", w.0, w.1, w.2 * 8, w.3, t[1], t[2], t[3], 100.0 * t[4], 100.0 * t[5], t[6], 100.0 * t[0]);
    }
}
