//! What a move gets at live speed (as `speed`) with the network of some batches on the Neural Engine:
//!   beside NETS_FOLDER MODELS_FOLDER MAP tail|whole SHARES [TICKS] [ROUNDS] [SPIN_US] [MS A MOVE] [MS WAITING]
//! SHARES: F/N/OUT with commas between: of N batches in turn the first F go to the Neural Engine, OUT are out at once.
//! Every setting plays the same number of moves, one setting after another, ROUNDS times over. Prints as it goes.

#[cfg(not(gpusearch))]
fn main() {
    println!("this needs a Mac with Metal 4");
}

use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Flow, FlowHow, Lead};
#[cfg(gpusearch)]
use victris_gpusearch::gpu::{ane::EngineHow, Metal};
use victris_gpusearch::Tables;

#[cfg(gpusearch)]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (map, whole) = (a[2].as_str(), a[3] == "whole");
    let (ticks, rounds, spin) = (number(5, 15), number(6, 2), number(7, 0));
    let (think, wait) = (Duration::from_millis(number(8, 450) as u64), Duration::from_millis(number(9, 100) as u64));
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened();
    let e = &Engine::shipped(map);
    let how = FlowHow::with_room(1_000_000);
    let mut chip = Metal::open(vec![(&net, Tables::new(e, true).unwrap())], &how, 1024, std::env::var_os("GPUSEARCH_SIDE").is_some()).unwrap();
    chip.engine(0, &EngineHow { path: &format!("{}/{map}.{}", a[1], a[3]), views: &[512, 1024, 2048], whole, threads: 2, spin: spin as f64 * 1e-6 }).unwrap();
    let mut f = Flow::new(chip, &how);
    println!("{map}, {} on the Neural Engine, {} ms a move and {} ms of waiting, its thread looks for {spin} us before it sleeps", if whole { "the whole network" } else { "the last two layers" }, think.as_millis(), wait.as_millis());
    for round in 0..rounds {
      for share in a[4].split(',') {
        let k: Vec<u32> = share.split('/').map(|k| k.parse().unwrap()).collect();
        let ahead = k[2] as usize;
        f.chip.engine_share(k[0], k[1]);
        f.chip.engine_did();
        let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
        let mut rng = Rng::new(9 + round as u64);
        let mut s = e.new_match(3);
        let mut last = None;
        // sums over the ticks: lines, lines kept, lines while waiting, tick over time, batches, positions, waiting for the GPU, tree kept, walks
        let mut sum = [0f64; 9];
        let (mut late, mut moved) = (0f64, (0, 0f64));
        for t in 0..ticks {
            let begun = Instant::now();
            let kept = last.is_some_and(|old| f.advance_to(e, &old, &s, &cfg));
            let (was, idle) = if kept { ((f.batches, f.worked, f.told().0.walks), f.idle) } else { ((0, 0, 0), 0.0) };
            if kept {
                f.aim(&s, &cfg);
            } else {
                moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
                f.plant(0, &s, &cfg).unwrap();
            }
            let had = if kept { f.visits() } else { 0 };
            let lines = f.run(u32::MAX, Some(begun + think), ahead, Some(&Lead { e, cfg: &cfg, root: &s })).unwrap();
            let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
            late = late.max(over);
            let did = [f.batches - was.0, f.worked - was.1, (f.told().0.walks - was.2) as u64];
            let idle = f.idle - idle;
            // (one move in eight is drawn from the lines, so that the games are not all one)
            let pair = f.root().map(|l| {
                let at = rng.below(l.iter().map(|a| a.1 as usize).sum::<usize>().max(1));
                let mut past = 0;
                let drawn = l.iter().find(|a| { past += a.1 as usize; past > at });
                let best = l.iter().max_by_key(|a| a.1);
                if t % 8 == 7 { drawn } else { best }.map_or(RawTurn::IDLE, |a| a.0)
            });
            let more = f.ponder(0, &pair[0], u32::MAX, Some(Instant::now() + wait), ahead).unwrap().unwrap_or(0);
            for (s, v) in sum.iter_mut().zip([lines as f64, had as f64, more as f64, over, did[0] as f64, did[1] as f64, idle * 1e3, kept as u8 as f64, did[2] as f64]) {
                *s += v / ticks as f64;
            }
            last = Some(s);
            e.step(&mut s, &pair);
            if s.result.is_some() {
                (s, last) = (e.new_match(t as i64), None);
            }
        }
        let (did, core_ml) = f.chip.engine_did();
        println!(
            "{map} round {round} {share}: {:.0} new lines a move ({:.0} more while waiting), {:.0} batches of {:.0} positions, {:.2} walks a line, the core waits {:.0}%; Neural Engine {:.0} batches a move, {:.0} us each in Core ML",
            sum[0], sum[2], sum[4], sum[5] / sum[4].max(1.0), sum[8] / sum[0].max(1.0), sum[6] / think.as_secs_f64() / 10.0, did as f64 / ticks as f64, core_ml / did.max(1) as f64 * 1e6
        );
        f.moved = (0, 0.0);
      }
    }
}
