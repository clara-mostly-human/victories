//! Hundreds of small trees that share one chip, as in self-play: how many lines a second the core loop (`lines.h`) and the GPU do together.
//!   pool NETS_FOLDER MAP [THREADS] [TREES] [GROUPS] [AT_ONCE] [LINES] [SECONDS]
//! The TREES (512) stand in GROUPS (2). A group's trees each send AT_ONCE (8) lines down, and what those want to know is one batch for the GPU, so that GROUPS batches
//! are under way. All THREADS (3) work on the same group, each on the next tree that nobody has. All trees start together, and a round is over when the first has its
//! LINES (5000); rounds are played for SECONDS (8).
//! CORNER: what is on the lists of turns; 63, the default, is what the training's games have.
//! Without a Mac's GPU the processor stands in for it, and a tree must come out the same alone as among others.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{aims_of, PvConfig};
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{Chip, FlowHow, GAsk, GGot, PATIENT, SLOTS};
use victris_gpusearch::game::game;
use victris_gpusearch::lines::{Rules, Tree};
use victris_gpusearch::tree::NONE;
use victris_gpusearch::{GAims, Tables};

/// A tree's own part of the store of lists, for those of its root (`ROOT_LIST`); the lists of all other positions come behind those of all trees.
const ROOTS: usize = 520;
/// Room for the turns of a position, both fighters' together.
const EACH: usize = 100;

/// Threads wait for each other here. None of them sleeps: it is never long.
struct Gate {
    of: usize,
    here: AtomicUsize,
    times: AtomicUsize,
}
impl Gate {
    fn pass(&self) {
        let now = self.times.load(Acquire);
        if self.here.fetch_add(1, AcqRel) + 1 == self.of {
            self.here.store(0, Relaxed);
            self.times.store(now + 1, Release);
        } else {
            while self.times.load(Acquire) == now { std::hint::spin_loop(); }
        }
    }
}
/// A tree and what it has under way: the positions as it numbers them, and where they stand in the batch.
struct Seat {
    tree: Tree,
    asks: Vec<GAsk>,
    got: Vec<GGot>,
    n: usize,
    at: usize,
    planted: bool,
    whole: bool,
}
/// The seats, for all threads: whoever drew a number (`next`) has that seat to itself until the gate.
struct Seats(*mut Seat);
unsafe impl Sync for Seats {}
struct Answers(std::cell::Cell<*const GGot>);
unsafe impl Sync for Answers {}

#[derive(Default, Debug, Clone, Copy)]
struct Did {
    seconds: f64,
    waited: f64,
    lines: u64,
    positions: u64,
    batches: u64,
    walks: u64,
    stopped: u64,
}

struct Way { room: usize, turns: usize, lines: u32, at_once: usize, groups: usize, threads: usize, to_end: bool }

/// One round: every tree is planted and gets its lines. `to_end`: until all have them.
fn round<C: Chip>(chip: &mut C, seats: &mut [Seat], from: &[State], aim: &State, w: &Way, cfg: &PvConfig) -> Did {
    let k = seats.len();
    let (tiles, corner) = aims_of(cfg, aim);
    *chip.aims() = GAims::new(&tiles, corner);
    chip.clear();
    let part = w.turns / SLOTS / 8 * 8;
    // (as far from the start of every part of the store, so that a list is in the same part whichever tree looks at it)
    chip.lists_from(std::array::from_fn(|p| (p * part + (k + 1) * ROOTS) as u32));
    for (i, s) in seats.iter_mut().enumerate() {
        let first = chip.tables().pack(&from[i % from.len()]).expect("a position the kernels know");
        chip.tree().1[i * w.room] = first;
        s.tree.plant();
        s.tree.goal(w.lines);
        (s.n, s.planted, s.whole) = (0, false, false);
    }
    let (gate, over, next, group, whole) = (Gate { of: w.threads, here: AtomicUsize::new(0), times: AtomicUsize::new(0) }, AtomicBool::new(false), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let (all, answers) = (Seats(seats.as_mut_ptr()), Answers(std::cell::Cell::new(std::ptr::null())));
    // the trees of the group: what they asked for is there, and they go on
    let work = || {
        let (all, answers) = (&all, &answers);
        loop {
            let i = group.load(Relaxed) + w.groups * next.fetch_add(1, Relaxed);
            if i >= k { return; }
            let s = unsafe { &mut *all.0.add(i) };
            if s.n > 0 {
                let got = unsafe { std::slice::from_raw_parts(answers.0.get().add(s.at), s.n) };
                for (g, a) in s.got.iter_mut().zip(got) { *g = GGot { acts: a.acts.map(|x| x.wrapping_sub((i * ROOTS) as u32)), ..*a }; }
                s.tree.settle(&s.asks[..s.n], &s.got[..s.n]);
                s.n = 0;
            }
            if s.whole { continue; }
            // (no line may go down before the first position has its answer; and lines may all end at once, without a question)
            for _ in 0..8 {
                if s.planted {
                    s.tree.unstop();
                    s.tree.walk(w.at_once as u32);
                }
                s.planted = true;
                s.n = s.tree.batch(&mut s.asks);
                if s.n > 0 { break; }
                if s.tree.told().lines >= w.lines || s.tree.full() {
                    s.whole = true;
                    whole.fetch_add(1, Relaxed);
                    break;
                }
            }
        }
    };
    let mut did = Did::default();
    std::thread::scope(|t| {
        for _ in 1..w.threads {
            t.spawn(|| loop {
                gate.pass();
                if over.load(Acquire) { return; }
                work();
                gate.pass();
            });
        }
        let t0 = Instant::now();
        // (how many of each batch; a batch of none was not handed over)
        let mut out = [0; SLOTS];
        let mut r = 0;
        loop {
            let (slot, was) = (r % SLOTS, (r + SLOTS - w.groups) % SLOTS);
            if r >= w.groups && out[was] > 0 {
                let t = Instant::now();
                assert!(chip.done(was, PATIENT).expect("the GPU gave no answer"), "the batch is not done");
                did.waited += t.elapsed().as_secs_f64();
                answers.0.set(chip.answers(was).1.as_ptr());
                out[was] = 0;
            }
            group.store(r % w.groups, Relaxed);
            next.store(0, Relaxed);
            gate.pass();
            work();
            gate.pass();
            let seen = whole.load(Relaxed);
            if if w.to_end { seen == k && out == [0; SLOTS] } else { seen > 0 } { break; }
            let (asks, mut n) = (chip.asks(slot), 0);
            for i in (r % w.groups..k).step_by(w.groups) {
                // (no thread is at work now)
                let s = unsafe { &mut *all.0.add(i) };
                let more = |id: u32| if id == NONE { NONE } else { id + (i * w.room) as u32 };
                for (to, a) in asks[n..].iter_mut().zip(&s.asks[..s.n]) { *to = GAsk { id: more(a.id), from: more(a.from), ..*a }; }
                s.at = n;
                n += s.n;
            }
            if n > 0 {
                chip.start(slot, n);
                (did.positions, did.batches) = (did.positions + n as u64, did.batches + 1);
            }
            out[slot] = n;
            r += 1;
        }
        did.seconds = t0.elapsed().as_secs_f64();
        over.store(true, Release);
        gate.pass();
        // (what is still out comes back before the next round, the oldest first)
        for old in r + SLOTS + 1 - w.groups..r + SLOTS {
            if out[old % SLOTS] > 0 { assert!(chip.done(old % SLOTS, PATIENT).expect("the GPU gave no answer")); }
        }
    });
    for s in seats.iter() {
        let t = s.tree.told();
        assert_eq!(t.bad, 0, "positions did not fit");
        (did.lines, did.walks, did.stopped) = (did.lines + t.lines as u64, did.walks + t.walks as u64, did.stopped + t.stopped as u64);
    }
    did
}

fn seats<C: Chip>(chip: &mut C, k: usize, w: &Way, cfg: &PvConfig) -> Vec<Seat> {
    let rules = Rules::new(cfg, w.at_once as u32, w.room as u32, w.turns as u32);
    let (_, pos, lists, _) = chip.tree();
    assert!(pos.len() >= k * w.room && lists.len() >= w.turns);
    (0..k).map(|i| Seat {
        tree: unsafe { Tree::new(&rules, pos[i * w.room..].as_mut_ptr(), lists[i * ROOTS..].as_mut_ptr()) },
        asks: vec![GAsk::default(); w.at_once], got: vec![GGot::default(); w.at_once], n: 0, at: 0, planted: false, whole: false,
    }).collect()
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: usize| a.get(i).map_or(d, |v| v.parse().expect("a number"));
    let (map, threads, k, groups, at_once, lines, seconds) = (a[2].as_str(), n(3, 3), n(4, 512), n(5, 2), n(6, 8), n(7, 5000) as u32, n(8, 8));
    assert!((1..SLOTS + 1).contains(&groups) && k >= groups);
    let (e, net) = (Engine::shipped(map), PvNet::load(&std::path::Path::new(&a[1]).join(format!("{map}.json"))).expect("the network"));
    let corner = std::env::var("CORNER").map_or(63, |v| v.parse::<u32>().expect("CORNER is a number"));
    let cfg = PvConfig { corner: [(corner & 3) as u8; 2], dodge_into: corner & 32 != 0, reach: corner & 4 != 0, whole: corner & 8 != 0, dodge: corner & 16 != 0, ..PvConfig::default() };
    // (a shot in the air from far away has a direction that only one tree of a chip can have: `Tables::pack`)
    let from: Vec<State> = game(&e, &net, PvConfig::default(), 96).into_iter().map(|g| g.0).filter(|s| s.result.is_none() && s.n_projectiles == 0).collect();
    let (room, size) = (lines as usize + 64, k.div_ceil(groups) * at_once);
    let turns = (k * (lines as usize * EACH + SLOTS * ROOTS) + 2 * 512 * size * SLOTS) / 32 * 32;
    let mut w = Way { room, turns, lines, at_once, groups, threads, to_end: false };
    println!("{map}, from {} positions, {threads} threads, {k} trees in {groups} groups, {lines} lines a tree, {at_once} at a time, so batches of up to {size}, lists {corner}", from.len());
    let how = FlowHow { most: at_once as u32, kids: 0, max_nodes: (k * room) as u32, max_acts: turns as u32, ..FlowHow::with_room(1000) };
    if !cfg!(gpusearch) {
        use victris_gpusearch::flow::Slow;
        let chip = |size: usize| Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, size, 1);
        let (mut c, mut one) = (chip(size), chip(at_once));
        w.to_end = true;
        let mut many = seats(&mut c, k, &w, &cfg);
        println!("{:?}", round(&mut c, &mut many, &from, &from[0], &w, &cfg));
        let by_itself = Way { groups: 1, threads: 1, ..w };
        for i in [0, k / 2, k - 1] {
            let mut alone = seats(&mut one, 1, &by_itself, &cfg);
            round(&mut one, &mut alone, &from[i % from.len()..][..1], &from[0], &by_itself, &cfg);
            let (a, b) = (&many[i].tree, &alone[0].tree);
            println!("tree {i}: {} lines among the others and {} alone: {}", a.told().lines, b.told().lines, if a.told().lines == b.told().lines && a.root() == b.root() { "the same" } else { "DIFFERENT" });
        }
        return;
    }
    static NEVER: AtomicBool = AtomicBool::new(false);
    let mut chip = victris_gpusearch::flow::open(vec![(&net, Tables::new(&e, true).unwrap())], &how, size, false, &NEVER).expect("the GPU");
    let mut all = seats(&mut chip, k, &w, &cfg);
    // (the first round only makes the memory ready)
    round(&mut chip, &mut all, &from, &from[0], &w, &cfg);
    let (t0, mut d) = (Instant::now(), Did::default());
    while t0.elapsed() < Duration::from_secs(seconds as u64) {
        let r = round(&mut chip, &mut all, &from, &from[0], &w, &cfg);
        d = Did { seconds: d.seconds + r.seconds, waited: d.waited + r.waited, lines: d.lines + r.lines, positions: d.positions + r.positions, batches: d.batches + r.batches, walks: d.walks + r.walks, stopped: d.stopped + r.stopped };
    }
    println!("all: {:.2} million lines a second, {:.2} million new positions; {:.0} batches a second of {:.0}; the cores waited for the GPU {:.0}% of the time, and needed {:.0} ns a line in all; {:.1}% of the lines sent down were stopped",
        d.lines as f64 / d.seconds / 1e6, d.positions as f64 / d.seconds / 1e6, d.batches as f64 / d.seconds, d.positions as f64 / d.batches as f64, 100.0 * d.waited / d.seconds,
        1e9 * (d.seconds - d.waited) * threads as f64 / d.lines as f64, 100.0 * d.stopped as f64 / d.walks as f64);
}
