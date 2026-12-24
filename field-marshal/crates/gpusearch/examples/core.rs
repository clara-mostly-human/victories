//! The core's part of a search alone, in nanoseconds a line: down the tree, answers taken in, batches put together. The GPU's part is made up in no time (and not
//! counted): every new position gets the lists of turns of a real one, and a value a little off its parent's (a quarter of what it is in a small search, so that
//! lines go as deep and stop as seldom as in a real large one). The same positions and the same tree on every machine and for every build, as the last number of a
//! round says: two builds that print the same number picked the same lines.
//!   core NETS_FOLDER [LINES, THOUSANDS] [ROUNDS] [MAP]
//! Half a minute. ROUNDS (8) and MAP (all three) for a look under a slower eye, such as valgrind's.

use std::time::Instant;
use victris_engine::offers::Offers;
use victris_engine::plain::game;
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;
use victris_gpusearch::chip::{first_shares, Chip, GAct, GAsk, GGot, Lost, Room, Slow, NONE, SLOTS};
use victris_gpusearch::lines::{Lines, Rules};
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
    pos: Vec<GPos>,
    acts: Vec<GAct>,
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
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) {
        (&mut self.pos, &mut self.acts)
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
                    *b = GAct { code: *code, prior: *prior, n: 0, w: 0.0 };
                }
                (g.acts[x], g.len[x]) = (at, to.len() as u32);
                self.ends[slot] += (to.len() as u32).next_multiple_of(8);
                self.lists[a.id as usize][x] = (at, g.len[x]);
            }
            g.first = first_shares(&g, &self.acts);
            for x in 0..2 { to_memory(&self.acts[g.acts[x] as usize..][..g.len[x] as usize]); }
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

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| a.get(i).map_or(or, |v| v.parse().expect("a number"));
    let (lines, rounds) = (1000 * number(1, 700), number(2, 8) as u64);
    for map in ["arena-21", "columns-21", "pillars-21"] {
        if a.get(3).is_some_and(|m| m != map) { continue; }
        let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("a network for each map").widened();
        let (e, offers) = (Engine::shipped(map), Offers::default());
        let tables = || Tables::new(&e, true).unwrap();
        let played = game(&e, &net, 800, 41);
        let (mut real, small) = (vec![Vec::new(); 16], Room::new(20_000));
        // (one batch out at a time, so its answers are there as soon as it has gone)
        let mut l = Lines::new(Seen { chip: Slow::new(vec![(&net, tables())], &small, 32, 0), all: Vec::new(), values: vec![0.0; 20_000], lists: vec![Default::default(); 20_000] }, &Rules::new(32, small.positions, small.turns));
        for (s, _) in played.iter().step_by(10) {
            l.plant(0, s, &offers).unwrap();
            l.run(1500, None, 1, None).unwrap();
            for (places, r) in l.chip.all.drain(..) { real[kind(places)].push(r); }
        }
        assert!(real.iter().all(|r| !r.is_empty()));
        // (room for every line's position and its lists: this chip can't have its store moved together)
        let (n, turns) = ((2 * lines).min(1 << 20), 96 * lines);
        let chip = MadeUp {
            real, tables: tables(), aim: GAims::default(), asked: 0, took: 0.0, ends: [0; SLOTS], pos: vec![GPos::default(); n as usize], acts: vec![GAct::default(); turns as usize],
            way: vec![0; n as usize], value: vec![0.0; n as usize], lists: vec![[(0, 0); 2]; n as usize], game: 0, asks: vec![GAsk::default(); BATCH * SLOTS], got: vec![GGot::default(); BATCH * SLOTS],
        };
        let (mut l, mut all) = (Lines::new(chip, &Rules::new(2048, n, turns)), 0.0);
        // (the first round only makes the memory ready)
        for round in 0..=rounds {
            l.chip.game = round.max(1);
            l.plant(0, &played[20].0, &offers).unwrap();
            // (a third of a move's lines are there from the move before)
            l.run(lines / 3, None, 2, None).unwrap();
            let (t0, made_up, walks) = (Instant::now(), l.chip.took, l.told().walks);
            assert_eq!(l.run(lines, None, 2, None), Ok(lines));
            let took = (t0.elapsed().as_secs_f64() - (l.chip.took - made_up)) * 1e9 / lines as f64;
            let walks = (l.told().walks - walks) as f64 / lines as f64;
            if round > 0 { all += took / rounds as f64; }
            // (what the lines did: how many went where, and what came of it)
            let sum = (0..l.positions()).map(|i| l.at(i)).fold(l.positions() as u64, |h, d| (h ^ d.n as u64 ^ (d.w.to_bits() as u64) << 32).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29));
            println!("  {map}, round {round}: {took:.0} ns a line, {walks:.2} walks a line; {sum:016x}");
        }
        println!("{map}: {all:.0} ns a line, {:.0} thousand lines in 450 ms", 450e3 / all);
    }
}

/// Writes down what a real chip answers: the places of the turns that led to each position, and the position (`Real`).
struct Seen<'a> {
    chip: Slow<'a>,
    all: Vec<([u32; 2], Real)>,
    values: Vec<f32>,
    lists: Vec<[Vec<(u32, f32)>; 2]>,
}
impl Chip for Seen<'_> {
    fn turn_to(&mut self, map: usize) { self.chip.turn_to(map) }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) { self.chip.store() }
    fn tables(&mut self) -> &mut Tables { self.chip.tables() }
    fn aims(&mut self) -> &mut GAims { self.chip.aims() }
    fn batch(&self) -> usize { self.chip.batch() }
    fn clear(&mut self) { self.chip.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.chip.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.chip.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.chip.start(slot, n);
        let (asks, got) = self.chip.answers(slot);
        let said: Vec<_> = asks[..n].iter().copied().zip(got.iter().copied()).collect();
        for (ask, got) in said.into_iter().filter(|a| a.1.result == 0) {
            let acts = self.chip.store().1;
            let turns = [0, 1].map(|x| acts[got.acts[x] as usize..][..got.len[x] as usize].iter().map(|a| (a.code, a.prior)).collect::<Vec<_>>());
            if ask.from != NONE {
                let place = |x: usize| self.lists[ask.from as usize][x].iter().position(|t| t.0 == ask.code[x]);
                // (a shot ahead of a moving target is on the root's list only)
                if let (Some(i), Some(j)) = (place(0), place(1)) { self.all.push(([i as u32, j as u32], Real { off: got.v - self.values[ask.from as usize], turns: turns.clone() })); }
            }
            (self.values[ask.id as usize], self.lists[ask.id as usize]) = (got.v, turns);
        }
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { self.chip.done(slot, wait) }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.chip.answers(slot) }
    fn back(&mut self) -> bool { self.chip.back() }
}
