//! What the views of a batch have in common: the network's inputs that are not zero, on batches of a real search.
//!   shared NETS_FOLDER MAP
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, Slow};
use victris_gpusearch::{cpu, Tables, CAPIN};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let map = a[1].as_str();
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened();
    let e = Engine::shipped(map);
    let t = Tables::new(&e, true).unwrap();
    let how = FlowHow::with_room(60_000);
    let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 512, 2), &how);
    let mut s = e.new_match(3);
    for _ in 0..30 {
        f.plant(0, &s, &PvConfig::default()).unwrap();
        f.run(400, None, 2, None).unwrap();
        let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
        e.step(&mut s, &best);
        if s.result.is_some() { s = e.new_match(4); }
    }
    f.plant(0, &s, &PvConfig::default()).unwrap();
    f.run(20_000, None, 2, None).unwrap();
    let n = f.told().1;
    let (_, pos, _, _) = f.chip.tree();
    let from = n - 512;
    let (idx, val, cnt) = cpu::encode(&t, &pos[from..n]);
    let views = 1024;
    println!("{map}: {} rows, positions {from} to {n} of the store", t.n_rows());
    let each: usize = cnt.iter().map(|c| *c as usize).sum();
    println!("inputs not zero a view: {:.1} on average, most {}", each as f64 / views as f64, cnt.iter().max().unwrap());
    let set = |v: usize| (0..cnt[v] as usize).map(move |k| (v, k));
    for step in [1usize, 2] {
        for group in [8usize, 16, 32, 64] {
            let (mut all, mut groups, mut slow) = (0, 0, 0);
            for g in 0..views / group {
                let mut there = std::collections::HashSet::new();
                let mut most = 0;
                for i in 0..group {
                    // step 2: the views of one fighter together
                    let v = if step == 1 { g * group + i } else { let at = g / 2 * 2 * group + 2 * i + g % 2; at };
                    for (v, k) in set(v) { there.insert(idx[v * CAPIN + k]); }
                    most = most.max(cnt[v]);
                }
                all += there.len();
                slow += most as usize;
                groups += 1;
            }
            println!("  {group} views together{}: {:.0} inputs not zero in any of them, the longest list {:.1}", if step == 2 { " of one fighter" } else { "" }, all as f64 / groups as f64, slow as f64 / groups as f64);
        }
    }
    // is an input ever there twice in one view? (the shared first layer keeps one of them)
    let (all, pos_all, _, _) = (f.told().1, f.chip.tree().1, 0, 0);
    let (mut twice, mut seen_views, mut most_cold) = (0, 0, 0);
    for from in (0..all).step_by(512) {
        let part = &pos_all[from..all.min(from + 512)];
        let (idx, _, cnt) = cpu::encode(&t, part);
        for v in 0..2 * part.len() {
            let mut l: Vec<u16> = (0..cnt[v] as usize).map(|k| idx[v * CAPIN + k] as u16).collect();
            l.sort_unstable();
            twice += l.windows(2).filter(|w| w[0] == w[1]).count();
            most_cold = most_cold.max(l.len());
            seen_views += 1;
        }
    }
    println!("  {twice} inputs are there twice in one view, of {seen_views} views of the store; the longest list {most_cold}");
    // how often each input is there
    let mut times = vec![0usize; t.n_rows()];
    let mut ones = 0;
    for v in 0..views { for (v, k) in set(v) { times[idx[v * CAPIN + k] as usize] += 1; ones += (val[v * CAPIN + k] == 1.0) as usize; } }
    let used = times.iter().filter(|t| **t > 0).count();
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    println!("  {used} inputs are there at all; the 16, 32, 64, 128 most frequent make {:?} % of all; values of exactly 1: {:.0}%", [16, 32, 64, 128].map(|k| (100 * sorted[..k].iter().sum::<usize>()) / each), 100.0 * ones as f64 / each as f64);
}
