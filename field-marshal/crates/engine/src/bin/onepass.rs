//! onepass PACK HABITS OUT [--case 0..3] [--least HP] [--most TICKS] [--guard SHARE] [--hits OUT] [--shots FILE]: works out the settled tables of the one pass
//! (`crossing::onepass`) and says how large they are.

use std::time::Instant;
use victris_engine::crossing::{onepass::OnePass, Crossing};
use victris_engine::movemap::facts::Facts;
use victris_engine::setuppack::Pack;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = |n: &str| args.windows(2).filter(|a| a[0] == n).map(|a| a[1].clone()).collect::<Vec<_>>();
    let number = |n: &str, or: f32| all(n).first().map_or(or, |v| v.parse().unwrap());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let c = Crossing::new(&e, Facts::of(&e), &pack, serde_json::from_value(habits["weights"]["weapons, now"].clone()).unwrap());
    let t0 = Instant::now();
    let mut o = OnePass::new(&e, &c, all("--shots").first().map(|p| std::fs::read(p).unwrap()).as_deref());
    o.guard = number("--guard", o.guard);
    o.after = [number("--goes-on-us", 0.0), number("--goes-on-them", 0.0)];
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    let some: Vec<f32> = o.hits.iter().copied().filter(|x| *x > 0.0).collect();
    println!("shots: {:.1} s; {} of {} places in sight, a shot hits in {:.1}% of them on average", t0.elapsed().as_secs_f32(), some.len(), n * n * w, 100.0 * some.iter().sum::<f32>() / some.len() as f32);
    if let Some(to) = all("--hits").first() {
        std::fs::write(to, o.shots()).unwrap();
    }
    let cases: Vec<usize> = all("--case").first().map_or((0..4).collect(), |c| vec![c.parse().unwrap()]);
    let mut out = Vec::new();
    for case in cases {
        let t0 = Instant::now();
        let (x, ticks) = o.work_out(&e, [case & 1 != 0, case & 2 != 0], number("--least", 0.02), number("--most", 200.0) as usize);
        let hp = |v: &[u16]| v.iter().map(|x| *x as f64 / 512.0).sum::<f64>() / v.len() as f64;
        let most = |v: &[u16]| *v.iter().max().unwrap() as f32 / 512.0;
        println!("case {case}: {ticks} ticks, {:.0} s; we get {:.2} on average, {:.1} at most; they get {:.2}, {:.1} at most", t0.elapsed().as_secs_f32(), hp(&x.ours), most(&x.ours), hp(&x.theirs), most(&x.theirs));
        out.extend(x.bytes());
    }
    std::fs::write(&args[2], out).unwrap();
}
