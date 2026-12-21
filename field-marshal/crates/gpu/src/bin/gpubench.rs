//! gpubench: the solver's move-pair job (play out one tick for a position and a pair of turns,
//! then fingerprint the state, count the lead change and the timers, as grow3's `value` does
//! for every pair) timed on the CPU and on the GPU, on the same positions.
//!
//!   gpubench --list GAMES.txt [--positions 20000] [--threads 1,4,6,10] [--batches 1,16,128,1024,4096]
//!            [--slots 3] [--secs 6] [--r 2] [--seed 1] [--tg 64]
//!
//! CPU: each thread works through the positions, every pair of every one. GPU: `--batches`
//! positions to a batch (every pair of each), `--slots` batches in flight, so the CPU packs the
//! next while the GPU plays the last; the time counted is the wall clock, packing and reading
//! the answers included. Positions come from real games played on by random pairs.

use std::time::Instant;
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};
use victris_gpu::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
}

fn replay_text(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").args(["-dc", path]).output().ok()?;
        return String::from_utf8(out.stdout).ok();
    }
    std::fs::read_to_string(path).ok()
}

struct Pos {
    s: State,
    g: GState,
    fl: [GFlight; GP],
    e: usize,
    x: usize,
    ours: Vec<RawTurn>,
    theirs: Vec<RawTurn>,
    po: Vec<u32>,
    pt: Vec<u32>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let num = |name: &str, d: f64| opt(name).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    let list_of = |name: &str, d: &str| -> Vec<usize> { opt(name).unwrap_or(d.to_string()).split(',').filter_map(|v| v.trim().parse().ok()).collect() };
    let list = opt("--list").expect("--list GAMES.txt");
    let want = num("--positions", 20000.0) as usize;
    let threads = list_of("--threads", "1,4,6,10");
    let batches = list_of("--batches", "1,16,128,1024,4096");
    let slots = (num("--slots", 3.0) as usize).clamp(1, SLOTS);
    let secs = num("--secs", 6.0);
    let r = num("--r", 2.0) as u32;
    let tg = num("--tg", 64.0) as u32;
    let mut rng = Rng(num("--seed", 1.0) as u64);
    let skip_cpu = args.iter().any(|a| a == "--no-cpu");
    let skip_gpu = args.iter().any(|a| a == "--no-gpu");
    let bits = num("--bits", 0.0) as u32;
    let deep = num("--deep", 0.0) as usize;

    let mut gpu = Gpu::open(tg).unwrap_or_else(|e| panic!("GPU: {e}"));
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read --list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut engines: Vec<Engine> = Vec::new();
    let mut worlds: Vec<u32> = Vec::new();
    let mut pos: Vec<Pos> = Vec::new();
    let t0 = Instant::now();
    for path in &files {
        if pos.len() >= want {
            break;
        }
        let Some(text) = replay_text(path) else { continue };
        let Ok(rep) = parse_replay(&text) else { continue };
        let wi = match engines.iter().position(|e| e.rules.hash == rep.engine.rules.hash && e.map.name == rep.engine.map.name) {
            Some(i) => i,
            None => {
                worlds.push(gpu.world(&rep.engine).unwrap());
                engines.push(rep.engine.clone());
                engines.len() - 1
            }
        };
        let e = &engines[wi];
        let mut s = e.new_match(rep.seed);
        for t in rep.ticks.iter() {
            if s.result.is_some() || pos.len() >= want {
                break;
            }
            // the solver's positions: the fighters near each other, every few ticks
            let d = (s.fighters[0].pos[0] - s.fighters[1].pos[0]).abs().max((s.fighters[0].pos[1] - s.fighters[1].pos[1]).abs());
            if d <= 6 && rng.below(4) == 0 {
                // --deep N: N ticks of a made-up fight first (both sides, shots and frosts
                // favoured), for positions like those deep in a search
                let mut s = s;
                for _ in 0..deep {
                    if s.result.is_some() {
                        break;
                    }
                    let mut pair = [RawTurn::IDLE; 2];
                    for seat in 0..2 {
                        let mut l = Vec::new();
                        solver_turns(e, &s, seat, &mut l);
                        let armed: Vec<RawTurn> = l.iter().copied().filter(|t| t.attack != victris_engine::turn::AttackIn::None).collect();
                        pair[seat] = if !armed.is_empty() && rng.below(10) < 6 { armed[rng.below(armed.len() as u64) as usize] } else { l[rng.below(l.len() as u64) as usize] };
                    }
                    e.step(&mut s, &pair);
                }
                let mut g = GState::default();
                let mut fl = [GFlight::default(); GP];
                if s.result.is_none() && pack(e, &s, &mut g, &mut fl) {
                    let x = rng.below(2) as usize;
                    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
                    solver_turns(e, &s, x, &mut ours);
                    solver_turns(e, &s, 1 - x, &mut theirs);
                    let po = ours.iter().map(|t| t.pack().unwrap()).collect();
                    let pt = theirs.iter().map(|t| t.pack().unwrap()).collect();
                    pos.push(Pos { s, g, fl, e: wi, x, ours, theirs, po, pt });
                }
            }
            e.step(&mut s, &t.turns);
        }
    }
    let pairs_total: usize = pos.iter().map(|p| p.ours.len() * p.theirs.len()).sum();
    eprintln!("shots in the air {:.2} a position, frosts {:.2}", pos.iter().map(|p| p.s.n_projectiles as f64).sum::<f64>() / pos.len() as f64, pos.iter().map(|p| p.s.n_areas as f64).sum::<f64>() / pos.len() as f64);
    let mut sizes: Vec<usize> = pos.iter().map(|p| p.ours.len() * p.theirs.len()).collect();
    sizes.sort();
    eprintln!(
        "{} positions from {} worlds in {:.1}s: {} pairs, {:.0} a position (median {}, 90% {}, most {})",
        pos.len(),
        engines.len(),
        t0.elapsed().as_secs_f64(),
        pairs_total,
        pairs_total as f64 / pos.len() as f64,
        sizes[sizes.len() / 2],
        sizes[sizes.len() * 9 / 10],
        sizes[sizes.len() - 1]
    );
    let mut report = serde_json::Map::new();
    report.insert("gpu".into(), serde_json::json!(gpu.name));
    report.insert("positions".into(), serde_json::json!(pos.len()));
    report.insert("pairs_per_position".into(), serde_json::json!(pairs_total as f64 / pos.len() as f64));

    // --latency N: one position per batch, N trips, waiting by blocking and by polling
    let lat = num("--latency", 0.0) as usize;
    if lat > 0 {
        for how in ["block", "poll", "block"] {
            let (mut wall, mut gms, mut pairs) = (0.0f64, 0.0f64, 0usize);
            let mut trips = Vec::with_capacity(lat);
            for i in 0..lat {
                let p = &pos[i % pos.len()];
                let n = p.po.len() * p.pt.len();
                let t = Instant::now();
                {
                    let (states, flights, reqs) = gpu.inputs(0, 1, n);
                    states[0] = p.g;
                    flights[..GP].copy_from_slice(&p.fl);
                    let mut q = 0;
                    for &o in &p.po {
                        for &th in &p.pt {
                            let (t0, t1) = if p.x == 0 { (o, th) } else { (th, o) };
                            reqs[q] = GReq { pos: 0, t0, t1, meta: meta(r, p.x, worlds[p.e]) };
                            q += 1;
                        }
                    }
                }
                gpu.commit(0, n, Mode::Pairs).unwrap();
                if how == "poll" {
                    while !gpu.ready(0) {
                        std::hint::spin_loop();
                    }
                }
                gms += gpu.wait(0).unwrap();
                let w = t.elapsed().as_secs_f64() * 1e6;
                wall += w;
                trips.push(w);
                pairs += n;
            }
            trips.sort_by(|a, b| a.partial_cmp(b).unwrap());
            eprintln!("latency ({how}): {lat} trips, {:.0} pairs a trip, {:.1} us a trip (median {:.1}, 10% {:.1}, 90% {:.1}), GPU's own time {:.1} us", pairs as f64 / lat as f64, wall / lat as f64, trips[lat / 2], trips[lat / 10], trips[lat * 9 / 10], gms * 1e3 / lat as f64);
        }
        return;
    }

    // ---------------------------------------------------------------- CPU
    if !skip_cpu {
        let mut cpu = Vec::new();
        for &t in &threads {
            let stop = std::sync::atomic::AtomicBool::new(false);
            let start = Instant::now();
            let counts: Vec<(u64, u64)> = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..t)
                    .map(|k| {
                        let (pos, engines, stop) = (&pos, &engines, &stop);
                        sc.spawn(move || {
                            let (mut n, mut check) = (0u64, 0u64);
                            let mut i = k * 7919 % pos.len();
                            let mut pairs: Vec<(u128, i32, [[i16; 8]; 2])> = Vec::with_capacity(8192);
                            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                                let p = &pos[i];
                                let e = &engines[p.e];
                                let here = lead(&p.s, p.x);
                                pairs.clear();
                                for o in &p.ours {
                                    for th in &p.theirs {
                                        let mut st = p.s;
                                        let mut pair = [RawTurn::IDLE; 2];
                                        pair[p.x] = *o;
                                        pair[1 - p.x] = *th;
                                        e.step(&mut st, &pair);
                                        let (kb, cds) = parts(&st, r);
                                        pairs.push((kb, lead(&st, p.x) - here, cds));
                                    }
                                }
                                for q in &pairs {
                                    check = check.wrapping_add(q.0 as u64 ^ q.1 as u64);
                                }
                                n += pairs.len() as u64;
                                i = (i + 1) % pos.len();
                            }
                            (n, check)
                        })
                    })
                    .collect();
                std::thread::sleep(std::time::Duration::from_secs_f64(secs));
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let el = start.elapsed().as_secs_f64();
            let n: u64 = counts.iter().map(|c| c.0).sum();
            let rate = n as f64 / el;
            eprintln!("CPU {t:2} threads: {:.2} M pairs/s ({:.2} M a thread)", rate / 1e6, rate / 1e6 / t as f64);
            cpu.push(serde_json::json!({ "threads": t, "pairs_per_sec": rate }));
        }
        report.insert("cpu".into(), serde_json::json!(cpu));
    }

    // ---------------------------------------------------------------- GPU
    if !skip_gpu {
        // first, the answers are the CPU's (a quick check on this run's own positions)
        {
            let n_check = pos.len().min(200);
            let mut states = Vec::new();
            let mut flights = Vec::new();
            let mut reqs = Vec::new();
            let mut want = Vec::new();
            for (i, p) in pos.iter().take(n_check).enumerate() {
                states.push(p.g);
                flights.extend_from_slice(&p.fl);
                for (a, o) in p.ours.iter().enumerate() {
                    for (b, th) in p.theirs.iter().enumerate() {
                        let (t0, t1) = if p.x == 0 { (p.po[a], p.pt[b]) } else { (p.pt[b], p.po[a]) };
                        reqs.push(GReq { pos: i as u32, t0, t1, meta: meta(r, p.x, worlds[p.e]) });
                        let mut pair = [RawTurn::IDLE; 2];
                        pair[p.x] = *o;
                        pair[1 - p.x] = *th;
                        want.push(cpu_pair(&engines[p.e], &p.s, &pair, r, p.x).2);
                    }
                }
            }
            let (outs, _, _) = gpu.run(0, &states, &flights, &reqs, Mode::Pairs).unwrap();
            let wrong = outs.iter().zip(&want).filter(|(a, b)| a != b).count();
            eprintln!("check: {} pairs, {} differ from the CPU", outs.len(), wrong);
            assert_eq!(wrong, 0, "GPU and CPU differ");
        }
        let mut gres = Vec::new();
        for &b in &batches {
            let b = b.max(1).min(pos.len());
            let mut next = 0usize;
            let pack = |gpu: &mut Gpu, slot: usize, next: &mut usize| -> usize {
                let first = *next;
                let n_pairs: usize = (0..b).map(|k| {
                    let p = &pos[(first + k) % pos.len()];
                    p.po.len() * p.pt.len()
                }).sum();
                let (states, flights, reqs) = gpu.inputs(slot, b, n_pairs);
                let mut q = 0;
                for k in 0..b {
                    let p = &pos[(first + k) % pos.len()];
                    states[k] = p.g;
                    flights[k * GP..(k + 1) * GP].copy_from_slice(&p.fl);
                    let m = meta(r, p.x, worlds[p.e]);
                    for &o in &p.po {
                        for &th in &p.pt {
                            let (t0, t1) = if p.x == 0 { (o, th) } else { (th, o) };
                            reqs[q] = GReq { pos: k as u32, t0, t1, meta: m };
                            q += 1;
                        }
                    }
                }
                *next = (first + b) % pos.len();
                n_pairs
            };
            let start = Instant::now();
            let mut inflight: Vec<(usize, usize)> = Vec::new(); // (slot, pairs)
            let (mut n, mut gpu_ms, mut batches_done, mut check, mut flagged) = (0u64, 0.0f64, 0u64, 0u64, 0u64);
            let mut slot = 0usize;
            while start.elapsed().as_secs_f64() < secs {
                if inflight.len() == slots {
                    let (s0, np) = inflight.remove(0);
                    gpu_ms += gpu.wait(s0).unwrap();
                    for o in gpu.outs(s0, np) {
                        check = check.wrapping_add(o.k_lo ^ o.g as u64);
                        flagged += (o.flags != 0) as u64;
                    }
                    n += np as u64;
                    batches_done += 1;
                }
                let np = pack(&mut gpu, slot, &mut next);
                gpu.commit_bits(slot, np, Mode::Pairs, bits).unwrap();
                inflight.push((slot, np));
                slot = (slot + 1) % slots;
            }
            for (s0, np) in inflight.drain(..) {
                gpu_ms += gpu.wait(s0).unwrap();
                for o in gpu.outs(s0, np) {
                    check = check.wrapping_add(o.k_lo ^ o.g as u64);
                    flagged += (o.flags != 0) as u64;
                }
                n += np as u64;
                batches_done += 1;
            }
            let el = start.elapsed().as_secs_f64();
            let rate = n as f64 / el;
            eprintln!(
                "GPU {b:5} positions a batch ({:6.0} pairs): {:.2} M pairs/s wall, {:.2} M pairs/s while the GPU runs, {:.3} ms a batch, flagged {flagged} [{check:x}]",
                n as f64 / batches_done as f64,
                rate / 1e6,
                n as f64 / (gpu_ms / 1e3) / 1e6,
                el * 1e3 / batches_done as f64
            );
            gres.push(serde_json::json!({ "positions_per_batch": b, "pairs_per_batch": n as f64 / batches_done as f64, "pairs_per_sec": rate, "pairs_per_gpu_sec": n as f64 / (gpu_ms / 1e3), "ms_per_batch": el * 1e3 / batches_done as f64, "flagged": flagged }));
        }
        report.insert("gpu_runs".into(), serde_json::json!(gres));
    }
    println!("{}", serde_json::Value::Object(report));
}
