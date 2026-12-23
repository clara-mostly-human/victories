//! playtest DIR LIST OUT [--times N] [--every K] [--threads N]: every way to play the turns of LIST (as `threelayers` reads it) played out N times
//! (`victris_engine::crossing::onepass::playouts`), a line a turn.

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::played;
use victris_engine::Engine;
use victris_exact::layers::Layers;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let l = Layers::open(&Engine::shipped("columns-21"), &args[0], "columns", number("--deep", 3)).unwrap();
    let list = std::fs::read_to_string(&args[1]).unwrap();
    let lines: Vec<&str> = list.lines().step_by(number("--every", 1)).collect();
    let (next, out, times) = (AtomicUsize::new(0), Mutex::new(std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap())), number("--times", 64));
    std::thread::scope(|sc| (0..number("--threads", 4)).for_each(|_| { sc.spawn(|| while let Some(line) = lines.get(next.fetch_add(1, Relaxed)) {
        let f: Vec<&str> = line.split('\t').collect();
        let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        for t in r.ticks.iter().take_while(|t| t.turns.len() == 2) {
            if s.tick >= tick || s.result.is_some() {
                break;
            }
            l.e.step(&mut s, &t.turns);
        }
        let Some(found) = l.ahead(&s, x, 1).0 else { continue };
        let t0 = Instant::now();
        let mut done = Vec::new();
        let ways: Vec<_> = found.list.iter().filter(|w| { let new = !done.contains(&(w.go, w.attack)); done.push((w.go, w.attack)); new }).map(|w| {
            let c = l.o.play_out(l.e, &s, x, &played(&l.o, l.e, &s, x, w, &found.replies), &l.now, times, tick as u64 * 1009);
            serde_json::json!({ "go": go_name(w.go), "attack": w.attack.map(|a| &l.e.rules.attacks[a].name), "hp": c.hp, "then": c.then })
        }).collect();
        let v = serde_json::json!({ "game": f[1], "group": f[0], "tick": tick, "seat": x, "ms": t0.elapsed().as_secs_f64() * 1e3, "ways": ways });
        writeln!(out.lock().unwrap(), "{v}").unwrap();
    }); }));
}
