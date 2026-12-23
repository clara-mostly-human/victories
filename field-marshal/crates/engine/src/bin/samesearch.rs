//! samesearch NET MAP LINES EVERY UNTIL FILE.own ..: positions of recorded lesson games, decided in sight before tick UNTIL (each EVERY-th), searched afresh here with LINES lines, one at a time, by the
//! network that played them. How far what was recorded is from that: the kinds of turn on offer, the shares (distance and first choice), the value. For two programs that should be the same
//! search, run it on the games of each: the numbers must agree. Also by tick what the recorded shares look like.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::azdata::shares_earned;
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::{class_of, PvNet, CLASSES};
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap().widened();
    net.one_ages();
    let (lines, every, until): (u32, usize, i32) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut q = Vec::new();
    let mut n = 0;
    for f in &a[5..] {
        let t = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default();
        let out: Vec<u64> = t.lines().filter(|l| l.contains(" rival ")).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            if out.contains(&g.id) { continue }
            g.with_since(&e);
            for r in g.recs.iter().filter(|r| r.kind == SEEN && r.tick < until) { n += 1; if n % every == 0 { q.push((g.id, r.clone())) } }
        }
    }
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(Vec::<[f64; 9]>::new()));
    std::thread::scope(|sc| for _ in 0..4 { sc.spawn(|| while let Some((_, r)) = q.get(next.fetch_add(1, Relaxed)) {
        let me = r.me as usize;
        let cfg = PvConfig { lead_at: 256, max_nodes: 150_000, corner: [2; 2], reach: true, whole: true, dodge: true, odds: [2; 2], even_root: 0.25, ..Default::default() };
        let mut s = Search::new(&e, &net, cfg);
        s.iterate(&r.s, lines);
        let mut offer = [false; CLASSES];
        s.root()[me].iter().for_each(|t| offer[class_of(&t.0)] = true);
        let pol = shares_earned(&s.root_earned()[me]);
        let sum = |p: &[u8; CLASSES]| p.iter().map(|x| *x as f64).sum::<f64>().max(1.0);
        let (x, y) = (sum(&r.pol), sum(&pol));
        let top = |p: &[u8; CLASSES]| (0..CLASSES).max_by_key(|c| p[*c]).unwrap();
        let l1 = (0..CLASSES).map(|c| (r.pol[c] as f64 / x - pol[c] as f64 / y).abs()).sum::<f64>() / 2.0;
        let ent = |p: &[u8; CLASSES], t: f64| -p.iter().filter(|v| **v > 0).map(|v| { let z = *v as f64 / t; z * z.ln() }).sum::<f64>();
        let v = r.q.unwrap_or(0.0) as f64;
        let only = |p: &[bool; CLASSES], q: &[bool; CLASSES]| (0..CLASSES).filter(|c| p[*c] && !q[*c]).count() as f64;
        rows.lock().unwrap().push([(offer == r.offer) as u8 as f64, only(&r.offer, &offer), only(&offer, &r.offer), l1, (top(&r.pol) == top(&pol)) as u8 as f64, ent(&r.pol, x), ent(&pol, y), v - s.value() as f64, (v - s.value() as f64).abs()]);
    }); });
    let rows = rows.into_inner().unwrap();
    let m = |i: usize| { let k = rows.len() as f64; let a = rows.iter().map(|r| r[i]).sum::<f64>() / k; format!("{a:.4} +-{:.4}", 1.96 * (rows.iter().map(|r| (r[i] - a).powi(2)).sum::<f64>() / k / k).sqrt()) };
    println!("{} positions. the same list on offer {}; on offer only in the record {}, only here {}\n  shares: moved {}, same first choice {}, entropy recorded {} here {}\n  value: recorded less here {}, distance {}", rows.len(), m(0), m(1), m(2), m(3), m(4), m(5), m(6), m(7), m(8));
}
