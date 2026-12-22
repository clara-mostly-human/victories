//! What a decision loses with more cores feeding the GPU, at the same number of lines:
//!   cores MAP NET.json POSITIONS SEARCHES_AT_ONCE DEEP LINES SETTING...
//! SETTING: FLIGHT:CORES. The loss is against a search of DEEP lines of the same position, 64 under way.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::{Engine, State};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (count, at_once, deep, lines) = (n(3), n(4), n(5) as u32, n(6) as u32);
    let sets: Vec<(usize, usize)> = a[7..].iter().map(|s| s.split_once(':').map(|(f, c)| (f.parse().unwrap(), c.parse().unwrap())).unwrap()).collect();
    let next = AtomicUsize::new(0);
    // by setting: (loss, whether the deep search's own move, share of visits placed elsewhere than by the deep search)
    let all = std::sync::Mutex::new(vec![Vec::<[f64; 3]>::new(); sets.len()]);
    std::thread::scope(|sc| {
        for _ in 0..at_once {
            sc.spawn(|| {
                let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
                let search = |s: &State, lines: u32, flight: usize, cores: usize| {
                    while !g.rested() {
                        std::thread::sleep(Duration::from_micros(50));
                    }
                    let mut q = Search::new(&e, &net, PvConfig { max_nodes: 1_200_000, ..Default::default() });
                    let r = q.iterate_batched(s, lines, cores, None, &g, Batching { flight, least: flight / 4, loss: 0.0, patience: Duration::from_secs(20), ..Default::default() });
                    assert!(!r.gave_up && r.lines >= lines);
                    q.root()
                };
                loop {
                    let k = next.fetch_add(1, SeqCst);
                    if k >= count {
                        break;
                    }
                    // a game played with 150 lines a move and some chance, to a tick of its own
                    let mut rng = Rng::new(1000 + k as u64);
                    let mut s: State = e.new_match(k as i64 + 1);
                    let stop = 6 + rng.below(110) as u32;
                    while (s.tick as u32) < stop {
                        let mut se = Search::new(&e, &net, PvConfig::default());
                        se.iterate(&s, 150);
                        let pair = [0, 1].map(|x| pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
                        let mut m = s;
                        e.step(&mut m, &pair);
                        if m.result.is_some() {
                            break;
                        }
                        s = m;
                    }
                    let truth = search(&s, deep, 64, 2);
                    let mut row = Vec::new();
                    for i in 0..sets.len() {
                        // (taken in turn, so that no setting always runs beside the same neighbours)
                        let (flight, cores) = sets[(i + k) % sets.len()];
                        let q = search(&s, lines, flight, cores);
                        let mut got = [0.0; 3];
                        for x in 0..2 {
                            let sum = |v: &[(victris_engine::RawTurn, u32, f32)]| v.iter().map(|a| a.1 as f64).sum::<f64>();
                            let (tn, qn) = (sum(&truth[x]), sum(&q[x]));
                            let good = truth[x].iter().filter(|t| t.1 as f64 * 200.0 >= tn).map(|t| t.2 as f64).fold(f64::MIN, f64::max);
                            let top = |v: &[(victris_engine::RawTurn, u32, f32)]| v.iter().max_by_key(|a| a.1).unwrap().0;
                            let t = top(&q[x]);
                            let had = truth[x].iter().find(|r| r.0 == t);
                            got[0] += (good - had.filter(|h| h.1 > 0).map_or(-1.0, |h| h.2 as f64)).max(0.0) / 2.0;
                            got[1] += (t == top(&truth[x])) as u32 as f64 / 2.0;
                            got[2] += truth[x].iter().map(|a| (a.1 as f64 / tn - q[x].iter().find(|b| b.0 == a.0).map_or(0.0, |b| b.1 as f64) / qn).abs()).sum::<f64>() / 4.0;
                        }
                        row.push(((i + k) % sets.len(), got));
                    }
                    let mut al = all.lock().unwrap();
                    for (i, got) in row {
                        al[i].push(got);
                    }
                }
            });
        }
    });
    let al = all.lock().unwrap();
    println!("{} {} positions, {lines} lines, against {deep}", a[1], al[0].len());
    let m = |v: Vec<f64>| {
        let n = v.len() as f64;
        let m = v.iter().sum::<f64>() / n;
        (m, 1.96 * (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / n / n).sqrt())
    };
    for (i, set) in a[7..].iter().enumerate() {
        let col = |c: usize| m(al[i].iter().map(|g| g[c]).collect());
        // the same positions in both, so the difference is surer than either
        let d = |c: usize| m(al[i].iter().zip(&al[0]).map(|(p, q)| p[c] - q[c]).collect());
        println!("  {set:>7}: loses {:.5} +- {:.5} a decision ({:+.5} +- {:.5} against {}); the deep search's move {:.1}% ({:+.1} +- {:.1}); visits placed elsewhere {:.2}% ({:+.2} +- {:.2})", col(0).0, col(0).1, d(0).0, d(0).1, a[7], 100.0 * col(1).0, 100.0 * d(1).0, 100.0 * d(1).1, 100.0 * col(2).0, 100.0 * d(2).0, 100.0 * d(2).1);
    }
}
