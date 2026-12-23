//! Searches in waves (`gpusearch::wave`) of several bots on one made-up GPU, each with its own line to a real router: each gets the
//! part of the GPU's time that the router gives it, whatever the others do, and one alone gets all of it.

use fleet::chip::client::Client;
use fleet::chip::serve::{listen, route, World};
use fleet::chip::{Moved, Need};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::Lost;
use victris_gpusearch::share::Share;
use victris_gpusearch::wave::{Sea, Slow, Store, WAsk, WaveHow, Waves};
use victris_gpusearch::{GAims, Tables};

/// Takes the waves of all searches one after another, in the order they are handed over.
struct Gpu {
    from: Instant,
    /// when it is done with all it has, and how long it stood still
    free: f64,
    idle: f64,
}

/// A search's way to it: a wave takes time and counts its lines at the root, and nothing else.
struct Timed<'a> {
    slow: Slow<'a>,
    gpu: Arc<Mutex<Gpu>>,
    out: VecDeque<(f64, f64)>,
    told: (usize, f64),
    used: f64,
}
impl Sea for Timed<'_> {
    fn turn_to(&mut self, map: usize) { self.slow.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.slow.store() }
    fn tables(&mut self) -> &mut Tables { self.slow.tables() }
    fn aims(&mut self) -> &mut GAims { self.slow.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        if plant { self.slow.go(ask, true) } else { self.slow.store().nodes[ask.root as usize].n += ask.width }
        // (each wave a little different, as they are)
        let k = self.out.len() as f64 + self.used * 1e4;
        let takes = (0.0003 + 0.0022 * ask.width as f64 / 4096.0) * (1.0 + 0.2 * (k * 7.0).sin());
        let mut g = self.gpu.lock().unwrap();
        let now = g.from.elapsed().as_secs_f64();
        g.idle += (now - g.free).max(0.0);
        g.free = g.free.max(now) + takes;
        self.out.push_back((g.free, takes));
    }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let (end, takes) = self.out[0];
        let left = end - self.gpu.lock().unwrap().from.elapsed().as_secs_f64();
        if left > 0.0 { std::thread::sleep(Duration::from_secs_f64(left.min(wait.max(0.0)))) }
        if left > wait { return Ok(false) }
        self.out.pop_front();
        self.used += takes;
        self.told = (self.told.0 + 1, self.told.1 + takes);
        Ok(true)
    }
    fn back(&mut self) -> bool { self.out.is_empty() }
    fn spent(&mut self) -> (usize, f64) { std::mem::take(&mut self.told) }
}

const MOVE: Duration = Duration::from_millis(450);

/// Bots that see this play for `time`: of each, the GPU's time it had over the time it was on the clock, what the router gave it, and
/// the longest move; and the part of the time the GPU stood still.
fn play(needs: &[Need], time: Duration) -> (Vec<(f64, f64, f64)>, f64) {
    let map = "columns-21";
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let engine = Engine::shipped(map);
    let sock = std::env::temp_dir().join(format!("chipwaves-{}-{}.sock", std::process::id(), needs.len()));
    let listener = listen(&sock).unwrap();
    let (stop, moves) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::<Moved>::new())));
    let (s, m) = (stop.clone(), moves.clone());
    let router = std::thread::spawn(move || route(listener, Arc::new(Mutex::new(World::default())), |x, _| m.lock().unwrap().push(x), &|| s.load(Relaxed)));
    let gpu = Arc::new(Mutex::new(Gpu { from: Instant::now(), free: 0.0, idle: 0.0 }));
    let ready = std::sync::Barrier::new(needs.len());
    let bots: Vec<(f64, f64, f64)> = std::thread::scope(|scope| {
        let all: Vec<_> = needs.iter().enumerate().map(|(i, need)| {
            let (gpu, sock, engine, net, ready) = (gpu.clone(), sock.clone(), &engine, &net, &ready);
            scope.spawn(move || {
                let how = WaveHow { ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(20_000) };
                let slow = Slow::new(vec![(net, Tables::new(engine, false).unwrap())], &how);
                let mut w = Waves::new(Timed { slow, gpu: gpu.clone(), out: VecDeque::new(), told: (0, 0.0), used: 0.0 }, &how);
                let share: &'static Share = Box::leak(Box::new(Share::whole()));
                w.share = share;
                w.plant(0, &engine.new_match(5), &PvConfig::default()).unwrap();
                let line = Client::start(sock, &format!("b{i}"), Box::new(|p| share.set(marshal::chip::as_told(p))));
                line.game("g", map, "o");
                while !line.linked() { std::thread::sleep(Duration::from_millis(1)) }
                ready.wait();
                if i == 0 {
                    let mut g = gpu.lock().unwrap();
                    (g.idle, g.free) = (0.0, g.from.elapsed().as_secs_f64());
                }
                let (from, mut on, mut longest) = (Instant::now(), 0.0, 0f64);
                std::thread::sleep(Duration::from_millis(83 * i as u64));
                w.sea.used = 0.0;
                while from.elapsed() < time {
                    let t = Instant::now();
                    line.think(1, None, need);
                    let lines = w.run(u32::MAX / 2, Some(t + MOVE), 2, None).unwrap();
                    line.rest(Some(lines as u64));
                    on += t.elapsed().as_secs_f64();
                    longest = longest.max(t.elapsed().as_secs_f64());
                    // (the others go on alone meanwhile)
                    if needs.len() > 1 { std::thread::sleep(Duration::from_millis(60 + 17 * i as u64)) }
                }
                (w.sea.used / on, on, longest)
            })
        }).collect();
        all.into_iter().map(|b| b.join().unwrap()).collect()
    });
    let idle = { let g = gpu.lock().unwrap(); g.idle / g.free };
    stop.store(true, Relaxed);
    router.join().unwrap();
    let _ = std::fs::remove_file(&sock);
    let moves = moves.lock().unwrap();
    let given = |i: usize| moves.iter().filter(|m| m.bot == format!("b{i}")).map(|m| m.part_us).sum::<f64>() / 1e6;
    (bots.iter().enumerate().map(|(i, b)| (b.0, given(i) / b.1, b.2)).collect(), idle)
}

fn sees(away: Option<i64>, hp: [i64; 2]) -> Need {
    Need { seen: away.is_some(), away, lost: Some(if away.is_some() { 0 } else { 40 }), hp: Some(hp), gap: Some(1.0), asked_ms: 450.0, cap_ms: 450.0, ..Need::default() }
}

#[test]
fn one_alone_has_the_whole_gpu() {
    let (b, idle) = play(&[sees(None, [100, 60])], Duration::from_secs(3));
    println!("alone: had {:.3}, given {:.3}, longest move {:.1} ms, idle {idle:.3}", b[0].0, b[0].1, b[0].2 * 1e3);
    assert!(b[0].0 > 0.96 && b[0].1 > 0.99, "{b:?}");
}

#[test]
fn each_has_the_part_that_the_router_gives_it() {
    // close fight and behind; close and far ahead; out of sight and even; out of sight and far ahead
    let needs = [sees(Some(2), [40, 60]), sees(Some(2), [90, 50]), sees(None, [70, 70]), sees(None, [100, 60])];
    let (b, idle) = play(&needs, Duration::from_secs(12));
    for (i, b) in b.iter().enumerate() {
        println!("bot {i}: had {:.3}, given {:.3}, longest move {:.1} ms", b.0, b.1, b.2 * 1e3);
    }
    println!("idle {idle:.3}");
    assert!(b[0].0 > b[1].0 && b[1].0 > b[2].0 && b[2].0 > b[3].0, "Mike's order: {b:?}");
    assert!(idle < 0.05, "the GPU stood still for {idle}");
    for (had, given, longest) in b {
        assert!((had - given).abs() < 0.03, "had {had}, given {given}");
        assert!(longest < 0.480, "a move of {longest} s");
    }
}
