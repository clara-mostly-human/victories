//! The learned search in batches (`Search::iterate_batched`): the network read by a stand-in for
//! the GPU, one that answers, one that never does and one that breaks.
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{Batching, PvConfig, Reader, Search};
use victris_engine::{Engine, RawTurn, State};

const ROOM: usize = 64;
struct Fake<'a> {
    net: &'a PvNet,
    x: Vec<UnsafeCell<Vec<Inputs>>>,
    o: Vec<UnsafeCell<Vec<[f32; 1 + CLASSES]>>>,
    back: Vec<AtomicBool>,
    /// batches answered before it goes quiet
    good: u32,
    sent: AtomicU32,
    breaks: bool,
}
unsafe impl Sync for Fake<'_> {}
impl<'a> Fake<'a> {
    fn new(net: &'a PvNet, good: u32, breaks: bool) -> Fake<'a> {
        let k = 8;
        Fake { net, x: (0..k).map(|_| UnsafeCell::new((0..2 * ROOM).map(|_| Inputs::default()).collect())).collect(), o: (0..k).map(|_| UnsafeCell::new(vec![[0.0; 1 + CLASSES]; 2 * ROOM])).collect(), back: (0..k).map(|_| AtomicBool::new(false)).collect(), good, sent: AtomicU32::new(0), breaks }
    }
}
impl Reader for Fake<'_> {
    fn slots(&self) -> usize { self.x.len() }
    fn room(&self) -> usize { ROOM }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        let to = unsafe { &mut (&mut *self.x[k].get())[v] };
        (to.n, to.n0, to.n1, to.idx, to.val) = (x.n, x.n0, x.n1, x.idx, x.val);
    }
    fn go(&self, k: usize, views: usize) {
        self.back[k].store(false, SeqCst);
        if self.sent.fetch_add(1, SeqCst) >= self.good { return; }
        let mut p = Pass::default();
        for v in 0..views {
            unsafe {
                self.net.forward(&(&*self.x[k].get())[v], &mut p);
                let o = &mut (&mut *self.o[k].get())[v];
                o[0] = p.g;
                o[1..].copy_from_slice(&p.logits);
            }
        }
        self.back[k].store(true, SeqCst);
    }
    fn done(&self, k: usize) -> bool { self.back[k].load(SeqCst) }
    fn failed(&self) -> bool { self.breaks && self.sent.load(SeqCst) > self.good }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { *to = unsafe { (&*self.o[k].get())[v] } }
}

/// Answers 3 ms after a batch went, and the search takes `pause` over the first position of every batch.
struct Slow<'a> { r: Fake<'a>, went: UnsafeCell<Vec<Instant>>, pause: Duration }
unsafe impl Sync for Slow<'_> {}
impl<'a> Slow<'a> {
    fn new(net: &'a PvNet, pause: Duration) -> Slow<'a> {
        let r = Fake::new(net, u32::MAX, false);
        Slow { went: UnsafeCell::new(vec![Instant::now(); r.slots()]), r, pause }
    }
}
impl Reader for Slow<'_> {
    fn slots(&self) -> usize { self.r.slots() }
    fn room(&self) -> usize { self.r.room() }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        if v == 0 { std::thread::sleep(self.pause); }
        self.r.put(k, v, x)
    }
    fn go(&self, k: usize, views: usize) {
        unsafe { (&mut *self.went.get())[k] = Instant::now() };
        self.r.go(k, views);
    }
    fn done(&self, k: usize) -> bool { self.r.done(k) && unsafe { (&*self.went.get())[k] }.elapsed() > Duration::from_millis(3) }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { self.r.out(k, v, to) }
}

/// A position some way into a game with the fighters in sight of each other.
fn middle(e: &Engine) -> State {
    let mut s = e.new_match(3);
    let mut rng = victris_engine::pvsearch::Rng::new(9);
    let mut t = Vec::new();
    for _ in 0..400 {
        let pair = [0, 1].map(|f| { victris_engine::pvnet::turns(e, &s, f, &mut t); t[rng.below(t.len())] });
        let mut n = s;
        e.step(&mut n, &pair);
        if n.result.is_some() { break; }
        s = n;
        if s.tick > 30 && victris_engine::geom::chebyshev(s.fighters[0].pos, s.fighters[1].pos) <= 5 { break; }
    }
    s
}

/// Every line counted at the root is one that ended: nothing is left on its way.
fn whole(se: &Search<'_>, lines: u32) {
    let r = se.root();
    for x in 0..2 {
        assert_eq!(r[x].iter().map(|a| a.1).sum::<u32>(), lines, "seat {x}");
        for a in &r[x] {
            assert!(a.2.abs() <= 1.0 + 1e-3, "a turn worth {}", a.2);
        }
    }
    assert_eq!(se.visits(), lines);
    se.adds_up().unwrap();
}

#[test]
fn batches_count_what_they_search() {
    for map in victris_engine::shipped::MAP_NAMES {
        let e = Engine::shipped(map);
        let net = PvNet::blank(map, 32, 64, 5);
        let s = middle(&e);
        for (threads, loss, by_pair, again) in [(1, 1.0, false, false), (3, 1.0, false, true), (1, 0.0, true, true), (2, 0.0, true, false), (3, 0.4, false, false), (4, 0.0, true, true)] {
            let r = Fake::new(&net, u32::MAX, false);
            let mut se = Search::new(&e, &net, PvConfig { lead_at: 256, max_nodes: 3000, ..Default::default() });
            let got = se.iterate_batched(&s, 9000, threads, None, &r, Batching { flight: 96, least: 24 / threads, deep: threads + 1, loss, by_pair, again, cap: if again { 1.0 } else { 0.0 }, patience: Duration::from_secs(60), ..Default::default() });
            assert_eq!((got.lines, got.gave_up, got.cut), (9000, false, false));
            whole(&se, 9000);
            assert!(se.nodes() <= 3000);
            // more lines under our turn, as the bot does between ticks
            let ours: RawTurn = se.best(0);
            let more = se.ponder_batched(&s, 0, &ours, 500, threads, None, &r, Batching { flight: 96, least: 24 / threads, deep: threads + 1, loss, by_pair, again, cap: if again { 1.0 } else { 0.0 }, patience: Duration::from_secs(60), ..Default::default() }).unwrap();
            assert_eq!(more.lines, 500);
            whole(&se, 9500);
        }
    }
}

#[test]
fn a_dead_reader_is_given_up_on() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    for (good, breaks, loss, threads) in [(0, false, 1.0, 1), (12, false, 1.0, 1), (12, true, 1.0, 1), (12, false, 0.0, 1), (0, false, 0.0, 2), (12, false, 0.0, 3), (12, true, 0.0, 2)] {
        let r = Fake::new(&net, good, breaks);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        let got = se.iterate_batched(&s, u32::MAX, threads, Some(t + Duration::from_secs(20)), &r, Batching { flight: 96, least: 24, patience: Duration::from_millis(30), loss, by_pair: loss == 0.0, again: good == 12, cap: 0.5 * (threads - 1) as f32, ..Default::default() });
        assert!(got.gave_up && !got.cut);
        assert!(t.elapsed() < Duration::from_secs(5));
        whole(&se, got.lines);
        // the tree goes on one line at a time
        se.iterate(&s, 300);
        whole(&se, got.lines + 300);
    }
}

#[test]
fn late_answers_are_not_waited_for() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    for threads in [1, 2, 3] {
        let r = Fake::new(&net, 12, false);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        let got = se.iterate_batched(&s, u32::MAX, threads, Some(t + Duration::from_millis(300)), &r, Batching { flight: 96, least: 24, patience: Duration::from_secs(60), grace: Duration::from_millis(10), ..Default::default() });
        assert!(got.cut && !got.gave_up);
        assert!(t.elapsed() < Duration::from_secs(3));
        whole(&se, got.lines);
    }
}

#[test]
fn the_time_is_kept_when_nothing_is_waited_for() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    for threads in [1, 2, 4] {
        let r = Fake::new(&net, u32::MAX, false);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let how = Batching { flight: 96, least: 24, grace: Duration::ZERO, ..Default::default() };
        let t = Instant::now();
        let got = se.iterate_batched(&s, u32::MAX, threads, Some(t + Duration::from_millis(200)), &r, how);
        assert!(got.lines > 0 && !got.gave_up);
        assert!(t.elapsed() >= Duration::from_millis(200));
        whole(&se, got.lines);
        // a count is always run to its end
        let got = se.iterate_batched(&s, 500, threads, Some(Instant::now() + Duration::from_secs(60)), &r, how);
        assert_eq!((got.lines, got.cut), (500, false));
    }
}

/// Answers taken up by the other threads count as a sign of life: a search far longer than its
/// patience is not given up on while they keep coming.
#[test]
fn answers_the_others_take_are_heard() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    for threads in [2, 3] {
        let r = Slow::new(&net, Duration::ZERO);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        // few lines under way, so that the owner often has nothing to do
        let got = se.iterate_batched(&s, u32::MAX, threads, Some(t + Duration::from_millis(600)), &r, Batching { flight: 16, least: 8, patience: Duration::from_millis(60), grace: Duration::ZERO, ..Default::default() });
        assert!(!got.gave_up, "given up after {:?}", t.elapsed());
        whole(&se, got.lines);
    }
}

/// Cores taken away and given back while the search runs: every line is still counted once, the
/// time is kept, and with one core only the owner's thread is left.
#[test]
fn cores_may_change_under_way() {
    use std::sync::atomic::AtomicUsize;
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    let cores = AtomicUsize::new(3);
    let how = Batching { flight: 96, least: 24, loss: 0.0, grace: Duration::ZERO, patience: Duration::from_secs(60), cores: Some(&cores), ..Default::default() };
    let r = Fake::new(&net, u32::MAX, false);
    let over = AtomicBool::new(false);
    std::thread::scope(|sc| {
        sc.spawn(|| {
            let mut k = 0;
            while !over.load(SeqCst) {
                k += 1;
                cores.store([1, 3, 0, 2, usize::MAX][k % 5], SeqCst);
                std::thread::sleep(Duration::from_micros(700));
            }
        });
        let mut se = Search::new(&e, &net, PvConfig { max_nodes: 3000, ..Default::default() });
        let got = se.iterate_batched(&s, 20_000, 3, None, &r, how);
        let mut timed = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        let cut = timed.iterate_batched(&s, u32::MAX, 3, Some(t + Duration::from_millis(300)), &r, how);
        let took = t.elapsed();
        over.store(true, SeqCst);
        assert_eq!((got.lines, got.gave_up, got.cut), (20_000, false, false));
        whole(&se, 20_000);
        assert!(!cut.gave_up && took >= Duration::from_millis(300) && took < Duration::from_secs(3));
        whole(&timed, cut.lines);
    });
}

/// A pause of the search's own with nothing out, longer than the patience (a full tree being cut
/// down), is not the reader's silence: here every batch after the first starts such a pause.
#[test]
fn its_own_pauses_are_not_held_against_the_reader() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    let r = Slow::new(&net, Duration::from_millis(40));
    let mut se = Search::new(&e, &net, PvConfig::default());
    let got = se.iterate_batched(&s, 200, 1, None, &r, Batching { flight: 8, least: 8, loss: 0.0, patience: Duration::from_millis(30), ..Default::default() });
    assert_eq!((got.lines, got.gave_up), (200, false));
    whole(&se, 200);
}

/// Quick answers, but once the thread that helps is held up for `pause` over a position it is writing.
struct Held<'a> { r: Fake<'a>, owner: std::thread::ThreadId, puts: AtomicU32, pause: Duration }
impl Reader for Held<'_> {
    fn slots(&self) -> usize { self.r.slots() }
    fn room(&self) -> usize { self.r.room() }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        if std::thread::current().id() != self.owner && self.puts.fetch_add(1, SeqCst) == 40 { std::thread::sleep(self.pause); }
        self.r.put(k, v, x)
    }
    fn go(&self, k: usize, views: usize) { self.r.go(k, views) }
    fn done(&self, k: usize) -> bool { self.r.done(k) }
    fn failed(&self) -> bool { false }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) { self.r.out(k, v, to) }
}

/// On a busy machine a helping thread can lose its core for longer than the patience, with a batch
/// closed that waits for its position. That batch has not gone out: the reader is not silent.
#[test]
fn a_helper_held_up_is_not_taken_for_a_silent_reader() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    let r = Held { r: Fake::new(&net, u32::MAX, false), owner: std::thread::current().id(), puts: AtomicU32::new(0), pause: Duration::from_millis(150) };
    let mut se = Search::new(&e, &net, PvConfig::default());
    let got = se.iterate_batched(&s, 4000, 2, None, &r, Batching { flight: 64, least: 16, loss: 0.0, patience: Duration::from_millis(30), ..Default::default() });
    assert!(r.puts.load(SeqCst) > 40, "the helper was never held up");
    assert_eq!((got.lines, got.gave_up), (4000, false));
    whole(&se, 4000);
}

/// Counted by pair, and with lines that waited sent back to the root, the two fighters' choices
/// go less in step than when each turn's own result stands for a line under way.
#[test]
fn counted_by_pair_the_choices_go_less_in_step() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    let step = |flight: usize, new: bool| {
        let r = Fake::new(&net, u32::MAX, false);
        let mut se = Search::new(&e, &net, PvConfig::default());
        se.iterate_batched(&s, 6000, 1, None, &r, Batching { flight, least: (flight / 4).max(1), loss: 0.0, by_pair: new, again: new, cap: new as u32 as f32, patience: Duration::from_secs(60), ..Default::default() });
        whole(&se, 6000);
        se.in_step(100)
    };
    let (one, old, new) = (step(1, false), step(128, false), step(128, true));
    println!("in step: one at a time {one:.4} nats, 128 under way {old:.4}, by pair {new:.4}");
    assert_eq!(step(1, true), one);
    assert!(new < old);
}
