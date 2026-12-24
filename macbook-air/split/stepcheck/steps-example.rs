//! steps [LINES] [POSITIONS A MAP] [WIDTH]: every step of the waves on the GPU against the same step on this processor.
use victris_engine::{pvnet::PvNet, pvsearch::{pick, PvConfig, Rng, Search}, state::{FState, State}, Engine};
use victris_gpusearch::{wave::{steps::{Twice, NAMES}, Slow, WaveHow, Waves}, Tables};
fn start(e: &Engine, net: &PvNet, seed: u64) -> State {
    let mut rng = Rng::new(seed);
    loop {
        let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(200) as i32);
        while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
            let mut q = Search::new(e, net, PvConfig::default());
            q.iterate(&s, 24);
            let r = q.root();
            let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
            e.step(&mut s, &pair);
        }
        if s.result.is_none() { return s; }
    }
}
fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let (lines, many, width) = (*a.first().unwrap_or(&20_000) as u32, *a.get(1).unwrap_or(&2), *a.get(2).unwrap_or(&2048) as u32);
    for map in ["arena-21", "columns-21", "pillars-21"] {
        let e = Engine::shipped(map);
        let n = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let how = WaveHow { width, nodes: 60_000, grown: 30_000, acts: 300_000, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(1) };
        let mut w = Waves::new(Twice::new(Slow::new(vec![(&n, Tables::new(&e, true).unwrap())], &how)), &how);
        let t = std::time::Instant::now();
        for seed in 0..many {
            let s = start(&e, &n, 11 + seed);
            w.plant(0, &s, &PvConfig::default()).unwrap();
            w.run(lines, None, 1, None).unwrap();
            w.adds_up().unwrap();
        }
        println!("== {map}: {many} positions, {lines} lines each, {:.1} s", t.elapsed().as_secs_f64());
        for (k, s) in w.sea.said.iter().enumerate() {
            println!("  {:<8} {:>9} compared, {:>6} not the same, by kind {:?}; a number off by at most {:.2e}; {:>4} runs of {:>5.0} us", NAMES[k], s.items, s.other, s.what, s.far, w.sea.runs[k], 1e6 * w.sea.secs[k] / w.sea.runs[k].max(1) as f64);
        }
    }
}
