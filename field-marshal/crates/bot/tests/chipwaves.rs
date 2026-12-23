//! Searches in waves (`gpusearch::wave`) of several bots on one made-up GPU and by a made-up clock, with the real router: each gets
//! the part of the GPU's time that the router gives it, whatever the others do, and one alone gets all of it.

use fleet::chip::{Need, Router, Rules, Say};
use marshal::chip::as_told;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::Lost;
use victris_gpusearch::share::Share;
use victris_gpusearch::wave::{Clock, Sea, Slow, Store, WAsk, WaveHow, Waves};
use victris_gpusearch::{GAims, Tables};

/// Time that goes on only when every bot waits, and then to where the first of them goes on. Those run one at a time: nothing hangs on how
/// fast this machine is, or on what else it does.
struct Made {
    start: Instant,
    now: Mutex<Now>,
    turn: Condvar,
}
struct Now {
    at: Duration,
    /// until when each bot waits; none for the one that runs, and for those that have not begun
    until: Vec<Option<Duration>>,
    begun: usize,
    runs: usize,
}
thread_local!(static ME: Cell<usize> = const { Cell::new(usize::MAX) });
impl Made {
    fn new(bots: usize) -> Made {
        // (after all that the searches do by the machine's clock before they begin)
        Made { start: Instant::now() + Duration::from_secs(600), now: Mutex::new(Now { at: Duration::ZERO, until: vec![None; bots], begun: 0, runs: usize::MAX }), turn: Condvar::new() }
    }
    fn seconds(&self) -> f64 { self.now.lock().unwrap().at.as_secs_f64() }
    fn next(&self, now: &mut Now) {
        let first = now.until.iter().enumerate().filter_map(|(i, t)| t.map(|t| (t, i))).min();
        let Some((at, i)) = first else { return };
        (now.at, now.runs, now.until[i]) = (now.at.max(at), i, None);
        self.turn.notify_all();
    }
    /// The first word of bot `me`: it goes on once all are there.
    fn begin(&self, me: usize) {
        ME.set(me);
        let mut now = self.now.lock().unwrap();
        now.until[me] = Some(Duration::ZERO);
        now.begun += 1;
        if now.begun == now.until.len() { self.next(&mut now) }
        drop(self.turn.wait_while(now, |n| n.runs != me).unwrap());
    }
    fn end(&self) { self.next(&mut self.now.lock().unwrap()) }
}
impl Clock for Made {
    fn now(&self) -> Instant { self.start + self.now.lock().unwrap().at }
    fn sleep(&self, time: Duration) {
        let me = ME.get();
        let mut now = self.now.lock().unwrap();
        now.until[me] = Some(now.at + time);
        self.next(&mut now);
        drop(self.turn.wait_while(now, |n| n.runs != me).unwrap());
    }
}

/// Takes the waves of all searches one after another, in the order they are handed over.
#[derive(Default)]
struct Gpu {
    /// when it is done with all it has, and how long it stood still
    free: f64,
    idle: f64,
}

/// A search's way to it: a wave takes time and counts its lines at the root, and nothing else.
struct Timed<'a> {
    slow: Slow<'a>,
    time: &'static Made,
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
        if plant {
            self.slow.go(ask, true);
            return self.out.push_back((0.0, 0.0));
        }
        self.slow.store().nodes[ask.root as usize].n += ask.width;
        // (what the live mini's takes: 0.19 ms a wave, and 0.27 microseconds for each of its lines that is new, about one in ten.
        // Each wave a little different, as they are)
        let takes = (190e-6 + 0.27e-6 * 0.1 * ask.width as f64) * (1.0 + 0.2 * (self.used * 7e4).sin());
        let now = self.time.seconds();
        let mut g = self.gpu.lock().unwrap();
        g.idle += (now - g.free).max(0.0);
        g.free = g.free.max(now) + takes;
        self.out.push_back((g.free, takes));
    }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> {
        let (end, takes) = self.out[0];
        let left = end - self.time.seconds();
        if left > 0.0 && wait > 0.0 { self.time.sleep(Duration::from_secs_f64(left.min(wait)) + Duration::from_nanos(1)) }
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
/// the longest move; and the part of the time the GPU stood still. (How the router's word gets to a bot: `chipflow.rs`.)
fn play(needs: &[Need], time: Duration) -> (Vec<(f64, f64, f64)>, f64) {
    let map = "columns-21";
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let engine = Engine::shipped(map);
    let made: &'static Made = Box::leak(Box::new(Made::new(needs.len())));
    let gpu = Arc::new(Mutex::new(Gpu::default()));
    let mut router = Router::new(Rules::default());
    for i in 0..needs.len() { router.hear(i as u64, Say::Hi { bot: format!("b{i}") }, 0); }
    let router = Mutex::new(router);
    let shares: Vec<&'static Share> = needs.iter().map(|_| &*Box::leak(Box::new(Share::whole()))).collect();
    let say = |i: usize, what: Say| for g in router.lock().unwrap().hear(i as u64, what, (made.seconds() * 1e6) as u64) { shares[g.id as usize].set(as_told(g.part)) };
    let bots: Vec<(f64, f64, f64)> = std::thread::scope(|scope| {
        let all: Vec<_> = needs.iter().enumerate().map(|(i, need)| {
            let (gpu, share, say, engine, net) = (gpu.clone(), shares[i], &say, &engine, &net);
            scope.spawn(move || {
                let how = WaveHow { ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(20_000) };
                let slow = Slow::new(vec![(net, Tables::new(engine, false).unwrap())], &how);
                let mut w = Waves::new(Timed { slow, time: made, gpu, out: VecDeque::new(), told: (0, 0.0), used: 0.0 }, &how);
                (w.share, w.time) = (share, made);
                w.plant(0, &engine.new_match(5), &PvConfig::default()).unwrap();
                made.begin(i);
                let (mut n, mut on, mut longest) = (0, 0.0, 0f64);
                made.sleep(Duration::from_millis(83 * i as u64));
                while made.seconds() < time.as_secs_f64() {
                    let (t, from) = (made.seconds(), made.now());
                    n += 1;
                    say(i, Say::Think { n, most: 1, can: None, need: need.clone() });
                    let lines = w.run(u32::MAX / 2, Some(from + MOVE), 2, None).unwrap();
                    say(i, Say::Rest { n, lines: Some(lines as u64) });
                    let took = made.seconds() - t;
                    (on, longest) = (on + took, longest.max(took));
                    // (the others go on alone meanwhile)
                    if needs.len() > 1 { made.sleep(Duration::from_millis(60 + 17 * i as u64)) }
                }
                made.end();
                (w.sea.used / on, on, longest)
            })
        }).collect();
        all.into_iter().map(|b| b.join().unwrap()).collect()
    });
    let idle = { let g = gpu.lock().unwrap(); g.idle / g.free };
    for i in 0..needs.len() { say(i, Say::Over); }
    let moves = std::mem::take(&mut router.lock().unwrap().done);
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
