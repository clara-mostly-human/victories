//! lessonscpu MAP NET.json OUTDIR THREADS LINES FIRST_ID HOURS
//! Lessons for a network: it plays itself, both sides seeing everything, one search of LINES lines for both a position, one
//! game a thread, read on the processor. The same games as batchplay's `lessons` (seed, opening draws, spread at the root).
//! Each game is added to OUTDIR/gNNNN.az as it ends, 250 games a file (NNNN = game id / 250). Started again with the same
//! FIRST_ID it goes on after the games it has. Ends after HOURS or when OUTDIR/stop is there; unfinished games are lost.
//! LIVE=1: with the live bots' shots round corners, off one wall and led (columns and pillars only; default: without)
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::azdata::{shares_earned, GameLog, TickLog};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng, Search};
use victris_engine::{Engine, FState, RawTurn};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 7 { eprintln!("lessonscpu MAP NET.json OUTDIR THREADS LINES FIRST_ID HOURS"); std::process::exit(2) }
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).expect("network");
    let dir = std::path::PathBuf::from(&a[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let (threads, lines, first): (usize, u32, u64) = (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap());
    let hours: f64 = a[6].parse().unwrap();
    let live = a[0] != "arena-21" && std::env::var("LIVE").is_ok_and(|v| v == "1");
    // the games there are already, by the ids they were given (seeds)
    let mut had = std::collections::HashSet::new();
    for f in std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "az")) {
        for g in GameLog::read_all(&std::fs::read(f.path()).unwrap()) { had.insert((g.seed - 7_000_000_000) as u64); }
    }
    let (next, ended, positions, t0) = (AtomicU64::new(first), AtomicU64::new(0), AtomicU64::new(0), Instant::now());
    let won = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];
    let out = Mutex::new(());
    let over = || t0.elapsed().as_secs_f64() > hours * 3600.0 || dir.join("stop").exists();
    println!("{} games there already, {lines} lines, live shots {live}", had.len());
    let env = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<f64>().ok());
    let (quick, deep_of) = (env("QUICK").map_or(0, |v| v as u32), (env("DEEP").unwrap_or(0.25) * 1000.0) as usize);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| 'games: loop {
                let id = next.fetch_add(1, Relaxed);
                if had.contains(&id) { continue }
                if over() { break }
                let seed = 7_000_000_000 + id as i64;
                let mut s = e.new_match(seed);
                let mut rng = Rng::new(id.wrapping_mul(1_000_003).wrapping_add(17));
                let mut by = Search::new(&e, &net, PvConfig { even_root: 0.25, max_nodes: 5 * lines as usize / 2, corner: [live as u8 * 2; 2], lead_at: live as u32 * 256, ..PvConfig::default() });
                let mut log = GameLog { seed, z: 0, ticks: Vec::new() };
                while s.result.is_none() {
                    if !(0..2).any(|x| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                        e.step(&mut s, &[RawTurn::IDLE; 2]);
                        log.ticks.push(TickLog { turns: [RawTurn::IDLE; 2], q: None, pol: None, guess: [None; 2] });
                        by.advance(&RawTurn::IDLE, &RawTurn::IDLE);
                        continue;
                    }
                    if s.tick % 16 == 0 && over() { break 'games }
                    by.begin(&s);
                    // QUICK=N: only DEEP of the positions (0.25) get the full lines and teach the moves; the others are searched with N
                    // lines, to play on and for the score alone (their shares are saved as nothing)
                    let deep = quick == 0 || rng.below(1000) < deep_of;
                    by.iterate(&s, if deep { lines } else { quick });
                    let v = [0, 1].map(|f| by.root()[f].iter().map(|a| (a.0, a.1)).collect::<Vec<(RawTurn, u32)>>());
                    let w = if s.tick < 12 { 1.0 } else { 0.25 };
                    let pair = [pick(&v[0], w, &mut rng), pick(&v[1], w, &mut rng)];
                    let k = by.root_earned();
                    log.ticks.push(TickLog { turns: pair, q: Some(by.value()), pol: Some(if deep { [shares_earned(&k[0]), shares_earned(&k[1])] } else { [[0; victris_engine::pvnet::CLASSES]; 2] }), guess: [None; 2] });
                    e.step(&mut s, &pair);
                    by.advance(&pair[0], &pair[1]);
                }
                log.z = outcome(&s).unwrap_or(0.0) as i8;
                let mut b = Vec::new();
                log.write(&mut b);
                let _g = out.lock().unwrap();
                std::fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("g{:04}.az", id / 250))).unwrap().write_all(&b).unwrap();
                won[(log.z + 1) as usize].fetch_add(1, Relaxed);
                let p = log.ticks.iter().filter(|t| t.pol.is_some()).count() as u64;
                let (n, p) = (ended.fetch_add(1, Relaxed) + 1, positions.fetch_add(p, Relaxed) + p);
                if n % 5 == 0 { println!("{:.0} s: {n} games, {p} positions, {:.0} games an hour; seat 0 won {}, drew {}, lost {}", t0.elapsed().as_secs_f64(), n as f64 / t0.elapsed().as_secs_f64() * 3600.0, won[2].load(Relaxed), won[1].load(Relaxed), won[0].load(Relaxed)); }
            });
        }
    });
    println!("done: {} games, {} positions in {:.0} s", ended.load(Relaxed), positions.load(Relaxed), t0.elapsed().as_secs_f64());
}
