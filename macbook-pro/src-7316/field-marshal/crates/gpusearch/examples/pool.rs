//! Hundreds of small trees that share a chip, as in self-play: how many lines a second the core loop (`lines.h`) and the GPU do together.
//!   pool NETS_FOLDER MAP [POOLS] [TREES] [LINES] [SECONDS] [BATCH] [OUT]
//! POOLS (2): threads, each with TREES (128) trees and a chip of its own, which has up to OUT (2) batches of up to BATCH (1024) positions under way. Every tree
//! sends 8 lines down at a time and waits for them. All trees start together and get LINES (6400) lines, for SECONDS (10).
//! Without a Mac's GPU the processor stands in for it, and a tree must come out the same alone as among others.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{aims_of, PvConfig};
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{Chip, FlowHow, GAsk, GGot, PATIENT, SLOTS};
use victris_gpusearch::game::game;
use victris_gpusearch::lines::{Rules, Told};
use victris_gpusearch::tree::{GAct, NONE};
use victris_gpusearch::{GAims, GPos, Tables};

extern "C" {
    fn gs_lines(rules: *const Rules, pos: *mut GPos, lists: *mut GAct) -> *mut c_void;
    fn gs_lines_close(t: *mut c_void);
    fn gs_lines_plant(t: *mut c_void);
    fn gs_lines_walk(t: *mut c_void, many: i32) -> i32;
    fn gs_lines_unstop(t: *mut c_void);
    fn gs_lines_goal(t: *mut c_void, goal: u32);
    fn gs_lines_batch(t: *mut c_void, out: *mut GAsk, most: u32) -> u32;
    fn gs_lines_settle(t: *mut c_void, asks: *const GAsk, got: *const GGot, n: u32, values: bool, lists: bool);
    fn gs_lines_full(t: *const c_void) -> bool;
    fn gs_lines_told(t: *const c_void, out: *mut Told, positions: *mut u32, waiting: *mut u32);
    fn gs_lines_root_list(t: *const c_void, x: u32, out: *mut GAct) -> u32;
}

/// Lines of a tree at a time.
const AT_ONCE: u32 = 8;
/// A tree's own part of the store of lists, for those of its root (`ROOT_LIST`); the lists of all other positions come behind those of all trees.
const ROOTS: usize = 520;
/// Room for the turns of a position, both fighters' together.
const EACH: usize = 100;

struct Tree(*mut c_void);
impl Tree {
    fn told(&self) -> Told {
        let (mut t, mut n, mut w) = (Told::default(), 0, 0);
        unsafe { gs_lines_told(self.0, &mut t, &mut n, &mut w) };
        t
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        unsafe { gs_lines_close(self.0) }
    }
}
/// A batch that is under way: whose positions it has, as the trees number them.
#[derive(Default)]
struct Batch {
    asks: Vec<GAsk>,
    of: Vec<(usize, usize)>,
}
#[derive(Default, Debug, Clone, Copy)]
struct Did {
    seconds: f64,
    waited: f64,
    lines: u64,
    positions: u64,
    batches: u64,
    walks: u64,
    stopped: u64,
    turns: u64,
}

/// One round: every tree is planted and gets `lines` lines. What was done until the first tree had them all.
#[allow(clippy::too_many_arguments)]
fn round<C: Chip>(chip: &mut C, trees: &[Tree], from: &[State], aim: &State, room: usize, turns: usize, lines: u32, ahead: usize, cfg: &PvConfig) -> Did {
    let (most, k) = (chip.batch(), trees.len());
    let (tiles, corner) = aims_of(cfg, aim);
    *chip.aims() = GAims::new(&tiles, corner);
    chip.clear();
    let part = turns / SLOTS / 8 * 8;
    // (as far from the start of every part of the store, so that a list is in the same part whichever tree looks at it)
    chip.lists_from(std::array::from_fn(|p| (p * part + (k + 1) * ROOTS) as u32));
    for (i, t) in trees.iter().enumerate() {
        let first = chip.tables().pack(&from[i % from.len()]).expect("a position the kernels know");
        chip.tree().1[i * room] = first;
        unsafe {
            gs_lines_plant(t.0);
            gs_lines_goal(t.0, lines);
        }
    }
    let mut out: VecDeque<usize> = VecDeque::new();
    let mut batch: [Batch; SLOTS] = Default::default();
    let (mut busy, mut planted, mut next, mut at) = (vec![false; k], vec![false; k], 0, 0);
    let mut got = vec![GGot::default(); most];
    let (mut did, t0) = (Did::default(), Instant::now());
    let mut turns = 0;
    let mut settle = |chip: &C, slot: usize, b: &Batch, busy: &mut [bool]| {
        let (_, answers) = chip.answers(slot);
        let mut n = 0;
        for &(i, many) in &b.of {
            for (g, a) in got[..many].iter_mut().zip(&answers[n..]) {
                *g = *a;
                turns += (g.len[0] + g.len[1]) as u64;
                g.acts = g.acts.map(|x| x.wrapping_sub((i * ROOTS) as u32));
            }
            unsafe { gs_lines_settle(trees[i].0, b.asks[n..].as_ptr(), got.as_ptr(), many as u32, true, true) };
            busy[i] = false;
            n += many;
        }
    };
    // the trees that have all their lines, or no room for more
    let (mut whole, mut ended) = (vec![false; k], 0);
    loop {
        // (a batch is full, or has something of every tree that is not waiting)
        while out.len() < ahead {
            let b = &mut batch[next];
            b.asks.clear();
            b.of.clear();
            let asks = chip.asks(next);
            for _ in 0..k {
                if b.asks.len() + AT_ONCE as usize > most { break; }
                let i = at;
                at = (at + 1) % k;
                if busy[i] || whole[i] { continue; }
                let t = trees[i].0;
                let n = unsafe {
                    // (no line may go down before the first position has its answer)
                    if planted[i] {
                        gs_lines_unstop(t);
                        gs_lines_walk(t, AT_ONCE as i32);
                    }
                    planted[i] = true;
                    b.asks.resize(b.asks.len() + AT_ONCE as usize, GAsk::default());
                    let from = b.asks.len() - AT_ONCE as usize;
                    let n = gs_lines_batch(t, b.asks[from..].as_mut_ptr(), AT_ONCE) as usize;
                    b.asks.truncate(from + n);
                    n
                };
                if n == 0 {
                    // (all of its lines ended at once: it is asked again next time)
                    if trees[i].told().lines >= lines || unsafe { gs_lines_full(t) } {
                        whole[i] = true;
                        ended += 1;
                        if ended == 1 {
                            // (what counts is the time that all trees want the chip)
                            did.seconds = t0.elapsed().as_secs_f64();
                            for t in trees {
                                let t = t.told();
                                (did.lines, did.walks, did.stopped) = (did.lines + t.lines as u64, did.walks + t.walks as u64, did.stopped + t.stopped as u64);
                            }
                        }
                    }
                    continue;
                }
                let from = b.asks.len() - n;
                for (to, a) in asks[from..].iter_mut().zip(&b.asks[from..]) {
                    let more = |id: u32| if id == NONE { NONE } else { id + (i * room) as u32 };
                    *to = GAsk { id: more(a.id), from: more(a.from), ..*a };
                }
                b.of.push((i, n));
                busy[i] = true;
            }
            if b.asks.is_empty() { break; }
            chip.start(next, b.asks.len());
            if ended == 0 {
                did.positions += b.asks.len() as u64;
                did.batches += 1;
            }
            out.push_back(next);
            next = (next + 1) % SLOTS;
        }
        let Some(slot) = out.pop_front() else { if ended == k { break } else { continue } };
        let w = Instant::now();
        assert!(chip.done(slot, PATIENT).expect("the GPU gave no answer"), "the batch is not done");
        if ended == 0 { did.waited += w.elapsed().as_secs_f64(); }
        settle(chip, slot, &batch[slot], &mut busy);
    }
    assert!(trees.iter().all(|t| t.told().bad == 0), "positions did not fit");
    did.turns = turns;
    did
}

fn plant<C: Chip>(chip: &mut C, k: usize, room: usize, turns: usize, cfg: &PvConfig) -> Vec<Tree> {
    let rules = Rules::new(cfg, AT_ONCE, room as u32, turns as u32);
    let (_, pos, lists, _) = chip.tree();
    assert!(pos.len() >= k * room && lists.len() >= turns);
    (0..k).map(|i| Tree(unsafe { gs_lines(&rules, pos[i * room..].as_mut_ptr(), lists[i * ROOTS..].as_mut_ptr()) })).collect()
}
fn roots(t: &Tree) -> Vec<(u32, u32, u32)> {
    (0..2).flat_map(|x| {
        let mut l = [GAct::default(); 256];
        let n = unsafe { gs_lines_root_list(t.0, x, l.as_mut_ptr()) } as usize;
        l[..n].iter().map(|a| (a.code, a.n, a.w.to_bits())).collect::<Vec<_>>()
    }).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: usize| a.get(i).map_or(d, |v| v.parse().expect("a number"));
    let (map, pools, k, lines, seconds, size, ahead) = (a[2].as_str(), n(3, 2), n(4, 128), n(5, 6400) as u32, n(6, 10), n(7, 1024), n(8, 2));
    let (e, net) = (Engine::shipped(map), PvNet::load(&std::path::Path::new(&a[1]).join(format!("{map}.json"))).expect("the network"));
    // (what is on the lists of turns: 15 is what the training's games have, with 16 (and 32) a fighter gets out of the way of a shot it sees)
    let corner = std::env::var("CORNER").map_or(0, |v| v.parse::<u32>().expect("CORNER is a number"));
    let cfg = PvConfig { corner: [(corner & 3) as u8; 2], dodge_into: corner & 32 != 0, reach: corner & 4 != 0, whole: corner & 8 != 0, dodge: corner & 16 != 0, ..PvConfig::default() };
    // (a shot in the air from far away has a direction that only one tree of a chip can have: `Tables::pack`)
    let from: Vec<State> = if std::env::var("START").is_ok() { (0..k as i64).map(|i| e.new_match(i)).collect() } else { game(&e, &net, PvConfig::default(), 96).into_iter().map(|g| g.0).filter(|s| s.result.is_none() && s.n_projectiles == 0).collect() };
    println!("{map}, from {} positions, {pools} threads with {k} trees each, {lines} lines a tree, {ahead} batches of {size} at most under way, lists {corner}", from.len());
    let room = lines as usize + 64;
    let turns = (k * (lines as usize * EACH + SLOTS * ROOTS) + 2 * 512 * size * SLOTS) / 32 * 32;
    let how = FlowHow { most: AT_ONCE, kids: 0, max_nodes: (k * room) as u32, max_acts: turns as u32, ..FlowHow::with_room(1000) };
    if !cfg!(gpusearch) {
        use victris_gpusearch::flow::Slow;
        let chip = |size: usize| Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, size, 1);
        let (mut c, mut one) = (chip(size), chip(size));
        let trees = plant(&mut c, k, room, turns, &cfg);
        let d = round(&mut c, &trees, &from, &from[0], room, turns, lines, ahead, &cfg);
        println!("{d:?}");
        for i in [0, k / 2, k - 1] {
            let alone = plant(&mut one, 1, room, turns, &cfg);
            round(&mut one, &alone, &from[i % from.len()..][..1], &from[0], room, turns, lines, 1, &cfg);
            println!("tree {i}: {} lines among the others and {} alone: {}", trees[i].told().lines, alone[0].told().lines,
                if trees[i].told().lines != alone[0].told().lines { "not the same number" } else if roots(&trees[i]) == roots(&alone[0]) { "the same" } else { "DIFFERENT" });
        }
        return;
    }
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let side = std::env::var("GPUSEARCH_SIDE").is_ok_and(|v| v == "1");
    let gate = std::sync::Barrier::new(pools);
    let all: Vec<Did> = std::thread::scope(|s| {
        let work: Vec<_> = (0..pools).map(|_| s.spawn(|| {
            let mut chip = victris_gpusearch::flow::open(vec![(&net, Tables::new(&e, true).unwrap())], &how, size, side, &NEVER).expect("the GPU");
            let trees = plant(&mut chip, k, room, turns, &cfg);
            round(&mut chip, &trees, &from, &from[0], room, turns, lines, ahead, &cfg);
            gate.wait();
            let (t0, mut sum) = (Instant::now(), Did::default());
            while t0.elapsed() < Duration::from_secs(seconds as u64) {
                let d = round(&mut chip, &trees, &from, &from[0], room, turns, lines, ahead, &cfg);
                sum = Did { seconds: sum.seconds + d.seconds, waited: sum.waited + d.waited, lines: sum.lines + d.lines, positions: sum.positions + d.positions, batches: sum.batches + d.batches, walks: sum.walks + d.walks, stopped: sum.stopped + d.stopped, turns: sum.turns + d.turns };
            }
            sum
        })).collect();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let (mut lps, mut pps) = (0.0, 0.0);
    for d in &all {
        lps += d.lines as f64 / d.seconds;
        pps += d.positions as f64 / d.seconds;
        println!("  a thread: {:.0} lines a second, {:.0} batches a second of {:.0} positions, waited for the GPU {:.0}% of the time, so {:.0} ns of the core a line; {:.1}% of the lines sent down were stopped; {:.0} turns a position",
            d.lines as f64 / d.seconds, d.batches as f64 / d.seconds, d.positions as f64 / d.batches as f64, 100.0 * d.waited / d.seconds, 1e9 * (d.seconds - d.waited) / d.lines as f64, 100.0 * d.stopped as f64 / d.walks as f64, d.turns as f64 / d.positions as f64);
    }
    println!("all: {:.2} million lines a second, {:.2} million new positions", lps / 1e6, pps / 1e6);
}
