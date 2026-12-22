//! One search's batches on the GPU, on the Neural Engine and on both.
//!   split raw NET.json MODEL                                the chips alone, no search: batches back to back
//!   split same MAP NET.json MODEL POSITIONS LINES           the answers of each chip, and the moves they lead to
//!   split time MAP NET.json MODEL MS POSITIONS SPEC...      searches on the clock
//! MODEL: the Core ML models' path up to ".v128.mlmodelc". SPEC: processes that run at once, joined by "+",
//! each CHIP,FLIGHT,LEAST,DEEP,THREADS[,ANE_THREADS] and "*N" for N of them (g,512,128,2,1*3+a,512,128,2,1*2);
//! CHIP: g (GPU), a (Neural Engine), b (both) or c (the processor, today's search). With FRONT=1 in the
//! environment the searches run ahead of everything else on the machine, for the speed of a quiet one.
use std::io::{BufRead, Write};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{outcome, pick, Batched, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::{Engine, RawTurn, State};
use victris_gpunet::{AneNet, Both, GpuNet};

/// Positions some way into games, the same ones whatever is timed.
fn starts(e: &Engine, net: &PvNet, n: u64) -> Vec<State> {
    (1..=n)
        .map(|p| {
            let mut rng = Rng::new(500 + p);
            let mut s: State = e.new_match(p as i64 + 1);
            for _ in 0..8 + rng.below(60) {
                let mut se = Search::new(e, net, PvConfig::default());
                se.iterate(&s, 60);
                let pair = [0, 1].map(|x| pick(&se.root()[x].iter().map(|a| (a.0, a.1)).collect::<Vec<_>>(), 1.0, &mut rng));
                let mut m = s;
                e.step(&mut m, &pair);
                if m.result.is_some() {
                    break;
                }
                s = m;
            }
            s
        })
        .collect()
}

enum Chip {
    Gpu(GpuNet),
    Ane(AneNet),
    Both(Both),
    Cpu,
}

impl Chip {
    fn open(net: &PvNet, model: &str, v: &[String]) -> Chip {
        let n = |i: usize, d: usize| v.get(i).map(|x| x.parse().unwrap()).unwrap_or(d);
        let views = 2 * n(2, 128);
        let slots = 2 + n(1, 512).div_ceil(n(2, 128)).max(n(3, 2));
        let ane = || AneNet::open(net, &format!("{model}.v{views}.mlmodelc"), views, slots, n(5, 1)).unwrap();
        match v[0].as_str() {
            "g" => Chip::Gpu(GpuNet::open(net, slots).unwrap()),
            "a" => Chip::Ane(ane()),
            "b" => Chip::Both(Both { gpu: GpuNet::open(net, slots).unwrap(), ane: ane(), cost: [1.0, 1.0] }),
            _ => Chip::Cpu,
        }
    }
    fn reader(&self) -> Option<&dyn Reader> {
        match self {
            Chip::Gpu(r) => Some(r),
            Chip::Ane(r) => Some(r),
            Chip::Both(r) => Some(r),
            Chip::Cpu => None,
        }
    }
    fn rested(&self) -> bool {
        match self {
            Chip::Gpu(r) => r.rested(),
            Chip::Ane(r) => r.rested(),
            Chip::Both(r) => r.rested(),
            Chip::Cpu => true,
        }
    }
    fn busy(&self) -> Duration {
        match self {
            Chip::Gpu(r) => r.busy(),
            Chip::Both(r) => r.gpu.busy(),
            _ => Duration::ZERO,
        }
    }
}

/// This process's time on the cores, all threads.
fn cpu_time() -> f64 {
    extern "C" {
        fn clock_gettime_nsec_np(c: i32) -> u64;
    }
    unsafe { clock_gettime_nsec_np(12) as f64 / 1e9 }
}

/// One process of `time`: reads a position's number from stdin, searches it, says how it went.
fn child(e: &Engine, net: &PvNet, model: &str, ms: u64, positions: u64, spec: &str) {
    let v: Vec<String> = spec.split(',').map(String::from).collect();
    let all = starts(e, net, positions);
    let c = Chip::open(net, model, &v);
    let n = |i: usize, d: usize| v.get(i).map(|x| x.parse().unwrap()).unwrap_or(d);
    if std::env::var("FRONT").is_ok() {
        // ahead of everything else on the machine, on the fast cores: the speed of a quiet machine
        extern "C" {
            fn pthread_set_qos_class_self_np(c: u32, r: i32) -> i32;
        }
        unsafe { pthread_set_qos_class_self_np(0x21, 0) };
    }
    println!("ready");
    for l in std::io::stdin().lock().lines() {
        let Ok(p) = l.unwrap().trim().parse::<usize>() else { break };
        let asked = Instant::now();
        while !c.rested() && asked.elapsed().as_millis() < 100 {
            std::thread::sleep(Duration::from_micros(50));
        }
        let mut se = Search::new(e, net, PvConfig { max_nodes: 300_000, ..Default::default() });
        let (b0, t0, t) = (c.busy(), cpu_time(), Instant::now());
        let until = Some(t + Duration::from_millis(ms));
        let r = match c.reader() {
            Some(r) => se.iterate_batched(&all[p], u32::MAX, n(4, 1), until, r, Batching { flight: n(1, 512), least: n(2, 128), deep: n(3, 2), loss: 0.0, grace: Duration::ZERO, ..Default::default() }),
            None => Batched { lines: se.iterate_threads(&all[p], u32::MAX, n(4, 1), until), ..Default::default() },
        };
        let d = t.elapsed().as_secs_f64();
        let cpu = cpu_time() - t0;
        std::thread::sleep(Duration::from_millis(3));
        // (chip 0 is the only one a reader of one chip has)
        let (mut had, mut sent) = (r.had, r.sent_to);
        if matches!(c, Chip::Ane(_)) {
            had.swap(0, 1);
            sent.swap(0, 1);
        }
        println!("{} {} {} {} {} {} {} {} {} {} {}", d, r.lines, se.nodes(), r.batches, r.waited.as_secs_f64(), (c.busy() - b0).as_secs_f64(), had[0].as_secs_f64(), had[1].as_secs_f64(), sent[0], sent[1], cpu);
        if r.gave_up {
            eprintln!("{spec}: gave up on the chip after {:.0} ms", 1e3 * d);
        }
    }
}

struct Kid {
    spec: String,
    p: std::process::Child,
    i: std::process::ChildStdin,
    o: std::io::Lines<std::io::BufReader<std::process::ChildStdout>>,
    sums: Vec<f64>,
    longest: f64,
}

fn time(a: &[String]) {
    let (ms, positions) = (&a[4], a[5].parse::<usize>().unwrap());
    let me = std::env::current_exe().unwrap();
    // every spec's processes are up at once, idle but for those whose turn it is
    let mut groups: Vec<(String, Vec<Kid>, Vec<f64>)> = Vec::new();
    for spec in &a[6..] {
        let mut kids = Vec::new();
        for s in spec.split('+') {
            let (one, k) = s.split_once('*').map(|(o, k)| (o, k.parse().unwrap())).unwrap_or((s, 1));
            for _ in 0..k {
                let mut p = std::process::Command::new(&me)
                    .args(["child", &a[1], &a[2], &a[3], ms, &a[5], one])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                let (i, o) = (p.stdin.take().unwrap(), std::io::BufReader::new(p.stdout.take().unwrap()).lines());
                kids.push(Kid { spec: one.to_string(), p, i, o, sums: vec![0.0; 11], longest: 0.0 });
            }
        }
        groups.push((spec.clone(), kids, Vec::new()));
    }
    for (_, kids, _) in groups.iter_mut() {
        for k in kids.iter_mut() {
            assert_eq!(k.o.next().unwrap().unwrap(), "ready");
        }
    }
    let load = || {
        let o = std::process::Command::new("uptime").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        o.split("averages:").last().unwrap_or("").trim().to_string()
    };
    println!("load before: {}", load());
    let n = groups.len();
    for p in 0..positions {
        for j in 0..n {
            let (_, kids, rates) = &mut groups[(j + p) % n];
            for (c, k) in kids.iter_mut().enumerate() {
                writeln!(k.i, "{}", (p + c) % positions).unwrap();
            }
            let mut sum = 0.0;
            for k in kids.iter_mut() {
                let r: Vec<f64> = k.o.next().unwrap().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
                k.sums.iter_mut().zip(&r).for_each(|(q, x)| *q += x);
                k.longest = k.longest.max(r[0] * 1e3);
                sum += r[1] / r[0] / 1e3;
            }
            rates.push(sum);
        }
    }
    println!("load after: {}", load());
    for (spec, kids, r) in &groups {
        let m = r.iter().sum::<f64>() / r.len() as f64;
        let sd = (r.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (r.len() as f64 - 1.0).max(1.0) / r.len() as f64).sqrt();
        let each = if kids.len() > 1 { format!(" in all, {:.0}k a search", m / kids.len() as f64) } else { String::new() };
        println!("{spec}: {m:.0}k +- {:.0}k lines/s{each}", 1.96 * sd);
        for k in kids {
            let (q, pc) = (&k.sums, |x: f64| 100.0 * x / k.sums[0]);
            println!(
                "   {:16} {:4.0}k lines/s, {:.2} new positions a line, {:3.0} a batch | core waiting {:2.0}%, cores used {:.2} | GPU working {:2.0}% | batch out: GPU {:3.0}% of the time ({:.0} a move), Neural Engine {:3.0}% ({:.0}) | longest move {:.1} ms",
                k.spec, q[1] / q[0] / 1e3, q[2] / q[1], q[2] / q[3].max(1.0), pc(q[4]), q[10] / q[0], pc(q[5]), pc(q[6]), q[8] / positions as f64, pc(q[7]), q[9] / positions as f64, k.longest
            );
        }
    }
    for (_, kids, _) in groups {
        for mut k in kids {
            drop(k.i);
            let _ = k.p.wait();
        }
    }
}

/// Batches of real inputs back to back, two out at once on each chip.
fn raw(net: &PvNet, e: &Engine, model: &str) {
    let mut xs = Vec::new();
    for s in &starts(e, net, 8) {
        for f in 0..2 {
            let mut x = Inputs::default();
            victris_engine::pvnet::encode(e, s, f, &mut x);
            xs.push(x);
        }
    }
    for half in [64usize, 128, 256] {
        let ane = AneNet::open(net, &format!("{model}.v{}.mlmodelc", 2 * half), 2 * half, 2, std::env::var("ANE_THREADS").map(|n| n.parse().unwrap()).unwrap_or(1)).unwrap();
        let c = Both { gpu: GpuNet::open(net, 2).unwrap(), ane, cost: [1.0, 1.0] };
        for k in 0..4 {
            for v in 0..2 * half {
                c.put(k, v, &xs[v % xs.len()]);
            }
        }
        // one trip at a time: the middle, a tenth of the way in from each end
        let trip = |k: usize| {
            let mut b: Vec<f64> = (0..200)
                .map(|_| {
                    let t = Instant::now();
                    c.go(k, 2 * half);
                    while !c.done(k) {
                        std::hint::spin_loop();
                    }
                    t.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            b.sort_by(|a, b| a.total_cmp(b));
            (b[20], b[100], b[180])
        };
        let (g, a) = (trip(0), trip(2));
        let run = |ks: &[usize]| {
            let (mut n, t) = ([0u64; 4], Instant::now());
            for &k in ks {
                c.go(k, 2 * half);
            }
            while t.elapsed().as_millis() < 700 {
                for &k in ks {
                    if c.done(k) {
                        n[k] += 1;
                        c.go(k, 2 * half);
                    }
                }
            }
            let d = t.elapsed().as_secs_f64();
            while !c.rested() {}
            [(n[0] + n[1]) as f64 * half as f64 / d / 1e3, (n[2] + n[3]) as f64 * half as f64 / d / 1e3]
        };
        let (g1, a1, both) = (run(&[0, 1]), run(&[2, 3]), run(&[0, 1, 2, 3]));
        println!(
            "{half:3} positions a batch: one trip GPU {:.0} us ({:.0} to {:.0}), Neural Engine {:.0} us ({:.0} to {:.0}); thousand positions/s with two out: GPU {:.0}, Neural Engine {:.0}; both at once {:.0} + {:.0} = {:.0}",
            g.1, g.0, g.2, a.1, a.0, a.2, g1[0], a1[1], both[0], both[1], both[0] + both[1]
        );
    }
}

/// A reader that waits for each batch, so that a search goes the same way every time; without
/// one, the processor's own answers.
struct Still<'a> {
    r: Option<&'a dyn Reader>,
    net: &'a PvNet,
    sheet: std::cell::UnsafeCell<Vec<[f32; 1 + CLASSES]>>,
}
unsafe impl Sync for Still<'_> {}
impl<'a> Still<'a> {
    fn new(r: Option<&'a dyn Reader>, net: &'a PvNet) -> Still<'a> {
        Still { r, net, sheet: std::cell::UnsafeCell::new(vec![[0.0; 1 + CLASSES]; 128]) }
    }
}
impl Reader for Still<'_> {
    fn slots(&self) -> usize {
        1
    }
    fn room(&self) -> usize {
        64
    }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        match self.r {
            Some(r) => r.put(k, v, x),
            None => {
                let mut p = Pass::default();
                self.net.forward(x, &mut p);
                let o = unsafe { &mut (&mut *self.sheet.get())[v] };
                o[0] = p.g;
                o[1..].copy_from_slice(&p.logits);
            }
        }
    }
    fn go(&self, k: usize, n: usize) {
        if let Some(r) = self.r {
            r.go(k, n);
            while !r.done(k) && !r.failed() {
                std::thread::yield_now();
            }
        }
    }
    fn done(&self, k: usize) -> bool {
        self.r.is_none_or(|r| r.done(k))
    }
    fn failed(&self) -> bool {
        self.r.is_some_and(|r| r.failed())
    }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) {
        match self.r {
            Some(r) => r.out(k, v, to),
            None => *to = unsafe { (&*self.sheet.get())[v] },
        }
    }
}

const NAMES: [&str; 3] = ["GPU and processor", "Neural Engine and processor", "GPU and Neural Engine"];

fn spread(d: &mut [Vec<f32>; 3]) {
    for (n, v) in NAMES.iter().zip(d) {
        v.sort_by(|a, b| a.total_cmp(b));
        println!("  {n}: half below {:.5}, 99% below {:.5}, worst {:.5}", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]);
    }
}

fn same(e: &Engine, net: &PvNet, model: &str, positions: u64, lines: u32) {
    let g = GpuNet::open(net, 1).unwrap();
    let a = AneNet::open(net, &format!("{model}.v128.mlmodelc"), 128, 1, 1).unwrap();
    // the answers: positions of games and, from each, 16 reached by 1 to 12 turns at random
    let mut rng = Rng::new(3);
    let all = starts(e, net, positions);
    let mut pool: Vec<State> = Vec::new();
    let mut buf = Vec::new();
    for s in &all {
        for _ in 0..16 {
            let mut m = *s;
            for _ in 0..1 + rng.below(12) {
                let pair = [0, 1].map(|f| {
                    victris_engine::pvnet::turns(e, &m, f, &mut buf);
                    buf[rng.below(buf.len())]
                });
                let mut q = m;
                e.step(&mut q, &pair);
                if outcome(&q).is_some() {
                    break;
                }
                m = q;
            }
            pool.push(m);
        }
    }
    let (mut dv, mut dl): ([Vec<f32>; 3], [Vec<f32>; 3]) = Default::default();
    for part in pool.chunks_exact(64) {
        let mut want = Vec::new();
        for (i, s) in part.iter().enumerate() {
            for f in 0..2 {
                let (mut x, mut p) = (Inputs::default(), Pass::default());
                victris_engine::pvnet::encode(e, s, f, &mut x);
                net.forward(&x, &mut p);
                g.put(0, 2 * i + f, &x);
                a.put(0, 2 * i + f, &x);
                want.push((p.g, p.logits));
            }
        }
        g.go(0, 128);
        a.go(0, 128);
        while !g.done(0) || !a.done(0) {
            std::thread::yield_now();
        }
        let read = |r: &dyn Reader| {
            (0..128)
                .map(|v| {
                    let mut o = [0.0f32; 1 + CLASSES];
                    r.out(0, v, &mut o);
                    o
                })
                .collect::<Vec<_>>()
        };
        let (og, oa) = (read(&g), read(&a));
        for i in 0..64 {
            let v = |x: f32, y: f32| ((x - y) * 0.5).tanh();
            let c = v(want[2 * i].0, want[2 * i + 1].0);
            let (vg, va) = (v(og[2 * i][0], og[2 * i + 1][0]), v(oa[2 * i][0], oa[2 * i + 1][0]));
            for (d, x) in dv.iter_mut().zip([vg - c, va - c, vg - va]) {
                d.push(x.abs());
            }
            for w in 2 * i..2 * i + 2 {
                for k in 0..CLASSES {
                    let (c, x, y) = (want[w].1[k], og[w][1 + k], oa[w][1 + k]);
                    for (d, z) in dl.iter_mut().zip([x - c, y - c, x - y]) {
                        d.push(z.abs());
                    }
                }
            }
        }
    }
    println!("{} positions. Value of a position (-1 lost to 1 won), how far apart:", dv[0].len());
    spread(&mut dv);
    println!("Numbers for the kinds of turn, how far apart:");
    spread(&mut dl);
    // the moves: the same search, batch after batch in the same order, on each
    let readers = [Still::new(None, net), Still::new(Some(&g), net), Still::new(Some(&a), net)];
    let (mut agree, mut apart, mut dw, mut n) = ([0u32; 3], [0.0f64; 3], [0.0f64; 3], 0u32);
    type Turns = Vec<(RawTurn, u32, f32)>;
    let top = |v: &Turns| v.iter().max_by_key(|a| a.1).unwrap().0;
    let tot = |v: &Turns| v.iter().map(|a| a.1 as f64).sum::<f64>().max(1.0);
    for s in &all {
        let r: Vec<_> = readers
            .iter()
            .map(|r| {
                let mut se = Search::new(e, net, PvConfig { max_nodes: 300_000, ..Default::default() });
                se.iterate_batched(s, lines, 1, None, r, Batching { flight: 64, least: 64, deep: 1, loss: 0.0, patience: Duration::from_secs(10), ..Default::default() });
                (se.root(), se.value())
            })
            .collect();
        for x in 0..2 {
            n += 1;
            for (k, (i, j)) in [(0, 1), (0, 2), (1, 2)].into_iter().enumerate() {
                let (p, q) = (&r[i].0[x], &r[j].0[x]);
                agree[k] += (top(p) == top(q)) as u32;
                let (tp, tq) = (tot(p), tot(q));
                apart[k] += 0.5 * p.iter().map(|a| (a.1 as f64 / tp - q.iter().find(|b| b.0 == a.0).map(|b| b.1).unwrap_or(0) as f64 / tq).abs()).sum::<f64>();
                dw[k] += (r[i].1 - r[j].1).abs() as f64;
            }
        }
    }
    println!("{n} moves of {lines} lines each: same most-visited move, share of visits that went elsewhere, difference in the root's value");
    for (k, name) in NAMES.iter().enumerate() {
        println!("  {name}: {}/{n}, {:.2}%, {:.4}", agree[k], 100.0 * apart[k] / n as f64, dw[k] / n as f64);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let load = |p: &str| PvNet::load(std::path::Path::new(p)).expect("the network");
    match a[0].as_str() {
        "raw" => {
            let net = load(&a[1]);
            raw(&net, &Engine::shipped(&net.map), &a[2])
        }
        "same" => same(&Engine::shipped(&a[1]), &load(&a[2]), &a[3], a[4].parse().unwrap(), a[5].parse().unwrap()),
        "time" => time(&a),
        "child" => child(&Engine::shipped(&a[1]), &load(&a[2]), &a[3], a[4].parse().unwrap(), a[5].parse().unwrap(), &a[6]),
        _ => eprintln!("raw, same or time"),
    }
}
