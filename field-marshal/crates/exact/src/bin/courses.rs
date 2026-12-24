//! courses DIR LIST STEP THREADS LINES:TICKS:ENDS[,..] [NET]: the search over plans (`Courses`) on every STEP-th turn of LIST (threelayers' lists): a line of JSON a turn and form with how deep it went,
//! why its lines ended and what came of each way. TICKS 0: the search turn after turn (`Search::judged`) in its place, -1: today's search with
//! the network NET.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use victris_engine::courses::Courses;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::tactics::attack_of;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::{Engine, RawTurn};
use victris_exact::go_of;
use victris_exact::layers::Layers;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let l = Layers::open(&Engine::shipped("columns-21"), &a[0], "columns", 6).unwrap();
    let forms: Vec<Vec<i32>> = a[4].split(',').map(|f| f.split(':').map(|v| v.parse().unwrap()).collect()).collect();
    let list = std::fs::read_to_string(&a[1]).unwrap();
    let list: Vec<&str> = list.lines().step_by(a[2].parse().unwrap()).collect();
    let net = a.get(5).map(|p| PvNet::load(std::path::Path::new(p)).expect("cannot read the network"));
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
                    let name = |t: &RawTurn| (go_name(go_of(t)), attack_of(t).map(|a| &l.e.rules.attacks[a].name));
                    for (n, form) in forms.iter().enumerate() {
                        let form_as = a[4].split(',').nth(n);
                        if form[1] <= 0 {
                            let t0 = std::time::Instant::now();
                            let mut t = match &net {
                                Some(net) if form[1] < 0 => Search::new(l.e, net, PvConfig { lead_at: 256, ..Default::default() }),
                                _ => Search::judged(l.e, &mind, PvConfig::default()),
                            };
                            t.iterate(&s, form[0] as u32);
                            let ms = t0.elapsed().as_secs_f64() * 1e3;
                            let deep = t.depth_hist.iter().enumerate().map(|(d, n)| d as f64 * *n as f64).sum::<f64>() / form[0] as f64;
                            let ways: Vec<_> = t.root()[x].iter().map(|w| { let (go, attack) = name(&w.0); serde_json::json!({ "go": go, "attack": attack, "n": w.1, "q": w.2 }) }).collect();
                            let out = serde_json::json!({ "game": f[1], "tick": tick, "seat": x, "lines": form[0], "form": form_as, "ms": ms, "value": t.value(), "ways": ways, "deep": deep });
                            writeln!(std::io::stdout().lock(), "{out}").unwrap();
                            continue;
                        }
                        let c = Courses { e: l.e, c: l.o.c, mind: &mind, ticks: form[1], ends: form[2] != 0 };
                        let t0 = std::time::Instant::now();
                        let t = c.search(&s, form[0] as u32);
                        let ms = t0.elapsed().as_secs_f64() * 1e3;
                        let per = |n: u64| n as f64 / t.went.lines as f64;
                        let ways: Vec<_> = t.root()[x].iter().map(|w| { let (go, attack) = name(&w.turn); serde_json::json!({ "go": go, "attack": attack, "n": w.n, "q": w.mean() }) }).collect();
                        let out = serde_json::json!({ "game": f[1], "tick": tick, "seat": x, "lines": form[0], "form": form_as, "ms": ms, "value": t.value(), "ways": ways,
                            "deep": per(t.went.ticks), "choices": per(t.went.choices), "over": per(t.went.over as u64), "setups": per(t.went.setups as u64), "dark": per(t.went.dark as u64), "nodes": t.nodes() });
                        writeln!(std::io::stdout().lock(), "{out}").unwrap();
                    }
                }
            });
        }
    });
}
