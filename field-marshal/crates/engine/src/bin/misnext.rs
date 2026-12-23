//! misnext NET MAP LINES EVERY FILE.own ..: what the search itself thinks of stepping closer with the shot against shooting where it stands, and of waiting, in the turns that checks/drawn.rs measures by chance: the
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
                let Some(o) = g.recs.iter().find(|w| w.tick == r.tick && w.me != r.me && w.pol.iter().any(|p| *p > 0)) else { continue };
                if n % every == 0 { q.push((r.clone(), o.pol, if c > 0.01 { s * c / (s + c) } else { 0.0 }, if w > 0.01 { s * w / (s + w) } else { 0.0 })) }
            }
        }
    }
    let deep: u32 = std::env::var("DEEP").ok().and_then(|d| d.parse().ok()).unwrap_or(lines);
    let (next, rows) = (AtomicUsize::new(0), Mutex::new(Vec::<Vec<f64>>::new()));
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| while let Some((r, their, wc, _)) = q.get(next.fetch_add(1, Relaxed)) {
        let me = r.me as usize;
        let cfg = PvConfig { lead_at: 256, max_nodes: 400_000, corner: [2; 2], reach: true, whole: true, dodge: true, dodge_into: true, odds: [2; 2], sum_aims: 2, even_root: 0.25, ..Default::default() };
        let mut s = Search::new(&e, &net, cfg.clone());
        s.iterate(&r.s, lines);
        let root = s.root();
        let top = |k: usize| (0..root[me].len()).filter(|i| kind(r, class_of(&root[me][*i].0)) == k).max_by_key(|i| root[me][*i].1);
        let (Some(st), Some(cl)) = (top(3), top(4)) else { continue };
        // the other's turns: as our tree has them, and as its own search had them in the game
        let o = &root[1 - me];
        let all: f64 = o.iter().map(|t| t.1 as f64).sum();
        let sum: f64 = their.iter().map(|p| *p as f64).sum();
        let best = (0..CLASSES).max_by_key(|c| (their[*c], CLASSES - c)).unwrap();
        let in_game = |c: usize| 0.125 * their[c] as f64 / sum + if c == best { 0.875 } else { 0.0 };
        let mut real = vec![0.0; o.len()];
        for c in 0..CLASSES {
            if let Some(j) = (0..o.len()).filter(|j| class_of(&o[*j].0) == c).max_by_key(|j| o[*j].1) { real[j] = in_game(c) }
        }
        let tree: Vec<f64> = o.iter().map(|t| t.1 as f64 / all).collect();
        // the five likeliest of each
        let mut want: Vec<usize> = Vec::new();
        for l in [&tree, &real] { let mut k: Vec<usize> = (0..o.len()).collect(); k.sort_by(|a, b| l[*b].total_cmp(&l[*a])); want.extend(k.into_iter().take(5)) }
        want.sort(); want.dedup();
        let side = if me == 0 { 1.0 } else { -1.0 };
        let fresh = |i: usize, j: usize| -> (f64, f64) {
            let (mine, his) = (root[me][i].0, o[j].0);
            let mut n = r.s;
            e.step(&mut n, &if me == 0 { [mine, his] } else { [his, mine] });
            if let Some(z) = victris_engine::pvsearch::outcome(&n) { return (z as f64 * side, z as f64 * side) }
            let mut t = Search::new(&e, &net, cfg.clone());
            t.iterate(&n, deep);
            (t.value() as f64 * side, t.net_value() as f64 * side)
        };
        // for each: the mean result in our tree of that pair, and a new search's value of the position after it
        let mut l = [[0.0f64; 2]; 8];
        let (mut wt, mut wr) = (0.0, 0.0);
        for &j in &want {
            let cell = |i: usize| { let (v, n) = if me == 0 { s.pair(i, j) } else { s.pair(j, i) }; (v as f64 * side, n) };
            let (a, b) = (cell(st), cell(cl));
            if a.1 == 0 || b.1 == 0 { continue }
            let (x, y) = (fresh(st, j), fresh(cl, j));
            for (k, (p, q)) in [(a.0, b.0), (x.0, y.0), (x.1, y.1)].into_iter().enumerate() {
                l[k][0] += tree[j] * p; l[k][1] += tree[j] * q;
                l[k + 3][0] += real[j] * p; l[k + 3][1] += real[j] * q;
            }
            wt += tree[j]; wr += real[j];
        }
        if wt == 0.0 || wr == 0.0 { continue }
        let mut row = vec![*wc, (root[me][cl].2 - root[me][st].2) as f64, root[me][cl].1 as f64, root[me][st].1 as f64];
        for k in 0..6 { let w = if k < 3 { wt } else { wr }; row.push((l[k][1] - l[k][0]) / w) }
        for k in 0..6 { let w = if k < 3 { wt } else { wr }; row.push(l[k][0] / w) }
        row.push(wt); row.push(wr); row.push(s.value() as f64 * side);
        rows.lock().unwrap().push(row);
    }); });
    let rows = rows.into_inner().unwrap();
    let all: f64 = rows.iter().map(|r| r[0]).sum();
    let say = |name: &str, v: usize| {
        let m = rows.iter().map(|r| r[0] * r[v]).sum::<f64>() / all;
        let s = rows.iter().map(|r| (r[0] * (r[v] - m)).powi(2)).sum::<f64>().sqrt() / all;
        println!("   {name:90} {:+.2} +-{:.2}", m / 0.0102, 1.96 * s / 0.0102);
    };
    println!("{} turns, {lines} lines, {deep} after the turn. Stepping closer with the shot less shooting standing, hp:", rows.len());
    say("the search's own results of the two turns", 1);
    say("its results against the other's likely turns, by the tree's shares", 4);
    say("a new search of the positions after them, same shares", 5);
    say("the network alone there, same shares", 6);
    say("the tree's results, the other's turns as in the game", 7);
    say("a new search, the other's turns as in the game", 8);
    say("the network alone, the other's turns as in the game", 9);
    let pair = |name: &str, v: usize, w: usize| {
        let m = rows.iter().map(|r| r[0] * (r[v] - r[w])).sum::<f64>() / all;
        let s = rows.iter().map(|r| (r[0] * (r[v] - r[w] - m)).powi(2)).sum::<f64>().sqrt() / all;
        println!("   {name:90} {:+.2} +-{:.2}", m / 0.0102, 1.96 * s / 0.0102);
    };
    println!(" turn by turn, what each adds to closer less standing:");
    pair("the other's likely turns only, for all its turns", 4, 1);
    pair("a new search after the turn, for the tree's result (the tree's shares)", 5, 4);
    pair("the other's turns as in the game, for the tree's shares (tree's results)", 7, 4);
    pair("a new search after the turn, for the tree's result (as in the game)", 8, 7);
    pair("all of it: a new search after the turns of the game, for the search's own results", 8, 1);
    println!(" the value of shooting standing itself:");
    for (n, v) in [("the root's value", 18), ("tree, tree's shares", 10), ("new search, tree's shares", 11), ("network, tree's shares", 12), ("tree, as in the game", 13), ("new search, as in the game", 14), ("network, as in the game", 15), ("share of the tree's turns covered (x 0.0102)", 16), ("of the game's", 17)] { say(n, v) }
}
