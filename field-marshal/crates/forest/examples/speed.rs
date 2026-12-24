//! How many lines a second the GPU plays for many trees at once, as in training games: every tree is searched, goes on with turns drawn from its lines, and is
//! searched again. No two trees are alike: they would ask the network about the same boards.
//!   speed FOLDER [MAP] [SECONDS] [TREES]
//! FOLDER has 512x256 networks as MAP.json. FOREST_TIME=N times each step of the waves of one hand-over in N by itself, which costs speed.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{aims_of, PvConfig, Rng};
use victris_engine::Engine;
use victris_forest::forest::How;
use victris_gpusearch::flow::{FlowHow, Slow};
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::tree::GAct;
use victris_gpusearch::{GAims, Tables};

/// Lines of a decision.
const LINES: u32 = 6400;

fn main() {
    let arg = |i: usize, or: &str| std::env::args().nth(i).unwrap_or(or.into());
    let (folder, map) = (std::env::args().nth(1).expect("speed FOLDER [MAP] [SECONDS] [TREES]"), arg(2, "pillars-21"));
    let (seconds, trees): (u64, usize) = (arg(3, "60").parse().unwrap(), arg(4, "512").parse().unwrap());
    let e = Engine::shipped(&map);
    let net = PvNet::load(std::path::Path::new(&format!("{folder}/{map}.json"))).unwrap().widened();
    let cfg = PvConfig { even_root: 0.25, corner: [3; 2], reach: true, whole: true, dodge: true, dodge_into: true, ..PvConfig::default() };
    let time = std::env::var("FOREST_TIME").map_or(0, |v| v.parse().unwrap());
    let how = How { store: (64 + trees * 7) << 20, trees: 2 * trees, time, ..How::default() };
    let forest = victris_forest::open(how, &e, cfg.c, cfg.fpu, cfg.even).unwrap();
    let mind = forest.mind(&net).unwrap();
    // the roots: what `lines` says of the positions of a few games
    let small = FlowHow { most: 1, even: cfg.even, ..FlowHow::with_room(4_000) };
    let mut lines = Lines::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &small, 16, 1), &Rules::new(&cfg, 1, small.max_nodes, small.max_acts));
    let roots: Vec<_> = victris_gpusearch::game::game(&e, &net, PvConfig::default(), 64).into_iter().map(|(s, _)| {
        lines.plant(0, &s, &cfg).unwrap();
        let acts = lines.root_lists().map(|l| l.iter().map(|a| GAct { code: a.code(), prior: a.prior, n: 0, w: 0.0 }).collect::<Vec<_>>());
        (s, lines.at(0).v, acts)
    }).collect();
    let (over, decisions) = (AtomicBool::new(false), AtomicU64::new(0));
    std::thread::scope(|t| {
        for i in 0..trees {
            let (mind, roots, over, decisions, cfg) = (&mind, &roots, &over, &decisions, &cfg);
            t.spawn(move || {
                let plot = mind.plot(i);
                let (mut at, mut rng) = (i, Rng::new(i as u64 + 1));
                while !over.load(Relaxed) {
                    let (s, v, acts) = &roots[at % roots.len()];
                    at += 1;
                    let (tiles, corner) = aims_of(cfg, s);
                    let acts = [0, 1].map(|x| {
                        let mut l = acts[x].clone();
                        l.iter_mut().for_each(|a| a.prior *= 0.5 + rng.unit() as f32);
                        let sum: f32 = l.iter().map(|a| a.prior).sum();
                        l.iter_mut().for_each(|a| a.prior /= sum);
                        l
                    });
                    let mut tree = plot.plant(s, GAims::new(&tiles, corner), *v, [&acts[0], &acts[1]], LINES).unwrap();
                    for _ in 0..10 {
                        tree.send(tree.root().0 + LINES);
                        tree.wait();
                        decisions.fetch_add(1, Relaxed);
                        let (n, _, _, l) = tree.root();
                        let [a, b] = [0, 1].map(|x| {
                            let mut left = rng.below(n as usize) as u32;
                            l[x].iter().position(|a| { let here = left < a.n; left = left.saturating_sub(a.n); here }).unwrap() as u32
                        });
                        if over.load(Relaxed) || !tree.step(a << 16 | b, LINES) { break; }
                    }
                }
            });
        }
        let (mut last, mut had) = ([0; 7], 0);
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            let from = Instant::now();
            std::thread::sleep(Duration::from_secs(10).min(end - from));
            let now = decisions.load(Relaxed);
            println!("{} decisions; {}", now - had, forest.say(&mut last, from.elapsed().as_secs_f64()));
            had = now;
        }
        over.store(true, Relaxed);
    });
    forest.close();
}
