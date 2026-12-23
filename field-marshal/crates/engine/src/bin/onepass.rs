//! onepass PACK HABITS OUT [--case 0..3] [--least HP] [--most TICKS] [--guard SHARE] [--mean-us HP --mean-them HP] --hot FILE [--mean FILE] [--from FILE]: works out the settled tables of the one pass
//! (`crossing::onepass`) and says how large they are. --mean-us, --mean-them: what we and they get at an average place; --hot: what the weapons bring
//! (`bin/hot`); --mean: what they bring ready or not, as counted (f32, ours first).

use std::time::Instant;
use victris_engine::crossing::{onepass::{hot::Hot, OnePass, Paid, Worths}, Crossing};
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
    let c = Crossing::new(&e, Facts::of(&e), &pack, serde_json::from_value(habits["weights"][all("--weights").first().map_or("weapons, now", |w| w)].clone()).unwrap());
    let t0 = Instant::now();
    let file = |n: &str| all(n).first().map(|p| std::fs::read(p).unwrap());
    let mut hot = Hot::read(&e, c.m, &file("--hot").expect("--hot")).unwrap();
    hot.counted = file("--mean").map(|b| Hot::mean_of(&b));
    let mut o = OnePass::new(&e, &c, hot);
    o.paid = habits.get("paid").map_or(o.paid, |p| Paid::read(p).unwrap());
    o.guard = number("--guard", o.guard);
    o.mean = [number("--mean-us", 0.0), number("--mean-them", 0.0)];
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    println!("read in {:.1} s", t0.elapsed().as_secs_f32());
    let cases: Vec<usize> = all("--case").first().map_or((0..4).collect(), |c| vec![c.parse().unwrap()]);
    let mut out = Vec::new();
    for case in cases {
        let from = all("--from").first().map(|p| Worths::read(&std::fs::read(p).unwrap(), c.m.homes.len() * n * w * w).unwrap().swap_remove(0));
        let t0 = Instant::now();
        let (x, ticks) = o.work_out(&e, [case & 1 != 0, case & 2 != 0], from.as_ref(), number("--least", 0.02), number("--most", 200.0) as usize);
        let hp = |v: &[u16]| v.iter().map(|x| *x as f64 / 512.0).sum::<f64>() / v.len() as f64;
        let most = |v: &[u16]| *v.iter().max().unwrap() as f32 / 512.0;
        println!("case {case}: {ticks} ticks, {:.0} s; we get {:.2} on average, {:.1} at most; they get {:.2}, {:.1} at most", t0.elapsed().as_secs_f32(), hp(&x.ours), most(&x.ours), hp(&x.theirs), most(&x.theirs));
        if let Some(f) = &from {
            // how far the difference of the two is from what it was: the largest, and where
            let mut off: Vec<(f32, usize)> = (0..x.ours.len()).map(|k| { let d = |x: &Worths| (x.ours[k] as f32 - x.theirs[k] as f32) / 512.0; ((d(&x) - d(f)).abs(), k) }).collect();
            off.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            println!("  the difference of the two moved by over 0.02 in {} places, over 0.1 in {}; most:", off.iter().filter(|x| x.0 > 0.02).count(), off.iter().filter(|x| x.0 > 0.1).count());
            for (hp, k) in off.iter().take(8) {
                let (b, wb, wa, h) = (k % n, k / n % w, k / n / w % w, k / n / w / w);
                println!("    {hp:.3}: we on {:?} waiting {:?}, they on {:?} waiting {:?}: {:.2} {:.2} was {:.2} {:.2}, move {} was {}", c.m.tile(c.m.homes[h]), c.m.waits[wa], c.m.tile(c.m.tiles[b]), c.m.waits[wb], x.ours[*k] as f32 / 512.0, x.theirs[*k] as f32 / 512.0, f.ours[*k] as f32 / 512.0, f.theirs[*k] as f32 / 512.0, x.go[*k], f.go[*k]);
            }
        }
        out.extend(x.bytes());
    }
    std::fs::write(&args[2], out).unwrap();
}
