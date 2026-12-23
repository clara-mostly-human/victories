//! exactcheck LIST TRUTH TICKS [--threads N] [--every K] [--secs S] [--worst] [--attacks] [--one] [--fresh]: `Exact::ask` against
//! lines "GIVES GAME:TICK SEAT worth move:hp:turn .." of the checker, and its time a position. LIST: the replays, a path a line.
//! --one: asked for one first move at a time (the played one); --fresh: new tables for each position.
use std::collections::HashMap;
use std::time::Instant;
use victris_engine::*;
use victris_exact::{Ask, Exact};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |n: &str, d: f64| a.iter().position(|x| x == n).map_or(d, |i| a[i + 1].parse().unwrap());
    let has = |n: &str| a.iter().any(|x| x == n);
    let list = std::fs::read_to_string(&a[0]).unwrap();
    let files: HashMap<&str, &str> = list.lines().map(|p| (std::path::Path::new(p).file_stem().unwrap().to_str().unwrap(), p)).collect();
    let truth = std::fs::read_to_string(&a[1]).unwrap();
    let ticks: u32 = a[2].parse().unwrap();
    let mut kept: HashMap<String, Exact> = HashMap::new();
    let (mut ms, mut wrong, mut moves, mut late, mut lines, mut missing) = (Vec::new(), 0, 0, 0, 0, 0);
    for line in truth.lines().filter(|l| l.starts_with("GIVES")).step_by(num("--every", 1.0) as usize) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let (game, at) = w[1].split_once(':').unwrap();
        let Some(path) = files.get(game) else { missing += 1; continue };
        let (at, seat, worth): (usize, usize, f32) = (at.parse().unwrap(), w[2].parse().unwrap(), w[3].parse().unwrap());
        let r = replay::parse_replay(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        r.ticks.iter().take(at).for_each(|t| { r.engine.step(&mut s, &t.turns); });
        let map = r.engine.map.name.clone();
        if has("--fresh") {
            kept.clear();
        }
        let ex = kept.entry(map).or_insert_with(|| Exact::new(&r.engine));
        let want: Vec<(usize, f32)> = w[4..].iter().map(|m| { let mut p = m.split(':'); (p.next().unwrap().parse().unwrap(), p.next().unwrap().parse().unwrap()) }).collect();
        let only: Vec<usize> = if has("--one") { vec![victris_exact::go_of(&r.ticks[at].turns[seat])] } else { Vec::new() };
        let ask = Ask { ticks, goes: &only, attacks: has("--attacks"), worst: has("--worst"), secs: num("--secs", 1e9), threads: num("--threads", 1.0) as usize, ..Default::default() };
        let t0 = Instant::now();
        let got = ex.ask(&s, seat, &ask);
        ms.push(t0.elapsed().as_secs_f64() * 1e3);
        lines += 1;
        let Some(got) = got else { late += 1; continue };
        if (got.worth - worth).abs() > 0.02 {
            wrong += 1;
            println!("WORTH {} {} here {:.3} there {worth:.3}", w[1], seat, got.worth);
        }
        for m in 0..victris_exact::GOES {
            let there = want.iter().find(|q| q.0 == m).map(|q| q.1);
            if !only.is_empty() && !only.contains(&m) { continue; }
            match (got.goes[m], there) {
                (Some(q), Some(g)) => {
                    moves += 1;
                    let fine = if q.exact { (q.gives - g).abs() <= 0.03 } else { late += 1; q.gives <= g + 0.03 };
                    let least = got.attacks[m].iter().flatten().filter(|q| q.exact).map(|q| q.gives).fold(f32::MAX, f32::min);
                    if !fine || has("--attacks") && got.attacks[m].iter().flatten().all(|q| q.exact) && (least - g).abs() > 0.03 {
                        wrong += 1;
                        println!("MOVE {} {} {m} here {:.3} exact {} by attack {least:.3} there {g:.3}", w[1], seat, q.gives, q.exact);
                    }
                    if let Some((x, _)) = q.worst { if x < q.gives - 0.03 { wrong += 1; println!("WORST {} {} {m} {x:.3} under {:.3}", w[1], seat, q.gives); } }
                }
                (None, None) => {}
                (None, Some(_)) if ask.secs < 1e8 => late += 1,
                (h, t) => { wrong += 1; println!("LIST {} {} {m} here {:?} there {t:?}", w[1], seat, h.map(|q| q.gives)); }
            }
        }
    }
    ms.sort_by(f64::total_cmp);
    let q = |f: f64| ms.get(((ms.len() as f64 - 1.0) * f) as usize).copied().unwrap_or(0.0);
    println!("{lines} positions, {missing} without a replay, {moves} moves, {wrong} wrong, {late} not done in time; ms middle {:.1} 90% {:.1} 99% {:.1} most {:.1}", q(0.5), q(0.9), q(0.99), q(1.0));
}
