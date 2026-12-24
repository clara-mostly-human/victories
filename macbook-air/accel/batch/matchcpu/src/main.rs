//! matchcpu MAP A.json B.json FIRST PAIRS THREADS LINES[,LINES_B] OUT.jsonl
//! Two networks against each other, read on the processor, one game a thread. Start number N is always the same start with
//! the same opening draws; every start is played twice, seats swapped. The searches have the live bots' settings: shots round
//! corners and off one wall and led shots on maps with walls (LIVE=0 leaves them out). One line of OUT a finished game;
//! run it again with the same OUT and it goes on where it stopped.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng, Search};
use victris_engine::{Engine, FState, RawTurn};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 8 { eprintln!("matchcpu MAP A.json B.json FIRST PAIRS THREADS LINES[,LINES_B] OUT.jsonl"); std::process::exit(2) }
    let e = Engine::shipped(&a[0]);
    let nets = [1, 2].map(|k| PvNet::load(std::path::Path::new(&a[k])).expect("network"));
    let num = |k: usize| a[k].parse::<u64>().expect("a number");
    let (first, pairs, threads) = (num(3), num(4), num(5) as usize);
    let l: Vec<u32> = a[6].split(',').map(|v| v.parse().expect("lines")).collect();
    let lines = [l[0], *l.last().unwrap()];
    let live = a[0] != "arena-21" && !std::env::var("LIVE").is_ok_and(|v| v == "0");
    let old = std::fs::read_to_string(&a[7]).unwrap_or_default();
    let had: std::collections::HashSet<u64> = old.lines().filter_map(|l| l.strip_prefix("{\"id\":")?.split(',').next()?.parse().ok()).collect();
    let todo: Vec<u64> = (2 * first..2 * (first + pairs)).filter(|k| !had.contains(k)).collect();
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[7]).expect("OUT"));
    let (next, t0) = (AtomicUsize::new(0), Instant::now());
    println!("{} games to play, {} played already, {:?} lines, live shots {live}", todo.len(), had.len(), lines);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let Some(&id) = todo.get(next.fetch_add(1, Relaxed)) else { break };
                let t = Instant::now();
                let mut s = e.new_match(5000 + (id / 2) as i64);
                let mut rng = Rng::new(77 + id / 2);
                let mut by = [0, 1].map(|p| Search::new(&e, &nets[p], PvConfig { max_nodes: 6000.max(6 * lines[p] as usize), corner: [live as u8 * 2; 2], lead_at: live as u32 * 256, ..PvConfig::default() }));
                while s.result.is_none() {
                    let mut pair = [RawTurn::IDLE; 2];
                    if (0..2).any(|x| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                        let w = if s.tick < 12 { 1.0 } else { 0.0 };
                        for p in 0..2 {
                            by[p].begin(&s);
                            by[p].iterate(&s, lines[p]);
                            // A has seat 0 in even games
                            let seat = if id % 2 == 0 { p } else { 1 - p };
                            let v: Vec<(RawTurn, u32)> = by[p].root()[seat].iter().map(|q| (q.0, q.1)).collect();
                            pair[seat] = pick(&v, w, &mut rng);
                        }
                    }
                    e.step(&mut s, &pair);
                    for q in by.iter_mut() { q.advance(&pair[0], &pair[1]); }
                }
                let z = outcome(&s).unwrap_or(0.0) as i8;
                let mut f = out.lock().unwrap();
                writeln!(f, "{{\"id\":{id},\"a\":{},\"ticks\":{},\"lines\":[{},{}],\"secs\":{:.1}}}", if id % 2 == 0 { z } else { -z }, s.tick, lines[0], lines[1], t.elapsed().as_secs_f64()).unwrap();
            });
        }
    });
    println!("done in {:.0} s", t0.elapsed().as_secs_f64());
}
