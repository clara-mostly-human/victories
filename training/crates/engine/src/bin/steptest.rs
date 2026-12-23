//! steptest NET MAP LINES RULE,.. MANY FILE.own ..: do both sides of the search fall into step? Turns in sight of our own games where the mix is needed (the table of `mixturn` has a gain of 0.05 or more).
//! The judge: our 8 most searched turns (and best answers) against the other's 8, every pair stepped on and searched by itself with JUDGE lines (env, 4,000), by the plain rule or with JSHAKE; the table solved as
//! a game. Then a search of LINES lines by each rule: how far its value is off the table's, what an opponent that knew its shares could take beyond the table's value (by its shares of the lines and by the
//! earned ones), and what one that knew its most searched turn could.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::mixturn::{solve, How, Table};
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, PvConfig, Search};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, FState};
/// p: today's. cCHANCE@FROM: chance turns from each side's counts at positions with FROM lines. tCHANCE@FROM: from the solved table of the position. With +r the root is read as a table of the pairs met; with
/// +mLINES the pairs of the 7 most searched turns of each side are filled up to LINES each first.
struct Rule { kind: char, chance: f32, from: u32, table: bool, fill: u32 }
fn rule(s: &str) -> Rule {
    let (pick, read) = s.split_once('+').unwrap_or((s, ""));
    let (kind, rest) = pick.split_at(1);
    let (c, f) = rest.split_once('@').unwrap_or((rest, "2"));
    let n = |v: &str| v.parse::<f32>().unwrap_or(0.0);
    Rule { kind: kind.chars().next().unwrap(), chance: n(c), from: n(f) as u32, table: !read.is_empty(), fill: read.strip_prefix('m').map_or(0, |v| n(v) as u32) }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap().widened();
    net.one_ages();
    let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (lines, rules, many): (Vec<u32>, Vec<Rule>, usize) = (a[2].split(',').map(|v| v.parse().unwrap()).collect(), a[3].split(',').map(rule).collect(), a[4].parse().unwrap());
    let (judge, all_turns) = (env("JUDGE", 4000.0) as u32, std::env::var("ALL").is_ok());
    // WIDE: how far the root of a search that is graded is widened (the lesson games: 0.25)
    let wide = env("WIDE", 0.05);
    let cfg = |r: &Rule, judged: bool| PvConfig { lead_at: 256, max_nodes: 400_000, corner: [2; 2], reach: true, whole: true, dodge: true, dodge_into: true, odds: [2; 2], sum_aims: 2, even_root: if judged { 0.05 } else { wide }, shake: r.chance, shake_from: r.from, settle: r.kind == 't', ..Default::default() };
    // JTABLE: every pair's own search is read as a table too
    let by_table = std::env::var("JTABLE").is_ok();
    let plain = rule("p");
    let mut q = Vec::new();
    for f in &a[5..] {
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            g.with_since(&e);
            // (at most two turns of a game, far apart)
            let l: Vec<_> = g.recs.iter().filter(|r| r.kind == SEEN && r.tick >= 12 && r.me == 0 && r.s.fighters.iter().all(|f| f.state == FState::Idle)).collect();
            for k in [l.len() / 3, l.len() * 2 / 3] { if let Some(r) = l.get(k) { q.push((*r).clone()) } }
        }
    }
    let (next, done, rows) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Vec::<Vec<[f32; 5]>>::new()));
    let threads = env("THREADS", 3.0) as usize;
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| while let Some(r) = q.get(next.fetch_add(1, Relaxed)) {
        if done.load(Relaxed) >= many { break }
        // is it a turn where the mix is needed?
        let mut s = Search::new(&e, &net, cfg(&plain, true));
        s.iterate(&r.s, 6400);
        let root = s.root();
        if !all_turns {
            let how = How { floor: 1, ..How::default() };
            let Some(t) = Table::of(&e, &r.s, &root, 0, &how, &|i, j| s.pair(i, j)) else { continue };
            s.fill_pairs(&r.s, &t.pairs(), 100, 100_000, None);
            if t.solve(&how, &|i, j| s.pair(i, j)).is_none_or(|m| m.gain < 0.05) { continue }
        }
        done.fetch_add(1, Relaxed);
        // the judge's turns: the most searched of either rule
        let mut lists: [Vec<RawTurn>; 2] = Default::default();
        let mut found = Vec::new();
        for l in &lines { for k in &rules {
            let mut s = Search::new(&e, &net, cfg(k, false));
            let began = std::time::Instant::now();
            s.iterate(&r.s, *l);
            let took = began.elapsed().as_secs_f32() * 1e3;
            if k.fill > 0 {
                let list = s.root();
                let of = |x: usize| { let mut o: Vec<usize> = (0..list[x].len()).filter(|i| list[x][*i].1 > 0).collect(); o.sort_by_key(|i| std::cmp::Reverse(list[x][*i].1)); o.truncate(7); o };
                let (o, t) = (of(0), of(1));
                let pairs: Vec<_> = o.iter().flat_map(|i| t.iter().map(move |j| (*i, *j))).filter(|(i, j)| { let mut o = r.s; e.step(&mut o, &[list[0][*i].0, list[1][*j].0]); outcome(&o).is_none() }).collect();
                s.fill_pairs(&r.s, &pairs, k.fill, 1_000_000, None);
            }
            let root = s.root();
            for x in 0..2 {
                let mut o: Vec<_> = root[x].iter().filter(|t| t.1 > 0).collect();
                o.sort_by_key(|t| std::cmp::Reverse(t.1));
                for t in o.iter().take(8) { if !lists[x].contains(&t.0) { lists[x].push(t.0) } }
            }
            let (mix, worth) = s.root_settled(&r.s);
            // (the second reading: the table's own shares where the rule has them, else the earned ones)
            found.push((if k.table { worth } else { s.value() }, root, if k.table { mix } else { s.root_earned() }, took));
        } }
        let (m, n) = (lists[0].len(), lists[1].len());
        let mut t = vec![0f32; m * n];
        for i in 0..m { for j in 0..n {
            let mut o = r.s;
            e.step(&mut o, &[lists[0][i], lists[1][j]]);
            t[i * n + j] = outcome(&o).unwrap_or_else(|| { let mut s = Search::new(&e, &net, cfg(&plain, true)); s.iterate(&o, judge); if by_table { s.root_settled(&o).1 } else { s.value() } });
        } }
        let x = solve(&t, m, n);
        let turned: Vec<f32> = (0..m * n).map(|k| -t[k % m * n + k / m]).collect();
        let y = solve(&turned, n, m);
        let least = |x: &[f32]| (0..n).map(|j| (0..m).map(|i| x[i] * t[i * n + j]).sum::<f32>()).fold(f32::MAX, f32::min);
        let most = |y: &[f32]| (0..m).map(|i| (0..n).map(|j| y[j] * t[i * n + j]).sum::<f32>()).fold(f32::MIN, f32::max);
        let worth = (least(&x) + most(&y)) / 2.0;
        let row: Vec<[f32; 5]> = found.iter().map(|(v, root, earned, took)| {
            let part = |x: usize, w: &dyn Fn(&RawTurn) -> f32| { let p: Vec<f32> = lists[x].iter().map(w).collect(); let all: f32 = p.iter().sum(); p.iter().map(|v| v / all.max(1e-9)).collect::<Vec<_>>() };
            let count = |x: usize| part(x, &|t| root[x].iter().find(|o| o.0 == *t).map_or(0.0, |o| o.1 as f32));
            let earn = |x: usize| part(x, &|t| earned[x].iter().find(|o| o.0 == *t).map_or(0.0, |o| o.1));
            let one = |x: usize| { let p = count(x); let b = (0..p.len()).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap(); (0..p.len()).map(|i| (i == b) as u8 as f32).collect::<Vec<_>>() };
            let open = |a: &[f32], b: &[f32]| (worth - least(a) + most(b) - worth) / 2.0;
            [v - worth, open(&count(0), &count(1)), open(&earn(0), &earn(1)), open(&one(0), &one(1)), *took]
        }).collect();
        println!("tick {} table {worth:+.3} ({m} by {n}): {}", r.tick, row.iter().map(|r| format!("{:+.3} {:.3} {:.3} {:.3}", r[0], r[1], r[2], r[3])).collect::<Vec<_>>().join(" | "));
        rows.lock().unwrap().push(row);
    }); });
    let rows = rows.into_inner().unwrap();
    println!("{} turns. rule: value off (mean size, mean) | open to one that knows the shares | the earned shares | the most searched turn", rows.len());
    let mut k = 0;
    for l in &lines { for (_, s) in rules.iter().zip(a[3].split(',')) {
        let c = |f: &dyn Fn(&[f32; 5]) -> f32| { let v: Vec<f32> = rows.iter().map(|r| f(&r[k])).collect(); let m = v.iter().sum::<f32>() / v.len() as f32; let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt(); format!("{m:+.4} +-{:.4}", 1.96 * sd / (v.len() as f32).sqrt()) };
        println!("{l} lines, {s}: {} , {} | {} | {} | {} | {} ms", c(&|r| r[0].abs()), c(&|r| r[0]), c(&|r| r[1]), c(&|r| r[2]), c(&|r| r[3]), c(&|r| r[4]));
        k += 1;
    } }
}
