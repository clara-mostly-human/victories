//! What a move gets at live speed, with the tree kept from tick to tick and lines while waiting, as the
//! bot plays. The game it goes through is played beforehand (`game::game`) and is the same for every way, and on
//! every machine whose processor adds up alike.
//!   speed NETS_FOLDER [MS A MOVE] [MS WAITING] [ROOM IN THE STORE] [TICKS A MAP] [WAYS]
//! WAYS, one after the other on the same positions, with commas between: how many batches are out at once,
//! then letters with a number each: `k` pairs of turns worked out ahead of a new position (1), `w` lines
//! waiting (1024), `x` the lines a position must expect for anything to be worked out ahead of it (0),
//! `n` thousands (1,024) of boards whose numbers from the network the GPU keeps (0; `FlowHow::known`; the same or 0 for all
//! ways), `t` lines at most that go down as one (1), one for every `h` that both turns have had (128; `FlowHow::together`).
//! `c` what is on the lists of turns out of sight and after a dash (2; `PvConfig::corner`, and 4 more for `reach`, 8 for `whole`, 16 for `dodge`: 3 without
//! them, 15 with the first two, 31 with all). `m` the hundredths of the move held back for the pairs of turns of the last choice (0; `mixturn`, `tree_pv_mix`: how
//! many pairs there were, how many got all their lines, and how often the turn is drawn). As in 2,3k3,3x1w2048,3n512,2t8h64, or 2w2048n512c3,2w2048n512c15. GPUSEARCH_SIDE=1 in the environment: batches side by side on the GPU.
//! GPUSEARCH_BUSY=1: also how much of the move the GPU was at work, which costs a little time itself.
//! GPUSEARCH_AHEAD=12: so many batches wait on the GPU ahead of time (0; `FlowHow::armed`).
//! GPUSEARCH_FROM=1766412345: several of these at once, each a process of its own, as bots that think at the same time. Every map
//! and way begins at the same moment in all of them, the first at that second of the clock; the WAYS go by their places in the
//! lists, which have to be as long as each other, and `-` sits one out. GPUSEARCH_SHIFT=450: this one is so many ms behind the
//! others, so that its moves fall into their waits. The waits go in slices of 5 ms, as the bot's do. GPUSEARCH_TURNS=FILE: where they
//! say who is on the clock (`turns`); a way with `s1` holds back for the others by it, and `p` is how much hangs on its moves (0).
//! GPUSEARCH_MODELS=FOLDER: the Neural Engine runs the network (`flow::open_beside`), by its models of the same networks. With GPUSEARCH_BUSY
//! it says too how much of the move the Neural Engine was at work, with how many boards a run. (Two runs at once count twice.)
//! GPUSEARCH_SPARE=1 or 2: the search and those two threads leave the fast cores to others, as `rank` has it; h1 or h2: only the two threads.
//! GPUSEARCH_CORES=5, with those models: so many threads on the slow cores make the batches, and the GPU has nothing to do with them (`cores`); 5h1: they get a
//! fast core while nobody else wants it, 5h0: always. "Its own threads" is how long these worked then, all together. Without models the network is on them too.
//! GPUSEARCH_NOTES=FILE: when each batch was handed over, on the GPU and in the Neural Engine, in a move in the middle of each map and way (`notes`).
//! GPUSEARCH_SIZE=1024x512: the same networks with neurons of no weight added to that size, so what a network of that size costs.
//! Where there is no GPU for it, this processor does its part (a few thousand lines a move).

use std::time::{Duration, Instant, SystemTime};
use victris_engine::mixturn::{How, Table};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::cores::{self, Cores, Nets};
use victris_gpusearch::flow::{open, open_beside, Chip, Flow, FlowHow, Lead, Slow};
use victris_gpusearch::game::{game, padded};
use victris_gpusearch::turns::{Sharing, Turns};
use victris_gpusearch::{clock, notes, rank, Tables};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, wait, room, ticks) = (Duration::from_millis(number(1, 450) as u64), Duration::from_millis(number(2, 100) as u64), number(3, 1_000_000), number(4, 30));
    let ways: Vec<(String, usize, [f32; 10])> = a.get(5).map_or("2", |v| v.as_str()).split(',').map(|w| {
        if w == "-" {
            return (w.to_string(), 0, [1.0, 1024.0, 0.0, 0.0, 1.0, 128.0, 0.0, 0.0, 2.0, 0.0]);
        }
        let mut parts = w.split_inclusive(|c: char| c.is_alphabetic());
        let mut v = [1.0, 1024.0, 0.0, 0.0, 1.0, 128.0, 0.0, 0.0, 2.0, 0.0];
        let mut what = None;
        let mut out = 0;
        while let Some(p) = parts.next() {
            let n: f32 = p.trim_end_matches(char::is_alphabetic).parse().expect("a number in a way");
            match what { None => out = n as usize, Some(i) => v[i] = n }
            what = p.chars().last().and_then(|c| "kwxnthspcm".find(c));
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
    let spare = std::env::var("GPUSEARCH_SPARE").unwrap_or_default();
    let leaves: rank::Leaves = spare.trim_start_matches('h').parse().unwrap_or(0);
    rank::spare_helpers(leaves);
    let cores = std::env::var("GPUSEARCH_CORES").ok().map(|v| {
        let (threads, leaves) = v.split_once('h').unwrap_or((&v, "2"));
        (threads.parse::<usize>().expect("a number of threads"), leaves.parse::<rank::Leaves>().expect("0, 1 or 2"))
    });
    let opened: Result<Box<dyn Chip + Send>, String> = match std::env::var_os("GPUSEARCH_MODELS") {
        Some(models) if cores.is_some() => {
            let (threads, leaves) = cores.unwrap();
            cores::open(parts.clone(), &how, models.as_ref(), threads, leaves, &NEVER).map(|c| Box::new(c) as Box<dyn Chip + Send>)
        }
        None if cores.is_some() => {
            let nets = Nets::new(parts.iter().map(|p| p.0), 256);
            Cores::new(parts.clone(), &how, 256, Box::new(nets), cores.unwrap().0, 0).map(|c| Box::new(c) as Box<dyn Chip + Send>)
        }
        Some(models) => open_beside(parts.clone(), &how, size, models.as_ref(), &NEVER),
        None => open(parts.clone(), &how, size, std::env::var_os("GPUSEARCH_SIDE").is_some(), &NEVER),
    };
    let chip: Box<dyn Chip + '_> = match opened {
        Ok(c) => c,
        Err(why) => {
            println!("on this processor: {why}");
            Box::new(Slow::new(parts, &how, 128, 2))
        }
    };
    let mut f = Flow::new(chip, &how);
    let busy = std::env::var_os("GPUSEARCH_BUSY").is_some();
    // batches out and lines waiting while it waits for its next tick and another is on the clock, and while more hangs on another's move
    let hold = |i: usize| -> (u32, u32) {
        let all = std::env::var("GPUSEARCH_HOLD").unwrap_or("1x512,2x1024".into());
        let one = all.split(',').nth(i).and_then(|w| w.split_once('x')).expect("as 1x512,2x1024");
        (one.0.parse().unwrap(), one.1.parse().unwrap())
    };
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
    let notes = std::env::var("GPUSEARCH_NOTES").ok();
    let shift = Duration::from_millis(std::env::var("GPUSEARCH_SHIFT").map_or(0, |v| v.parse().expect("milliseconds")));
    let from = std::env::var("GPUSEARCH_FROM").ok().map(|v| SystemTime::UNIX_EPOCH + Duration::from_secs(v.parse().expect("a second of the clock")) + shift);
    let turns: Option<&'static Turns> = std::env::var_os("GPUSEARCH_TURNS").map(|p| &*Box::leak(Box::new(Turns::open(p.as_ref()).expect("the file for the turns"))));
    // (as the bot, where that is a Mac: ahead of work at the usual priority)
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
    let _spare = rank::spare(if spare.starts_with('h') { 0 } else { leaves });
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
        let bits = set[8] as u8;
        let cfg = PvConfig { corner: [bits & 3; 2], reach: bits & 4 != 0, whole: bits & 8 != 0, dodge: bits & 16 != 0, ..cfg };
        // (this also forgets the boards kept so far: the way before went through the same positions)
        f.forget();
        while !f.recover() {
            std::thread::sleep(Duration::from_millis(1));
        }
        f.chip.look_up(set[3] > 0.0);
        f.chip.spared();
        // sums over the ticks: lines, lines kept, lines while waiting, tick over time, batches, positions, waiting for the GPU, tree kept, walks
        let mut sum = [0f64; 9];
        let (mut late, mut moved, mut at_work, mut fewest, mut held, mut read) = (0f64, (0, 0f64), 0f64, u32::MAX, 0f64, [0f64; 4]);
        // (seconds a move that this thread was on a processor)
        let mut ran = 0.0;
        // moves with a table, their pairs, pairs that got all their lines, lines for them, moves with a turn to draw, ms
        let (last, mut mix) = (think.mul_f32(set[9] / 100.0), [0f64; 6]);
        for (t, (s, pair)) in games[m].iter().enumerate() {
            let begun = Instant::now();
            let kept = t > 0 && f.advance_to(e, &games[m][t - 1].0, s, &cfg);
            let holding = f.held;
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
                f.chip.engine_did();
            }
            let sharing = |weight| turns.filter(|_| set[6] > 0.0).map(|turns| Sharing { turns, weight, waiting: hold(0), less: hold(1), by: 40 });
            if let Some(t) = turns {
                t.on_clock(set[7] as u16, begun + think);
            }
            f.sharing = sharing(Some(set[7] as u16));
            let file = notes.as_ref().filter(|_| t as u32 == ticks / 2);
            if file.is_some() { notes::begin(); }
            let on = clock::cpu();
            let lines = f.run(u32::MAX, Some(begun + think - last), ahead, Some(&Lead { e, cfg: &cfg, root: s, net: None })).unwrap();
            ran += (clock::cpu() - on) / ticks as f64;
            if !last.is_zero() {
                let (from, how, root) = (Instant::now(), How::default(), f.root());
                let flow = std::cell::RefCell::new(&mut f);
                let cell = |i: usize, j: usize| flow.borrow_mut().pair(i, j);
                if let Some(table) = Table::of(e, s, &root, 0, &how, &cell) {
                    let pairs = table.pairs();
                    let filled = flow.borrow_mut().fill_pairs(&pairs, how.floor, u32::MAX, Some(begun + think), ahead).unwrap();
                    let drawn = table.solve(&how, &cell).is_some_and(|x| x.shares.len() > 1);
                    let full = pairs.iter().filter(|p| cell(p.0, p.1).1 >= how.floor).count();
                    for (s, v) in mix.iter_mut().zip([1.0, pairs.len() as f64, full as f64, filled as f64, drawn as u8 as f64, from.elapsed().as_secs_f64() * 1e3]) {
                        *s += v;
                    }
                }
            }
            if let Some(file) = file { println!("{}, {name}: {} notes", maps[m], notes::write(file)); }
            if let Some(t) = turns {
                t.off();
            }
            f.sharing = sharing(None);
            held += (f.held - holding) as f64 / ticks as f64;
            let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
            late = late.max(over);
            fewest = fewest.min(lines);
            if busy {
                let did = f.chip.engine_did();
                at_work += f.chip.worked() / ticks as f64;
                read = std::array::from_fn(|i| read[i] + did[i] / ticks as f64);
            }
            let did = [f.batches - was.0, f.worked - was.1, (f.told().0.walks - was.2) as u64];
            let idle = f.idle - idle;
            let (mut more, end) = (0, begun + think + wait);
            while Instant::now() < end {
                let slice = if from.is_some() { end.min(Instant::now() + Duration::from_millis(5)) } else { end };
                match f.ponder(0, &pair[0], u32::MAX, Some(slice), ahead).unwrap() {
                    Some(n) if n > 0 => more += n,
                    _ => break,
                }
            }
            if from.is_some() {
                std::thread::sleep(end.saturating_duration_since(Instant::now()));
            }
            for (s, v) in sum.iter_mut().zip([lines as f64, had as f64, more as f64, over, did[0] as f64, did[1] as f64, idle * 1e3, kept as u8 as f64, did[2] as f64]) {
                *s += v / ticks as f64;
            }
        }
        moved = (moved.0 + f.moved.0, moved.1 + f.moved.1);
        println!(
            "{}, {name}, {ticks} moves of {} ms: {:.0} new lines a move ({fewest} at least) on top of {:.0} kept (tree kept at {:.0}% of them), {:.0} more in {} ms of waiting; {:.0} batches of {:.0} positions, {:.0}% of their boards known to the network with n, {:.2} walks a line, the core waits {:.0}% and is on a processor for {:.0}%; over time by {:.1} ms on average, {:.1} at most; store moved together {} times, {:.1} ms each",
            maps[m], think.as_millis(), sum[0], sum[1], sum[7] * 100.0, sum[2], wait.as_millis(), sum[4], sum[5] / sum[4].max(1.0), 100.0 * f.chip.spared(), sum[8] / sum[0].max(1.0), sum[6] / think.as_secs_f64() / 10.0, 100.0 * ran / think.as_secs_f64(), sum[3], late, moved.0, moved.1 * 1e3 / moved.0.max(1) as f64
        );
        if busy {
            println!("{}, {name}: the GPU at work {:.0}% of the move; held back for others with {:.0}% of its batches", maps[m], 100.0 * at_work / think.as_secs_f64(), 100.0 * held / sum[4].max(1.0));
            if read[0] > 0.0 {
                println!("{}, {name}: the Neural Engine at work {:.0}% of the move, {:.0} runs of {:.0} boards, {:.3} ms each; its own threads were on a processor for {:.0}% of the move", maps[m], 100.0 * read[2] / think.as_secs_f64(), read[0], read[1] / read[0], 1e3 * read[2] / read[0], 100.0 * read[3] / think.as_secs_f64());
            }
        }
        if mix[0] > 0.0 {
            println!(
                "  the last choice as a game, at most {} ms: {:.0} of {ticks} moves, {:.0} pairs a move, {:.0}% of them with all their lines, {:.0} lines and {:.1} ms a move; a turn to draw in {:.0}",
                last.as_millis(), mix[0], mix[1] / mix[0], 100.0 * mix[2] / mix[1].max(1.0), mix[3] / mix[0], mix[5] / mix[0], mix[4]
            );
        }
        f.moved = (0, 0.0);
    }
}
