//! wavetime NETS WIDTH WAVES: a tree of 300,000 lines a map, then WAVES waves with every step in a hand-over of its own: microseconds of GPU time by step.
use victris_engine::{pvnet::PvNet, pvsearch::PvConfig, Engine};
use victris_gpusearch::{game::game, ocean::Ocean, wave::{WAsk, WaveHow, Waves, Sea}, Tables};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (width, waves): (u32, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).unwrap().widened());
    let engines = maps.map(Engine::shipped);
    let how = WaveHow { width, ..WaveHow::with_room(1_000_000) };
    let mut w = Waves::new(Ocean::open((0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect(), &how).unwrap(), &how);
    for m in 0..3 {
        let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
        let g = game(&engines[m], &nets[m], cfg, 2);
        w.plant(m, &g[1].0, &cfg).unwrap();
        w.run(300_000, None, 2, None).unwrap();
        let was = w.told();
        let mut sum: Vec<(String, f64)> = Vec::new();
        for _ in 0..waves {
            for (k, (n, t)) in w.sea.time(&WAsk::new(0, width)).unwrap().into_iter().enumerate() {
                let n = n.split(' ').next().unwrap().to_string();
                let _ = k;
                match sum.iter_mut().find(|s| s.0 == n) { Some(s) => s.1 += t, None => sum.push((n, t)) }
            }
        }
        let now = w.told();
        let all: f64 = sum.iter().map(|s| s.1).sum();
        println!("{:<10} {:.0} lines a wave, {:.0} us: {}", maps[m], (now.lines - was.lines) as f64 / waves as f64, 1e6 * all / waves as f64, sum.iter().map(|s| format!("{} {:.0}", s.0, 1e6 * s.1 / waves as f64)).collect::<Vec<_>>().join(", "));
    }
}
