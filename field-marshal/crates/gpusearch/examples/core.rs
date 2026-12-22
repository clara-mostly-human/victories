//! What the search costs the processor's core for each line, the GPU left out. The first search of a position gets its answers
//! from the GPU, after a set number of looks, and they are kept; the ones after it find the same answers and lists in place, so
//! all of them do the same work and must end with the same tree. Two versions of the core's part are compared by running one
//! program of each by turns: the same number behind `tree` says that they search alike.
//!
//! The answers go to files in KEPT_FOLDER (about 1 GB for 250,000 lines on three maps), for the next programs to play from
//! without a GPU. Different SETTINGS or LINES need a folder of their own.
//!
//!     core NETS_FOLDER KEPT_FOLDER [LINES] [REPEATS] [SETTINGS: again=1,few=256,most=1024,walkers=6,together=16,looks=20,map=arena,start=ANOTHER_KEPT_FOLDER]
//! (`looks`: how often the loop, which walks 8 lines or the `together` ones each time, looks for an answer before it is there;
//! `start`: the same positions as there)
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Rng};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{buckets, open, Chip, Flow, FlowHow, GAsk, GGot, Kid, Lost, Slow, PATIENT, SLOTS};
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

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}
fn bytes_of<T: Copy>(v: &mut [T]) -> &mut [u8] {
    unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr() as *mut u8, std::mem::size_of_val(v)) }
}

/// Memory for a tree and no chip: every answer is on the tape.
struct Memory {
    tables: Vec<Tables>,
    now: usize,
    aim: GAims,
    nodes: Vec<GNode>,
    pos: Vec<GPos>,
    acts: Vec<GAct>,
    table: Vec<Kid>,
    asks: Vec<GAsk>,
}
impl Chip for Memory {
    fn turn_to(&mut self, map: usize) {
        self.now = map;
    }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) {
        (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.table)
    }
    fn tables(&mut self) -> &mut Tables {
        &mut self.tables[self.now]
    }
    fn aims(&mut self) -> &mut GAims {
        &mut self.aim
    }
    fn batch(&self) -> usize {
        1024
    }
    fn clear(&mut self) {}
    fn lists_from(&mut self, _: [u32; SLOTS]) {}
    fn asks(&mut self, slot: usize) -> &mut [GAsk] {
        &mut self.asks[slot * 1024..][..1024]
    }
    fn start(&mut self, _: usize, _: usize) {}
    fn done(&mut self, _: usize, _: f64) -> Result<bool, Lost> {
        Ok(true)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) {
        (&self.asks[slot * 1024..][..1024], &[])
    }
    fn back(&mut self) -> bool {
        true
    }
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

/// where the lists of these answers end in each part of the room for them
fn ends(got: &[GGot], part: usize) -> [usize; SLOTS] {
    let mut e = std::array::from_fn(|p| p * part);
    for g in got.iter().filter(|g| g.result & 255 == 0) {
        for x in 0..2 {
            let p = g.acts[x] as usize / part;
            e[p] = e[p].max((g.acts[x] + g.len[x]) as usize);
        }
    }
    e
}

fn tape<'a>(c: Box<dyn Chip + 'a>, looks: usize) -> Tape<'a> {
    Tape { c, playing: false, got: Vec::new(), at: 0, base: [(0, 0); SLOTS], looks, looked: 0, batches: 0 }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (lines, repeats): (u32, usize) = (a.get(2).map_or(250_000, |v| v.parse().unwrap()), a.get(3).map_or(5, |v| v.parse().unwrap()));
    let set: Vec<(String, String)> = a.get(4).map_or("", |s| s).split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
    let of = |k: &str, or: usize| set.iter().find(|p| p.0 == k).map_or(or, |p| p.1.parse().unwrap());
    let one = set.iter().find(|p| p.0 == "map").map(|p| p.1.clone());
    let maps = ["arena-21", "columns-21", "pillars-21"];
    let wanted: Vec<usize> = (0..3).filter(|m| one.as_ref().is_none_or(|o| maps[*m].starts_with(o.as_str()))).collect();
    let engines = maps.map(Engine::shipped);
    let how = FlowHow { most: of("most", 1024) as u32, walkers: of("walkers", 6) as u32, again: of("again", 0) as u32, together: of("together", 0) as u32, ..FlowHow::with_room(3 * lines / 2 + 20_000) };
    let part = how.max_acts as usize / SLOTS / 8 * 8;
    let file = |m: usize| std::path::Path::new(&a[1]).join(maps[m]);
    let cfg = PvConfig { corner: [2, 2], ..PvConfig::default() };
    let few = of("few", 1) as u32;
    let looks = of("looks", 20);
    // (the tables of shots past a corner take a while, and only the GPU looks at them)
    let record = wanted.iter().any(|m| !file(*m).exists());
    let tables: Vec<Tables> = engines.iter().map(|e| Tables::new(e, record).unwrap()).collect();
    if record {
        let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{}/{m}.json", a[0]))).expect("a network for each map").widened());
        let parts: Vec<_> = nets.iter().zip(tables.iter().cloned()).collect();
        static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let c: Box<dyn Chip + '_> = open(parts.clone(), &how, 1024, false, &NEVER).unwrap_or_else(|why| {
            println!("on this processor: {why}");
            Box::new(Slow::new(parts, &how, 512, 0))
        });
        let mut f = Flow::new(tape(c, looks), &how);
        f.few = few;
        for m in wanted.iter().copied().filter(|m| !file(*m).exists()) {
            // (a position 60 turns in, by turns drawn from the lines of short searches)
            let e = &engines[m];
            let mut s = e.new_match(3);
            let mut rng = Rng::new(1);
            if let Some(d) = set.iter().find(|p| p.0 == "start") {
                use std::io::Read;
                let mut h = [0u64; 2];
                let mut from = std::fs::File::open(std::path::Path::new(&d.1).join(maps[m])).unwrap();
                from.read_exact(bytes_of(&mut h)).unwrap();
                from.read_exact(bytes_of(std::slice::from_mut(&mut s))).unwrap();
            }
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
            (f.chip.at, f.chip.looked) = (0, 0);
            f.plant(m, &s, &cfg).unwrap();
            f.run(lines, None, 3, None).unwrap();
            let n = f.chip.at;
            let got = f.chip.got[..n].to_vec();
            let mut out = std::io::BufWriter::new(std::fs::File::create(file(m).with_extension("new")).unwrap());
            use std::io::Write;
            out.write_all(bytes(&[n as u64, part as u64])).unwrap();
            out.write_all(bytes(&[s])).unwrap();
            out.write_all(bytes(&got)).unwrap();
            let acts = f.chip.tree().2;
            for (p, e) in ends(&got, part).iter().enumerate() {
                out.write_all(bytes(&acts[p * part..*e])).unwrap();
            }
            out.flush().unwrap();
            std::fs::rename(file(m).with_extension("new"), file(m)).unwrap();
        }
    }
    let n = how.max_nodes as usize;
    let c = Memory { tables, now: 0, aim: GAims::default(), nodes: vec![GNode::default(); n], pos: vec![GPos::default(); n], acts: vec![GAct::default(); how.max_acts as usize], table: vec![Kid::default(); buckets(n)], asks: vec![GAsk::default(); SLOTS * 1024] };
    let mut f = Flow::new(tape(Box::new(c), looks), &how);
    f.few = few;
    f.chip.playing = true;
    for m in wanted {
        use std::io::Read;
        let mut from = std::io::BufReader::with_capacity(1 << 22, std::fs::File::open(file(m)).unwrap());
        let (mut head, mut s) = ([0u64; 2], [engines[m].new_match(3)]);
        from.read_exact(bytes_of(&mut head)).unwrap();
        assert_eq!(head[1] as usize, part, "recorded with other LINES");
        from.read_exact(bytes_of(&mut s)).unwrap();
        let mut got = vec![GGot::default(); head[0] as usize];
        from.read_exact(bytes_of(&mut got)).unwrap();
        let ends = ends(&got, part);
        for (p, e) in ends.iter().enumerate() {
            from.read_exact(bytes_of(&mut f.chip.tree().2[p * part..*e])).unwrap();
        }
        f.chip.got = got;
        let mut trees: Vec<u64> = Vec::new();
        let mut seen: Vec<[f64; 2]> = Vec::new();
        for _ in 0..repeats {
            (f.chip.at, f.chip.looked, f.chip.batches) = (0, 0, 0);
            for (p, e) in ends.iter().enumerate() {
                for a in f.chip.tree().2[p * part..*e].iter_mut() {
                    (a.n, a.w) = (0, 0.0);
                }
            }
            f.plant(m, &s[0], &cfg).unwrap();
            let c0 = work();
            f.run(lines, None, 3, None).unwrap();
            let c1 = work();
            let l = f.told().0.lines as f64;
            seen.push([(c1[0] - c0[0]) as f64 / l, (c1[1] - c0[1]) as f64 / l]);
            let n = f.told().1;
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
        }
        seen.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let ((told, n, _), b) = (f.told(), f.chip.batches);
        let l = told.lines as f64;
        println!(
            "{}: {} cycles a line at least, {} in the middle, {} instructions; {:.2} walks a line, {:.2} turns picked, {:.0}% at once, {n} positions, {b} batches of {:.0}; tree {:016x}{}",
            maps[m], seen[0][1] as u32, seen[seen.len() / 2][1] as u32, seen[0][0] as u32, told.walks as f64 / l, told.levels as f64 / l, 100.0 * told.at_once as f64 / l, f.chip.at as f64 / b as f64, trees[0],
            if trees.iter().all(|t| *t == trees[0]) { "" } else { ", NOT THE SAME EVERY TIME" }
        );
    }
}
