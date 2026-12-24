//! courses DIR LIST STEP THREADS LINES:TICKS:ENDS[,..]: the search over plans (`Courses`) on every STEP-th turn of LIST (threelayers' lists): a line of JSON a turn and form with how deep it went,
//! why its lines ended and what came of each way.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use victris_engine::courses::Courses;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::attack_of;
use victris_engine::Engine;
use victris_exact::go_of;
use victris_exact::layers::Layers;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let l = Layers::open(&Engine::shipped("columns-21"), &a[0], "columns", 6).unwrap();
    let forms: Vec<Vec<i32>> = a[4].split(',').map(|f| f.split(':').map(|v| v.parse().unwrap()).collect()).collect();
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let list: Vec<&str> = list.lines().step_by(a[2].parse().unwrap()).collect();
    let (next, mind) = (AtomicUsize::new(0), l.mind().unwrap());
    std::thread::scope(|sc| {
        for _ in 0..a[3].parse().unwrap() {
            sc.spawn(|| {
                while let Some(line) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let f: Vec<&str> = line.split('\t').collect();
                    let (tick, x): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
                    let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
                    let mut s = r.engine.new_match(r.seed);
                    for t in &r.ticks {
                        if s.tick < tick {
                            l.e.step(&mut s, &t.turns);
                        }
                    }
                    for form in &forms {
                        let c = Courses { e: l.e, c: l.o.c, mind: &mind, ticks: form[1], ends: form[2] != 0 };
                        let t0 = std::time::Instant::now();
                        let t = c.search(&s, form[0] as u32);
                        let ms = t0.elapsed().as_secs_f64() * 1e3;
                        let per = |n: u64| n as f64 / t.went.lines as f64;
                        let ways: Vec<_> = t.root()[x].iter().map(|w| serde_json::json!({ "go": go_name(go_of(&w.turn)), "attack": attack_of(&w.turn).map(|a| &l.e.rules.attacks[a].name), "n": w.n, "q": w.mean() })).collect();
                        let out = serde_json::json!({ "game": f[1], "tick": tick, "seat": x, "lines": form[0], "form": a[4].split(',').nth(forms.iter().position(|g| g == form).unwrap()), "ms": ms, "value": t.value(), "ways": ways,
                            "deep": per(t.went.ticks), "choices": per(t.went.choices), "over": per(t.went.over as u64), "setups": per(t.went.setups as u64), "dark": per(t.went.dark as u64), "nodes": t.nodes() });
                        writeln!(std::io::stdout().lock(), "{out}").unwrap();
                    }
                }
            });
        }
    });
}
