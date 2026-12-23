//! The search in waves on the GPU (`ocean`): what each step of a wave takes, and what a move gets at live speed.
//!   waves NETS_FOLDER [MS A MOVE] [MS WAITING] [TICKS A MAP] [WIDTHS] [ROOM] [MAPS]
//! WIDTHS: lines of a wave at most, with commas between (512,1024,2048,4096,8192). First, for every map and width, the steps, each
//! in a hand-over of its own, at a tree of about 500,000 lines; then the moves of `game::game`, played as `speed` plays them, two
//! waves out. WAVES_ONLY=steps or =moves in the environment: only that. WAVES_OUT=3: so many waves out. WAVES_NEW=1: every move with a new
//! tree and no waiting, so that all ways have the same positions to search.
//! WAVES_FROM=1766412345: every map begins at its moment, the first at that second of the clock, as with `speed`'s GPUSEARCH_FROM: beside a
//! `speed` with the same times and moves both go through the same positions at once. With one width only.
//! GPUSEARCH_NINE=MODEL,MODEL,MODEL (or `core`) and GPUSEARCH_NINE_HOW: the Neural Engine and the core beside it (`Ocean::open`).
//! WAVES_SET=cap=1,grow=1,share=0.25,first=32,pair_n=64,seq=4,several=2,other=1,lap=1,both=1,pieces=1/2/4/4: other settings of `WaveHow`.

#[cfg(not(target_os = "macos"))]
fn main() { println!("this needs the GPU of a Mac"); }

#[cfg(target_os = "macos")]
fn main() {
    use std::time::{Duration, Instant};
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::PvConfig;
    use victris_engine::Engine;
    use victris_gpusearch::flow::Lead;
    use victris_gpusearch::game::game;
    use victris_gpusearch::ocean::Ocean;
    use victris_gpusearch::wave::{Sea, WAsk, WaveHow, Waves};
    use victris_gpusearch::Tables;

    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (think, wait, ticks, room) = (Duration::from_millis(number(1, 450) as u64), Duration::from_millis(number(2, 100) as u64), number(3, 30), number(5, 4_000_000));
    let widths: Vec<u32> = a.get(4).map_or("512,1024,2048,4096,8192", |v| v).split(',').map(|w| w.parse().expect("a width")).collect();
    let maps: Vec<String> = a.get(6).map_or("arena-21,columns-21,pillars-21", |v| v).split(',').map(|m| m.to_string()).collect();
    let nets: Vec<_> = maps.iter().map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened()).collect();
    let engines: Vec<_> = maps.iter().map(|m| Engine::shipped(m)).collect();
    let mut how = WaveHow { width: 8192, ..WaveHow::with_room(room) };
    for (k, v) in std::env::var("WAVES_SET").unwrap_or_default().split(',').filter_map(|w| w.split_once('=')) {
        match k {
            "cap" => how.cap = v.parse().unwrap(),
            "grow" => how.grow = v.parse().unwrap(),
            "share" => how.share = v.parse().unwrap(),
            "first" => how.first = v.parse().unwrap(),
            "pair_n" => how.pair_n = v.parse().unwrap(),
            "seq" => how.seq = v.parse().unwrap(),
            "several" => how.several = v.parse().unwrap(),
            "other" => how.other = v.parse().unwrap(),
            "fill" => how.fill = v.parse().unwrap(),
            "both" => how.both = v != "0",
            "lap" => how.lap = v != "0",
            "pieces" => for (p, v) in how.pieces.iter_mut().zip(v.split('/')) { *p = v.parse().unwrap(); },
            _ => panic!("no setting {k}"),
        }
    }
    let only = std::env::var("WAVES_ONLY").unwrap_or_default();
    let new = std::env::var_os("WAVES_NEW").is_some();
    let ahead: usize = std::env::var("WAVES_OUT").map_or(2, |v| v.parse().unwrap());
    let sea = Ocean::open(nets.iter().zip(&engines).map(|(n, e)| (n, Tables::new(e, true).unwrap())).collect(), &how).expect("the GPU");
    let mut w = Waves::new(sea, &how);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let games: Vec<_> = std::thread::scope(|t| {
        let all: Vec<_> = engines.iter().zip(&nets).map(|(e, net)| t.spawn(move || game(e, net, cfg, ticks as usize))).collect();
        while !all.iter().all(|g| g.is_finished()) {
            w.sea.stay_ready();
            std::thread::sleep(Duration::from_millis(500));
        }
        all.into_iter().map(|g| g.join().unwrap()).collect()
    });
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }

    if only != "moves" {
        for (m, map) in maps.iter().enumerate() {
            let s = &games[m][ticks as usize / 2].0;
            let mut table: Vec<(String, Vec<f64>)> = Vec::new();
            let mut facts: Vec<(&str, Vec<f64>)> = ["lines", "new positions", "lists made", "boards new", "boards known", "lines alone", "steps alone", "met", "capped", "stopped"].map(|n| (n, Vec::new())).into();
            let (mut wholes, mut beside) = (Vec::new(), Vec::new());
            for &width in &widths {
                w.set_width(width);
                w.plant(m, s, &cfg).unwrap();
                w.run(500_000, None, 2, None).unwrap();
                // (a whole wave in one hand-over, in a flow of them)
                w.sea.worked();
                let (was, t0) = (w.told(), Instant::now());
                w.run(20 * width, None, 2, None).unwrap();
                let (t, n) = (w.told(), (w.told().waves - was.waves) as f64);
                wholes.push([w.sea.worked() * 1e6 / n, t0.elapsed().as_secs_f64() * 1e6 / n]);
                assert!(w.quiet());
                let ask = w.next_ask(false);
                let (was, times, mut sum, mut boards) = (t, 20, Vec::new(), [0f64; 2]);
                for _ in 0..times {
                    let t = w.sea.time(&ask).unwrap();
                    let f = w.sea.store().fresh;
                    boards = [boards[0] + f.n as f64, boards[1] + f.had as f64];
                    if sum.is_empty() { sum = t } else { sum.iter_mut().zip(t).for_each(|(s, t)| s.1 += t.1) }
                }
                let t = w.told();
                assert_eq!(t.full, 0);
                for (k, (name, v)) in sum.iter().enumerate() {
                    if table.len() <= k { table.push((name.clone(), Vec::new())); }
                    table[k].1.push(v * 1e6 / times as f64);
                }
                let d = [t.lines - was.lines, t.nodes - was.nodes, t.grown - was.grown, 0, 0, 0, t.steps - was.steps, t.met - was.met, t.capped - was.capped, t.stopped - was.stopped].map(|v| v as f64 / times as f64);
                if how.both {
                    // (each stage of two waves at once in a hand-over of its own; the first one only goes down)
                    let ask = w.next_ask(true);
                    w.sea.time(&ask).unwrap();
                    let mut sum: Vec<(String, f64)> = Vec::new();
                    for _ in 0..times {
                        let t = w.sea.time(&ask).unwrap();
                        if sum.is_empty() { sum = t } else { sum.iter_mut().zip(t).for_each(|(s, t)| s.1 += t.1) }
                    }
                    assert!(w.quiet());
                    beside.push((width, sum.into_iter().map(|s| (s.0, s.1 * 1e6 / times as f64)).collect::<Vec<_>>()));
                }
                for (k, f) in facts.iter_mut().enumerate() { f.1.push(match k { 3 | 4 => boards[k - 3] / times as f64, 5 => t.last().lines_now as f64, _ => d[k] }); }
            }
            println!("\n{map}: microseconds of each step, a hand-over each, at a tree of 500,000 lines; waves of at most");
            println!("{:>16}{}", "", widths.iter().map(|w| format!("{w:>9}")).collect::<String>());
            let line = |name: &str, v: &[f64]| println!("{name:>16}{}", v.iter().map(|x| format!("{x:9.1}")).collect::<String>());
            for (name, v) in &table { line(name, v); }
            line("all steps", &(0..widths.len()).map(|i| table.iter().map(|t| t.1[i]).sum()).collect::<Vec<_>>());
            line("in one hand-over", &wholes.iter().map(|w| w[0]).collect::<Vec<_>>());
            line("wave to wave", &wholes.iter().map(|w| w[1]).collect::<Vec<_>>());
            for (name, v) in &facts { line(name, v); }
            for (width, t) in &beside {
                println!("\n{map}, waves of {width}, two at once: microseconds of each stage, {:.1} in all", t.iter().map(|t| t.1).sum::<f64>());
                for (name, v) in t { println!("{v:9.1}  {name}"); }
            }
        }
    }
    if only == "steps" { return; }
    println!();
    let from = std::env::var("WAVES_FROM").ok().map(|v| std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(v.parse().expect("a second of the clock")));
    for (m, map) in maps.iter().enumerate() {
        for &width in &widths {
            w.set_width(width);
            if let Some(from) = from {
                let begin = from + ((think + wait) * ticks + Duration::from_millis(1500)) * m as u32;
                if let Ok(late) = std::time::SystemTime::now().duration_since(begin) {
                    println!("{map}: begins {:.0} ms after its time, so not all of it is at the same time as the other", late.as_secs_f64() * 1e3);
                }
                while let Ok(left) = begin.duration_since(std::time::SystemTime::now()) {
                    w.sea.stay_ready();
                    std::thread::sleep(left.min(Duration::from_millis(500)));
                }
            }
            // sums over the ticks: lines, lines kept, lines while waiting, tick over time, waves, tree kept, waiting, met, capped, deepest
            let mut sum = [0f64; 10];
            let mut read = 0f64;
            let mut beside = [0f64; 5];
            w.sea.engine_did();
            let (mut late, mut moved, mut at_work, mut fewest) = (0f64, (0, 0f64), 0f64, u32::MAX);
            for (t, (s, pair)) in games[m].iter().enumerate() {
                let begun = Instant::now();
                let kept = t > 0 && !new && w.advance_to(&engines[m], &games[m][t - 1].0, s, &cfg);
                if kept { w.aim(s, &cfg) } else {
                    moved = (moved.0 + w.moved.0, moved.1 + w.moved.1);
                    w.plant(m, s, &cfg).unwrap();
                }
                let (had, was, idle) = (if kept { w.visits() } else { 0 }, if kept { w.told() } else { unsafe { std::mem::zeroed() } }, w.idle);
                w.sea.worked();
                let rows = w.told().rows;
                let lines = w.run(u32::MAX, Some(begun + think), ahead, Some(&Lead { e: &engines[m], cfg: &cfg, root: s, net: None })).unwrap();
                read += w.told().rows.wrapping_sub(rows) as f64 / ticks as f64;
                at_work += w.sea.worked() / ticks as f64;
                for (s, v) in beside.iter_mut().zip(w.sea.engine_did()) { *s += v / ticks as f64; }
                let over = (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3;
                (late, fewest) = (late.max(over), fewest.min(lines));
                let (now, idle) = (w.told(), w.idle - idle);
                let more = if new { 0 } else { w.ponder(0, &pair[0], u32::MAX, Some(begun + think + wait), ahead).unwrap().unwrap_or(0) };
                for (s, v) in sum.iter_mut().zip([lines as f64, had as f64, more as f64, over, (now.waves - was.waves) as f64, kept as u8 as f64, idle, (now.met - was.met) as f64, (now.capped - was.capped) as f64, now.deep as f64]) { *s += v / ticks as f64; }
            }
            moved = (moved.0 + w.moved.0, moved.1 + w.moved.1);
            println!("{map}, waves of {width}, {ticks} moves of {} ms: {:.0} new lines a move ({fewest} at least) on top of {:.0} kept (tree kept at {:.0}% of them), {:.0} more in {} ms of waiting; {:.0} waves of {:.0} lines, the GPU at work {:.0}% of the move; {:.0} met, {:.0} capped, {:.0} deep; over time by {:.1} ms on average, {:.1} at most; store moved together {} times, {:.1} ms each",
                think.as_millis(), sum[0], sum[1], 100.0 * sum[5], sum[2], wait.as_millis(), sum[4], sum[0] / sum[4], 100.0 * at_work / think.as_secs_f64(), sum[7], sum[8], sum[9], sum[3], late, moved.0, moved.1 * 1e3 / moved.0.max(1) as f64);
            println!("{map}, waves of {width}: {read:.0} boards a move were new to the network, {:.2} a line", read / sum[0]);
            if beside[1] + beside[3] > 0.0 {
                println!("{map}, waves of {width}: beside the GPU, a move: the Neural Engine {:.0} boards in {:.0} batches, {:.0} ms of work; the core {:.0} boards in {:.0} ms", beside[1], beside[0], beside[2] * 1e3, beside[3], beside[4] * 1e3);
            }
            w.moved = (0, 0.0);
        }
    }
}
