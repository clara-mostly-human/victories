//! What a move gets at live speed, with the tree kept from tick to tick and lines while waiting, as the
//! bot plays. The game it goes through is played beforehand (`game`) and is the same for every way, and on
//! every machine whose processor adds up alike.
//!   speed NETS_FOLDER [MS A MOVE] [MS WAITING] [ROOM IN THE STORE] [TICKS A MAP] [WAYS]
//! WAYS, one after the other on the same positions, with commas between: how many batches are out at once,
//! then letters with a number each: `k` pairs of turns worked out ahead of a new position (1), `w` lines
//! waiting (1024), `x` the lines a position must expect for anything to be worked out ahead of it (0),
//! `d` lines on their way down at once (6), `t` lines that go down together instead (0), `a` how often a line
//! that was stopped goes on from there (0), `f` the least positions of a batch while the core has other lines
//! to walk (1), `j` 1 or 2 for one place in the tree for all ways to a position (0, `FlowHow::join`), `n` thousands (1,024) of
//! boards whose numbers from the network the GPU keeps (0; `FlowHow::known`; the same or 0 for all ways). As in 2,3k3,2w2048f512t16,3n512.
//! In the environment, GPUSEARCH_SIDE=1: batches side by side on the GPU; GPUSEARCH_SPENT=1: where the core's time goes.
//! Where there is no GPU for it, this processor does its part (a few thousand lines a move).

use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng, Search};
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lead, Slow, Spent};
use victris_gpusearch::Tables;

/// instructions and processor cycles of this thread so far (0 where nobody counts them)
fn work() -> [u64; 2] {
    let mut b = [0u64; 2];
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn thread_selfcounts(kind: u32, to: *mut u64, size: usize) -> i32;
        }
        unsafe { thread_selfcounts(1, b.as_mut_ptr(), 16) };
    }
    b
}

/// Ticks of a match that are played before the first one that is timed: nobody shoots at once.
const EARLIER: usize = 20;

/// The positions of `ticks` ticks of the network against itself at 2,000 lines a move, with the turns that were
/// played there. (One move in eight is drawn from the lines, so that a match is not like the next.)
fn game(e: &Engine, net: &PvNet, cfg: PvConfig, ticks: usize) -> Vec<(State, [RawTurn; 2])> {
    let mut rng = Rng::new(9);
    let mut search = Search::new(e, net, cfg);
    let (mut s, mut line) = (e.new_match(3), Vec::new());
    for t in 0..EARLIER + ticks {
        search.iterate(&s, 2000);
        let pair = search.root().map(|l| {
            let at = rng.below(l.iter().map(|a| a.1 as usize).sum::<usize>().max(1));
            let mut past = 0;
            let drawn = l.iter().find(|a| { past += a.1 as usize; past > at });
            let best = l.iter().max_by_key(|a| a.1);
            if t % 8 == 7 { drawn } else { best }.map_or(RawTurn::IDLE, |a| a.0)
        });
        if t >= EARLIER {
            line.push((s, pair));
        }
        let old = s;
        e.step(&mut s, &pair);
        if s.result.is_some() {
            s = e.new_match(t as i64);
            search.clear();
        } else if !search.advance_to(&old, &s) {
            search.clear();
        }
    }
    line
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, wait, room, ticks) = (Duration::from_millis(number(1, 450) as u64), Duration::from_millis(number(2, 100) as u64), number(3, 1_000_000), number(4, 30));
    let ways: Vec<(String, usize, [f32; 9])> = a.get(5).map_or("2", |v| v.as_str()).split(',').map(|w| {
        let mut parts = w.split_inclusive(|c: char| c.is_alphabetic());
        let mut v = [1.0, 1024.0, 0.0, 6.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        let mut what = None;
        let mut out = 0;
        while let Some(p) = parts.next() {
            let n: f32 = p.trim_end_matches(char::is_alphabetic).parse().expect("a number in a way");
            match what { None => out = n as usize, Some(i) => v[i] = n }
            what = p.chars().last().and_then(|c| "kwxdftajn".find(c));
        }
        (w.to_string(), out, v)
    }).collect();
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened());
    let engines = maps.map(Engine::shipped);
    let how = FlowHow { most: ways.iter().fold(1024, |m, w| m.max(w.2[1] as u32)), walkers: ways.iter().fold(6, |m, w| m.max(w.2[3] as u32)), join: ways.iter().fold(0, |m, w| m.max(w.2[7] as u32)), known: ways.iter().fold(0, |m, w| m.max(w.2[8] as u32 * 1024)), ..FlowHow::with_room(room) };
    let t0 = Instant::now();
    let parts: Vec<_> = (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect();
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let chip: Box<dyn Chip + '_> = match open(parts.clone(), &how, 1024, std::env::var_os("GPUSEARCH_SIDE").is_some(), &NEVER) {
        Ok(c) => c,
        Err(why) => {
            println!("on this processor: {why}");
            Box::new(Slow::new(parts, &how, 128, 2))
        }
    };
    let mut f = Flow::new(chip, &how);
    println!("open after {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let t0 = Instant::now();
    let games: Vec<_> = std::thread::scope(|t| {
        let all: Vec<_> = (0..3).map(|m| { let (e, net) = (&engines[m], &nets[m]); t.spawn(move || game(e, net, cfg, ticks as usize)) }).collect();
        all.into_iter().map(|g| g.join().unwrap()).collect()
    });
    println!("the games played after {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    for (m, e, (name, ahead, set)) in engines.iter().enumerate().flat_map(|(m, e)| ways.iter().map(move |w| (m, e, w))) {
        let ahead = *ahead;
        f.ahead_of(set[0] as u32);
        f.under_way(set[1] as u32);
        f.going_down(set[3] as u32);
        f.least = set[2];
        f.few = set[4] as u32;
        f.go_down(set[5] as u32, set[6] as u32);
        f.joining(set[7] as u32);
        f.chip.look_up(set[8] > 0.0);
        f.chip.spared();
        f.spent = std::env::var_os("GPUSEARCH_SPENT").map(|_| Spent::default());
        // sums over the ticks: lines, lines kept, lines while waiting, tick over time, batches, positions, waiting for the GPU, tree kept, walks
        // (and turns picked, cycles and instructions of the core, positions that were there before, places taken in the store)
        let mut sum = [0f64; 14];
        let (mut late, mut moved) = (0f64, (0, 0f64));
        for (t, (s, pair)) in games[m].iter().enumerate() {
            let begun = Instant::now();
            let kept = t > 0 && f.advance_to(e, &games[m][t - 1].0, s, &cfg);
            let (was, idle) = if kept { ((f.batches, f.worked, f.told().0.walks, f.told().0.levels, f.told().0.joined), f.idle) } else { ((0, 0, 0, 0, 0), 0.0) };
            if kept {
                f.aim(s, &cfg);
            } else {
                moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
                f.plant(m, s, &cfg).unwrap();
            }
            let had = if kept { f.visits() } else { 0 };
            let c = work();
            let lines = f.run(u32::MAX, Some(begun + think), ahead, Some(&Lead { e, cfg: &cfg, root: s })).unwrap();
            let c = [0, 1].map(|x| work()[x] - c[x]);
            let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
            late = late.max(over);
            let did = [f.batches - was.0, f.worked - was.1, (f.told().0.walks - was.2) as u64];
            let (idle, joined, places) = (f.idle - idle, f.told().0.joined - was.4, f.told().1);
            let more = f.ponder(0, &pair[0], u32::MAX, Some(Instant::now() + wait), ahead).unwrap().unwrap_or(0);
            for (s, v) in sum.iter_mut().zip([lines as f64, had as f64, more as f64, over, did[0] as f64, did[1] as f64, idle * 1e3, kept as u8 as f64, did[2] as f64, (f.told().0.levels - was.3) as f64, c[1] as f64, c[0] as f64, joined as f64, places as f64]) {
                *s += v / ticks as f64;
            }
        }
        moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
        println!(
            "{}, {name}, {ticks} moves of {} ms: {:.0} new lines a move on top of {:.0} kept (tree kept at {:.0}% of them), {:.0} more in {} ms of waiting; {:.0} batches of {:.0} positions, {:.0}% of them there before with j1, {:.0}% of their boards known to the network with n, {:.0} places of the store taken, {:.2} walks and {:.2} turns picked a line, {:.0} cycles of the core and {:.0} instructions, and it waits {:.0}% of the time; over time by {:.1} ms on average, {:.1} at most; store moved together {} times, {:.1} ms each",
            maps[m], think.as_millis(), sum[0], sum[1], sum[7] * 100.0, sum[2], wait.as_millis(), sum[4], sum[5] / sum[4].max(1.0), 100.0 * sum[12] / sum[5].max(1.0), 100.0 * f.chip.spared(), sum[13], sum[8] / sum[0].max(1.0), sum[9] / sum[0].max(1.0), sum[10] / sum[0].max(1.0), sum[11] / sum[0].max(1.0), sum[6] / think.as_secs_f64() / 10.0, sum[3], late, moved.0, moved.1 * 1e3 / moved.0.max(1) as f64
        );
        f.moved = (0, 0.0);
        if let Some(c) = f.spent {
            // (the waiting between moves counts too)
            let each = |s: f64| s * 1e9 / ((sum[0] + sum[2]) * ticks as f64);
            println!("  the core, nanoseconds a line: {:.0} going down, {:.0} taking answers in, {:.0} picking batches, {:.0} handing them over ({:.0} us a batch)", each(c.walk), each(c.settle), each(c.pick), each(c.start), c.start * 1e6 / (sum[4] * ticks as f64 * (1.0 + sum[2] / sum[0])));
        }
    }
}
