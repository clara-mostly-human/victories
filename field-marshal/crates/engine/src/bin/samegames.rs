//! samegames MAP A.own.. -- B.own..: are the lesson games of two programs alike? For each number the mean of the first and of the second heap, their difference and its 95% margin (games as
//! wholes). Turns decided in sight and out of sight apart: how spread the search's shares are (entropy, share of the first), how many kinds of turn had a share and were on offer, what
//! part of the shares goes to dashes and to each attack, the search's value (its size, its error against the result) and how much it moves from turn to turn.
use victris_engine::ownlog::{Game, NO_TURN, SEEN, UNSEEN};
use victris_engine::pvnet::{ATTACKS, CLASSES, MOVES};
use victris_engine::Engine;

const NAMES: [&str; 18] = ["entropy", "share of the first", "kinds with a share", "kinds on offer", "standing", "steps", "dashes", "no attack", "attack 1", "attack 2", "attack 3",
    "value, its size", "value for seat 0", "error against the result", "change a turn", "turns decided a game", "hp of its own", "distance"];

fn of(g: &Game, kind: u8) -> Option<[f64; 18]> {
    let mut v = [0.0; 18];
    let (mut n, mut m) = (0.0, 0.0);
    let mut last: [Option<(i32, f64)>; 2] = [None; 2];
    for r in g.recs.iter() {
        let me = r.me as usize;
        let q = r.q.map(|q| q as f64);
        let was = last[me & 1];
        if let Some(q) = q { last[me & 1] = Some((r.tick, q)); }
        if r.kind != kind { continue }
        let all: f64 = r.pol.iter().map(|p| *p as f64).sum();
        if all <= 0.0 { continue }
        n += 1.0;
        for c in 0..CLASSES {
            let p = r.pol[c] as f64 / all;
            if p > 0.0 { v[0] -= p * p.ln(); v[2] += 1.0; }
            v[3] += r.offer[c] as u8 as f64;
            let mv = c / ATTACKS;
            v[if mv == 0 { 4 } else if mv < 9 { 5 } else { 6 }] += p;
            v[7 + c % ATTACKS] += p;
        }
        v[1] += *r.pol.iter().max().unwrap() as f64 / all;
        v[16] += r.s.fighters[me].hp as f64;
        let (a, b) = (r.s.fighters[0].pos, r.s.fighters[1].pos);
        v[17] += (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) as f64;
        if let Some(q) = q {
            v[11] += q.abs(); v[12] += q; v[13] += (q - g.z as f64).powi(2);
            if let Some((t, w)) = was { if t + 1 == r.tick { v[14] += (q - w).abs(); m += 1.0; } }
        }
    }
    if n == 0.0 { return None }
    for (i, x) in v.iter_mut().enumerate() { if i == 14 { *x /= f64::max(m, 1.0) } else if i != 15 { *x /= n } }
    v[15] = n;
    Some(v)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let _ = (Engine::shipped(&a[0]), NO_TURN, MOVES);
    let cut = a.iter().position(|x| x == "--").expect("A -- B");
    // games against an attacker stay out (the line of the .txt beside the file says so)
    let heap = |l: &[String]| -> Vec<Game> {
        l.iter().flat_map(|f| {
            let t = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default();
            let out: Vec<u64> = t.lines().filter(|l| l.contains(" rival ")).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
            Game::read_all(&std::fs::read(f).unwrap()).into_iter().filter(move |g| !out.contains(&g.id))
        }).collect()
    };
    let mut two = [heap(&a[1..cut]), heap(&a[cut + 1..])];
    // SHORT=0.57: of the second heap only that share of the games, those that ended first (for a first heap that was cut that way)
    if let Some(x) = std::env::var("SHORT").ok().and_then(|x| x.parse::<f64>().ok()) {
        two[1].sort_by_key(|g| g.recs.iter().map(|r| r.tick).max());
        let n = (two[1].len() as f64 * x).round() as usize;
        two[1].truncate(n);
    }
    let ends = |g: &[Game]| { let n = g.len() as f64; let c = |z: i8| g.iter().filter(|x| x.z == z).count() as f64 / n * 100.0; let mut t: Vec<i32> = g.iter().map(|x| x.recs.iter().map(|r| r.tick).max().unwrap_or(0)).collect(); t.sort(); format!("{} games, first seat won {:.0}%, drawn {:.0}%, ticks mean {:.0}, middle {}", g.len(), c(1), c(0), t.iter().sum::<i32>() as f64 / n, t[t.len() / 2]) };
    println!("first: {}\nsecond: {}", ends(&two[0]), ends(&two[1]));
    for (k, name) in [(SEEN, "IN SIGHT"), (UNSEEN, "OUT OF SIGHT")] {
        println!("{name}");
        let v: Vec<Vec<[f64; 18]>> = two.iter().map(|h| h.iter().filter_map(|g| of(g, k)).collect()).collect();
        for i in 0..18 {
            let ms = |h: &[[f64; 18]]| { let n = h.len() as f64; let m = h.iter().map(|x| x[i]).sum::<f64>() / n; (m, h.iter().map(|x| (x[i] - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0) / n) };
            let ((a, va), (b, vb)) = (ms(&v[0]), ms(&v[1]));
            let w = 1.96 * (va + vb).sqrt();
            println!("  {:26} {a:8.3} {b:8.3}   {:+.3} +-{w:.3}{}", NAMES[i], b - a, if (b - a).abs() > 1.5 * w { "   <<" } else { "" });
        }
    }
}
