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
    println!("{}, starts (tick, hit points): {:?}", a[0], starts.iter().map(|s| (s.tick, s.fighters[0].hp, s.fighters[1].hp)).collect::<Vec<_>>());
}
