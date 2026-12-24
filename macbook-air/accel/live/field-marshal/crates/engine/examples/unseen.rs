//! Two networks on held-out fogged games, by whether the fighter saw its opponent: unseen MAP SMALL.json BIG.json FILES.az...
//! Out of sight the board is the one its live search looked at: the opponent on the tile it was guessed to be on.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::{azdata::GameLog, pvnet::{class_of, encode, turns, Inputs, Pass, PvNet, CLASSES}, Engine};
#[derive(Default, Clone, Copy)]
struct Sum { n: f64, l: [[f64; 2]; 2] }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::shipped(&a[1]);
    let nets = [2, 3].map(|i| PvNet::load(std::path::Path::new(&a[i])).unwrap());
    let (next, files) = (AtomicUsize::new(0), &a[4..]);
    // a game: [seen, guessed, truth of the guessed] sums, so that the margin counts games, not positions
    let games: Mutex<Vec<[Sum; 4]>> = Mutex::new(Vec::new());
    std::thread::scope(|sc| { for _ in 0..4 { sc.spawn(|| loop {
        let Some(f) = files.get(next.fetch_add(1, Relaxed)) else { break };
        let (mut x, mut p, mut ts) = (Inputs::default(), Pass::default(), Vec::new());
        for g in GameLog::read_all(&std::fs::read(f).unwrap()).iter().step_by(64) {
            let mut sums = [Sum::default(); 4];
            let mut s = e.new_match(g.seed);
            for t in &g.ticks {
                if s.result.is_some() { break; }
                if let Some(pol) = &t.pol { for me in 0..2 {
                    let total: f64 = pol[me].iter().map(|v| *v as f64).sum();
                    if total <= 0.0 { continue; }
                    let near = victris_engine::observe::can_see(&e.rules, &e.map, s.fighters[me].pos, s.fighters[1 - me].pos);
                    let mut boards = vec![(if near { 0 } else { 3 }, s)];
                    if let Some(at) = t.guess[me] { let mut b = s; b.fighters[1 - me].pos = at; boards = vec![(1, b), (2, s)]; }
                    for (kind, b) in boards {
                        let mut legal = [false; CLASSES];
                        turns(&e, &b, me, &mut ts);
                        for v in &ts { legal[class_of(v)] = true; }
                        for c in 0..CLASSES { legal[c] |= pol[me][c] > 0; }
                        if legal.iter().filter(|l| **l).count() < 2 { continue; }
                        let q = &mut sums[kind];
                        q.n += 1.0;
                        for (k, net) in nets.iter().enumerate() {
                            // the score is one number from both views, first ours, then theirs
                            encode(&e, &b, me, &mut x); net.forward(&x, &mut p);
                            let own = p.g;
                            let top = (0..CLASSES).filter(|c| legal[*c]).map(|c| p.logits[c]).fold(f32::MIN, f32::max);
                            let z: f64 = (0..CLASSES).filter(|c| legal[*c]).map(|c| ((p.logits[c] - top) as f64).exp()).sum::<f64>().ln();
                            q.l[k][0] -= (0..CLASSES).filter(|c| pol[me][*c] > 0).map(|c| pol[me][c] as f64 / total * ((p.logits[c] - top) as f64 - z)).sum::<f64>();
                            encode(&e, &b, 1 - me, &mut x); net.forward(&x, &mut p);
                            let win = 1.0 / (1.0 + (-(own - p.g) as f64).exp());
                            let y = (1.0 + if me == 0 { g.z as f64 } else { -(g.z as f64) }) / 2.0;
                            let w = win.clamp(1e-6, 1.0 - 1e-6);
                            q.l[k][1] -= y * w.ln() + (1.0 - y) * (1.0 - w).ln();
                        }
                    }
                } }
                e.step(&mut s, &t.turns);
            }
            games.lock().unwrap().push(sums);
        }
    }); } });
    let games = games.into_inner().unwrap();
    println!("{} {} games", a[1], games.len());
    for (kind, name) in ["opponent in sight", "out of sight, on the guessed tile", "the same, on its real tile", "out of sight, no guess saved, on its real tile"].iter().enumerate() {
        let n: f64 = games.iter().map(|g| g[kind].n).sum();
        if n == 0.0 { println!("  {name}: none"); continue; }
        for (j, what) in ["moves", "winner"].iter().enumerate() {
            let m = [0, 1].map(|k| games.iter().map(|g| g[kind].l[k][j]).sum::<f64>() / n);
            let d = m[1] - m[0];
            let v: f64 = games.iter().map(|g| { let q = g[kind]; (q.l[1][j] - q.l[0][j] - d * q.n).powi(2) }).sum::<f64>().sqrt() / n;
            println!("  {name}, {n:.0} positions, {what}: small {:.4}, big {:.4}, big minus small {d:+.4} +- {:.4}", m[0], m[1], 1.96 * v);
        }
    }
}
