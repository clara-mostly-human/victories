//! widecost NET.json LINES FILES.jsonl...: what the wider lists (`PvConfig::reach`, `PvConfig::whole`) cost: every tenth tick of real games searched afresh with and without them, one after the other. In sight and out of sight apart:
//! time a line, turns on the root's list.
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[0])).unwrap();
    let lines: u32 = a[1].parse().unwrap();
    let mut t = [[(0f64, 0u32, 0usize); 2]; 2];
    for f in &a[2..] {
        let r = parse_replay(&std::fs::read_to_string(f).unwrap()).unwrap();
        let e = &r.engine;
        let corner = if e.map.name == "arena-21" { 0 } else { 3 };
        // (the first time round only fills the tables of shots past corners, as a live bot has them)
        for round in 0..2 {
        let mut s = e.new_match(r.seed);
        for k in &r.ticks {
            if s.result.is_some() { break; }
            if s.tick % 10 == 5 {
                let dark = !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) as usize;
                for i in 0..2 {
                    let on = (i + (s.tick / 10) as usize) % 2 == 1;
                    let started = std::time::Instant::now();
                    let mut q = Search::new(e, &net, PvConfig { lead_at: 256, max_nodes: 150_000, corner: [corner; 2], reach: on, whole: on, ..Default::default() });
                    q.iterate(&s, lines);
                    if round == 0 { continue; }
                    let c = &mut t[dark][on as usize];
                    *c = (c.0 + started.elapsed().as_secs_f64(), c.1 + 1, c.2 + q.root()[0].len() + q.root()[1].len());
                }
            }
            e.step(&mut s, &k.turns);
        }
        }
    }
    for (d, n) in ["in sight", "out of sight"].iter().enumerate() {
        let [a, b] = t[d];
        println!("{n}: {} positions, {:.2} microseconds a line without, {:.2} with ({:+.1}%); turns on the root's list a side {:.1}, {:.1}", a.1, 1e6 * a.0 / a.1 as f64 / lines as f64, 1e6 * b.0 / b.1 as f64 / lines as f64, 100.0 * (b.0 / a.0 - 1.0), a.2 as f64 / 2.0 / a.1 as f64, b.2 as f64 / 2.0 / b.1 as f64);
    }
}
