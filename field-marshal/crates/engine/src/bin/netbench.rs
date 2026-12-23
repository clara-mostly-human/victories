//! netbench NET [THREADS]: how long the first two layers take for both views of a position, and how far the 16-bit way is from the plain one.
use std::time::Instant;
use victris_engine::pvnet::{encode, turns, Inputs, Pass, PvNet, SHORT};
use victris_engine::{turn::RawTurn, Engine};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let threads: usize = a.get(1).map_or(1, |v| v.parse().unwrap());
    let plain = PvNet::load(std::path::Path::new(&a[0])).unwrap();
    let short = plain.clone();
    let e = Engine::shipped(&plain.map);
    // positions of games of random turns
    let mut at: Vec<[Inputs; 2]> = Vec::new();
    let mut r = 1u64;
    let mut list = Vec::new();
    for g in 0..12 {
        let mut s = e.new_match(g);
        while s.result.is_none() && at.len() < 250 * (g as usize + 1) {
            let mut x: [Inputs; 2] = Default::default();
            { let [x0, x1] = &mut x; encode(&e, &s, 0, x0); encode(&e, &s, 1, x1); }
            at.push(x);
            let mut pair = [RawTurn::IDLE; 2];
            for f in 0..2 {
                turns(&e, &s, f, &mut list);
                r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                pair[f] = list[(r >> 33) as usize % list.len()];
            }
            e.step(&mut s, &pair);
        }
    }
    let run = |net: &PvNet| {
        let t = Instant::now();
        std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| {
            let mut p: [Pass; 2] = Default::default();
            for _ in 0..20 { for x in &at { net.hidden_two(x, &mut p); std::hint::black_box(p[0].g); } }
        }); });
        t.elapsed().as_secs_f64() / (20 * at.len()) as f64 * 1e6
    };
    let mut p: [Pass; 2] = Default::default();
    plain.hidden_two(&at[0], &mut p);
    SHORT.store(true, std::sync::atomic::Ordering::Relaxed);
    short.hidden_two(&at[0], &mut p);
    let (mut worst, mut sum, mut unit) = (0.0f32, 0.0f64, 0.0f32);
    let mut q: [Pass; 2] = Default::default();
    for x in &at {
        plain.hidden_two(x, &mut p);
        short.hidden_two(x, &mut q);
        for f in 0..2 {
            let d = (p[f].g - q[f].g).abs();
            worst = worst.max(d);
            sum += (d * d) as f64;
            unit = p[f].a2.iter().zip(&q[f].a2).fold(unit, |m, (a, b)| m.max((a - b).abs()));
        }
    }
    println!("{} positions, score off by at most {worst:.5}, {:.6} on average, a unit by at most {unit:.5}", at.len(), (sum / (2 * at.len()) as f64).sqrt());
    let n: usize = at.iter().flatten().map(|x| x.n).sum();
    let ones: usize = at.iter().flatten().map(|x| x.val[..x.n].iter().filter(|v| **v == 1.0).count()).sum();
    println!("largest input {}", at.iter().flatten().flat_map(|x| x.val[..x.n].to_vec()).fold(0.0f32, |m, v| m.max(v.abs())));
    println!("{:.1} inputs a view, {:.1} of them 1", n as f64 / (2 * at.len()) as f64, ones as f64 / (2 * at.len()) as f64);
    for _ in 0..3 {
        println!("{threads} threads: plain {:.2} us, 16 bits {:.2} us", run(&plain), run(&short));
    }
}
