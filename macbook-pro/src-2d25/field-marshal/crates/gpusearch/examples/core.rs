//! The core's part of the search alone, in nanoseconds a line, of the loop we play with (`flow`) and of the one that is to take its
//! place (`lines`), by turns: down the tree, answers taken in, batches put together. The GPU's
//! part is made up in no time (and not counted): every new position gets the lists of turns of a real one, and a value a
//! little off its parent's (a quarter of what it is in a small search, so that lines go as deep and stop as seldom as in a real
//! large one). The same positions and the same tree on every machine and for every
//! build, as the last number of a round says: two builds that print the same number picked the same lines. Both loops do.
//!   core NETS_FOLDER [LINES, THOUSANDS] [ROUNDS] [MAP] [flow|lines]
//! A minute. ROUNDS (8), MAP (all three) and the loop (both) for a look under a slower eye, such as valgrind's.

use std::time::Instant;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{buckets, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, Slow, SLOTS};
use victris_gpusearch::game::game;
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::tree::{list, GAct, GNode, NONE};
use victris_gpusearch::{GAims, GPos, Tables};

/// A real position: how far its value is from the one before it, and each fighter's turns.
#[derive(Clone)]
struct Real {
    off: f32,
    turns: [Vec<(u32, f32)>; 2],
}

const BATCH: usize = 1024;
/// A batch is back when it has been asked after this many times: once in 8 lines, so with batches of 320 lines.
const LAG: usize = 40;

struct MadeUp {
    /// by the places in their lists of the turns that led there
    real: Vec<Vec<Real>>,
    tables: Tables,
    aim: GAims,
    nodes: Vec<GNode>,
    pos: Vec<GPos>,
    acts: Vec<GAct>,
    table: Vec<Kid>,
    /// another number, another made-up game
    game: u64,
    /// of each position: the turns that led there, in one number, its value, and where its lists of turns are
    way: Vec<u64>,
    value: Vec<f32>,
    lists: Vec<[(u32, u32); 2]>,
    ends: [u32; SLOTS],
    asks: Vec<GAsk>,
    got: Vec<GGot>,
    asked: usize,
    /// seconds this took
    took: f64,
}

/// Both fighters' likeliest turns lead to other positions than two unlikely ones. The places of the two turns in their lists.
fn kind(places: [u32; 2]) -> usize {
    let near = |i: u32| [0, 1, 2, 2, 3][i.min(4) as usize];
    4 * near(places[0]) + near(places[1])
}
/// `x` with the 11 digits of a half float, which is what `lines` keeps of a share.
fn half(x: f32) -> f32 {
    let far = x * 8193.0;
    far - (far - x)
}

/// What was written goes to memory, as when the GPU writes it.
fn to_memory<T>(p: &[T]) {
    let (from, to) = (p.as_ptr() as usize & !63, p.as_ptr() as usize + std::mem::size_of_val(p));
    for at in (from..to).step_by(64) {
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("dc civac, {}", in(reg) at)
        };
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::x86_64::_mm_clflush(at as *const u8)
        };
    }
}

impl Chip for MadeUp {
    fn turn_to(&mut self, _: usize) {}
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.table)
    }
    fn tables(&mut self) -> &mut Tables {
        &mut self.tables
    }
    fn aims(&mut self) -> &mut GAims {
        &mut self.aim
    }
    fn batch(&self) -> usize {
        BATCH
    }
    fn clear(&mut self) {
        let part = self.acts.len() as u32 / SLOTS as u32 / 8 * 8;
        self.ends = std::array::from_fn(|p| if p == 0 { 8 + 2 * 256 } else { p as u32 * part });
    }
    fn lists_from(&mut self, _: [u32; SLOTS]) {
        panic!("the store is full: more room for this many lines");
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.asks[slot * BATCH..][..BATCH]
    }
    fn start(&mut self, slot: usize, n: usize) {
        let t0 = Instant::now();
        for i in slot * BATCH..slot * BATCH + n {
            let a = self.asks[i];
            // (which real one stands in goes by all the turns that led there, so that the game is the same in whatever order the
            // lines come)
            let mut h = if a.from == NONE { self.game } else { self.way[a.from as usize] };
            for k in a.code {
                h = (h ^ h >> 31 ^ k as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            }
            self.way[a.id as usize] = h;
            let (places, before) = if a.from == NONE {
                ([0; 2], 0.0)
            } else {
                let from = self.lists[a.from as usize];
                let place = |x: usize| self.acts[from[x].0 as usize..][..from[x].1 as usize].iter().position(|t| t.code == a.code[x]).expect("a turn of the list") as u32;
                ([0, 1].map(place), self.value[a.from as usize])
            };
            let real = &self.real[kind(places)];
            let r = &real[(h >> 33) as usize % real.len()];
            let mut g = GGot { v: (before + 0.25 * r.off).clamp(-0.97, 0.97), ..GGot::default() };
            for x in 0..2 {
                let at = self.ends[slot];
                let to = &mut self.acts[at as usize..][..r.turns[x].len()];
                for (b, (code, prior)) in to.iter_mut().zip(&r.turns[x]) {
                    *b = GAct { code: *code, prior: half(*prior), n: 0, w: 0.0 };
                }
                to_memory(to);
                g.first[x] = std::array::from_fn(|k| victris_gpusearch::corenet::half(to.get(k).map_or(-65504.0, |a| a.prior)));
                (g.acts[x], g.len[x]) = (at, to.len() as u32);
                self.ends[slot] += (to.len() as u32).next_multiple_of(8);
                self.lists[a.id as usize][x] = (at, g.len[x]);
            }
            self.value[a.id as usize] = g.v;
            self.got[i] = g;
        }
        to_memory(&self.got[slot * BATCH..][..n]);
        self.took += t0.elapsed().as_secs_f64();
    }
    fn done(&mut self, _: usize, wait: f64) -> Result<bool, Lost> {
        self.asked += 1;
        if wait > 0.0 || self.asked > LAG {
            self.asked = 0;
            return Ok(true);
        }
        Ok(false)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        (&self.asks[slot * BATCH..][..BATCH], &self.got[slot * BATCH..][..BATCH])
    }
    fn back(&mut self) -> bool {
        true
    }
}

/// One of the two loops: a new tree, more lines, and what came of them.
enum Loop {
    Flow(Box<Flow<MadeUp>>),
    Lines(Lines<MadeUp>),
}
impl Loop {
    fn chip(&mut self) -> &mut MadeUp {
        match self {
            Loop::Flow(f) => &mut f.chip,
            Loop::Lines(l) => &mut l.chip,
        }
    }
    fn plant(&mut self, s: &State, cfg: &PvConfig) {
        match self {
            Loop::Flow(f) => f.plant(0, s, cfg).unwrap(),
            Loop::Lines(l) => l.plant(0, s, cfg).unwrap(),
        }
    }
    fn run(&mut self, lines: u32) {
        let did = match self {
            Loop::Flow(f) => f.run(lines, None, 2, None).unwrap(),
            Loop::Lines(l) => l.run(lines, None, 2, None).unwrap(),
        };
        assert_eq!(did, lines);
    }
    fn walks(&self) -> u32 {
        match self {
            Loop::Flow(f) => f.told().0.walks,
            Loop::Lines(l) => l.tree.told().walks,
        }
    }
    /// The lines of every position and their results
    fn positions(&mut self) -> Vec<(u32, f32)> {
        match self {
            Loop::Flow(f) => {
                let n = f.told().1;
                f.chip.nodes[..n].iter().map(|d| (d.n, d.w)).collect()
            }
            Loop::Lines(l) => (0..l.tree.positions()).map(|i| l.tree.at(i)).map(|a| (a.n, a.w)).collect(),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (lines, rounds) = (1000 * number(1, 700), number(2, 8) as u64);
    for map in ["arena-21", "columns-21", "pillars-21"] {
        if a.get(3).is_some_and(|m| m != map) { continue; }
        let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("a network for each map").widened();
        let e = Engine::shipped(map);
        let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
        let played = game(&e, &net, cfg, 41);
        let mut real = vec![Vec::new(); 16];
        let how = FlowHow { most: 32, ..FlowHow::with_room(20_000) };
        let mut f = Flow::new(Slow::new(vec![(&net, Tables::new(&e, true).unwrap())], &how, 16, 2), &how);
        for (s, _) in played.iter().step_by(10) {
            f.plant(0, s, &cfg).unwrap();
            f.run(1500, None, 2, None).unwrap();
            let n = f.told().1;
            let (nodes, _, acts, _) = f.chip.tree();
            for d in nodes[1..n].iter().filter(|d| d.result == 0) {
                real[kind([d.pair >> 16, d.pair & 0xffff])].push(Real { off: d.v - nodes[d.parent as usize].v, turns: [0, 1].map(|x| list(d, acts, x).iter().map(|a| (a.code, a.prior)).collect()) });
            }
        }
        assert!(real.iter().all(|r| !r.is_empty()));
        // (room for every line's position and its lists: this chip can't have its store moved together)
        let how = FlowHow { most: 2048, kids: 0, walkers: 6, together: 8, heavy: 128, max_acts: 96 * lines, ..FlowHow::with_room((2 * lines).min(1 << 20)) };
        let n = how.max_nodes as usize;
        // (what only `flow` uses takes no room for `lines`)
        let chip = |flow: bool| {
            let only = |n: usize| if flow { n } else { 1 };
            MadeUp {
                real: real.clone(), tables: Tables::new(&e, true).unwrap(), aim: GAims::default(), asked: 0, took: 0.0, ends: [0; SLOTS],
                nodes: vec![GNode::default(); only(n)], pos: vec![GPos::default(); n], acts: vec![GAct::default(); how.max_acts as usize], table: vec![Kid::default(); only(buckets(n))],
                way: vec![0; n], value: vec![0.0; n], lists: vec![[(0, 0); 2]; n], game: 0, asks: vec![GAsk::default(); BATCH * SLOTS], got: vec![GGot::default(); BATCH * SLOTS],
            }
        };
        let mut loops = Vec::new();
        if a.get(4).is_none_or(|l| l == "flow") { loops.push(("flow", Loop::Flow(Box::new(Flow::new(chip(true), &how))), 0.0)); }
        if a.get(4).is_none_or(|l| l == "lines") { loops.push(("lines", Loop::Lines(Lines::new(chip(false), &Rules::new(&cfg, how.most, how.max_nodes, how.max_acts))), 0.0)); }
        // (the first round only makes the memory ready)
        for round in 0..=rounds {
            let mut sums = Vec::new();
            for (name, by, all) in &mut loops {
                by.chip().game = round.max(1);
                by.plant(&played[20].0, &cfg);
                // (a third of a move's lines are there from the move before)
                by.run(lines / 3);
                let (t0, made_up, walks) = (Instant::now(), by.chip().took, by.walks());
                by.run(lines);
                let took = (t0.elapsed().as_secs_f64() - (by.chip().took - made_up)) * 1e9 / lines as f64;
                let walks = (by.walks() - walks) as f64 / lines as f64;
                if round > 0 { *all += took / rounds as f64; }
                // (what the lines did: how many went where, and what came of it)
                let at = by.positions();
                let sum = at.iter().fold(at.len() as u64, |h, d| (h ^ d.0 as u64 ^ (d.1.to_bits() as u64) << 32).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29));
                println!("  {map}, round {round}, {name}: {took:.0} ns a line, {walks:.2} walks a line; {sum:016x}");
                sums.push(sum);
            }
            assert!(sums.iter().all(|s| *s == sums[0]), "the two loops did not pick the same lines");
        }
        for (name, _, ns) in &loops {
            println!("{map}, {name}: {ns:.0} ns a line, {:.0} thousand lines in 450 ms", 450e3 / ns);
        }
    }
}
