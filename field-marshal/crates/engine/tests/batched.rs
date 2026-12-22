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
}

#[test]
fn batches_count_what_they_search() {
    for map in victris_engine::shipped::MAP_NAMES {
        let e = Engine::shipped(map);
        let net = PvNet::blank(map, 32, 64, 5);
        let s = middle(&e);
        for (threads, loss) in [(1, 1.0), (3, 1.0), (1, 0.0), (3, 0.4)] {
            let r = Fake::new(&net, u32::MAX, false);
            let mut se = Search::new(&e, &net, PvConfig { lead_at: 256, max_nodes: 3000, ..Default::default() });
            let got = se.iterate_batched(&s, 9000, threads, None, &r, Batching { flight: 96, least: 24, loss, patience: Duration::from_secs(60), ..Default::default() });
            assert_eq!((got.lines, got.gave_up, got.cut), (9000, false, false));
            whole(&se, 9000);
            assert!(se.nodes() <= 3000);
            // more lines under our turn, as the bot does between ticks
            let ours: RawTurn = se.best(0);
            let more = se.ponder_batched(&s, 0, &ours, 500, threads, None, &r, Batching { flight: 96, least: 24, loss, patience: Duration::from_secs(60), ..Default::default() }).unwrap();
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
    for (good, breaks, loss) in [(0, false, 1.0), (12, false, 1.0), (12, true, 1.0), (12, false, 0.0)] {
        let r = Fake::new(&net, good, breaks);
        let mut se = Search::new(&e, &net, PvConfig::default());
        let t = Instant::now();
        let got = se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_secs(20)), &r, Batching { flight: 96, least: 24, patience: Duration::from_millis(30), loss, ..Default::default() });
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
    let r = Fake::new(&net, 12, false);
    let mut se = Search::new(&e, &net, PvConfig::default());
    let t = Instant::now();
    let got = se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(300)), &r, Batching { flight: 96, least: 24, patience: Duration::from_secs(60), grace: Duration::from_millis(10), ..Default::default() });
    assert!(got.cut && !got.gave_up);
    assert!(t.elapsed() < Duration::from_secs(3));
    whole(&se, got.lines);
}

#[test]
fn the_time_is_kept_when_nothing_is_waited_for() {
    let e = Engine::shipped("arena-21");
    let net = PvNet::blank("arena-21", 32, 64, 5);
    let s = middle(&e);
    let r = Fake::new(&net, u32::MAX, false);
    let mut se = Search::new(&e, &net, PvConfig::default());
    let how = Batching { flight: 96, least: 24, grace: Duration::ZERO, ..Default::default() };
    let t = Instant::now();
    let got = se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(200)), &r, how);
    assert!(got.lines > 0 && !got.gave_up);
    assert!(t.elapsed() >= Duration::from_millis(200));
    whole(&se, got.lines);
    // a count is always run to its end
    let got = se.iterate_batched(&s, 500, 1, Some(Instant::now() + Duration::from_secs(60)), &r, how);
    assert_eq!((got.lines, got.cut), (500, false));
}
