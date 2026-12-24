//! netbench: the pvnet's costs on the CPU, one position at a time as the bot and the trainer do
//! it, and the same positions written out for the GPU and Neural Engine tests.
//!   netbench init  MAP DATA.az OUT.json [H1 H2]   blank net started as aztrain starts one
//!   netbench time  MAP NET.json DATA.az THREADS    cost of each part, a position
//!   netbench eval  MAP DATA.az NET.json...         held-out loss of nets
//!   netbench exact MAP PRICED.jsonl GAMESDIR OUTDIR NET LINES MIN KEEP   lessons from priced exact answers
//!   netbench dump  MAP DATA.az OUT.bin             inputs, legal turns, targets (little-endian)
use std::hint::black_box;
use std::io::Write;
use std::time::Instant;
use victris_engine::azdata::GameLog;
use victris_engine::pvnet::*;
use victris_engine::{Engine, RawTurn};

const PAD: usize = 128;

fn load(e: &Engine, f: &str) -> Vec<Sample> {
    let mut v = Vec::new();
    for g in GameLog::read_all(&std::fs::read(f).unwrap()) {
        assert!(g.samples(e, &mut v), "a game did not replay");
    }
    v
}
fn net(f: &str) -> PvNet {
    PvNet::load(std::path::Path::new(f)).expect("net")
}

/// f32 to the bits of a half float (values here are small and never denormal but for zero)
fn half(v: f32) -> u16 {
    if v == 0.0 { return 0; }
    let b = v.to_bits();
    let (sign, exp, man) = ((b >> 16) & 0x8000, ((b >> 23) & 0xff) as i32 - 127 + 15, b & 0x7f_ffff);
    if exp <= 0 { return sign as u16; }
    if exp >= 31 { return (sign | 0x7c00) as u16; }
    let r = (sign | (exp as u32) << 10 | man >> 13) + ((man >> 12) & 1);
    r as u16
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[1]);
    match a[0].as_str() {
        "init" => {
            let data = load(&e, &a[2]);
            let (h1, h2) = (a.get(4).map_or(128, |v| v.parse().unwrap()), a.get(5).map_or(64, |v| v.parse().unwrap()));
            let mut n = PvNet::blank(&a[1], h1, h2, 1);
            let mut share = vec![1e-4f64; CLASSES];
            for r in data.iter().step_by(7) {
                for f in 0..2 {
                    let sum: u32 = r.pol[f].iter().map(|v| *v as u32).sum();
                    if sum > 0 {
                        for c in 0..CLASSES {
                            share[c] += r.pol[f][c] as f64 / sum as f64;
                        }
                    }
                }
            }
            let all: f64 = share.iter().sum();
            let pb = n.layout().pb;
            for c in 0..CLASSES {
                n.w[pb + c] = (share[c] / all).ln() as f32;
            }
            n.save(std::path::Path::new(&a[3]), &serde_json::json!({"init": true})).unwrap();
        }
        "time" => {
            let (n, data, th) = (net(&a[2]), load(&e, &a[3]), a[4].parse::<usize>().unwrap());
            let data = &data[..data.len().min(60_000)];
            println!("net {}x{} in {}, {} positions, {} threads", n.h1, n.h2, n.n_in, data.len(), th);
            let views: Vec<[Inputs; 2]> = data.iter().take(20_000).map(|r| { let mut v = [Inputs::default(), Inputs::default()]; encode(&e, &r.s, 0, &mut v[0]); encode(&e, &r.s, 1, &mut v[1]); v }).collect();
            println!("inputs that are not zero, a view: {:.1}", views.iter().map(|v| (v[0].n + v[1].n) as f64 / 2.0).sum::<f64>() / views.len() as f64);
            // every part, run by all threads at once; ns a position is per thread
            let run = |name: &str, reps: usize, items: usize, f: &(dyn Fn(usize, &mut Pass, &mut Inputs, &mut Scratch, &mut Vec<f32>) + Sync)| {
                let mut best = f64::MAX;
                for _ in 0..3 {
                    let t = Instant::now();
                    std::thread::scope(|sc| {
                        for _ in 0..th {
                            sc.spawn(|| {
                                let (mut p, mut x, mut s, mut g) = (Pass::default(), Inputs::default(), Scratch::default(), vec![0.0f32; n.layout().len]);
                                for _ in 0..reps { for i in 0..items { f(i, &mut p, &mut x, &mut s, &mut g); } }
                            });
                        }
                    });
                    best = best.min(t.elapsed().as_secs_f64());
                }
                println!("{name:34} {:8.0} ns a position a thread, {:8.3} M positions/s in all", best * 1e9 / (reps * items) as f64, (th * reps * items) as f64 / best / 1e6);
            };
            let v = &views;
            run("encode, both views", 10, v.len(), &|i, _, x, _, _| { encode(&e, &data[i].s, 0, x); black_box(&x); encode(&e, &data[i].s, 1, x); black_box(&x); });
            run("hidden layers, both views", 10, v.len(), &|i, p, _, _, _| { n.hidden(&v[i][0], p); black_box(&p); n.hidden(&v[i][1], p); black_box(&p); });
            run("whole network, both views", 10, v.len(), &|i, p, _, _, _| { n.forward(&v[i][0], p); black_box(&p); n.forward(&v[i][1], p); black_box(&p); });
            run("engine tick", 10, v.len(), &|i, _, _, _, _| { let mut s = data[i].s; e.step(&mut s, &[RawTurn::IDLE; 2]); black_box(&s); });
            run("training, loss and slopes", 2, v.len(), &|i, _, _, sc, g| { black_box(loss_grad(&n, &e, &data[i], 0.5, 1.0, sc, Some(g))); });
        }
        "eval" => {
            let data = load(&e, &a[2]);
            for f in &a[3..] {
                let n = net(f);
                let (mut s, mut val, mut pol, mut pn, mut hit, mut dec, mut top) = (Scratch::default(), 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
                for r in &data {
                    let l = loss_grad(&n, &e, r, 0.5, 1.0, &mut s, None);
                    val += l.value as f64; pol += l.policy as f64; pn += l.policy_n as f64; top += l.top_hit as f64;
                    dec += l.decided as u8 as f64; hit += (l.decided && l.value_hit) as u8 as f64;
                }
                println!("{f}: value loss {:.4}, picks the winner {:.2}%, moves loss {:.4}, same first choice {:.2}%  ({} positions)", val / data.len() as f64, 100.0 * hit / dec, pol / pn, 100.0 * top / pn, data.len());
            }
        }
        "spread" => {
            // spread MAP OUTDIR CHUNKS EPOCHS FILES...: many files' positions spread at random over CHUNKS
            // files an epoch, each position in another image each epoch; one game in 64 is held out
            // (OUTDIR/test.bin). A record: 2 x (PAD u16 idx, PAD f16 val), 2 x 68 legal, 2 x 68 shares, target f32.
            let (dir, chunks, epochs) = (&a[2], a[3].parse::<usize>().unwrap(), a[4].parse::<usize>().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let open = |n: String| std::sync::Mutex::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(format!("{dir}/{n}")).unwrap()));
            let outs: Vec<Vec<_>> = (0..epochs).map(|ep| (0..chunks).map(|c| open(format!("e{ep}c{c}.bin"))).collect()).collect();
            let test = open("test.bin".into());
            let (next, most, kept, held) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
            use std::sync::atomic::Ordering::Relaxed;
            let files = &a[5..];
            std::thread::scope(|sc| { for _ in 0..8 { sc.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(f) = files.get(i) else { break };
                let (mut x, mut ts) = (Inputs::default(), Vec::new());
                let mut rng = victris_engine::pvsearch::Rng::new(1000 + i as u64);
                let mut buf: Vec<Vec<Vec<u8>>> = vec![vec![Vec::new(); chunks]; epochs];
                let mut tbuf = Vec::new();
                let mut lay = |r: &Sample, o: &mut Vec<u8>| {
                    for f in 0..2 {
                        encode(&e, &r.s, f, &mut x);
                        most.fetch_max(x.n, Relaxed);
                        assert!(x.n <= PAD, "{} inputs", x.n);
                        for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                        for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                    }
                    for f in 0..2 {
                        let mut legal = [0u8; CLASSES];
                        turns(&e, &r.s, f, &mut ts);
                        for t in &ts { legal[class_of(t)] = 1; }
                        for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                        o.extend_from_slice(&legal);
                    }
                    for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                    o.extend_from_slice(&value_target(r, 0.5).to_le_bytes());
                };
                for (gi, g) in GameLog::read_all(&std::fs::read(f).unwrap()).iter().enumerate() {
                    let mut v = Vec::new();
                    assert!(g.samples(&e, &mut v), "a game did not replay");
                    if gi % 64 == 0 { for r in &v { lay(r, &mut tbuf); } held.fetch_add(v.len(), Relaxed); continue; }
                    kept.fetch_add(v.len(), Relaxed);
                    for r in &v {
                        let base = rng.below(imgs.len());
                        for ep in 0..epochs {
                            let k = imgs[(base + ep) % imgs.len()];
                            let c = rng.below(chunks);
                            if k == 0 { lay(r, &mut buf[ep][c]) } else { lay(&sym.image(k, r), &mut buf[ep][c]) }
                        }
                    }
                    for ep in 0..epochs { for c in 0..chunks { if buf[ep][c].len() > 4 << 20 { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); buf[ep][c].clear(); } } }
                }
                for ep in 0..epochs { for c in 0..chunks { outs[ep][c].lock().unwrap().write_all(&buf[ep][c]).unwrap(); } }
                test.lock().unwrap().write_all(&tbuf).unwrap();
            }); } });
            for w in outs.iter().flatten() { w.lock().unwrap().flush().unwrap(); }
            test.lock().unwrap().flush().unwrap();
            println!("{} positions, {} held out, {} images, at most {} inputs a view, {} files", kept.load(Relaxed), held.load(Relaxed), imgs.len(), most.load(Relaxed), files.len());
        }
        "known" => {
            // known MAP SOLVED.jsonl GAMESDIR THREADS LINES[,LINES] NET...: how often a search with the live settings plays a turn the
            // solver calls as good as the best, on the sides of the held-out games where some turns are and some are not
            use victris_engine::pvsearch::{PvConfig, Search};
            let e = Engine::shipped(&a[1]);
            let games = &a[3];
            let threads: usize = a[4].parse().unwrap();
            let lines: Vec<u32> = a[5].split(',').map(|v| v.parse().unwrap()).collect();
            let nets: Vec<PvNet> = a[6..].iter().map(|p| PvNet::load(std::path::Path::new(p)).expect("network")).collect();
            let key = |v: &serde_json::Value| -> String {
                let d = |k: &str| v[k].as_str().and_then(|n| victris_engine::geom::DIR_NAMES.iter().position(|q| *q == n)).map_or(victris_engine::turn::DirIn::None, |i| victris_engine::turn::DirIn::Dir(i as u8));
                let attack = v["attack"]["name"].as_str().map_or(victris_engine::turn::AttackIn::None, |n| victris_engine::turn::AttackIn::Named {
                    attack: e.rules.attacks.iter().position(|q| q.name == n).expect("an attack the rules do not have") as u8,
                    target: v["attack"]["target"].as_array().map_or(victris_engine::turn::TargetIn::Missing, |p| victris_engine::turn::TargetIn::Tile([p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32])) });
                format!("{:?}", RawTurn { mv: d("move"), dash: d("dash"), attack, ..RawTurn::IDLE })
            };
            let of = |t: &RawTurn| format!("{t:?}");
            struct Case { s: victris_engine::State, seat: usize, good: std::collections::HashSet<String>, list: std::collections::HashSet<String>, sight: bool, game: String }
            let mut cases = Vec::new();
            let mut twice = std::collections::HashSet::new();
            for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                if out % 5 != 0 && std::env::var("ALL").is_err() || !twice.insert((g.to_string(), t)) { continue }
                let best = v["rows"].as_array().unwrap().last().unwrap();
                for (seat, tk, lk) in [(me, "our_ties", "our_list"), (1 - me, "their_ties", "their_list")] {
                    let Some(good) = best[tk].as_array().filter(|q| !q.is_empty()) else { continue };
                    let list: std::collections::HashSet<String> = best[lk].as_array().unwrap().iter().map(|q| key(q)).collect();
                    let good: std::collections::HashSet<String> = good.iter().map(|q| key(q)).collect();
                    if good.len() >= list.len() { continue }
                    let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                    let mut s = r.engine.new_match(r.seed);
                    for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                    cases.push(Case { s, seat, good, list, sight: v["sight"] == true, game: g.to_string() });
                }
            }
            println!("{} sides", cases.len());
            // OUT=FILE: a line for every side, network and number of lines as soon as it is searched (src/knownsum.py reads it)
            let rows = std::env::var("OUT").ok().map(|p| std::sync::Mutex::new(std::fs::File::create(p).unwrap()));
            let next = std::sync::atomic::AtomicUsize::new(0);
            // [case][net][lines] = (share of visits on good turns, on turns not on the solver's list, first choice: 1 good, 0 not, -1 not on the list)
            let got = std::sync::Mutex::new(vec![vec![vec![(0f64, 0f64, 0i8); lines.len()]; nets.len()]; cases.len()]);
            std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(c) = cases.get(k) else { break };
                for (n, net) in nets.iter().enumerate() { 
                    let wall = a[1] != "arena-21";
                    let mut q = Search::new(&e, net, PvConfig { corner: [wall as u8 * 2; 2], lead_at: wall as u32 * 256, ..PvConfig::default() });
                    let mut done = 0;
                    for (j, l) in lines.iter().enumerate() {
                        q.iterate(&c.s, l - done);
                        done = *l;
                        let r = &q.root()[c.seat];
                        let all: f64 = r.iter().map(|q| q.1 as f64).sum();
                        let (mut good, mut off) = (0.0, 0.0);
                        for q in r { let t = of(&q.0); if c.good.contains(&t) { good += q.1 as f64 } else if !c.list.contains(&t) { off += q.1 as f64 } }
                        let top = of(&r.iter().max_by_key(|q| q.1).unwrap().0);
                        let first = if c.good.contains(&top) { 1 } else if c.list.contains(&top) { 0 } else { -1 };
                        if let Some(f) = &rows { use std::io::Write; writeln!(f.lock().unwrap(), "{{\"side\":\"{} {} {}\",\"sight\":{},\"net\":\"{}\",\"lines\":{l},\"good\":{:.4},\"off\":{:.4},\"first\":{first}}}", c.game, c.s.tick, c.seat, c.sight, a[6 + n].rsplit('/').next().unwrap(), good / all, off / all).unwrap(); }
                        got.lock().unwrap()[k][n][j] = (good / all, off / all, if c.good.contains(&top) { 1 } else if c.list.contains(&top) { 0 } else { -1 });
                    }
                }
            }); });
            let got = got.into_inner().unwrap();
            for sight in [true, false] {
                let ks: Vec<usize> = (0..cases.len()).filter(|k| cases[*k].sight == sight).collect();
                println!("{}: {} sides of {} games", if sight { "in sight" } else { "out of sight" }, ks.len(), ks.iter().map(|k| &cases[*k].game).collect::<std::collections::HashSet<_>>().len());
                for (j, l) in lines.iter().enumerate() { for n in 0..nets.len() {
                    let m = ks.len().max(1) as f64;
                    let good = ks.iter().map(|k| got[*k][n][j].0).sum::<f64>() / m;
                    let off = ks.iter().map(|k| got[*k][n][j].1).sum::<f64>() / m;
                    let c = |w: i8| ks.iter().filter(|k| got[**k][n][j].2 == w).count();
                    // against the first network, paired by side
                    let d: Vec<f64> = ks.iter().map(|k| got[*k][n][j].0 - got[*k][0][j].0).collect();
                    let dm = d.iter().sum::<f64>() / m;
                    let sd = (d.iter().map(|q| (q - dm) * (q - dm)).sum::<f64>() / (m - 1.0).max(1.0) / m).sqrt();
                    println!("  {l:>7} lines, {}: {:.1}% of its lines on good turns, {:.1}% on turns not on the solver's list; first choice good {}, not {}, not on the list {}; good share less the first network's {:+.1} +- {:.1} points", a[6 + n], 100.0 * good, 100.0 * off, c(1), c(0), c(-1), 100.0 * dm, 196.0 * sd);
                } }
            }
        }
        "exact" => {
            // exact MAP PRICED.jsonl GAMESDIR OUTDIR NET LINES MIN KEEP: lessons from positions solved exactly and priced
            // (exact3). Our side's moves only: KEEP parts of the search's own shares (network NET at LINES lines) and
            // the rest the exact answer's; the score is not taught (target NaN), and neither is the other fighter.
            // Only positions where the search's first choice gives up MIN hp or more, and where the exact answer
            // is not mostly the same turn kinds already. One game in five, by its name, goes to held.bin instead.
            use victris_engine::turn::{AttackIn, DirIn};
            let (games, dir, name) = (&a[3], &a[4], &a[5]);
            let (lines, min, keep): (u64, f64, f64) = (a[6].parse().unwrap(), a[7].parse().unwrap(), a[8].parse().unwrap());
            std::fs::create_dir_all(dir).unwrap();
            let sym = Sym::of(&e);
            let imgs: Vec<usize> = (0..4).filter(|k| sym.ok[*k]).collect();
            let turn = |v: &serde_json::Value| {
                let d = |k: &str| v[k].as_str().and_then(|n| victris_engine::geom::DIR_NAMES.iter().position(|q| *q == n)).map_or(DirIn::None, |i| DirIn::Dir(i as u8));
                let attack = v["attack"]["name"].as_str().map_or(AttackIn::None, |n| AttackIn::Named {
                    attack: e.rules.attacks.iter().position(|q| q.name == n).expect("an attack the rules do not have") as u8,
                    target: v["attack"]["target"].as_array().map_or(victris_engine::turn::TargetIn::Missing, |p| victris_engine::turn::TargetIn::Tile([p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32])) });
                RawTurn { mv: d("move"), dash: d("dash"), attack, ..RawTurn::IDLE }
            };
            let class = |v: &serde_json::Value| class_of(&turn(v));
            let shares = |v: &serde_json::Value| {
                let mut o = [0f64; CLASSES];
                for q in v.as_array().unwrap() { o[class(&q[0])] += q[1].as_f64().unwrap(); }
                let all: f64 = o.iter().sum();
                o.map(|q| q / all)
            };
            let (mut x, mut ts) = (Inputs::default(), Vec::new());
            let mut lay = |r: &Sample, me: usize, o: &mut Vec<u8>| {
                for f in 0..2 {
                    encode(&e, &r.s, f, &mut x);
                    assert!(x.n <= PAD, "{} inputs", x.n);
                    for k in 0..PAD { o.extend_from_slice(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()); }
                    for k in 0..PAD { o.extend_from_slice(&half(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()); }
                }
                for f in 0..2 {
                    let mut legal = [0u8; CLASSES];
                    turns(&e, &r.s, f, &mut ts);
                    for t in &ts { legal[class_of(t)] = 1; }
                    for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                    o.extend_from_slice(&legal);
                }
                assert!(name == "-" || r.pol[1 - me].iter().all(|q| *q == 0));
                for f in 0..2 { o.extend_from_slice(&r.pol[f]); }
                o.extend_from_slice(&f32::NAN.to_le_bytes());
            };
            let (mut teach, mut held, mut list) = (Vec::new(), Vec::new(), String::new());
            let mut n = [0usize; 6]; // priced, not costly, same kinds, taught, held out, answers our search does not have on its list
            let (mut frosty, nofrost) = (0usize, std::env::var("NOFROST").is_ok_and(|v| v != "0"));
            // NOFROST=N above 1: neither side able to throw one within N - 1 ticks (2: not now)
            let wait = std::env::var("NOFROST").ok().and_then(|v| v.parse::<i32>().ok()).map_or(0, |v| (v - 1).max(0));
            let mut frosts = Vec::new();
            let mut twice = std::collections::HashSet::new();
            let prior = std::env::var("PRIOR").ok().map(|p| PvNet::load(std::path::Path::new(&p)).expect("PRIOR"));
            let loose = std::env::var("LOOSE").is_ok_and(|v| v == "1");
            let (mut tied, mut own_good) = ([0usize; 4], Vec::<f64>::new());
            let mut seen = [[0usize; 3]; 2]; // of the costly ones, hidden and in sight: better choosing helps, (unused), the list is at fault
            for l in std::fs::read_to_string(&a[2]).unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let rows = v["rows"].as_array().unwrap();
                if name == "-" {
                    // NET "-": a solver's own answers (grow3's rows, not priced): both sides' exact mixes, wherever 95% of
                    // the side's mix is on the list the live search has (round corners and off one wall too)
                    let Some(best) = rows.iter().rfind(|r| r["ours"].is_array() && r["d"].as_i64() >= Some(5)) else { continue };
                    let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                    if !twice.insert((g.to_string(), t)) { continue }
                    n[0] += 1;
                    let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                    let mut s = r.engine.new_match(r.seed);
                    for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                    assert_eq!([s.tick as i64, s.fighters[me].hp as i64, s.fighters[1 - me].hp as i64], [t as i64, v["hp"][0].as_i64().unwrap(), v["hp"][1].as_i64().unwrap()]);
                    let mut pol = [[0u8; CLASSES]; 2];
                    for (f, k, tk) in [(me, "ours", "our_ties"), (1 - me, "theirs", "their_ties")] {
                        let mut have = Vec::new();
                        turns_full(&e, &s, f, &[None; 3], 2, &mut have);
                        // PRIOR=NET: where turns are as good as each other, this network's own shares over the kinds that hold
                        // one of them; nothing where every turn is as good
                        if let Some(own) = &prior {
                            let t = &best[tk];
                            // (ties not worked out: a real mix is taught as it is, a single turn may only be the first of many)
                            if t.is_null() && best[k].as_array().unwrap().len() < 2 { tied[0] += 1; continue }
                            if t == "all" { tied[1] += 1; continue }
                            let none = Vec::new();
                            let t = t.as_array().unwrap_or(&none);
                            if !t.is_empty() {
                                let (mut fine, mut legal) = ([false; CLASSES], [false; CLASSES]);
                                for q in &have { legal[class_of(q)] = true }
                                let held: std::collections::HashSet<_> = have.iter().map(|q| format!("{q:?}")).collect();
                                for q in t { let q = turn(q); if if loose { legal[class_of(&q)] } else { held.contains(&format!("{q:?}")) } { fine[class_of(&q)] = true } }
                                if !fine.iter().any(|q| *q) { n[5] += 1; continue }
                                let mut x = Inputs::default();
                                let mut p = Pass::default();
                                encode(&e, &s, f, &mut x);
                                own.forward(&x, &mut p);
                                let top = (0..CLASSES).filter(|c| legal[*c]).map(|c| p.logits[c]).fold(f32::MIN, f32::max);
                                let w: Vec<f64> = (0..CLASSES).map(|c| if legal[c] { ((p.logits[c] - top) as f64).exp() } else { 0.0 }).collect();
                                let good: f64 = (0..CLASSES).filter(|c| fine[*c]).map(|c| w[c]).sum();
                                own_good.push(good / w.iter().sum::<f64>());
                                for c in 0..CLASSES { if fine[c] { pol[f][c] = (255.0 * w[c] / good.max(1e-12)).round() as u8 } }
                                tied[2] += 1;
                                n[1] += 1;
                                continue;
                            }
                            tied[3] += 1;
                        }
                        let mix = best[k].as_array().unwrap();
                        // LOOSE=1: enough that our list has a turn of the same kind (the solver keeps one of many shots that do the
                        // same, often not the one on our list, and the network only tells kinds apart)
                        let on: f64 = mix.iter().filter(|q| if loose { let c = class_of(&turn(&q[0])); have.iter().any(|h| class_of(h) == c) } else { have.contains(&turn(&q[0])) }).map(|q| q[1].as_f64().unwrap()).sum();
                        if on < 0.95 { n[5] += 1; continue }
                        pol[f] = shares(&best[k]).map(|q| (255.0 * q).round() as u8);
                        n[1] += 1;
                    }
                    if pol.iter().flatten().all(|q| *q == 0) { continue }
                    let one = Sample { s, pol, q: 0.0, has_q: false, z: 0, known: None };
                    let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                    let hold = out % 5 == 0;
                    n[if hold { 4 } else { 3 }] += 1;
                    for &k in &imgs {
                        let w = if hold { &mut held } else { &mut teach };
                        if k == 0 { lay(&one, me, w) } else { lay(&sym.image(k, &one), me, w) }
                    }
                    continue;
                }
                let Some(p) = rows.iter().find(|r| !r["nets"].is_null()) else { continue };
                let Some(best) = rows.iter().rfind(|r| r["ours"].is_array()) else { continue };
                let Some(q) = p["nets"].as_array().unwrap().iter().find(|q| q["net"] == name.as_str() && q["lines"] == lines) else { continue };
                n[0] += 1;
                if q["top_loss"].as_f64().is_none_or(|l| l < min) { n[1] += 1; continue }
                let _ = &best;
                // the best mix of the turns our own search has on its list (`within`), and nothing where the list itself costs MIN or more
                let Some(l) = q["list_loss"].as_f64() else { n[5] += 1; continue };
                let (want, had) = (shares(&q["list_mix"]), shares(&q["mix"]));
                let (g, t, me) = (v["g"].as_str().unwrap(), v["t"].as_i64().unwrap() as i32, v["x"].as_u64().unwrap() as usize);
                let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(format!("{games}/{g}.jsonl")).unwrap()).unwrap();
                let mut s = r.engine.new_match(r.seed);
                for k in &r.ticks { if s.tick == t { break } r.engine.step(&mut s, &k.turns); }
                assert_eq!(s.tick, t);
                let left = q["top_loss"].as_f64().unwrap() - l; // what choosing better from the list would save
                seen[(p["sight"] == true) as usize][if left >= min { 0 } else { 2 }] += 1;
                if left < min { n[5] += 1; continue }
                // NOFROST=1: only where the solved ticks can hold the whole truth of a frost burst (6 ticks from throw to
                // blast): none in the air that goes off after them, and neither side able to throw one within them
                let ticks = best["d"].as_i64().unwrap() as i32;
                let frost = e.rules.attacks.iter().position(|q| matches!(q.kind, victris_engine::rules::AttackKind::Area { .. })).unwrap();
                let icy = s.areas[..s.n_areas as usize].iter().any(|q| q.explodes_tick > s.tick + ticks) || s.fighters.iter().any(|f| f.cd_attack[frost] < if wait == 0 { ticks } else { wait });
                frosts.push((s.n_areas > 0, s.fighters[me].cd_attack[frost], s.fighters[1 - me].cd_attack[frost]));
                frosty += icy as usize;
                if icy && nofrost { continue }
                if (0..CLASSES).map(|c| want[c].min(had[c])).sum::<f64>() > 0.8 { n[2] += 1; continue }
                assert_eq!([s.fighters[me].hp as i64, s.fighters[1 - me].hp as i64], [v["hp"][0].as_i64().unwrap(), v["hp"][1].as_i64().unwrap()], "{g} {t}: not the position that was solved");
                let mut pol = [[0u8; CLASSES]; 2];
                for c in 0..CLASSES { pol[me][c] = (255.0 * ((1.0 - keep) * want[c] + keep * had[c])).round() as u8; }
                let one = Sample { s, pol, q: 0.0, has_q: false, z: 0, known: None };
                let out = g.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) >> 20 & 0xffff;
                let hold = out % 5 == 0;
                n[if hold { 4 } else { 3 }] += 1;
                list += &format!("{} {g} {t} {:.2} {}\n", if hold { "held" } else { "teach" }, q["top_loss"].as_f64().unwrap(), if p["sight"] == true { "in" } else { "out" });
                for &k in &imgs {
                    let w = if hold { &mut held } else { &mut teach };
                    if k == 0 { lay(&one, me, w) } else { lay(&sym.image(k, &one), me, w) }
                }
            }
            std::fs::write(format!("{dir}/teach.bin"), &teach).unwrap();
            std::fs::write(format!("{dir}/held.bin"), &held).unwrap();
            std::fs::write(format!("{dir}/list.txt"), &list).unwrap();
            if name == "-" {
                if prior.is_some() {
                    println!("sides: a single turn with no ties worked out, left out {}, every turn as good {}, some as good {}, only a mix {}; the network's own share on the good kinds {:.3} on average, under 0.5 on {}", tied[0], tied[1], tied[2], tied[3], own_good.iter().sum::<f64>() / own_good.len().max(1) as f64, own_good.iter().filter(|q| **q < 0.5).count());
                }
                println!("{} positions solved: {} sides' mixes on our list, {} not; {} positions to teach, {} held out, {} images each", n[0], n[1], n[5], n[3], n[4], imgs.len());
                return;
            }
            println!("{} priced: {} give up under {min} hp, {} the same turn kinds already; {} cost what they do because of the list of turns; {} to teach, {} held out, {} images each", n[0], n[1], n[2], n[5], n[3], n[4], imgs.len());
            println!("  of {}: blast in the air {}, we could throw now {}, they could {}, neither {}, neither and no blast {}", frosts.len(), frosts.iter().filter(|q| q.0).count(), frosts.iter().filter(|q| q.1 == 0).count(), frosts.iter().filter(|q| q.2 == 0).count(),
                frosts.iter().filter(|q| q.1 > 0 && q.2 > 0).count(), frosts.iter().filter(|q| !q.0 && q.1 > 0 && q.2 > 0).count());
            println!("  a frost burst could matter in {frosty} of those that better choosing helps{}", if nofrost { ", all left out" } else { "" });
            for (k, w) in ["out of sight", "in sight"].iter().enumerate() { println!("  costly, {w}: {} could be avoided by choosing better, {} are due to the list of turns", seen[k][0], seen[k][2]); }
        }
        "dump" => {
            let mut data = load(&e, &a[2]);
            if a.get(4).is_some_and(|v| v == "mirror") {
                // every position in each image the map allows, image by image
                let sym = Sym::of(&e);
                let n = data.len();
                for k in 1..4 { if sym.ok[k] { for i in 0..n { let r = sym.image(k, &data[i]); data.push(r); } } }
                println!("{} images", data.len() / n);
            }
            let mut o = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
            let (mut x, mut ts, mut most) = (Inputs::default(), Vec::new(), 0);
            o.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
            // a record: 2 x (PAD u16 idx, PAD f32 val), 2 x 68 legal, 2 x 68 shares, target f32
            for r in &data {
                for f in 0..2 {
                    encode(&e, &r.s, f, &mut x);
                    most = most.max(x.n);
                    assert!(x.n <= PAD, "{} inputs", x.n);
                    for k in 0..PAD { o.write_all(&(if k < x.n { x.idx[k] } else { 0 }).to_le_bytes()).unwrap(); }
                    for k in 0..PAD { o.write_all(&(if k < x.n { x.val[k] } else { 0.0 }).to_le_bytes()).unwrap(); }
                }
                for f in 0..2 {
                    let mut legal = [0u8; CLASSES];
                    turns(&e, &r.s, f, &mut ts);
                    for t in &ts { legal[class_of(t)] = 1; }
                    for c in 0..CLASSES { if r.pol[f][c] > 0 { legal[c] = 1; } }
                    o.write_all(&legal).unwrap();
                }
                for f in 0..2 { o.write_all(&r.pol[f]).unwrap(); }
                o.write_all(&value_target(r, 0.5).to_le_bytes()).unwrap();
            }
            println!("{} positions written, most inputs in a view {most}", data.len());
        }
        _ => panic!("what?"),
    }
}
