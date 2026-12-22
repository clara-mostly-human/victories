//! What the search costs the processor's core for each line, the GPU left out. The first search of a position gets its answers
//! from the GPU, after a set number of looks, and they are kept; the ones after it find the same answers and lists in place, so
//! all of them do the same work and must end with the same tree. Two versions of the core's part are compared by running one
//! program of each by turns: the same number behind `tree` says that they search alike.
//!
//!     core NETS_FOLDER [LINES] [REPEATS] [OTHER SETTINGS: again=1,few=256,most=1024,walkers=6,looks=20,map=arena] [CYCLES: a file for the places a profiler saw]
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, Slow, PATIENT, SLOTS};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::{GAims, GPos, Tables};

/// instructions and processor cycles of this thread so far
fn work() -> [u64; 2] {
    let mut b = [0u64; 2];
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn thread_selfcounts(kind: u32, to: *mut u64, size: usize) -> i32;
        }
        unsafe { thread_selfcounts(1, b.as_mut_ptr(), 16) };
    }
    b
}

/// The answers of a chip, kept, and given again.
struct Tape<'a> {
    c: Box<dyn Chip + 'a>,
    playing: bool,
    got: Vec<GGot>,
    at: usize,
    base: [(usize, usize); SLOTS],
    looks: usize,
    looked: usize,
    batches: usize,
}
impl Chip for Tape<'_> {
    fn turn_to(&mut self, map: usize) {
        self.c.turn_to(map)
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        self.c.tree()
    }
    fn tables(&mut self) -> &mut Tables {
        self.c.tables()
    }
    fn aims(&mut self) -> &mut GAims {
        self.c.aims()
    }
    fn batch(&self) -> usize {
        self.c.batch()
    }
    fn clear(&mut self) {
        if !self.playing {
            self.c.clear()
        }
    }
    fn lists_from(&mut self, at: [u32; SLOTS]) {
        self.c.lists_from(at)
    }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        self.c.asks(slot)
    }
    fn start(&mut self, slot: usize, n: usize) {
        self.base[slot] = (self.at, n);
        self.at += n;
        self.batches += 1;
        if !self.playing {
            self.c.start(slot, n);
        }
    }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        self.looked += 1;
        if wait <= 0.0 && self.looked <= self.looks {
            return Ok(false);
        }
        self.looked = 0;
        if !self.playing {
            self.c.done(slot, PATIENT)?;
            let (at, n) = self.base[slot];
            self.got.resize(at + n, GGot::default());
            self.got[at..].copy_from_slice(&self.c.answers(slot).1[..n]);
        }
        Ok(true)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        let (at, n) = self.base[slot];
        (&self.c.answers(slot).0[..n], &self.got[at..at + n])
    }
    fn back(&mut self) -> bool {
        self.c.back()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (lines, repeats): (u32, usize) = (a.get(1).map_or(300_000, |v| v.parse().unwrap()), a.get(2).map_or(5, |v| v.parse().unwrap()));
    let set: Vec<(String, String)> = a.get(3).map_or("", |s| s).split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
    let of = |k: &str, or: usize| set.iter().find(|p| p.0 == k).map_or(or, |p| p.1.parse().unwrap());
    let one = set.iter().find(|p| p.0 == "map").map(|p| p.1.clone());
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened());
    let engines = maps.map(Engine::shipped);
    let how = FlowHow { most: of("most", 1024) as u32, walkers: of("walkers", 6) as u32, again: of("again", 0) as u32, ..FlowHow::with_room(3 * lines + 20_000) };
    let parts: Vec<_> = (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect();
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let c: Box<dyn Chip + '_> = open(parts.clone(), &how, 1024, false, &NEVER).unwrap_or_else(|why| {
        println!("on this processor: {why}");
        Box::new(Slow::new(parts, &how, 512, 0))
    });
    let mut f = Flow::new(Tape { c, playing: false, got: Vec::new(), at: 0, base: [(0, 0); SLOTS], looks: of("looks", 20), looked: 0, batches: 0 }, &how);
    f.few = of("few", 1) as u32;
    for (m, e) in engines.iter().enumerate().filter(|(m, _)| one.as_ref().is_none_or(|o| maps[*m].starts_with(o.as_str()))) {
        let cfg = PvConfig { corner: [2, 2], ..PvConfig::default() };
        // (a position 60 turns in, by turns drawn from the network's shares)
        let mut s = e.new_match(3);
        let mut rng = Rng::new(1);
        f.chip.playing = false;
        while s.tick < 60 && s.result.is_none() {
            f.chip.at = 0;
            f.plant(m, &s, &cfg).unwrap();
            f.run(400, None, 1, None).unwrap();
            let pair = f.root().map(|l| {
                let at = rng.below(l.iter().map(|a| a.1 as usize).sum::<usize>().max(1));
                let mut past = 0;
                l.iter().find(|a| { past += a.1 as usize; past > at }).map_or(RawTurn::IDLE, |a| a.0)
            });
            e.step(&mut s, &pair);
        }
        let mut trees: Vec<u64> = Vec::new();
        let mut seen: Vec<[f64; 2]> = Vec::new();
        for rep in 0..=repeats {
            let t = &mut *f.chip;
            (t.at, t.looked, t.batches, t.playing) = (0, 0, 0, rep > 0);
            if rep > 0 {
                for a in t.tree().2.iter_mut() {
                    (a.n, a.w) = (0, 0.0);
                }
            }
            f.plant(m, &s, &cfg).unwrap();
            let c0 = work();
            f.run(lines, None, 3, None).unwrap();
            let c1 = work();
            let (told, n, _) = f.told();
            let l = told.lines as f64;
            if rep > 0 {
                seen.push([(c1[0] - c0[0]) as f64 / l, (c1[1] - c0[1]) as f64 / l]);
            }
            let (nodes, _, acts, _) = f.chip.tree();
            let mut h = 0u64;
            let mut add = |v: u64| {
                h = (h ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                h ^= h >> 29;
            };
            for d in &nodes[..n] {
                add((d.parent as u64) << 32 | d.pair as u64);
                add((d.n as u64) << 32 | d.w.to_bits() as u64);
                for x in 0..2 {
                    for a in acts[d.acts[x] as usize..][..(d.len >> (16 * x) & 0xffff) as usize].iter().filter(|a| a.n > 0) {
                        add((a.n as u64) << 32 | a.w.to_bits() as u64);
                    }
                }
            }
            trees.push(h);
            if rep == repeats {
                seen.sort_by(|a, b| a[1].total_cmp(&b[1]));
                let b = f.chip.batches;
                println!(
                    "{}: {} cycles a line at least, {} in the middle, {} instructions; {:.2} walks a line, {:.2} turns picked, {:.0}% at once, {n} positions, {b} batches of {:.0}; tree {:016x}{}",
                    maps[m], seen[0][1] as u32, seen[seen.len() / 2][1] as u32, seen[0][0] as u32, told.walks as f64 / l, told.levels as f64 / l, 100.0 * told.at_once as f64 / l, f.chip.at as f64 / b as f64, trees[0],
                    if trees.iter().all(|t| *t == trees[0]) { "" } else { ", NOT THE SAME EVERY TIME" }
                );
            }
        }
    }
}
