//! The trees of many searches in one store, and who plays their lines.
//!
//! A `Forest` has some `Stream`s: each a thread that hands waves (`forest.h`) to its part of the chip, one after another. A tree belongs
//! to one stream for as long as it lives. Its search asks for lines (`Tree::send`) and sleeps; the stream has the tree on the table of
//! every wave until its root has them, and wakes the search. So nobody touches a tree that is on the table of a wave that is out, and
//! the counts in `FTree` and `FNode` are read here only when that is certain.

use std::cell::UnsafeCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::State;
use victris_gpusearch::tree::GAct;
use victris_gpusearch::{GAims, GArea, GPos, GRules, GShot, RawTables, Tables, CAPIN, GF, LISTS, OUT};

pub const LINES_MOST: usize = 8192;
pub const UNIT: usize = 256;
const PAIRS_MOST: usize = 64;
/// networks that the trees of one wave are searched with, at most
pub const NETS: usize = 8;
/// The new boards that a network reads in a wave have their rows in whole tiles of so many (`TILE` in net.metal).
const ROWS: u32 = 16;
/// bytes that a board's numbers take (`GRow`), and what the square root of a distance is counted in there
pub const ROW: usize = 92;
const BELOW: f32 = 316.0;
const STEP: usize = 8;
const KIDS: usize = 4;
const TAIL: usize = 80;
const LISTS_ROOM: usize = 2 * (LISTS / STEP);
/// turns a root's list has room for: `Search::lead` adds some
const ROOT_LIST: usize = 384;
const NONE: u32 = u32::MAX;
const AWAY: u32 = 4;
/// where the numbers of thread groups of the networks' layers begin in `FCount::args`
pub(crate) const LAYERS: usize = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FNode { pub n: u32, pub w: f32, pub v: f32, pub len: u32, pub parent: u32, pub pair: u32, pub at: [u32; 2], pub state: u32, pub grown: u32, pub more: [u32; 2] }
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FTree { pub base: u32, pub pos_at: u32, pub acts_at: u32, pub kids_at: u32, pub rows_at: u32, pub buckets: u32, pub max_nodes: u32, pub max_grown: u32, pub max_acts: u32, pub nodes: u32, pub grown: u32, pub acts: u32, pub full: u32, pub dropped: u32, pub steps: u32, pub net: u32, pub pairs: u32, pub aim: GAims, pub pair: [u32; PAIRS_MOST], pub kid: [u32; PAIRS_MOST] }
impl Default for FTree {
    // (all numbers, 0 each)
    fn default() -> FTree { unsafe { std::mem::zeroed() } }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FPlace { pub slot: u32, pub stop: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FAsk { pub value: u32, pub trees: u32, pub k: u32, pub now: u32, pub c: f32, pub fpu: f32, pub even: f32, pub share: f32, pub ring: u32, pub known_mask: u32, pub reads: u32, pub salt: [u32; NETS], pub from: [u32; NETS] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FCount { pub leaves: u32, pub growing: u32, pub n_leaves: u32, pub n_growing: u32, pub rows: u32, pub had: u32, pub bad: u32, pub begun: u32, pub args: [[u32; 3]; LAYERS + 3 * NETS] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GFresh { pub now: u32, pub n: u32, pub had: u32, pub lists: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GSeen { pub a: u32, pub b: u32, pub row: u32, pub view: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FBoard { pub a: u32, pub b: u32, pub now: u32, pub row: u32 }
pub fn sizes_agree() -> bool {
    use std::mem::size_of as z;
    let own = [z::<GPos>(), z::<GF>(), z::<GShot>(), z::<GArea>(), z::<GRules>(), z::<GAims>(), z::<FNode>(), z::<FTree>(), z::<FAsk>(), z::<FCount>(), z::<FBoard>(), z::<GFresh>(), z::<GSeen>()];
    own.iter().enumerate().all(|(k, s)| size(k as i32) == *s) && [ROW, LISTS, LINES_MOST, LISTS_ROOM, UNIT, PAIRS_MOST, NETS] == [14, 15, 16, 17, 18, 19, 20].map(size)
}
/// bytes of a wave's own memory
pub fn own_bytes() -> usize { size(13) }
/// The sizes of the structs as C++ has them (`fo_sizes` says which).
fn size(which: i32) -> usize { unsafe { fo_sizes(which) as usize } }

/// How a forest is run.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// bytes of the store, and trees in it at once
    pub store: usize,
    pub trees: usize,
    pub streams: usize,
    /// lines that a wave has at most, over all its trees, and those of one tree. (Always so many, also with few trees: what a tree becomes
    /// must not hang on what else is searched meanwhile. A game is the same whenever it is played, which the leak check needs.)
    pub lines: usize,
    pub most: usize,
    /// waves handed over together, and hand-overs out at once
    pub waves: usize,
    pub out: usize,
    /// a tree has at most 1 + share * its lines so far under way
    pub share: f32,
    /// boards whose numbers are kept, by stream: a power of two
    pub ring: usize,
    /// for tests on the processor: threads that share a step
    pub threads: usize,
    /// places for networks, at most `NETS`
    pub nets: usize,
    /// for measuring: one hand-over in so many is played step by step, each timed (0: none). It comes when no other is out.
    pub time: u64,
}
impl Default for How {
    fn default() -> How { How { store: 1 << 30, trees: 2048, streams: 2, lines: 4096, most: 8, waves: 2, out: 2, share: 1.0 / 16.0, ring: 1 << 20, threads: 1, nets: NETS, time: 0 } }
}

/// Positions that a hand-over reads beside the lines' own, at most.
pub const READS_MOST: usize = 2048;
/// What a hand-over is about: the trees, and the positions that somebody wants read (`FAsk::reads` of its first wave), with whose sight and,
/// twice its place (`Nets`), by which network.
/// `nets`: the networks of all of them, a bit each.
pub struct Load<'a> { pub table: &'a [FPlace], pub asked: &'a [GPos], pub views: &'a [u32], pub nets: u32 }

/// What plays the waves: a part of the graphics chip, or the processor.
pub trait Chip: Send {
    /// `asks`: some waves with the same table, one after another. Into place `place`, where nothing is out.
    fn hand(&mut self, place: usize, asks: &[FAsk], load: &Load);
    /// What the network said of the `n` positions that the hand-over in this place had, once that is back: a row of `ROW` bytes each.
    fn told(&self, place: usize, n: usize) -> Vec<u8>;
    /// The oldest hand-over that is out is done. False: it broke.
    fn wait(&mut self) -> bool;
    fn count(&self) -> FCount;
    /// For measuring, with nothing out: the seconds that each step of these waves took by itself.
    fn time(&mut self, _asks: &[FAsk], _load: &Load) -> Vec<f64> { Vec::new() }
    /// Seconds that the chip was busy with these waves so far.
    fn busy(&self) -> f64 { 0.0 }
}
/// Places for the networks that the trees of a forest are searched with, `How::nets` of them.
pub trait Nets: Send + Sync {
    /// `net` goes to a place that no tree and no read uses.
    fn put(&self, place: usize, net: &PvNet) -> Result<(), String>;
}
/// The networks a forest has: whether each place is taken, and the salt of the network there (`FAsk::salt`); how many there ever were.
struct Taken { places: Vec<(bool, u32)>, ever: u32 }
/// A network of a forest, for as long as somebody has this.
pub struct Mind { f: Arc<Forest>, place: usize, salt: u32 }
impl Drop for Mind {
    fn drop(&mut self) { self.f.taken.lock().unwrap().places[self.place].0 = false; }
}
impl Mind {
    /// The forest, searching with this network, for the searches of one thread, all on stream `stream`.
    pub fn plot(self: &Arc<Mind>, stream: usize) -> Plot { Plot { m: self.clone(), stream: stream % self.f.how.streams } }
}
/// Memory that the chip sees too. It lives as long as the program.
#[derive(Clone, Copy)]
pub struct Shared { pub store: *mut u8, pub trees: *mut FTree }
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

/// The stretches of the store that are free, by where they begin, in UNITs.
struct Room { free: BTreeMap<u32, u32>, slots: Vec<u32>, left: u32, least: u32 }
impl Room {
    fn take(&mut self, len: u32) -> Option<u32> {
        let (&at, &has) = self.free.iter().find(|(_, l)| **l >= len)?;
        self.free.remove(&at);
        if has > len { self.free.insert(at + len, has - len); }
        self.left -= len;
        self.least = self.least.min(self.left);
        Some(at)
    }
    fn give(&mut self, mut at: u32, mut len: u32) {
        self.left += len;
        if let Some((&a, &l)) = self.free.range(..at).next_back() {
            if a + l == at { self.free.remove(&a); (at, len) = (a, l + len); }
        }
        if let Some(l) = self.free.remove(&(at + len)) { len += l; }
        self.free.insert(at, len);
    }
}

/// A tree that waits for its lines.
/// (`idle`: how often it came back without one more)
struct Job { net: (usize, u32), slot: u32, stop: u32, had: u32, idle: u32, who: std::thread::Thread, here: Arc<AtomicBool> }
/// Positions that somebody waits to have read.
struct Read { net: (usize, u32), at: Vec<GPos>, views: Vec<u32>, who: std::thread::Thread, here: Arc<AtomicBool>, to: Arc<Mutex<Vec<u8>>> }
#[derive(Default)]
struct Post { jobs: Vec<Job>, reads: Vec<Read>, over: bool }
#[derive(Default)]
struct Inbox { new: Mutex<Post>, more: Condvar }

/// What a stream did so far: waves, lines, hand-overs, trees on their tables; boards the network read, and those it had read lately;
/// positions that did not fit (`GPos::flags`: a shot too many is left out); microseconds with nothing to do, and those that the chip was busy with it; what each step took of the hand-overs that were timed, and
/// the waves of these.
#[derive(Default)]
pub struct Did { pub waves: AtomicU64, pub lines: AtomicU64, pub hands: AtomicU64, pub trees: AtomicU64, pub read: AtomicU64, pub had: AtomicU64, pub idle: AtomicU64, pub busy: AtomicU64, pub bad: AtomicU64, pub steps: Mutex<(u64, Vec<f64>)> }

pub struct Forest { pub how: How, pub tables: Tables, even: f32, shared: Shared, room: Mutex<Room>, inbox: Vec<Arc<Inbox>>, pub did: Vec<Arc<Did>>, pub broke: Arc<AtomicBool>, pub full: AtomicU64, pub dropped: AtomicU64, pub steps: AtomicU64, fill: [AtomicU64; 7], nets: Box<dyn Nets>, taken: Mutex<Taken>, threads: Mutex<Vec<std::thread::JoinHandle<()>>> }

impl Forest {
    /// `chips`: one a stream.
    pub fn open(how: How, tables: Tables, shared: Shared, chips: Vec<Box<dyn Chip>>, nets: Box<dyn Nets>, c: f32, fpu: f32, even: f32) -> Arc<Forest> {
        assert!(sizes_agree(), "a struct is laid out otherwise in C++");
        assert!(how.lines <= LINES_MOST && how.most >= 1 && how.ring.is_power_of_two() && how.ring >= 4 * LINES_MOST && chips.len() == how.streams);
        // (each network's rows begin at a whole tile)
        assert!(how.nets <= NETS && how.lines + NETS * ROWS as usize <= LINES_MOST);
        let units = (how.store / UNIT) as u32;
        let broke = Arc::new(AtomicBool::new(false));
        let (mut inbox, mut did, mut threads) = (Vec::new(), Vec::new(), Vec::new());
        for (i, chip) in chips.into_iter().enumerate() {
            let (box_, d, b) = (Arc::new(Inbox::default()), Arc::new(Did::default()), broke.clone());
            inbox.push(box_.clone());
            did.push(d.clone());
            let ask = FAsk { c, fpu, even, share: how.share, ring: how.ring as u32, known_mask: how.ring as u32 - 1, ..FAsk::default() };
            threads.push(std::thread::Builder::new().name(format!("forest {i}")).spawn(move || run(how, ask, shared, chip, &box_, &d, &b)).unwrap());
        }
        Arc::new(Forest { how, tables, even, shared, room: Mutex::new(Room { free: BTreeMap::from([(0, units)]), slots: (0..how.trees as u32).rev().collect(), left: units, least: units }), inbox, did, broke, full: AtomicU64::new(0), dropped: AtomicU64::new(0), steps: AtomicU64::new(0), fill: Default::default(), nets, taken: Mutex::new(Taken { places: vec![(false, 0); how.nets], ever: 0 }), threads: Mutex::new(threads) })
    }
    fn pack(&self, s: &State) -> Result<GPos, String> {
        let (g, far) = self.tables.packed(s)?;
        if far.is_empty() { Ok(g) } else { Err("a shot along a direction that is not in the table".into()) }
    }
    /// Bytes of the store in use now, and the most there ever were.
    pub fn used(&self) -> [usize; 2] {
        let r = self.room.lock().unwrap();
        [r.left, r.least].map(|l| self.how.store - l as usize * UNIT)
    }
    /// What it did so far, in a line: of its streams together. `last` is what this said before, `secs` how long ago.
    pub fn say(&self, last: &mut [u64; 7], secs: f64) -> String {
        // (`FCount::bad`)
        let odd = |at: u32, of: u64| self.did.iter().map(|d| d.bad.load(Ordering::Relaxed) >> at & of).sum::<u64>();
        let sum = |f: &dyn Fn(&Did) -> &AtomicU64| self.did.iter().map(|d| f(d).load(Ordering::Relaxed)).sum::<u64>();
        let now = [sum(&|d| &d.lines), sum(&|d| &d.waves), sum(&|d| &d.trees), sum(&|d| &d.read), sum(&|d| &d.had), sum(&|d| &d.busy), sum(&|d| &d.idle)];
        let d: Vec<f64> = now.iter().zip(&*last).map(|(a, b)| (a - b) as f64).collect();
        *last = now;
        let f = |k: usize| self.fill[k].load(Ordering::Relaxed) as f64;
        let (fill, room) = (|k: usize| 100.0 * f(k) / f(k + 1).max(1.0), |k: usize| f(k + 1) / f(6).max(1.0));
        let mut s = format!("{:.0} lines a second, {:.0} waves, {:.0} lines and {:.0} trees each, {:.2} boards read a line ({:.0}% known), chip busy {:.0}% (streams added up), streams without work {:.0}%; store {} MB, at most {}; full {}, did not fit {} shots, {} frosts, {} too far, dropped {} of {} steps; of a tree's room used {:.0}% of {:.0} positions, {:.0}% of {:.0} with lists, {:.0}% of {:.0} for the lists",
            d[0] / secs, d[1] / secs, d[0] / d[1].max(1.0), d[2] * self.how.waves as f64 / d[1].max(1.0), d[3] / d[0].max(1.0), 100.0 * d[4] / (d[3] + d[4]).max(1.0), d[5] / secs / 1e4, d[6] / secs / 1e4 / self.how.streams as f64,
            self.used()[0] >> 20, self.used()[1] >> 20, self.full.load(Ordering::Relaxed), odd(0, 0xffff), odd(16, 0xff), odd(24, 0xff), self.dropped.load(Ordering::Relaxed), self.steps.load(Ordering::Relaxed), fill(0), room(0), fill(2), room(2), fill(4), room(4));
        for d in &self.did {
            let t = d.steps.lock().unwrap();
            if t.0 > 0 {
                s += &format!("; us a wave by step, {} timed:{}", t.0, t.1.iter().map(|v| format!(" {:.0}", v * 1e6 / t.0 as f64)).collect::<String>());
            }
        }
        s
    }
    /// The streams end once nothing waits.
    pub fn close(&self) {
        for i in &self.inbox {
            i.new.lock().unwrap().over = true;
            i.more.notify_all();
        }
        for t in self.threads.lock().unwrap().drain(..) { let _ = t.join(); }
    }
    /// A network for searches here. While all places are taken this waits until the searches with one of them have ended.
    pub fn mind(self: &Arc<Forest>, net: &PvNet) -> Result<Arc<Mind>, String> {
        let mut tries = 0;
        let (place, salt) = loop {
            let mut t = self.taken.lock().unwrap();
            if let Some(i) = t.places.iter().position(|p| !p.0) {
                let salt = t.ever.wrapping_mul(0x9e37_79b9);
                t.ever += 1;
                t.places[i] = (true, salt);
                break (i, salt);
            }
            drop(t);
            tries += 1;
            if tries == 200 { eprintln!("forest: a new network waits, all {} places are taken", self.how.nets); }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        let m = Arc::new(Mind { f: self.clone(), place, salt });
        self.nets.put(place, net)?;
        Ok(m)
    }

    /// A stretch and a number for a tree with room for so much, searched as `like` is. Waits until others give some back.
    fn make(&self, nodes: usize, grown: usize, acts: usize, like: &FTree) -> (u32, u32, FTree) {
        let units = |bytes: usize| bytes.div_ceil(UNIT) as u32;
        let buckets = (nodes * 3 / 2).div_ceil(KIDS);
        let parts = [units(nodes * size_of::<FNode>()), units(grown * size_of::<GPos>()), units(acts * STEP * size_of::<GAct>()), units(buckets * KIDS * 16), units(nodes * 2 * ROW)];
        let len: u32 = parts.iter().sum();
        assert!(len as usize * UNIT <= self.how.store / 2, "the store is too small for a tree of {nodes} positions");
        let mut tries = 0;
        let (base, slot) = loop {
            let mut r = self.room.lock().unwrap();
            if !r.slots.is_empty() {
                if let Some(at) = r.take(len) { break (at, r.slots.pop().unwrap()); }
            }
            drop(r);
            tries += 1;
            if tries == 1000 { eprintln!("forest: no room for a tree of {} KB since a second", len as usize * UNIT / 1024); }
            assert!(tries < 60_000, "the store of {} MB is full, and nobody gives anything back", self.how.store >> 20);
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        let at = [0, 1, 2, 3].map(|k| parts[..=k].iter().sum::<u32>());
        let t = FTree { base, pos_at: at[0], acts_at: at[1], kids_at: at[2], rows_at: at[3], buckets: buckets as u32, max_nodes: nodes as u32, max_grown: grown as u32, max_acts: acts as u32, net: like.net, aim: like.aim, ..FTree::default() };
        unsafe { std::ptr::write_bytes(self.shared.store.add((base + at[2]) as usize * UNIT), 0, buckets * KIDS * 16) };
        (slot, len, t)
    }
    fn free(&self, slot: u32, at: u32, len: u32) {
        let mut r = self.room.lock().unwrap();
        r.slots.push(slot);
        r.give(at, len);
    }
}

/// A forest and a network of it for one thread's searches.
pub struct Plot { m: Arc<Mind>, stream: usize }

/// Room that lines need: up to three of five make a position's lists. Those of a position begin with two STEPs, and few ever get the other
/// 6 to 11: on the whole it was 1.2 STEPs a line. A tree that needs more gets it (`Tree::here`). A wave gives a tree lines only where all
/// `most` of them find room, whatever they need, so that much is always there beyond them: a tree without it would ask for ever.
fn room_for(lines: usize, most: usize) -> [usize; 3] { [lines + most.max(64), lines * 3 / 5 + most.max(64), lines * 3 / 2 + most.max(8) * LISTS_ROOM] }

impl Plot {
    /// A new tree: its root, what may be aimed at in it, the root's value for fighter 0 and both fighters' turns there with their shares. `lines`: how many it will
    /// have, about. None: the position does not fit the kernels, or the chip broke.
    pub fn plant(&self, root: &State, aims: GAims, v: f32, acts: [&[GAct]; 2], lines: u32) -> Option<Tree> {
        let f = &self.m.f;
        if f.broke.load(Ordering::Relaxed) { return None; }
        let pos = f.pack(root).map_err(|e| eprintln!("forest: {e}")).ok()?;
        let [nodes, grown, room] = room_for(lines as usize, f.how.most);
        let like = FTree { net: self.m.place as u32, aim: aims, ..FTree::default() };
        let (slot, len, t) = f.make(nodes, grown, room + 1 + 2 * ROOT_LIST / STEP, &like);
        let mut tree = Tree { m: self.m.clone(), f: f.clone(), stream: self.stream, slot, len, t, here: Arc::new(AtomicBool::new(true)), stop: 0, pairs: Vec::new() };
        unsafe {
            *tree.node(0) = FNode { v, parent: NONE, at: [1, 1 + (ROOT_LIST / STEP) as u32], more: [2, 2 + (ROOT_LIST / STEP) as u32], grown: 1, ..FNode::default() };
            *tree.pos(0) = pos;
        }
        (tree.t.nodes, tree.t.grown, tree.t.acts) = (1, 1, 1 + 2 * (ROOT_LIST / STEP) as u32);
        tree.store();
        tree.relist(acts);
        Some(tree)
    }
    /// What the network says of the kinds of turn at these positions, as the fighter named with each sees them. None: one does not fit, or they are too many.
    pub fn read(&self, at: &[(State, usize)]) -> Option<Vec<[f32; CLASSES]>> {
        let f = &self.m.f;
        let pos: Vec<GPos> = at.iter().map(|(s, _)| f.pack(s).ok()).collect::<Option<_>>()?;
        if pos.is_empty() || pos.len() > READS_MOST { return None; }
        let (here, to) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::new())));
        let b = &f.inbox[self.stream];
        b.new.lock().unwrap().reads.push(Read { net: (self.m.place, self.m.salt), at: pos, views: at.iter().map(|a| a.1 as u32 | (self.m.place as u32) << 1).collect(), who: std::thread::current(), here: here.clone(), to: to.clone() });
        b.more.notify_one();
        while !here.load(Ordering::Acquire) { std::thread::park(); }
        assert!(!f.broke.load(Ordering::Relaxed), "the chip broke");
        let rows = to.lock().unwrap();
        Some(rows.chunks_exact(ROW).map(said_in).collect())
    }
}

/// The turns of fighter `x`'s list that have their room at a position with lists.
fn there(d: &FNode, x: usize) -> usize {
    let l = (d.len >> (16 * x) & 0xffff) as usize;
    if d.more[x] == 0 { l.min(STEP) } else { l }
}
/// What a row (`GRow` in tree.h) says of the kinds of turn: how far each lies below the likeliest.
fn said_in(row: &[u8]) -> [f32; CLASSES] { std::array::from_fn(|k| -(((row[4 + k] as u32) << 2 | row[4 + CLASSES + k / 4] as u32 >> (2 * (k % 4)) & 3) as f32 / BELOW).powi(2)) }

/// A tree in the store. `t` says where it is; what it holds is counted in the store's own copy.
pub struct Tree { m: Arc<Mind>, f: Arc<Forest>, stream: usize, slot: u32, len: u32, t: FTree, here: Arc<AtomicBool>, stop: u32, pairs: Vec<u32> }
impl Tree {
    fn part(&self, at: u32) -> *mut u8 { unsafe { self.f.shared.store.add((self.t.base + at) as usize * UNIT) } }
    unsafe fn node(&self, i: usize) -> *mut FNode { (self.part(0) as *mut FNode).add(i) }
    unsafe fn pos(&self, i: usize) -> *mut GPos { (self.part(self.t.pos_at) as *mut GPos).add(i) }
    unsafe fn acts(&self, at: u32) -> *mut GAct { (self.part(self.t.acts_at) as *mut GAct).add(at as usize * STEP) }
    unsafe fn rows(&self, i: usize) -> *mut u8 { self.part(self.t.rows_at).add(i * 2 * ROW) }
    fn store(&self) { unsafe { *self.f.shared.trees.add(self.slot as usize) = self.t } }
    fn load(&mut self) { self.t = unsafe { std::ptr::read_volatile(self.f.shared.trees.add(self.slot as usize)) } }
    /// A new child in the table.
    unsafe fn add_kid(&self, node: u32, pair: u32, id: u32) {
        let kids = self.part(self.t.kids_at) as *mut [u32; 4];
        let mut h = (key_of(node, pair) as u64 * self.t.buckets as u64 >> 32) as usize;
        loop {
            for k in 0..KIDS {
                let e = kids.add(h * KIDS + k);
                if (*e)[0] == 0 {
                    *e = [node + 1, pair, id + 1, 0];
                    return;
                }
            }
            h = if h + 1 < self.t.buckets as usize { h + 1 } else { 0 };
        }
    }
    /// The position `start` and what is under it, moved to a new stretch with room for `lines` more, in the order that they came in.
    unsafe fn moved(&self, start: u32, lines: usize) -> Tree {
        let old = std::slice::from_raw_parts(self.node(0), self.t.nodes as usize);
        let mut new_of = vec![NONE; old.len()];
        let (mut nodes, mut grown, mut acts) = (0, 0, 0);
        for i in start as usize..old.len() {
            if i == start as usize || (old[i].parent != NONE && new_of[old[i].parent as usize] != NONE) {
                new_of[i] = nodes;
                nodes += 1;
                grown += (old[i].grown != 0) as usize;
                if old[i].at[0] != 0 { acts += [0, 1].map(|x| there(&old[i], x).div_ceil(STEP)).iter().sum::<usize>(); }
            }
        }
        let [n, g, a] = room_for(lines, self.f.how.most);
        let (slot, len, t) = self.f.make(nodes as usize + n, grown + g, acts + a + 1 + 2 * ROOT_LIST / STEP, &self.t);
        let mut to = Tree { m: self.m.clone(), f: self.f.clone(), stream: self.stream, slot, len, t, here: self.here.clone(), stop: 0, pairs: Vec::new() };
        let (mut g, mut a) = (0u32, 1u32);
        for i in start as usize..old.len() {
            let id = new_of[i];
            if id == NONE { continue; }
            let mut d = old[i];
            debug_assert!(d.state != AWAY);
            if d.grown != 0 {
                *to.pos(g as usize) = *self.pos(d.grown as usize - 1);
                g += 1;
                d.grown = g;
            }
            if d.at[0] != 0 {
                for x in 0..2 {
                    let l = there(&d, x);
                    std::ptr::copy_nonoverlapping(self.acts(d.at[x]), to.acts(a), l.min(STEP));
                    if l > STEP { std::ptr::copy_nonoverlapping(self.acts(d.more[x]), to.acts(a + 1), l - STEP); }
                    d.at[x] = a;
                    d.more[x] = if l > STEP || id == 0 { a + 1 } else { 0 };
                    a += if id == 0 { ROOT_LIST / STEP } else { l.div_ceil(STEP) } as u32;
                }
            }
            if d.more.contains(&0) { std::ptr::copy_nonoverlapping(self.rows(i), to.rows(id as usize), 2 * ROW); }
            if id == 0 { (d.parent, d.pair) = (NONE, 0) } else {
                d.parent = new_of[d.parent as usize];
                to.add_kid(d.parent, d.pair, id);
            }
            *to.node(id as usize) = d;
        }
        (to.t.nodes, to.t.grown, to.t.acts, to.t.steps, to.t.dropped) = (nodes, g, a, self.t.steps, self.t.dropped);
        to.store();
        to
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        while !self.here.load(Ordering::Acquire) { std::thread::park(); }
        self.f.free(self.slot, self.t.base, self.len);
    }
}
impl Tree {
    /// Asks for lines until the root has `stop`. Nothing else may be done with the tree until `here` says that it has them.
    pub fn send(&mut self, stop: u32) {
        self.stop = stop;
        self.here.store(false, Ordering::Release);
        let b = &self.f.inbox[self.stream];
        b.new.lock().unwrap().jobs.push(Job { net: (self.m.place, self.m.salt), slot: self.slot, stop, had: unsafe { (*self.node(0)).n }, idle: 0, who: std::thread::current(), here: self.here.clone() });
        b.more.notify_one();
    }
    /// The same, where every line begins with one of these pairs of turns (their places in the lists, fighter 0's << 16 | fighter 1's): always the one with the fewest.
    pub fn send_pairs(&mut self, pairs: &[u32], stop: u32) {
        assert!(!pairs.is_empty() && pairs.len() <= PAIRS_MOST, "{} pairs", pairs.len());
        self.pairs = pairs.to_vec();
        self.t.pairs = pairs.len() as u32;
        self.t.pair[..pairs.len()].copy_from_slice(pairs);
        self.t.kid = [0; PAIRS_MOST];
        let all = unsafe { std::slice::from_raw_parts(self.node(0), self.t.nodes as usize) };
        for (i, d) in all.iter().enumerate().filter(|(_, d)| d.parent == 0) {
            if let Some(k) = pairs.iter().position(|p| *p == d.pair) { self.t.kid[k] = i as u32 + 1; }
        }
        self.store();
        self.send(stop);
    }
    /// Whether it has its lines. (If not, it may have moved to where there is room, and goes on.) The thread is unparked when it is worth another look.
    pub fn here(&mut self) -> bool {
        if !self.here.load(Ordering::Acquire) { return false; }
        self.load();
        let n = unsafe { (*self.node(0)).n };
        assert!(!self.f.broke.load(Ordering::Relaxed), "the chip broke");
        if n >= self.stop {
            if self.t.pairs > 0 {
                self.t.pairs = 0;
                self.pairs.clear();
                self.store();
            }
            return true;
        }
        // it had no room left
        self.f.full.fetch_add(1, Ordering::Relaxed);
        let (stop, pairs) = (self.stop, std::mem::take(&mut self.pairs));
        // (the pairs' lines may be more than the move had, and the tree goes again with the next tick: only what they need)
        let left = (stop - n) as usize;
        *self = unsafe { self.moved(0, if pairs.is_empty() { left * 3 / 2 } else { left } + 512) };
        if pairs.is_empty() { self.send(stop) } else { self.send_pairs(&pairs, stop) }
        false
    }
    /// Waits until it has them.
    pub fn wait(&mut self) {
        while !self.here() { std::thread::park(); }
    }
    /// The root's lines, their results for fighter 0 added up, its value, and both fighters' turns there.
    pub fn root(&self) -> (u32, f32, f32, [Vec<GAct>; 2]) {
        unsafe {
            let d = *self.node(0);
            (d.n, d.w, d.v, [0, 1].map(|x| std::slice::from_raw_parts(self.acts(d.at[x]), (d.len >> (16 * x) & 0xffff) as usize).to_vec()))
        }
    }
    /// Other lists for the root, with other shares and turns that come after those it had.
    pub fn relist(&mut self, acts: [&[GAct]; 2]) {
        unsafe {
            let d = self.node(0);
            for x in 0..2 {
                assert!(acts[x].len() <= ROOT_LIST, "{} turns at a root", acts[x].len());
                std::ptr::copy_nonoverlapping(acts[x].as_ptr(), self.acts((*d).at[x]), acts[x].len());
            }
            (*d).len = acts[0].len() as u32 | (acts[1].len() as u32) << 16;
        }
    }
    /// The pairs of the root's turns that were tried and don't end the game: which, the mean result, and the lines.
    pub fn cells(&self) -> Vec<(u32, f32, u32)> {
        let all = unsafe { std::slice::from_raw_parts(self.node(0), self.t.nodes as usize) };
        all.iter().filter(|d| d.parent == 0 && d.state == 0).map(|d| (d.pair, (d.v + d.w) / (1 + d.n) as f32, 1 + d.n)).collect()
    }
    /// The position that this pair of turns leads to becomes the root, with all that is under it and room for `lines` more. Its lists are whole, with the shares that a
    /// position further down has (`PvConfig::even`). false, and nothing changed: no two lines came there.
    pub fn step(&mut self, pair: u32, lines: u32) -> bool {
        unsafe {
            let all = std::slice::from_raw_parts(self.node(0), self.t.nodes as usize);
            let Some(id) = all.iter().position(|d| d.parent == 0 && d.pair == pair && d.at[0] != 0) else { return false };
            self.f.dropped.fetch_add(self.t.dropped as u64, Ordering::Relaxed);
            self.f.steps.fetch_add(self.t.steps as u64, Ordering::Relaxed);
            let t = &self.t;
            for (a, v) in self.f.fill.iter().zip([t.nodes, t.max_nodes, t.grown, t.max_grown, t.acts, t.max_acts, 1]) { a.fetch_add(v as u64, Ordering::Relaxed); }
            let d = all[id];
            // (a list that has only its first turns yet is made anew from what the network said, and these keep their lines)
            let whole = [0, 1].map(|x| {
                let first = std::slice::from_raw_parts(self.acts(d.at[x]), STEP.min(there(&d, x)));
                if there(&d, x) == (d.len >> (16 * x) & 0xffff) as usize {
                    return if d.more[x] == 0 { first.to_vec() } else { [first, std::slice::from_raw_parts(self.acts(d.more[x]), there(&d, x) - STEP)].concat() };
                }
                let (mut code, mut prior) = ([0; LISTS], [0.0; LISTS]);
                let n = fo_list(&self.f.tables.raw(), self.pos(d.grown as usize - 1), x as u32, &self.t.aim, self.rows(id).add(x * ROW), self.f.even, code.as_mut_ptr(), prior.as_mut_ptr()) as usize;
                let mut l: Vec<GAct> = code[..n].iter().zip(prior).map(|(c, prior)| GAct { code: *c, prior, ..GAct::default() }).collect();
                for a in first {
                    let to = l.iter_mut().find(|t| t.code == a.code).expect("a turn that is not on the list");
                    (to.n, to.w) = (a.n, a.w);
                }
                l
            });
            let mut to = self.moved(id as u32, lines as usize);
            (to.t.steps, to.t.dropped) = (0, 0);
            to.store();
            *self = to;
            self.relist([&whole[0], &whole[1]]);
        }
        true
    }
}
/// `key_of` in `tree.h`.
fn key_of(node: u32, pair: u32) -> u32 {
    let mix = |mut h: u32| {
        h ^= h >> 16;
        h = h.wrapping_mul(0x7feb_352d);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846c_a68b);
        h ^ h >> 16
    };
    mix(node.wrapping_mul(0x9e37_79b9) ^ mix(pair))
}

/// A stream: waves over the trees that wait, until it is told to end.
fn run(how: How, base: FAsk, at: Shared, mut chip: Box<dyn Chip>, inbox: &Inbox, did: &Did, broke: &AtomicBool) {
    let lines_of = |slot: u32| unsafe {
        let t = at.trees.add(slot as usize);
        (std::ptr::read_volatile(&(*(at.store.add((*t).base as usize * UNIT) as *const FNode)).n), std::ptr::read_volatile(&(*t).full) != 0)
    };
    // `had`: the lines a tree had when that was last read, which is when no wave that is out has it. By tree: the lines handed over since
    // then, at most, and the hand-overs that are out with it
    let mut jobs: Vec<Job> = Vec::new();
    let mut under: Vec<(u32, u32)> = vec![(0, 0); how.trees];
    let mut out: VecDeque<(usize, Vec<FPlace>, Vec<Read>)> = VecDeque::new();
    let mut asking: VecDeque<Read> = VecDeque::new();
    let (mut now, mut turn, mut stepped, mut seen) = (0u32, 0usize, false, (0u32, 0u32));
    // the tree that the next table begins with; by network, its salt
    let (mut from, mut salt) = (0, [0; NETS]);
    loop {
        {
            let mut q = inbox.new.lock().unwrap();
            while q.jobs.is_empty() && q.reads.is_empty() && jobs.is_empty() && asking.is_empty() && out.is_empty() {
                if q.over { return; }
                let t = std::time::Instant::now();
                q = inbox.more.wait(q).unwrap();
                did.idle.fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
            }
            jobs.append(&mut q.jobs);
            asking.extend(q.reads.drain(..));
        }
        let timed = how.time > 0 && turn as u64 % how.time == how.time - 1;
        if out.len() < how.out && (!timed || out.is_empty()) {
            // those that will not have their lines from what is out already, by turns if there are more than a wave holds
            let want: Vec<usize> = (0..jobs.len()).filter(|i| jobs[*i].had + under[jobs[*i].slot as usize].0 < jobs[*i].stop).collect();
            if !want.is_empty() || !asking.is_empty() {
                // Games with an old network end while others have begun with the new one: trees of all are on one table.
                let k = how.most;
                let trees = want.len().min(how.lines / k);
                let table: Vec<&Job> = (0..trees).map(|i| &jobs[want[(from + i) % want.len()]]).collect();
                from = if trees < want.len() { (from + trees) % want.len() } else { 0 };
                let (mut reads, mut n) = (Vec::new(), 0);
                while asking.front().is_some_and(|r| n + r.at.len() <= READS_MOST.min(LINES_MOST - trees * k)) {
                    let r = asking.pop_front().unwrap();
                    n += r.at.len();
                    reads.push(r);
                }
                // by network: the boards it can be asked about in one of these waves
                let mut most = [0; NETS];
                table.iter().map(|j| (j.net, 2 * k)).chain(reads.iter().map(|r| (r.net, r.at.len()))).for_each(|((net, s), boards)| (most[net], salt[net]) = (most[net] + boards as u32, s));
                let mut rows = 0;
                let first = most.map(|m| { let at = rows; rows += m.next_multiple_of(ROWS); at });
                let (asked, views): (Vec<GPos>, Vec<u32>) = (reads.iter().flat_map(|r| r.at.iter().copied()).collect(), reads.iter().flat_map(|r| r.views.iter().copied()).collect());
                let nets = (0..NETS).filter(|q| most[*q] > 0).fold(0, |b, q| b | 1 << q);
                let load = |table| Load { table, asked: &asked, views: &views, nets };
                let waves = if trees > 0 { how.waves } else { 1 };
                let table: Vec<FPlace> = table.iter().map(|j| FPlace { slot: j.slot, stop: j.stop }).collect();
                let each = (k * how.waves) as u32;
                table.iter().for_each(|p| { let u = &mut under[p.slot as usize]; *u = (u.0 + each, u.1 + 1); });
                let asks: Vec<FAsk> = (0..waves).map(|w| { now = if now == u32::MAX { 1 } else { now + 1 }; FAsk { trees: trees as u32, k: k as u32, now, reads: if w == 0 { n as u32 } else { 0 }, salt, from: first, ..base } }).collect();
                if timed {
                    let t = chip.time(&asks, &load(&table));
                    let mut s = did.steps.lock().unwrap();
                    s.0 += waves as u64;
                    s.1.resize(t.len(), 0.0);
                    s.1.iter_mut().zip(&t).for_each(|(a, b)| *a += b);
                } else {
                    chip.hand(turn % how.out, &asks, &load(&table));
                }
                stepped = timed;
                out.push_back((turn % how.out, table, reads));
                turn += 1;
                did.waves.fetch_add(waves as u64, Ordering::Relaxed);
                did.hands.fetch_add(1, Ordering::Relaxed);
                did.trees.fetch_add(trees as u64, Ordering::Relaxed);
                if !timed { continue; }
            }
        }
        let Some((place, done, reads)) = out.pop_front() else { continue };
        if !std::mem::take(&mut stepped) && !chip.wait() {
            // (nothing can be trusted any more: every search that waits, now or later, is told so)
            broke.store(true, Ordering::SeqCst);
        }
        let c = chip.count();
        did.read.fetch_add(c.rows.wrapping_sub(seen.0) as u64, Ordering::Relaxed);
        did.had.fetch_add(c.had.wrapping_sub(seen.1) as u64, Ordering::Relaxed);
        seen = (c.rows, c.had);
        did.bad.store(c.bad as u64, Ordering::Relaxed);
        did.busy.store((chip.busy() * 1e6) as u64, Ordering::Relaxed);
        done.iter().for_each(|p| under[p.slot as usize].1 -= 1);
        let lost = broke.load(Ordering::Relaxed);
        if !reads.is_empty() {
            let rows = chip.told(place, reads.iter().map(|r| r.at.len()).sum());
            let mut rows = &rows[..];
            for r in reads {
                let (mine, rest) = rows.split_at(r.at.len() * ROW);
                rows = rest;
                *r.to.lock().unwrap() = mine.to_vec();
                r.here.store(true, Ordering::Release);
                r.who.unpark();
            }
        }
        if lost {
            // (those that are not handed over yet neither)
            for r in asking.drain(..) {
                r.here.store(true, Ordering::Release);
                r.who.unpark();
            }
        }
        jobs.retain_mut(|j| {
            let u = &mut under[j.slot as usize];
            if u.1 > 0 && !lost {
                return true;
            }
            u.0 = 0;
            let (n, full) = lines_of(j.slot);
            did.lines.fetch_add(n.wrapping_sub(j.had) as u64, Ordering::Relaxed);
            j.idle = if n == j.had { j.idle + 1 } else { 0 };
            if j.idle == 1000 {
                eprintln!("forest: a tree stands still at {n} lines of {}: {:?}", j.stop, unsafe { *at.trees.add(j.slot as usize) });
                broke.store(true, Ordering::SeqCst);
            }
            j.had = n;
            if n < j.stop && !full && !lost { return true; }
            j.here.store(true, Ordering::Release);
            j.who.unpark();
            false
        });
    }
}

// ---------------------------------------------------------------- on the processor

extern "C" {
    fn fo_sizes(k: i32) -> u32;
    fn fo_list(t: *const RawTables, s: *const GPos, x: u32, aim: *const GAims, row: *const u8, even: f32, code: *mut u32, prior: *mut f32) -> u32;
    fn fo_down(t: *const RawTables, at: *const RawAt, ask: *const FAsk, threads: u32);
    fn fo_up(at: *const RawAt, ask: *const FAsk, out: *const f32, threads: u32);
}
#[repr(C)]
struct RawAt { count: *mut FCount, fresh: *mut GFresh, seen: *mut GSeen, store: *mut u8, trees: *mut FTree, table: *const FPlace, ring: *mut u8, boards: *mut FBoard, asked: *const GPos, views: *const u32, answers: *mut u8, own: *mut u8, idx: *mut u16, val: *mut f32, cnt: *mut u16 }
unsafe impl Send for RawAt {}

/// The networks, where the waves are played on the processor.
type Known = Arc<Mutex<Vec<Option<Arc<PvNet>>>>>;
impl Nets for Known {
    fn put(&self, place: usize, net: &PvNet) -> Result<(), String> {
        self.lock().unwrap()[place] = Some(Arc::new(net.widened()));
        Ok(())
    }
}
/// The waves on the processor, for tests on any machine.
struct Alone { t: Tables, nets: Known, now: Vec<Option<Arc<PvNet>>>, at: RawAt, _held: Held, threads: u32, back: usize, answers: Vec<Vec<u32>> }
struct Held { _count: Box<UnsafeCell<FCount>>, _fresh: Box<UnsafeCell<[GFresh; NETS]>>, _seen: Vec<GSeen>, _ring: Vec<u32>, _boards: Vec<FBoard>, _own: Vec<u64>, _idx: Vec<u16>, _val: Vec<f32>, _cnt: Vec<u16> }
unsafe impl Send for Held {}
impl Alone {
    fn new(t: &Tables, nets: Known, shared: Shared, how: &How) -> Alone {
        let views = 2 * LINES_MOST;
        let mut h = Held { _count: Default::default(), _fresh: Default::default(), _seen: vec![GSeen::default(); views], _ring: vec![0; how.ring * ROW / 4], _boards: vec![FBoard::default(); how.ring], _own: vec![0; own_bytes() / 8 + 1], _idx: vec![0; views * CAPIN], _val: vec![0.0; views * CAPIN], _cnt: vec![0; views] };
        let at = RawAt { count: h._count.get(), fresh: h._fresh.get() as *mut GFresh, seen: h._seen.as_mut_ptr(), store: shared.store, trees: shared.trees, table: std::ptr::null(), ring: h._ring.as_mut_ptr() as *mut u8, boards: h._boards.as_mut_ptr(), asked: std::ptr::null(), views: std::ptr::null(), answers: std::ptr::null_mut(), own: h._own.as_mut_ptr() as *mut u8, idx: h._idx.as_mut_ptr(), val: h._val.as_mut_ptr(), cnt: h._cnt.as_mut_ptr() };
        Alone { t: t.clone(), nets, now: Vec::new(), at, _held: h, threads: how.threads as u32, back: 0, answers: vec![Vec::new(); how.out] }
    }
    /// The networks read the boards that are new.
    fn read(&self, ask: &FAsk) -> Vec<f32> {
        let new = unsafe { *(self.at.fresh as *const [GFresh; NETS]) };
        let rows: Vec<(usize, usize)> = (0..NETS).flat_map(|q| (0..new[q].n as usize).map(move |r| (q, ask.from[q] as usize + r))).collect();
        let mut out = vec![0.0f32; rows.last().map_or(1, |r| r.1 + 1) * OUT];
        let next = AtomicUsize::new(0);
        struct To(*mut f32, *const GSeen, *const u16, *const f32, *const u16);
        unsafe impl Sync for To {}
        let to = To(out.as_mut_ptr(), self.at.seen, self.at.idx, self.at.val, self.at.cnt);
        let nets = &self.now;
        let work = || {
            let to = &to;
            let (mut x, mut p) = (Inputs::default(), Pass::default());
            while let Some(&(q, r)) = rows.get(next.fetch_add(1, Ordering::Relaxed)) {
                let net = nets[q].as_ref().unwrap();
                unsafe {
                    let v = (*to.1.add(r)).view as usize;
                    let k = *to.4.add(v) as usize;
                    x.idx[..k].copy_from_slice(std::slice::from_raw_parts(to.2.add(v * CAPIN), k));
                    x.val[..k].copy_from_slice(std::slice::from_raw_parts(to.3.add(v * CAPIN), k));
                    (x.n, x.n0, x.n1, x.n2) = (k, k, k, k);
                    net.forward(&x, &mut p);
                    let o = std::slice::from_raw_parts_mut(to.0.add(r * OUT), OUT);
                    o[0] = p.g;
                    o[1..=CLASSES].copy_from_slice(&p.logits);
                }
            }
        };
        std::thread::scope(|s| { for _ in 1..self.threads { s.spawn(work); } work(); });
        out
    }
}
impl Chip for Alone {
    fn hand(&mut self, place: usize, asks: &[FAsk], load: &Load) {
        self.now = self.nets.lock().unwrap().clone();
        (self.at.table, self.at.asked, self.at.views) = (load.table.as_ptr(), load.asked.as_ptr(), load.views.as_ptr());
        self.answers[place].resize(load.asked.len() * ROW / 4, 0);
        self.at.answers = self.answers[place].as_mut_ptr() as *mut u8;
        for a in asks {
            unsafe {
                fo_down(&self.t.raw(), &self.at, a, self.threads);
                let out = self.read(a);
                fo_up(&self.at, a, out.as_ptr(), self.threads);
            }
        }
        self.back += 1;
    }
    fn wait(&mut self) -> bool {
        self.back -= 1;
        true
    }
    fn told(&self, place: usize, n: usize) -> Vec<u8> { unsafe { std::slice::from_raw_parts(self.answers[place].as_ptr() as *const u8, n * ROW) }.to_vec() }
    fn count(&self) -> FCount { unsafe { *self.at.count } }
}
/// A forest on the processor. The numbers are the search's own (`PvConfig::c`, `fpu`, `even`).
pub fn alone(how: How, mut tables: Tables, c: f32, fpu: f32, even: f32) -> Arc<Forest> {
    let nets: Known = Arc::new(Mutex::new(vec![None; how.nets]));
    tables.told = true;
    let store = vec![0u64; how.store / 8].leak().as_mut_ptr() as *mut u8;
    let trees = vec![FTree::default(); how.trees].leak().as_mut_ptr();
    let shared = Shared { store, trees };
    let chips = (0..how.streams).map(|_| Box::new(Alone::new(&tables, nets.clone(), shared, &how)) as Box<dyn Chip>).collect();
    Forest::open(how, tables, shared, chips, Box::new(nets), c, fpu, even)
}
const _: () = assert!(TAIL == 80);
