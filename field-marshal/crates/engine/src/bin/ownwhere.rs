//! ownwhere MAP NET FILES.own...: where the network's moves are farthest from what its search found: the distance (KL, in nats) by situation, and
//! how much of it is about where to go and how much about what to fire.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::ownlog::{Game, SEEN, UNSEEN};
use victris_engine::pvnet::{class_of, turns, PvNet, ATTACKS, CLASSES};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let mut games: Vec<Game> = a[2..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    games.iter_mut().for_each(|g| g.with_since(&e));
    let next = AtomicUsize::new(0);
    // by situation: turns, distance in all, of the going, of the attack once the going is given, same first choice
    let all: Mutex<BTreeMap<String, [f64; 5]>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| {
        let mut by: BTreeMap<String, [f64; 5]> = BTreeMap::new();
        while let Some(g) = games.get(next.fetch_add(1, Relaxed)) {
            for r in g.recs.iter().filter(|r| r.kind == SEEN || r.kind == UNSEEN) {
                let (x, s) = (r.me as usize, &r.s);
                let sum: f64 = r.pol.iter().map(|v| *v as f64).sum();
                if sum == 0.0 { continue; }
                let p: Vec<f64> = r.pol.iter().map(|v| *v as f64 / sum).collect();
                let l = net.eval(&e, s).logits[x];
                let mut can = r.offer;
                let mut list = Vec::new();
                turns(&e, s, x, &mut list);
                list.iter().for_each(|t| can[class_of(t)] = true);
                (0..CLASSES).for_each(|c| can[c] |= r.pol[c] > 0);
                let top = (0..CLASSES).filter(|c| can[*c]).map(|c| l[c] as f64).fold(f64::MIN, f64::max);
                let mut q: Vec<f64> = (0..CLASSES).map(|c| if can[c] { (l[c] as f64 - top).exp() } else { 0.0 }).collect();
                let z: f64 = q.iter().sum();
                q.iter_mut().for_each(|v| *v /= z);
                let kl = |p: &[f64], q: &[f64]| p.iter().zip(q).filter(|(p, _)| **p > 0.0).map(|(p, q)| p * (p / q.max(1e-9)).ln()).sum::<f64>();
                let go = |p: &[f64]| p.chunks(ATTACKS).map(|c| c.iter().sum::<f64>()).collect::<Vec<f64>>();
                let (d, dg) = (kl(&p, &q), kl(&go(&p), &go(&q)));
                let best = |p: &[f64]| (0..CLASSES).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap();
                let hit = (best(&p) == best(&q)) as u8 as f64;
                let (me, it) = (&s.fighters[x], &s.fighters[1 - x]);
                let theirs = s.projectiles().iter().any(|v| v.owner as usize != x) || s.areas().iter().any(|v| v.owner as usize != x);
                let far = (me.pos[0] - it.pos[0]).abs().max((me.pos[1] - it.pos[1]).abs());
                let seen = if r.kind == SEEN { "in sight" } else { "out of sight" };
                let free = me.cd_move == 0 || me.cd_dash == 0;
                let b = best(&p);
                let what = ["nothing", "a shot", "frost", "a push"][b % ATTACKS];
                for k in ["0 all".to_string(), format!("1 {seen}"), format!("2 {seen}, {}", if theirs { "something of theirs in the air" } else { "nothing of theirs in the air" }),
                    format!("3 {seen}, {}", if free { "free to go" } else { "feet still waiting" }), format!("4 {seen}, {} apart", ["0 to 2", "3 to 5", "6 to 8", "9 or more"][(far as usize / 3).min(3)]),
                    format!("5 the search's first choice: {}, {what}", ["stay", "step", "dash"][(b / ATTACKS > 0) as usize + (b / ATTACKS > 8) as usize])] {
                    let v = by.entry(k).or_default();
                    for (v, n) in v.iter_mut().zip([1.0, d, dg, d - dg, hit]) { *v += n; }
                }
            }
        }
        let mut all = all.lock().unwrap();
        for (k, v) in by { let w = all.entry(k).or_default(); for (w, v) in w.iter_mut().zip(v) { *w += v; } }
    }); });
    let all = all.into_inner().unwrap();
    let whole = all["0 all"];
    for (k, v) in &all {
        println!("{:>58}: {:5.1}% of turns, {:5.1}% of the distance; {:.3} a turn, going {:.3}, attack {:.3}; same first choice {:.0}%", &k[2..], 100.0 * v[0] / whole[0], 100.0 * v[1] / whole[1], v[1] / v[0], v[2] / v[0], v[3] / v[0], 100.0 * v[4] / v[0]);
    }
}
