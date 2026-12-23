//! samestate MAP A.own .. -- B.own ..: the positions of two heaps of lesson games side by side, by tick: kinds of turn on offer, how often each weapon and the dash are ready, slowed, hp, distance.
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let names: Vec<&str> = e.rules.attacks.iter().map(|a| a.name.as_ref()).collect();
    println!("{names:?}");
    let cut = a.iter().position(|x| x == "--").unwrap();
    let heap = |l: &[String]| -> Vec<Game> { l.iter().flat_map(|f| {
        let t = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default();
        let out: Vec<u64> = t.lines().filter(|l| l.contains(" rival ")).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        Game::read_all(&std::fs::read(f).unwrap()).into_iter().filter(move |g| !out.contains(&g.id)) }).collect() };
    let two = [heap(&a[1..cut]), heap(&a[cut + 1..])];
    let what = ["on offer", "dash ready", "att0 ready", "att1 ready", "att2 ready", "step not ready", "distance", "own hp", "projectiles", "records a game"];
    for (lo, hi) in [(0, 25), (25, 75), (75, 150), (150, 250), (250, 350), (350, 700)] {
        print!("ticks {lo:3} to {hi:3}: ");
        let mut m = Vec::new();
        for h in &two {
            let g: Vec<[f64; 10]> = h.iter().filter_map(|g| {
                let (mut v, mut n) = ([0.0; 10], 0.0);
                for r in g.recs.iter().filter(|r| r.kind == SEEN && r.tick >= lo && r.tick < hi) {
                    let (f, o) = (&r.s.fighters[r.me as usize], &r.s.fighters[1 - r.me as usize]);
                    n += 1.0;
                    v[0] += r.offer.iter().filter(|x| **x).count() as f64; v[1] += (f.cd_dash == 0) as u8 as f64;
                    for k in 0..3 { v[2 + k] += (f.cd_attack[k] == 0) as u8 as f64; }
                    v[5] += (f.cd_move > 0) as u8 as f64; v[6] += (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs()) as f64; v[7] += f.hp as f64; v[8] += r.s.n_projectiles as f64;
                }
                if n == 0.0 { return None }
                v.iter_mut().for_each(|x| *x /= n); v[9] = n; Some(v)
            }).collect();
            let k = g.len() as f64;
            m.push((0..10).map(|i| { let a = g.iter().map(|v| v[i]).sum::<f64>() / k; (a, g.iter().map(|v| (v[i] - a).powi(2)).sum::<f64>() / k / k) }).collect::<Vec<_>>());
        }
        for i in 0..10 { let (p, q) = (m[0][i], m[1][i]); let w = 1.96 * (p.1 + q.1).sqrt(); print!("{} {:.2}/{:.2}{} | ", what[i], p.0, q.0, if (p.0 - q.0).abs() > 1.3 * w { "<<" } else { "" }); }
        println!();
    }
}
