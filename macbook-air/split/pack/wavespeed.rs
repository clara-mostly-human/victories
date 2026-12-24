//! wavespeed NETS MS WAIT ROOM MOVES WAYS: new lines a move of today's search (`today`) and of the search in waves (`w4096a2`: 4,096 lines a wave at most, 2 waves out)
//! on the same positions of a game, the tree kept from move to move and lines while waiting, as the bot plays. Every map: all ways one after another, then again the other way round.
use std::time::{Duration, Instant};
use victris_engine::{pvnet::PvNet, pvsearch::PvConfig, state::State, Engine, RawTurn};
use victris_gpusearch::{flow::{open, Flow, FlowHow, Lead}, game::game, ocean::Ocean, wave::{Sea, WBoard, WaveHow, Waves}, Tables};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| a[i].parse::<u32>().unwrap();
    let (think, wait, room, moves) = (Duration::from_millis(num(1) as u64), Duration::from_millis(num(2) as u64), num(3), num(4) as usize);
    let ways: Vec<&str> = a[5].split(',').collect();
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).unwrap().widened());
    let engines = maps.map(Engine::shipped);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let games: Vec<Vec<(State, [RawTurn; 2])>> = std::thread::scope(|t| { let all: Vec<_> = (0..3).map(|m| { let (e, n) = (&engines[m], &nets[m]); t.spawn(move || game(e, n, cfg, moves)) }).collect(); all.into_iter().map(|g| g.join().unwrap()).collect() });
    let parts = || -> Vec<_> { (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect() };
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let fh = FlowHow { most: 2048, ..FlowHow::with_room(room) };
    let mut f = Flow::new(open(parts(), &fh, 1024, false, &NEVER).unwrap(), &fh);
    f.under_way(2048);
    #[cfg(target_os = "macos")]
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    // (one store for all widths: the width of a wave is `how`'s, so each way has a search of its own)
    let mut seas: Vec<Option<(Waves<Ocean>, usize)>> = ways.iter().map(|w| w.strip_prefix('w').map(|w| {
        let (width, ahead) = w.split_once('a').unwrap();
        let how = WaveHow { width: width.parse().unwrap(), ..WaveHow::with_room(room) };
        (Waves::new(Ocean::open(parts(), &how).unwrap(), &how), ahead.parse().unwrap())
    })).collect();
    let mut all = vec![[0f64; 2]; ways.len()];
    for (m, e) in engines.iter().enumerate() {
        for round in 0..2 {
            for i in 0..ways.len() {
                let i = if round == 0 { i } else { ways.len() - 1 - i };
                // new lines, kept, while waiting, over time, waves, positions, core waits, GPU at work, lines sent that did not count
                let (mut sum, mut late, mut fewest) = ([0f64; 9], 0f64, u32::MAX);
                if seas[i].is_none() { f.forget(); while !f.recover() { std::thread::sleep(Duration::from_millis(1)); } }
                if let Some((w, _)) = &mut seas[i] { let k = w.sea.store(); k.boards.fill(WBoard::default()); w.sea.stay_ready(); std::thread::sleep(Duration::from_millis(20)); }
                for (t, (s, pair)) in games[m].iter().enumerate() {
                    let begun = Instant::now();
                    let lead = Lead { e, cfg: &cfg, root: s };
                    let end = begun + think + wait;
                    let v = match &mut seas[i] {
                        None => {
                            let kept = t > 0 && f.advance_to(e, &games[m][t - 1].0, s, &cfg);
                            if kept { f.aim(s, &cfg) } else { f.plant(m, s, &cfg).unwrap() }
                            let had = if kept { f.visits() } else { 0 };
                            f.chip.worked();
                            let (b, p, idle) = if kept { (f.batches, f.worked, f.idle) } else { (0, 0, 0.0) };
                            let n = f.run(u32::MAX, Some(begun + think), 2, Some(&lead)).unwrap();
                            let over = begun.elapsed().as_secs_f64() - think.as_secs_f64();
                            let r = [n as f64, had as f64, 0.0, over * 1e3, (f.batches - b) as f64, (f.worked - p) as f64, f.idle - idle, f.chip.worked(), 0.0];
                            let mut more = 0;
                            while Instant::now() < end { match f.ponder(0, &pair[0], u32::MAX, Some(end), 2).unwrap() { Some(n) if n > 0 => more += n, _ => break } }
                            (r, more)
                        }
                        Some((w, ahead)) => {
                            let kept = t > 0 && w.advance_to(e, &games[m][t - 1].0, s, &cfg);
                            if kept { w.aim(s, &cfg) } else { w.plant(m, s, &cfg).unwrap() }
                            let had = if kept { w.visits() } else { 0 };
                            w.sea.worked();
                            let (b, idle, was) = (w.waves, w.idle, w.told());
                            let n = w.run(u32::MAX, Some(begun + think), *ahead, Some(&lead)).unwrap();
                            let over = begun.elapsed().as_secs_f64() - think.as_secs_f64();
                            let now = w.told();
                            let lost = (now.stopped - was.stopped) + (now.met - was.met) + (now.capped - was.capped);
                            let r = [n as f64, had as f64, 0.0, over * 1e3, (w.waves - b) as f64, now.nodes as f64 - was.nodes as f64, w.idle - idle, w.sea.worked(), lost as f64];
                            let mut more = 0;
                            while Instant::now() < end { match w.ponder(0, &pair[0], u32::MAX, Some(end), *ahead).unwrap() { Some(n) if n > 0 => more += n, _ => break } }
                            (r, more)
                        }
                    };
                    let (mut r, more) = v;
                    r[2] = more as f64;
                    late = late.max(r[3]);
                    fewest = fewest.min(r[0] as u32);
                    for (s, v) in sum.iter_mut().zip(r) { *s += v / moves as f64; }
                }
                all[i][round] += sum[0] / 3.0;
                println!("{:<10} {:<9} round {round}: {:>8.0} new lines a move ({fewest} at least), {:>8.0} kept, {:>7.0} while waiting; {:>5.0} batches or waves; {:>8.0} lines dropped; core waits {:>3.0}%, GPU at work {:>3.0}%; over time {:.1} ms, {:.1} at most", maps[m], ways[i], sum[0], sum[1], sum[2], sum[4], sum[8], 100.0 * sum[6] / think.as_secs_f64(), 100.0 * sum[7] / think.as_secs_f64(), sum[3], late);
            }
        }
    }
    for (w, a) in ways.iter().zip(&all) { println!("{w:<9} mean of the three maps: {:.0} and {:.0} new lines a move", a[0], a[1]); }
}
