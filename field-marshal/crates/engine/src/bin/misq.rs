//! misq NET MAP LINES EVERY FILE.own ..: what the search itself thinks of stepping closer with the shot against shooting where it stands, and of waiting, in the turns that checks/drawn.rs measures by chance: the
//! other in sight 3 to 4 tiles off, the gun loaded, the search's first choice a shot standing. Search anew with LINES lines; the difference of the results (closer less standing, waiting less standing),
//! weighted as there; 12 hp are about 0.122. Then the same by the lines the lesser of the two had.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::{class_of, PvNet, ATTACKS, CLASSES};
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{Engine, FState};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap().widened();
    net.one_ages();
    let (lines, every): (u32, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let far = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    let kind = |r: &victris_engine::ownlog::Rec, c: usize| -> usize {
        let (me, o) = (&r.s.fighters[r.me as usize], &r.s.fighters[1 - r.me as usize]);
        let (m, k) = (c / ATTACKS, c % ATTACKS);
        let p = if m == 0 { me.pos } else { let v = DIR_VEC[(m - 1) % 8]; let l = if m > 8 { 3 } else { 1 }; [me.pos[0] + v[0] * l, me.pos[1] + v[1] * l] };
        (if k == 0 { 0 } else if k == 1 + gun { 1 } else { 2 }) * 3 + if m == 0 { 0 } else if far(p, o.pos) < far(me.pos, o.pos) { 1 } else { 2 }
    };
    let mut q = Vec::new();
    let mut n = 0;
    for f in &a[4..] {
        let t = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default();
        let out: Vec<u64> = t.lines().filter(|l| l.contains(" rival ")).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            if out.contains(&g.id) { continue }
            g.with_since(&e);
            for r in g.recs.iter().filter(|r| r.kind == SEEN && r.tick >= 12) {
                let (me, o) = (&r.s.fighters[r.me as usize], &r.s.fighters[1 - r.me as usize]);
                let d = far(me.pos, o.pos);
                if !(3..=4).contains(&d) || me.state != FState::Idle || me.cd_attack[gun] != 0 || !can_see(&e.rules, &e.map, me.pos, o.pos) { continue }
                let sum: f64 = r.pol.iter().map(|p| *p as f64).sum();
                let best = (0..CLASSES).max_by_key(|c| (r.pol[*c], CLASSES - c)).unwrap();
                if sum <= 0.0 || kind(r, best) != 3 { continue }
                let odds = |k: &[usize]| (0..CLASSES).filter(|c| k.contains(&kind(r, *c))).map(|c| 0.25 * r.pol[c] as f64 / sum + if c == best { 0.75 } else { 0.0 }).sum::<f64>();
                let (s, c, w) = (odds(&[3]), odds(&[4]), odds(&[0, 1, 2]));
                if c <= 0.01 && (w <= 0.01 || std::env::var("CLOSER").is_ok()) { continue }
                n += 1;
                if n % every == 0 { q.push((r.clone(), if c > 0.01 { s * c / (s + c) } else { 0.0 }, if w > 0.01 { s * w / (s + w) } else { 0.0 })) }
            }
        }
    }
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(Vec::<[f64; 8]>::new()));
    std::thread::scope(|sc| for _ in 0..4 { sc.spawn(|| while let Some((r, wc, ww)) = q.get(next.fetch_add(1, Relaxed)) {
        let me = r.me as usize;
        let cfg = PvConfig { lead_at: 256, max_nodes: 400_000, corner: [2; 2], reach: true, whole: true, dodge: true, dodge_into: true, odds: [2; 2], sum_aims: 2, even_root: std::env::var("WIDE").map_or(0.25, |v| v.parse().unwrap()), wide_only: std::env::var("ALONE").is_ok().then_some(me), ..Default::default() };
        let mut s = Search::new(&e, &net, cfg);
        s.iterate(&r.s, lines);
        let root = s.root();
        // the most searched turn of a kind: its lines and its mean result
        let top = |k: &[usize]| root[me].iter().filter(|t| k.contains(&kind(r, class_of(&t.0)))).max_by_key(|t| t.1).map_or((0, 0.0), |t| (t.1, t.2 as f64));
        let (st, cl, wa) = (top(&[3]), top(&[4]), top(&[0, 1, 2]));
        rows.lock().unwrap().push([*wc, cl.1 - st.1, cl.0 as f64, *ww, wa.1 - st.1, wa.0 as f64, st.0 as f64, 0.0]);
    }); });
    let rows = rows.into_inner().unwrap();
    let mean = |w: usize, v: usize, keep: &dyn Fn(&[f64; 8]) -> bool| -> String {
        let l: Vec<(f64, f64)> = rows.iter().filter(|r| r[w] > 0.0 && r[v + 1] > 0.0 && keep(r)).map(|r| (r[w], r[v])).collect();
        let all: f64 = l.iter().map(|x| x.0).sum();
        let m = l.iter().map(|x| x.0 * x.1).sum::<f64>() / all;
        let s = l.iter().map(|x| (x.0 * (x.1 - m)).powi(2)).sum::<f64>().sqrt() / all;
        format!("{:+.2} +-{:.2} hp ({} turns)", m / 0.0102, 1.96 * s / 0.0102, l.len())
    };
    println!("{} turns, {lines} lines. closer less standing: {} | waits less standing: {}", rows.len(), mean(0, 1, &|_| true), mean(3, 4, &|_| true));
    println!("   where the lesser had 200 lines or more: {} | {}", mean(0, 1, &|r| r[2] >= 200.0), mean(3, 4, &|r| r[5] >= 200.0));
}
