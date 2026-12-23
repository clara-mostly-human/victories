//! ownfloor MAP NET OTHERS N LINES FILES.own...: how near to a lesson's moves can a network come at all? N turns in sight, drawn evenly from the
//! lessons, are searched again from scratch with each network of OTHERS (neighbouring generations, as the lessons of one pass come from ten of
//! them). Printed: how far the lesson's shares are (KL, in nats) from NET's own, from one other search's, and from the mean of all others',
//! which is the best guess at what a search finds there: no teaching brings a network nearer than that.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::{class_of, turns_full, PvNet, CLASSES};
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let others: Vec<PvNet> = a[2].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let (n, lines): (usize, u32) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut games: Vec<Game> = a[5..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    games.iter_mut().for_each(|g| g.with_since(&e));
    let recs: Vec<_> = games.iter().flat_map(|g| g.recs.iter().filter(|r| r.kind == SEEN && r.pol.iter().any(|v| *v > 0))).collect();
    let step = (recs.len() / n).max(1);
    let next = AtomicUsize::new(0);
    // per turn: entropy of the lesson, KL to the network, to each other search, to their mean, mean KL between two others, KL net to that mean
    let all: Mutex<Vec<Vec<f64>>> = Mutex::new(Vec::new());
    let kl = |p: &[f64], q: &[f64]| p.iter().zip(q).filter(|(p, _)| **p > 0.0).map(|(p, q)| p * (p / q.max(1e-4)).ln()).sum::<f64>();
    let norm = |v: Vec<f64>| { let z: f64 = v.iter().sum(); v.into_iter().map(|x| x / z.max(1e-9)).collect::<Vec<f64>>() };
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| loop {
        let k = next.fetch_add(1, Relaxed);
        if k >= n || k * step >= recs.len() { break; }
        let r = recs[k * step];
        let (x, s) = (r.me as usize, &r.s);
        let p = norm(r.pol.iter().map(|v| *v as f64).collect());
        let l = net.eval(&e, s).logits[x];
        let mut can = r.offer;
        let mut list = Vec::new();
        turns_full(&e, s, x, &[], 2, &mut list);
        list.iter().for_each(|t| can[class_of(t)] = true);
        (0..CLASSES).for_each(|c| can[c] |= r.pol[c] > 0);
        let top = (0..CLASSES).filter(|c| can[*c]).map(|c| l[c] as f64).fold(f64::MIN, f64::max);
        let q = norm((0..CLASSES).map(|c| if can[c] { (l[c] as f64 - top).exp() } else { 0.0 }).collect());
        let found: Vec<Vec<f64>> = others.iter().map(|o| {
            let mut z = Search::new(&e, o, PvConfig { lead_at: 256, max_nodes: 150_000, corner: [2; 2], even_root: 0.25, ..Default::default() });
            z.iterate(s, lines);
            let mut v = vec![0.0; CLASSES];
            z.root_earned()[x].iter().for_each(|(t, n)| v[class_of(t)] += *n as f64);
            norm(v)
        }).collect();
        let mean: Vec<f64> = (0..CLASSES).map(|c| found.iter().map(|f| f[c]).sum::<f64>() / found.len() as f64).collect();
        let best = |p: &[f64]| (0..CLASSES).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap();
        let h = -p.iter().filter(|p| **p > 0.0).map(|p| p * p.ln()).sum::<f64>();
        let mut row = vec![h, kl(&p, &q), kl(&p, &found[0]), kl(&p, &mean), found.iter().map(|f| kl(f, &q)).sum::<f64>() / found.len() as f64, kl(&mean, &q)];
        row.extend([&q, &found[0], &mean].map(|v| (best(&p) == best(v)) as u8 as f64));
        all.lock().unwrap().push(row);
    }); });
    let all = all.into_inner().unwrap();
    let m = all.len() as f64;
    for (i, t) in ["spread of the lesson's shares", "lesson from the network", "lesson from one other search", "lesson from the mean of the others", "one other search from the network", "mean of the others from the network",
        "same first choice: network", "same first choice: one other search", "same first choice: the mean"].iter().enumerate() {
        let mu = all.iter().map(|r| r[i]).sum::<f64>() / m;
        let sd = (all.iter().map(|r| (r[i] - mu).powi(2)).sum::<f64>() / m).sqrt();
        println!("{t:40} {mu:.4} +-{:.4}", 1.96 * sd / m.sqrt());
    }
}
