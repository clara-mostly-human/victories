//! The core's part of the search alone, in nanoseconds a line: down the tree, answers taken in, batches put together. The GPU's
//! part is made up in no time (and not counted): every new position gets the lists of turns of a real one, and a value a
//! little off its parent's (a quarter of what it is in a small search, so that lines go as deep and stop as seldom as in a real
//! large one). The same positions and the same tree on every machine and for every
//! build, as the last number of a round says: two builds that print the same number picked the same lines.
//!   core NETS_FOLDER [LINES, THOUSANDS] [LINES ON THEIR WAY AT ONCE]
//! Half a minute.

use std::time::Instant;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{buckets, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, Slow, SLOTS};
use victris_gpusearch::game::game;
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

/// (added on the Air, whose clock says little while other work runs) instructions and cycles of this thread so far
fn work() -> [u64; 2] {
    extern "C" {
        fn thread_selfcounts(kind: u32, to: *mut u64, size: usize) -> i32;
    }
    let mut b = [0u64; 2];
    unsafe { thread_selfcounts(1, b.as_mut_ptr(), 16) };
    b
}

struct MadeUp {
    made: [u64; 2],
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
    /// the turns that led to each position, in one number
    way: Vec<u64>,
    ends: [u32; SLOTS],
    asks: Vec<GAsk>,
    got: Vec<GGot>,
    asked: usize,
    /// seconds this took
    took: f64,
}

/// Both fighters' likeliest turns lead to other positions than two unlikely ones.
fn kind(pair: u32) -> usize {
    let near = |i: u32| [0, 1, 2, 2, 3][i.min(4) as usize];
    4 * near(pair >> 16) + near(pair & 0xffff)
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
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        self.ends = at;
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.asks[slot * BATCH..][..BATCH]
    }
    fn start(&mut self, slot: usize, n: usize) {
        let (t0, c) = (Instant::now(), work());
        for i in slot * BATCH..slot * BATCH + n {
            let a = self.asks[i];
            // (which real one stands in goes by all the turns that led there, so that the game is the same in whatever order the
            // lines come)
            let mut h = if a.from == NONE { self.game } else { self.way[a.from as usize] };
            for k in a.code {
                h = (h ^ h >> 31 ^ k as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            }
            self.way[a.id as usize] = h;
            let real = &self.real[kind(self.nodes[a.id as usize].pair)];
            let r = &real[(h >> 33) as usize % real.len()];
            let before = if a.from == NONE { 0.0 } else { self.nodes[a.from as usize].v };
            let mut g = GGot { v: (before + 0.25 * r.off).clamp(-0.97, 0.97), ..GGot::default() };
            for x in 0..2 {
                let at = self.ends[slot];
                let to = &mut self.acts[at as usize..][..r.turns[x].len()];
                for (b, (code, prior)) in to.iter_mut().zip(&r.turns[x]) {
                    *b = GAct { code: *code, prior: *prior, n: 0, w: 0.0 };
                }
                to_memory(to);
                (g.acts[x], g.len[x]) = (at, to.len() as u32);
                self.ends[slot] += (to.len() as u32).next_multiple_of(8);
            }
            self.got[i] = g;
        }
        to_memory(&self.got[slot * BATCH..][..n]);
        self.took += t0.elapsed().as_secs_f64();
        let d = work();
        self.made = [self.made[0] + d[0] - c[0], self.made[1] + d[1] - c[1]];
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

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (lines, walkers) = (1000 * number(1, 700), number(2, 6));
    for map in ["arena-21", "columns-21", "pillars-21"] {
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
                real[kind(d.pair)].push(Real { off: d.v - nodes[d.parent as usize].v, turns: [0, 1].map(|x| list(d, acts, x).iter().map(|a| (a.code, a.prior)).collect()) });
            }
        }
        assert!(real.iter().all(|r| !r.is_empty()));
        let room = 2 * lines as usize;
        let how = FlowHow { most: 2048, kids: 0, walkers, ..FlowHow::with_room(room.min(1 << 20) as u32) };
        let n = how.max_nodes as usize;
        let chip = MadeUp {
            real, tables: Tables::new(&e, true).unwrap(), aim: GAims::default(), asked: 0, took: 0.0, made: [0; 2], ends: [0; SLOTS],
            nodes: vec![GNode::default(); n], pos: vec![GPos::default(); n], acts: vec![GAct::default(); how.max_acts as usize], table: vec![Kid::default(); buckets(n)], way: vec![0; n], game: 0,
            asks: vec![GAsk::default(); BATCH * SLOTS], got: vec![GGot::default(); BATCH * SLOTS],
        };
        let mut f = Flow::new(chip, &how);
        // (the first round only makes the memory ready)
        let (mut sums, rounds) = ([0.0; 5], 8);
        for round in 0..=rounds {
            f.chip.game = round.max(1);
            f.plant(0, &played[20].0, &cfg).unwrap();
            // (a third of a move's lines are there from the move before)
            f.run(lines / 3, None, 2, None).unwrap();
            let (t0, made_up, was) = (Instant::now(), f.chip.took, f.told().0);
            let (c, m) = (work(), f.chip.made);
            f.run(lines, None, 2, None).unwrap();
            let (d, e) = (work(), f.chip.made);
            let [instructions, cycles] = [0, 1].map(|i| ((d[i] - c[i]) - (e[i] - m[i])) as f64 / lines as f64);
            let took = (t0.elapsed().as_secs_f64() - (f.chip.took - made_up)) * 1e9 / lines as f64;
            let (told, n, _) = f.told();
            let (nodes, ..) = f.chip.tree();
            // (what the lines did: how many went where, and what came of it)
            let sum = nodes[..n].iter().fold(n as u64, |h, d| (h ^ d.n as u64 ^ (d.w.to_bits() as u64) << 32).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29));
            let steps = nodes[..n].iter().filter(|d| d.len != 0).map(|d| d.n as f64).sum::<f64>() / told.lines as f64;
            let walks = (told.walks - was.walks) as f64 / lines as f64;
            if round > 0 {
                for (s, v) in sums.iter_mut().zip([took, steps, walks, instructions, cycles]) {
                    *s += v / rounds as f64;
                }
            }
            println!("  {map}, round {round}: {took:.0} ns a line, {steps:.1} steps a line, {walks:.2} walks a line; {cycles:.0} cycles, {instructions:.0} instructions a line; {sum:016x}");
        }
        println!("{map}: {:.0} ns a line, {:.0} thousand lines in 450 ms; {:.1} steps and {:.2} walks a line, {:.0} cycles and {:.0} instructions a line, {:.0} cycles a step, {:.0} ns a step", sums[0], 450e3 / sums[0], sums[1], sums[2], sums[4], sums[3], sums[4] / sums[1], sums[0] / sums[1]);
    }
}
