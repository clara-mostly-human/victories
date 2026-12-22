//! What a move gets at live speed, with the tree kept from tick to tick and lines while waiting, as the
//! bot plays. The game it goes through is played beforehand (`game::game`) and is the same for every way, and on
//! every machine whose processor adds up alike.
//!   speed NETS_FOLDER [MS A MOVE] [MS WAITING] [ROOM IN THE STORE] [TICKS A MAP] [WAYS]
//! WAYS, one after the other on the same positions, with commas between: how many batches are out at once,
//! then letters with a number each: `k` pairs of turns worked out ahead of a new position (1), `w` lines
//! waiting (1024), `x` the lines a position must expect for anything to be worked out ahead of it (0),
//! `n` thousands (1,024) of boards whose numbers from the network the GPU keeps (0; `FlowHow::known`; the same or 0 for all
//! ways), `t` lines at most that go down as one (1), one for every `h` that both turns have had (128; `FlowHow::together`).
//! As in 2,3k3,3x1w2048,3n512,2t8h64. GPUSEARCH_SIDE=1 in the environment: batches side by side on the GPU.
//! GPUSEARCH_BUSY=1: also how much of the move the GPU was at work, which costs a little time itself.
//! GPUSEARCH_AHEAD=12: so many batches wait on the GPU ahead of time (0; `FlowHow::armed`).
//! GPUSEARCH_FROM=1766412345: several of these at once, each a process of its own, as bots that think at the same time. Every map
//! and way begins at the same moment in all of them, the first at that second of the clock; the WAYS go by their places in the
//! lists, which have to be as long as each other, and `-` sits one out.
//! GPUSEARCH_SIZE=1024x512: the same networks with neurons of no weight added to that size, so what a network of that size costs.
//! Where there is no GPU for it, this processor does its part (a few thousand lines a move).

use std::time::{Duration, Instant, SystemTime};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lead, Slow};
use victris_gpusearch::game::{game, padded};
use victris_gpusearch::Tables;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, wait, room, ticks) = (Duration::from_millis(number(1, 450) as u64), Duration::from_millis(number(2, 100) as u64), number(3, 1_000_000), number(4, 30));
    let ways: Vec<(String, usize, [f32; 6])> = a.get(5).map_or("2", |v| v.as_str()).split(',').map(|w| {
        if w == "-" {
            return (w.to_string(), 0, [1.0, 1024.0, 0.0, 0.0, 1.0, 128.0]);
        }
        let mut parts = w.split_inclusive(|c: char| c.is_alphabetic());
        let mut v = [1.0, 1024.0, 0.0, 0.0, 1.0, 128.0];
        let mut what = None;
        let mut out = 0;
        while let Some(p) = parts.next() {
            let n: f32 = p.trim_end_matches(char::is_alphabetic).parse().expect("a number in a way");
            match what { None => out = n as usize, Some(i) => v[i] = n }
            what = p.chars().last().and_then(|c| "kwxnth".find(c));
        }
        (w.to_string(), out, v)
    }).collect();
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened());
    // (the game is played with the networks as they are)
    let large = std::env::var("GPUSEARCH_SIZE").ok().map(|v| {
        let (h1, h2) = v.split_once('x').expect("as 1024x512");
        nets.each_ref().map(|n| padded(n, h1.parse().unwrap(), h2.parse().unwrap()))
    });
    let engines = maps.map(Engine::shipped);
    let how = FlowHow { most: ways.iter().fold(1024, |m, w| m.max(w.2[1] as u32)), known: ways.iter().fold(0, |m, w| m.max(w.2[3] as u32 * 1024)), ..FlowHow::with_room(room) };
    // (as many lines as wait come to the GPU in two batches or more)
    let size = if how.most > 2048 { 2048 } else { 1024 };
    let t0 = Instant::now();
    let parts: Vec<_> = (0..3).map(|m| (&large.as_ref().unwrap_or(&nets)[m], Tables::new(&engines[m], true).unwrap())).collect();
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let chip: Box<dyn Chip + '_> = match open(parts.clone(), &how, size, std::env::var_os("GPUSEARCH_SIDE").is_some(), &NEVER) {
        Ok(c) => c,
        Err(why) => {
            println!("on this processor: {why}");
            Box::new(Slow::new(parts, &how, 128, 2))
        }
    };
    let mut f = Flow::new(chip, &how);
    let busy = std::env::var_os("GPUSEARCH_BUSY").is_some();
    println!("open after {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let t0 = Instant::now();
    let games: Vec<_> = std::thread::scope(|t| {
        let all: Vec<_> = (0..3).map(|m| { let (e, net) = (&engines[m], &nets[m]); t.spawn(move || game(e, net, cfg, ticks as usize)) }).collect();
        // (meanwhile the GPU's memory is kept at hand, as the bot does between matches: where it is short it is gone after seconds)
        while !all.iter().all(|g| g.is_finished()) {
            f.chip.stay_ready();
            std::thread::sleep(Duration::from_millis(500));
        }
        all.into_iter().map(|g| g.join().unwrap()).collect()
    });
    println!("the games played after {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    let from = std::env::var("GPUSEARCH_FROM").ok().map(|v| SystemTime::UNIX_EPOCH + Duration::from_secs(v.parse().expect("a second of the clock")));
    // (a second and a half to spare: a move ends up to some milliseconds late, and the GPU's store is emptied for the next way)
    let long = (think + wait) * ticks + Duration::from_millis(1500);
    for (i, (m, e, (name, ahead, set))) in engines.iter().enumerate().flat_map(|(m, e)| ways.iter().map(move |w| (m, e, w))).enumerate() {
        let ahead = *ahead;
        if let Some(from) = from {
            let begin = from + long * i as u32;
            if let Ok(late) = SystemTime::now().duration_since(begin) {
                println!("{}, {name}: begins {:.0} ms after its time, so not all of it is at the same time as the others", maps[m], late.as_secs_f64() * 1e3);
            }
            // (the memory is kept at hand as the bot does it between its searches)
            while let Ok(left) = begin.duration_since(SystemTime::now()) {
                f.chip.stay_ready();
                std::thread::sleep(left.min(Duration::from_millis(500)));
            }
        }
        if ahead == 0 {
            continue;
        }
        f.ahead_of(set[0] as u32);
        f.under_way(set[1] as u32);
        f.least = set[2];
        f.together(set[4] as u32, set[5] as u32);
        // (this also forgets the boards kept so far: the way before went through the same positions)
        while !f.chip.back() {
            std::thread::sleep(Duration::from_millis(1));
        }
        f.chip.look_up(set[3] > 0.0);
        f.chip.spared();
        // sums over the ticks: lines, lines kept, lines while waiting, tick over time, batches, positions, waiting for the GPU, tree kept, walks
        let mut sum = [0f64; 9];
        let (mut late, mut moved, mut at_work, mut fewest) = (0f64, (0, 0f64), 0f64, u32::MAX);
        for (t, (s, pair)) in games[m].iter().enumerate() {
            let begun = Instant::now();
            let kept = t > 0 && f.advance_to(e, &games[m][t - 1].0, s, &cfg);
            let (was, idle) = if kept { ((f.batches, f.worked, f.told().0.walks), f.idle) } else { ((0, 0, 0), 0.0) };
            if kept {
                f.aim(s, &cfg);
            } else {
                moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
                f.plant(m, s, &cfg).unwrap();
            }
            let had = if kept { f.visits() } else { 0 };
            if busy {
                f.chip.worked();
            }
            let lines = f.run(u32::MAX, Some(begun + think), ahead, Some(&Lead { e, cfg: &cfg, root: s })).unwrap();
            let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
            late = late.max(over);
            fewest = fewest.min(lines);
            if busy {
                at_work += f.chip.worked() / ticks as f64;
            }
            let did = [f.batches - was.0, f.worked - was.1, (f.told().0.walks - was.2) as u64];
            let idle = f.idle - idle;
            let more = f.ponder(0, &pair[0], u32::MAX, Some(Instant::now() + wait), ahead).unwrap().unwrap_or(0);
            for (s, v) in sum.iter_mut().zip([lines as f64, had as f64, more as f64, over, did[0] as f64, did[1] as f64, idle * 1e3, kept as u8 as f64, did[2] as f64]) {
                *s += v / ticks as f64;
            }
        }
        moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
        println!(
            "{}, {name}, {ticks} moves of {} ms: {:.0} new lines a move ({fewest} at least) on top of {:.0} kept (tree kept at {:.0}% of them), {:.0} more in {} ms of waiting; {:.0} batches of {:.0} positions, {:.0}% of their boards known to the network with n, {:.2} walks a line, the core waits {:.0}%; over time by {:.1} ms on average, {:.1} at most; store moved together {} times, {:.1} ms each",
            maps[m], think.as_millis(), sum[0], sum[1], sum[7] * 100.0, sum[2], wait.as_millis(), sum[4], sum[5] / sum[4].max(1.0), 100.0 * f.chip.spared(), sum[8] / sum[0].max(1.0), sum[6] / think.as_secs_f64() / 10.0, sum[3], late, moved.0, moved.1 * 1e3 / moved.0.max(1) as f64
        );
        if busy {
            println!("{}, {name}: the GPU at work {:.0}% of the move", maps[m], 100.0 * at_work / think.as_secs_f64());
        }
        f.moved = (0, 0.0);
    }
}
