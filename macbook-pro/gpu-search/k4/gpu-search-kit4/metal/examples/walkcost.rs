//! What a walk down the tree costs a core, by the size of the tree: walkcost MAP NET.json LINES [LINES ON THEIR WAY AT ONCE]
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;
use victris_gpusearch::flow::{Flow, FlowHow, Slow};
use victris_gpusearch::Tables;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap().widened());
    let lines: u32 = a[2].parse().unwrap();
    let how = FlowHow { max_nodes: 3 * lines + 9000, max_acts: (3 * lines + 9000) * 40, walkers: a.get(3).map_or(6, |w| w.parse().unwrap()), ..FlowHow::default() };
    let mut f = Flow::new(Slow::new(&net, Tables::new(&e, false).unwrap(), &how, 512, 31), &how);
    let mut s = e.new_match(3);
    let mut r = victris_engine::pvsearch::Rng::new(1);
    let mut b = Vec::new();
    while s.tick < 60 { let p = [0, 1].map(|x| { victris_engine::pvnet::turns_full(&e, &s, x, &[None; 3], 0, &mut b); b[r.below(b.len())] }); e.step(&mut s, &p); }
    f.plant(&s).unwrap();
    let mut was = (0, 0);
    for _ in 0..5 {
        f.chip.spent = 0.0;
        let t0 = std::time::Instant::now();
        f.run(lines / 5, 1e9, 1);
        let own = t0.elapsed().as_secs_f64() - f.chip.spent;
        let t = f.told().0;
        println!("{} to {} lines: {:.0} ns a walk, {:.0} ns a line (settling included), {:.2} walks a line, batches of {:.0}, their own cost {:.0} ns a line", a[0], t.lines, own / (t.walks - was.0) as f64 * 1e9, own / (t.lines - was.1) as f64 * 1e9, (t.walks - was.0) as f64 / (t.lines - was.1) as f64, f.worked as f64 / f.batches as f64, f.chip.spent / (t.lines - was.1) as f64 * 1e9);
        was = (t.walks, t.lines);
    }
}
