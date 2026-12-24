//! The search in two halves (`joint`) by a clock of its own: this processor works the positions out, a made-up GPU says when it would have been done with
//! them, and the time goes by what is done, not by how busy this machine is (`clock::by_count`). Beside others, what the waves and the core's batches take of the GPU's time together is the part that the router gave
//! the search (`share`). Waves that bring little leave the GPU to the core's batches. And where the core's answers come late its counts stay right.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{PvNet, IN, IN_SOON};
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::Since;
use victris_engine::Engine;
use victris_gpusearch::clock;
use victris_gpusearch::cores::{Cores, Nets};
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, SLOTS};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::share::{Part, Share};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::wave::{self, Sea, Store, WAsk, WaveHow, Waves};
use victris_gpusearch::{GAims, GPos, Tables};

/// What the core does between two looks at the time.
const LOOK: Duration = Duration::from_micros(5);

/// Takes what both halves hand over one after another.
struct Gpu {
    from: Instant,
    free: f64,
}
/// One half's way to it: when each of its hand-overs is done, and how long the GPU works on it; what came back since it was last asked; all.
struct Way {
    gpu: Arc<Mutex<Gpu>>,
    out: VecDeque<(f64, f64)>,
    told: (usize, f64),
    used: f64,
}
impl Way {
    fn new(gpu: &Arc<Mutex<Gpu>>) -> Way { Way { gpu: gpu.clone(), out: VecDeque::new(), told: (0, 0.0), used: 0.0 } }
    fn go(&mut self, takes: f64) {
        let mut g = self.gpu.lock().unwrap();
        g.free = g.free.max(clock::since(g.from)) + takes;
        self.out.push_back((g.free, takes));
    }
    /// Beside all that is out, done `takes` seconds from now.
    fn beside(&mut self, takes: f64) {
        let now = clock::since(self.gpu.lock().unwrap().from);
        self.out.push_back((now + takes, takes));
    }
    fn done(&mut self, wait: f64) -> bool {
        let left = self.out[0].0 - clock::since(self.gpu.lock().unwrap().from);
        if left > 0.0 { clock::pass(left.min(wait.max(0.0))) }
        if left > wait { return false }
        let takes = self.out.pop_front().unwrap().1;
        self.used += takes;
        self.told = (self.told.0 + 1, self.told.1 + takes);
        true
    }
}

/// (the seconds a wave takes, by its lines)
struct Timed<'a>(wave::Slow<'a>, Way, fn(f64) -> f64);
impl Sea for Timed<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn store(&mut self) -> Store<'_> { self.0.store() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        self.0.go(ask, plant);
        self.1.go(self.2(ask.width as f64));
    }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> { if self.1.done(wait) { self.0.done(1.0) } else { Ok(false) } }
    fn back(&mut self) -> bool { self.0.back() }
    fn spent(&mut self) -> (usize, f64) { std::mem::take(&mut self.1.told) }
}
/// (the seconds that each batch takes by itself, however many are out; None: they go one after another. Where the values come first
/// (`flow::Slow::early`): the way of the lists, a millisecond each, and how many batches wait for the next hand-over with theirs)
struct Batches<'a>(flow::Slow<'a>, Way, Option<f64>, Way, usize);
impl Batches<'_> {
    fn lists(&mut self) { for _ in 0..std::mem::take(&mut self.4) { self.3.beside(0.001); } }
}
impl Chip for Batches<'_> {
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.0.tree() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn early(&self) -> bool { self.0.early() }
    fn flush(&mut self) { self.0.flush(); self.lists(); }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        if !self.1.done(wait) { return Ok(false); }
        self.4 += 1;
        self.0.valued(slot, 1.0)
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.0.start(slot, n);
        self.lists();
        match self.2 {
            Some(takes) => self.1.beside(takes),
            None => self.1.go(0.0005 + 0.00005 * n as f64),
        }
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let way = if self.0.early { &mut self.3 } else { &mut self.1 };
        if !way.out.is_empty() && way.done(wait) { self.0.done(slot, 1.0) } else { Ok(false) }
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
    fn spent(&mut self) -> f64 { std::mem::take(&mut self.1.told).1 }
}

// (Where the core's lines begin at its own pieces it has next to nothing to do in trees as small as these: none is large enough to be given. The waves have it all then.)
#[test]
fn both_halves_together_have_the_part_they_are_given() { parts_of_the_gpu(false) }
#[test]
fn they_have_it_too_where_the_core_begins_at_its_own_pieces() { parts_of_the_gpu(true) }
fn parts_of_the_gpu(direct: bool) {
    clock::by_count(LOOK);
    let (map, think) = ("columns-21", Duration::from_millis(400));
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let e = Engine::shipped(map);
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let (cfg, s) = (PvConfig::default(), e.new_match(5));
    let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
    let wide = WaveHow { width: 64, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(60_000) };
    let how = FlowHow { most: 64, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(60_000) };
    let share: &'static Share = Box::leak(Box::new(Share::whole()));
    let mut waves = Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |lines| 0.001 + 0.004 * lines / 64.0), &wide);
    waves.share = share;
    let mut q = Joint::new(Flow::new(Batches(flow::Slow::new(tables(), &how, 32, 0), Way::new(&gpu), None, Way::new(&gpu), 0), &how), waves, JointHow { direct, ..JointHow::default() });
    let mut had = Vec::new();
    for (gpu, pays, out) in [(1.0, 0.0, 2), (0.5, 0.0, 1), (0.2, 0.0, 1), (1.0, 1e12, 2)] {
        q.how.pays = pays;
        // (the largest part has full waves and never waits)
        share.set(Part { gpu, wave: if gpu == 1.0 { 1.0 } else { 0.6 }, out, ..Part::WHOLE });
        let (mut on, mut used) = (0.0, [0.0; 2]);
        for _ in 0..4 {
            q.plant_by(0, &s, &cfg, None).unwrap();
            let (t, was) = (clock::now(), [q.waves.sea.1.used, q.flow.chip.1.used]);
            let lead = flow::Lead { e: &e, cfg: &cfg, root: &s, net: None };
            q.run(u32::MAX / 2, Some(t + think), 2, &lead).unwrap();
            on += clock::since(t);
            used = [used[0] + q.waves.sea.1.used - was[0], used[1] + q.flow.chip.1.used - was[1]];
            assert!(q.did.whole, "what the waves had out at the end of a move did not come in");
            q.waves.adds_up().unwrap();
        }
        println!("given {gpu}, {out} out, waves pay from {pays} times the core's lines on: the waves had {:.3} of the GPU's time, the core's batches {:.3}", used[0] / on, used[1] / on);
        had.push([used[0] / on, used[1] / on]);
    }
    assert!(had[0][0] + had[0][1] > 0.8, "alone it leaves the GPU waiting: {had:?}");
    assert!((had[3][0] < 0.55 || direct) && had[3][1] > 1.2 * had[0][1], "waves that don't pay don't make room for the core: {had:?}");
    for (had, given) in had[1..].iter().zip([0.5, 0.2]) {
        assert!(had[0] > 0.02 && (had[1] > 0.02 || direct) && (had[0] + had[1] - given).abs() < 0.05, "given {given}: {had:?}");
    }
}

// (With the Neural Engine of an M1 Max a batch is out for some 5 ms. The core has little of its own to do then, and finds one line after
// another for the waves. It counts those before they are done, which once grew to 40 million between two times that the halves told each other.)
#[test]
fn late_answers_leave_the_counts_right() { late_answers(false) }
#[test]
fn values_that_come_before_the_lists_do_too() { late_answers(true) }
fn late_answers(early: bool) {
    clock::by_count(LOOK);
    let map = "columns-21";
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let e = Engine::shipped(map);
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let (cfg, mut s) = (PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() }, e.new_match(5));
    let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
    let wide = WaveHow { width: 512, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(200_000) };
    let how = FlowHow { most: 2048, together: 8, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(200_000) };
    let waves = Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |_| 0.001), &wide);
    let mut chip = flow::Slow::new(tables(), &how, 1024, 0);
    chip.early = early;
    let mut q = Joint::new(Flow::new(Batches(chip, Way::new(&gpu), Some(0.005), Way::new(&gpu), 0), &how), waves, JointHow { out: if early { 3 } else { 4 }, ..JointHow::default() });
    q.plant_by(0, &s, &cfg, None).unwrap();
    for t in 0..12 {
        let lead = flow::Lead { e: &e, cfg: &cfg, root: &s, net: None };
        q.run(u32::MAX / 2, Some(clock::now() + Duration::from_millis(150)), 2, &lead).unwrap();
        println!("move {t}: {} lines, the core's half {}, and {} picks for the waves; whole: {}", q.visits(), q.did.core, q.did.abroad, q.did.whole);
        assert!(q.did.whole, "what the waves had out at the end of move {t} did not come in");
        q.waves.adds_up().unwrap();
        let r = q.root();
        let best = [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0);
        let old = s.clone();
        e.step(&mut s, &best);
        if !q.advance_to(&e, &old, &s, &cfg) { q.plant_by(0, &s, &cfg, None).unwrap(); }
    }
}

// The next position is most often the one after the pair of turns that most lines went to, and that pair is the core's or shared. What the core had there
// used to be forgotten at every move: a third of the lines of a move, and in some positions next to all of them.
#[test]
fn the_core_goes_on_with_its_tree() { goes_on(0) }
// The same where the core's batches come from threads on other cores, their network from somewhere else, and the GPU does the waves alone (`cores`).
#[test]
fn it_does_with_threads_that_make_its_batches() { goes_on(3) }
fn goes_on(threads: usize) {
    clock::by_count(LOOK);
    let (mut kept, mut most) = (0, 0.0f64);
    for (map, seed) in [("columns-21", 5), ("pillars-21", 6)] {
        let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let e = Engine::shipped(map);
        let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
        let (cfg, mut s) = (PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() }, e.new_match(seed));
        let wide = WaveHow { width: 256, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(120_000) };
        let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
        // (little room: the core's store is moved together on the way)
        let how = FlowHow { most: 256, together: 8, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(40_000) };
        let chip: Box<dyn Chip + Send> = if threads > 0 { Box::new(Cores::new(tables(), &how, 128, Box::new(Nets::new([&net], 128)), threads, 0).unwrap()) } else { Box::new(flow::Slow::new(tables(), &how, 128, 1)) };
        let mut q = Joint::new(Flow::new(chip, &how), Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |_| 0.008), &wide), JointHow { think: 0.1, ..JointHow::default() });
        q.plant_by(0, &s, &cfg, None).unwrap();
        for t in 0..14 {
            let lead = flow::Lead { e: &e, cfg: &cfg, root: &s, net: None };
            let had = q.visits();
            q.run(5000, None, 2, &lead).unwrap();
            q.agree().unwrap();
            let r = q.root();
            // (now and then a turn that few lines went to)
            let best = [0, 1].map(|x| { let mut l = r[x].clone(); l.sort_by_key(|a| std::cmp::Reverse(a.1)); l[if t % 5 == 4 { 1.min(l.len() - 1) } else { 0 }].0 });
            let old = s;
            e.step(&mut s, &best);
            // (nobody can do anything for a tick now and then: the trees go along)
            let on = q.advance_to(&e, &old, &s, &cfg);
            let core = q.agree().unwrap();
            if !on { q.plant_by(0, &s, &cfg, None).unwrap(); }
            let (now, whole) = (q.visits(), q.agree().unwrap());
            println!("{map} tick {}: {} lines, {had} of them from before, the core's {}; {now} stay, {whole} of them the core's own; the waves had it: {on}, {core}; moved {:?}", old.tick, r[0].iter().map(|t| t.1).sum::<u32>(), q.did.core, q.flow.moved);
            assert!(now >= whole, "the core has {whole} of {now} lines");
            kept += (whole > 100) as u32;
            most = most.max(whole as f64 / now.max(1) as f64);
        }
    }
    assert!(kept >= 10 && most > 0.3, "the core went on with its tree {kept} times, with {most:.2} of the lines at most");
}

// What the core finds after a pair of turns goes along when the pair goes back to the waves. (It was lost once: an eighth to a third of all lines.) And the
// waves can go on from a pair that takes nearly all the lines: it stayed the core's for good as long as they had no lists there, and up to 97% of
// their lines ended there for nothing.
#[test]
fn nothing_is_found_twice() { found_twice(false) }
#[test]
fn nor_where_the_core_begins_at_its_own_pieces() { found_twice(true) }
fn found_twice(direct: bool) {
    clock::by_count(LOOK);
    let map = "columns-21";
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let e = Engine::shipped(map);
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let (mut back, mut all) = (0, [0; 2]);
    for game in [11, 12, 13] {
        let (mut s, mut rng, mut q) = (e.new_match(9000 + game), Rng::new(177 + game as u64), Search::new(&e, &net, cfg));
        while s.tick < 10 {
            q.clear();
            q.iterate(&s, 300);
            let pair = q.root().map(|l| pick(&l.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 1.0, &mut rng));
            e.step(&mut s, &pair);
        }
        let (wide, how) = (WaveHow::with_room(400_000), FlowHow { most: 2048, kids: 0, together: 8, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(200_000) });
        let mut waves = Waves::new(wave::Slow::new(tables(), &wide), &wide);
        // (an M1 Max's waves for 60 ms beside 1,100 picks of the core a millisecond)
        waves.toll = Some([0.446, 0.000115, 60.0, 0.0]);
        let mut q = Joint::new(Flow::new(flow::Slow::new(tables(), &how, 1024, 2), &how), waves, JointHow { direct, ..JointHow::default() });
        q.plant_by(0, &s, &cfg, None).unwrap();
        q.join(0, &s, &cfg, None).unwrap();
        q.as_if(12, [1100.0, 2000.0], 2, Some(&flow::Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
        q.agree().unwrap();
        let (n, twice, told) = (q.visits(), q.twice(), q.waves.told());
        let sent = told.waves * wide.width;
        println!("game {game}: {n} lines, {twice} of them where the other half has more; {:?}; {} of the waves' lines, at most {sent}, ended at the core's pairs", q.did, told.lent + told.unpaid);
        assert!(twice as f64 <= 0.11 * n as f64, "{twice} of {n} lines were found by one half and are not known to the other");
        assert!(q.did.core > 40_000, "the core did {} lines", q.did.core);
        all = [all[0] + n, all[1] + q.did.core];
        back += q.did.back;
    }
    assert!(back > 0);
    assert!(all[0] as f64 > 1.4 * all[1] as f64, "{} lines, the core's {}", all[0], all[1]);
}

// What the waves know of a pair that the core is given stays with them until a line of the core's comes there. So the core keeps their numbers for it, and these
// change when their store is moved together; and what the waves do alone between two moves must not be lost when the pair goes back.
#[test]
fn what_stays_with_the_waves_is_found_again() {
    clock::by_count(LOOK);
    // (the waves' store in a move and in the wait after it, the core's)
    let (mut moved, mut pondered, mut own) = ([0; 3], 0, 0);
    for (map, seed) in [("columns-21", 25), ("pillars-21", 26)] {
        let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let e = Engine::shipped(map);
        let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
        let (cfg, mut s) = (PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() }, e.new_match(seed));
        // (little room for both)
        let wide = WaveHow { width: 512, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(12_000) };
        let how = FlowHow { most: 256, together: 8, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(16_000) };
        let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
        let mut q = Joint::new(Flow::new(flow::Slow::new(tables(), &how, 128, 1), &how), Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |_| 0.0008), &wide), JointHow { think: 0.1, ..JointHow::default() });
        q.plant_by(0, &s, &cfg, None).unwrap();
        for t in 0..12 {
            let lead = flow::Lead { e: &e, cfg: &cfg, root: &s, net: None };
            q.run(9000, None, 2, &lead).unwrap();
            moved[0] += q.did.moved;
            q.agree().unwrap();
            let was = q.waves.moved.0;
            let r = q.root();
            let best = [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0);
            // (after a wait there is room for the whole next move)
            if t % 2 == 0 { pondered += q.ponder(0, &best[0], 3000, None, 2).unwrap().unwrap_or(0); }
            own += q.agree().unwrap();
            moved = [moved[0], moved[1] + q.waves.moved.0 - was, moved[2] + q.flow.moved.0];
            let old = s;
            e.step(&mut s, &best);
            if !q.advance_to(&e, &old, &s, &cfg) { q.plant_by(0, &s, &cfg, None).unwrap(); }
            q.agree().unwrap();
        }
    }
    println!("moved together {moved:?} times, {pondered} lines between the moves, {own} the core's own after that");
    assert!(moved.iter().all(|n| *n >= 5) && pondered > 0 && own > 0);
}

// On the mini three of 1,057 moves ended 39 to 55 ms after their time: the waves' store was full in their last moment, and it was moved together then as at any
// other time. Now the waves rest there and the core goes on alone.
#[test]
fn no_move_is_late_because_the_store_was_full_at_its_end() {
    clock::by_count(LOOK);
    let (mut late, mut moved, mut rested) = (0.0f64, [0; 2], 0);
    for (map, seed) in [("columns-21", 31), ("pillars-21", 32)] {
        let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let e = Engine::shipped(map);
        let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
        let (cfg, mut s) = (PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() }, e.new_match(seed));
        let wide = WaveHow { width: 512, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(12_000) };
        let how = FlowHow { most: 256, together: 8, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(40_000) };
        let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
        let mut q = Joint::new(Flow::new(flow::Slow::new(tables(), &how, 128, 1), &how), Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |_| 0.002), &wide), JointHow { think: 0.1, ..JointHow::default() });
        q.waves.longer = 0.02;
        q.plant_by(0, &s, &cfg, None).unwrap();
        for t in 0..16 {
            // (they end at another place in the store's round each time)
            let until = clock::now() + Duration::from_millis(100 + 7 * t);
            q.run(u32::MAX / 2, Some(until), 2, &flow::Lead { e: &e, cfg: &cfg, root: &s, net: None }).unwrap();
            let over = clock::since(until);
            println!("{map} move {t}: {:.1} ms over its time, the store moved together {} times, too late for it: {}, whole {}", over * 1e3, q.did.moved, q.did.rested, q.did.whole);
            (late, moved[0], rested) = (late.max(over), moved[0] + q.did.moved, rested + q.did.rested as u32);
            q.agree().unwrap();
            let r = q.root();
            let best = [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0);
            let was = q.waves.moved.0;
            q.ponder(0, &best[0], 1500, None, 2).unwrap();
            q.agree().unwrap();
            moved[1] += q.waves.moved.0 - was;
            let old = s;
            e.step(&mut s, &best);
            if !q.advance_to(&e, &old, &s, &cfg) { q.plant_by(0, &s, &cfg, None).unwrap(); }
        }
    }
    println!("{:.1} ms late at most; the store moved together {moved:?} times in the moves and between them, {rested} moves were too far on for it", late * 1e3);
    assert!(late < 0.008 && moved[0] >= 10 && moved[1] >= 10 && rested >= 5);
}

// On a Mac mini 11 of 24 moves ended with positions that had fewer lines than their turns together, up to 2,500 fewer. The halves' networks don't agree to the last
// digit there, so turns with next to the same share stand in another order. The waves' lines were added to the core's turn by turn until one was another turn than
// theirs, and the position itself got none. And of a position in another order nothing went back to the waves.
#[test]
fn halves_with_their_turns_in_another_order_fit_together() {
    clock::by_count(LOOK);
    let (mut handed, mut lost) = (0, 0);
    // (and with the values before the lists, as with the Neural Engine, late: the core gives pairs back that no line of its own came to)
    for (map, game, early) in [("columns-21", 5, true), ("arena-21", 3, false), ("pillars-21", 4, false)] {
        let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let e = Engine::shipped(map);
        let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
        let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
        let mut s = e.new_match(9100 + game);
        let (wide, how) = (WaveHow { width: 4096, ..WaveHow::with_room(200_000) }, FlowHow { most: 1024, kids: 0, together: 8, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(150_000) });
        let mut chip = flow::Slow::new(tables(), &how, 512, if early { 6 } else { 2 });
        (chip.off, chip.early) = (0.05, early);
        let mut q = Joint::new(Flow::new(chip, &how), Waves::new(wave::Slow::new(tables(), &wide), &wide), JointHow::default());
        q.plant_by(0, &s, &cfg, None).unwrap();
        for t in 0..6 {
            let lead = flow::Lead { e: &e, cfg: &cfg, root: &s, net: None };
            // (slow waves beside a slow core: pairs go from one half to the other and back)
            q.waves.toll = Some([0.446, 0.000115, 60.0, 0.0]);
            q.join(0, &s, &cfg, None).unwrap();
            q.as_if(30, [300.0, 600.0], 2, Some(&lead)).unwrap();
            q.waves.toll = None;
            println!("{map}, move {t}: {} lines, {:?}", q.visits(), q.did);
            q.agree().unwrap();
            (handed, lost) = (handed + q.did.handed, lost + q.did.lost);
            let r = q.root();
            let best = [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0);
            q.ponder(0, &best[0], 3000, None, 2).unwrap();
            q.agree().unwrap();
            let old = s;
            e.step(&mut s, &best);
            if !q.advance_to(&e, &old, &s, &cfg) { q.plant_by(0, &s, &cfg, None).unwrap(); }
            q.agree().unwrap();
        }
    }
    assert!(handed > 1000 && lost == 0, "{handed} lines went back to the waves, {lost} did not");
}

// A network that has learned from how long ago one fighter saw the other and each pad reads it in both halves, along every line and from move to move.
#[test]
fn both_halves_carry_how_long_ago_things_were_seen() {
    clock::by_count(LOOK);
    let (mut hidden, mut more) = ([0; 2], 0);
    for (map, me) in [("columns-21", 0), ("pillars-21", 1)] {
        let mut net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/{map}.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
        let (h1, mut rng) = (net.h1, Rng::new(3));
        net.w[IN_SOON * h1..IN * h1].iter_mut().for_each(|w| *w = rng.unit() as f32 * 0.6 - 0.3);
        let e = Engine::shipped(map);
        let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
        // (on pillars frost may be thrown at a fighter out of sight too)
        let (cfg, mut s) = (PvConfig { lead_at: 256, corner: if me == 1 { [3, 3] } else { [2, 2] }, ..PvConfig::default() }, e.new_match(31));
        while s.tick < 20 { e.step(&mut s, &[victris_engine::RawTurn::IDLE; 2]); }
        s.since = Since { other: 13, ..Since::new(me) };
        let wide = WaveHow { width: 512, ring: 1 << 17, known: 1 << 14, ..WaveHow::with_room(150_000) };
        let how = FlowHow { most: 256, together: 8, kids: 0, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(150_000) };
        let gpu = Arc::new(Mutex::new(Gpu { from: clock::now(), free: 0.0 }));
        let mut q = Joint::new(Flow::new(flow::Slow::new(tables(), &how, 128, 1), &how), Waves::new(Timed(wave::Slow::new(tables(), &wide), Way::new(&gpu), |_| 0.004), &wide), JointHow { think: 0.1, ..JointHow::default() });
        q.plant_by(0, &s, &cfg, None).unwrap();
        let (first, since) = (s.tick, s.tick - s.since.other as i32);
        for _ in 0..8 {
            q.run(6000, None, 2, &flow::Lead { e: &e, cfg: &cfg, root: &s, net: None }).unwrap();
            q.agree().unwrap();
            // seen on the way, or not since the first position of all
            let good = |p: &GPos| {
                let on = p.tick as i32 - first;
                on < 0 || p.result != 0 || (p.who as usize == me && ((p.other as i32) < on || p.other as i32 == (since + on).min(40)))
            };
            let all = [q.flow.chip.tree().1.to_vec(), q.waves.sea.store().pos.to_vec()];
            for (half, all) in all.iter().enumerate() {
                if let Some(p) = all.iter().find(|p| !good(p)) { panic!("{map}, half {half}: not seen for {} ticks by {} at tick {}, the first position {since} at {first}", p.other, p.who, p.tick); }
                hidden[half] += all.iter().filter(|p| p.other > 0).count();
            }
            // each position of the waves' has the turns that the search on one core gives it, and those of the core's half are the waves' at the root (`agree`)
            let a = q.waves.audit(&e, &net, &cfg, &s, 40, &mut rng);
            assert!(a.faults == 0 && a.lists > 0, "{map}: {} of {} positions wrong: {:?}", a.faults, a.positions, a.first);
            // (takes the whole configuration: rustc 1.93.1 crashes on a closure that takes `corner` alone and fills in the rest from `cfg`)
            let turns = |cfg: PvConfig| {
                let mut one = Search::new(&e, &net, cfg);
                one.iterate(&s, 1);
                one.root_acts().iter().map(|l| l.len()).sum::<usize>()
            };
            more += turns(cfg) - turns(PvConfig { corner: [2, 2], ..cfg });
            let r = q.root();
            let best = [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0);
            let old = s;
            e.step(&mut s, &best);
            if !q.advance_to(&e, &old, &s, &cfg) { q.plant_by(0, &s, &cfg, None).unwrap(); }
        }
    }
    println!("positions with the other fighter out of sight: {hidden:?}; {more} turns that throw frost there at the positions played");
    assert!(hidden.iter().all(|n| *n > 1000) && more > 0, "{hidden:?} {more}");
}
