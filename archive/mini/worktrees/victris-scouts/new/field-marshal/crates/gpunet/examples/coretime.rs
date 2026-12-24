//! scratch timing (not committed): coretime MAP NET.json MS POSITIONS AT_ONCE FLIGHT:CORES...
//! lines a second and longest move per setting, AT_ONCE searches at the same time.
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, Batching, PvConfig, Rng, Search};
use victris_engine::{Engine, State};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let ms: u64 = a[3].parse().unwrap();
    let count: usize = a[4].parse().unwrap();
    let at_once: usize = a[5].parse().unwrap();
    let sets: Vec<(usize, usize)> = a[6..].iter().map(|s| { let (f, c) = s.split_once(':').unwrap(); (f.parse().unwrap(), c.parse().unwrap()) }).collect();
    let mut pos = Vec::new();
    for k in 0..count {
        let mut rng = Rng::new(1000 + k as u64);
        let mut s: State = e.new_match(k as i64 + 1);
        let stop = 6 + rng.below(110) as u32;
        while (s.tick as u32) < stop {
            let mut se = Search::new(&e, &net, PvConfig::default());
            se.iterate(&s, 150);
            let pair = [0, 1].map(|x| pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            let mut m = s; e.step(&mut m, &pair);
            if m.result.is_some() { break; }
            s = m;
        }
        pos.push(s);
    }
    for &(flight, cores) in &sets {
        let res = std::sync::Mutex::new(Vec::<(f64, f64, bool, bool)>::new());
        std::thread::scope(|sc| {
            for _ in 0..at_once {
                sc.spawn(|| {
                    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
                    for s in &pos {
                        while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
                        let mut q = Search::new(&e, &net, PvConfig { max_nodes: 1_200_000, ..Default::default() });
                        let t0 = Instant::now();
                        let r = q.iterate_batched(s, u32::MAX / 2, cores, Some(t0 + Duration::from_millis(ms)), &g, Batching { flight, least: flight / 4, deep: 2, loss: 0.0, ..Default::default() });
                        let el = t0.elapsed().as_secs_f64();
                        res.lock().unwrap().push((r.lines as f64 / el, el * 1000.0, r.gave_up, r.cut));
                    }
                });
            }
        });
        let v = res.into_inner().unwrap();
        let mut lps: Vec<f64> = v.iter().map(|x| x.0).collect(); lps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mean = lps.iter().sum::<f64>() / lps.len() as f64;
        let longest = v.iter().map(|x| x.1).fold(0.0, f64::max);
        println!("flight {flight:5} cores {cores} x{at_once}: {:4.0}k lines/s a search (median {:4.0}k), {:4.0}k in all; longest move {longest:.1} ms; gave up {}, cut {}",
            mean / 1e3, lps[lps.len() / 2] / 1e3, mean * at_once as f64 / 1e3, v.iter().filter(|x| x.2).count(), v.iter().filter(|x| x.3).count());
    }
}
