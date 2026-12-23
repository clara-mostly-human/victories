//! The learned search in waves (`wave.h`): the GPU goes down the tree itself, thousands of lines at once, and works out what they
//! come to. The processor hands waves over, moves the tree together when the store is full, and reads the root.
//! `Waves` runs on any `Sea`: the GPU (`gpu`), or this processor (`Slow`), with the same functions.

use crate::flow::{Lost, Not};
use crate::share::{Part, Purse, Share, SHARE};
use crate::tops::{self, Tops, Tree};
use crate::tree::{can_be, spoilt, GAct, NONE};
use crate::*;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{self, aims_of, earned, lead_turns, widen, Act, Onward, PvConfig, Rng};
use victris_engine::RawTurn;

/// Most lines of a wave.
pub const WMAX: usize = 1 << WAVE_BITS;
/// ... and those it may begin with: many find no room on their way.
pub const WIDEST: usize = 4 * WMAX;
pub(crate) const WAVE_BITS: usize = 13;
pub const ACT_STEP: usize = 8;
const NODE_BITS: u32 = 23;
const KIDS: usize = 4;
/// Steps in which positions with several lines are gone through, at most, and all steps that find their own number of items.
pub(crate) const LEVELS: usize = 32;
pub(crate) const STEPS: usize = 10 + LEVELS;
/// The Neural Engine's places, the boards of each, and how many of them a wave fills or empties at most.
pub const PLACES: usize = 32;
pub const PLACE_VIEWS: usize = 512;
pub const PLACES_MOST: usize = 8;
const AWAY: u32 = 4;
/// in `spare`: what was found at the position and after it is with the other half of the search (`joint.rs`)
pub(crate) const MOVED: u32 = 1 << 31;
const ENDED: u32 = 0xff_ffff;
/// Turns the root's lists have room for (`TURNS_MAX`).
const ROOT_ROOM: usize = LISTS;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WNode { pub n: u32, pub w: f32, pub v: f32, pub len: u32, pub parent: u32, pub pair: u32, pub at: [u32; 2], pub place: u32, pub grown: u32, pub state: u32, pub spare: u32 }
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct WKid { pub from: u32, pub id: u32, pub at: [u32; 2] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WBoard { pub name: [u32; 2], pub now: u32, pub row: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WCfg { pub c: f32, pub fpu: f32, pub even: f32, pub cap: f32, pub share: f32, pub first: u32, pub pair_n: u32, pub seq: u32, pub max_nodes: u32, pub max_grown: u32, pub max_acts: u32, pub ring: u32, pub known_mask: u32, pub kid_mask: u32, pub round: u32, pub grow: f32, pub other: u32, pub fill: u32, pub soon: u32, pub sink: f32, pub odds: [f32; LISTS + 1] }
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WAsk { pub value: u32, pub width: u32, pub stop: u32, pub root: u32, pub first_x: i32, pub first_turn: u32, pub level: u32, pub now: u32, pub away: u32, pub late: u32, pub x_row: u32, pub y_row: u32, pub levels: u32, pub waves: u32, pub both: u32, pub pieces: [u32; 4], pub bold: f32, pub more: f32, pub into: [u32; PLACES_MOST], pub from: [u32; PLACES_MOST], pub x_at: [u64; PLACES_MOST], pub y_at: [u64; PLACES_MOST] }
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WCount {
    pub nodes: u32, pub grown: u32, pub acts: u32, pub rows: u32,
    pub lines: u32, pub waves: u32, pub full: u32, pub bad: u32,
    pub stopped: u32, pub met: u32, pub capped: u32, pub deep: u32,
    pub steps: u32, pub alone: u32, pub grows: u32, pub again: u32,
    pub now: u32, pub begun: u32, pub away: u32, pub may: u32, pub gone: u32, pub reach: u32, pub lent: u32, pub unpaid: u32, pub credit: u32, pub spare: [u32; 3], pub own: [WOwn; 2],
}
/// What came of a wave's lines so far: of the waves with an even number, and of those with an odd one.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WOwn { pub wide: u32, pub lines_now: u32, pub leaves: u32, pub growing: u32, pub items: u32, pub spare: [u32; 3], pub args: [[u32; 3]; STEPS] }
impl WCount {
    /// The last wave's.
    pub fn last(&self) -> &WOwn { &self.own[(self.now & 1) as usize] }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GFresh { pub now: u32, pub n: u32, pub had: u32, pub lists: u32 }

impl WAsk {
    pub fn new(root: u32, width: u32) -> WAsk { WAsk { value: 0, width, stop: u32::MAX, root, first_x: -1, first_turn: 0, level: 0, now: 0, away: 0, late: 0, x_row: 0, y_row: 0, levels: LEVELS as u32, waves: 1, both: 0, pieces: [1; 4], bold: 1.0, more: 1.0, into: [0; PLACES_MOST], from: [0; PLACES_MOST], x_at: [0; PLACES_MOST], y_at: [0; PLACES_MOST] } }
}
/// A board with the Neural Engine.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WAway { pub node: u32, pub row: u32, pub name: [u32; 2] }

/// How a search picks, and how much it may hold.
#[derive(Clone, Copy, Debug)]
pub struct WaveHow {
    pub c: f32,
    pub fpu: f32,
    pub even: f32,
    /// lines that a wave begins with at most, up to `WIDEST`; `share`: and at most this part of the lines so far; `first`: but at least so many
    pub width: u32,
    pub share: f32,
    pub first: u32,
    /// waves in one hand-over, while nobody else wants the GPU: it stands still between two hand-overs, and not between two waves of one
    pub several: u32,
    /// short steps that don't need each other share a stage: a wave begins beside the end of the one before, and what the Neural Engine
    /// needs beside other steps. (A stage is a wait for the whole GPU: some 10 microseconds, of 400 to 1,000 a wave.)
    pub lap: bool,
    /// two waves at once: while one has its positions worked out the next one goes down the tree (`wave.h`)
    pub both: bool,
    /// ... and into how many pieces the wide steps are cut for that, to run beside a level each: the new places in the store, the
    /// lists, the new positions, the way back
    pub pieces: [u32; 4],
    /// a turn gets at most 1 + `cap` x its lines so far of a wave, the position after a pair of turns 1 + `grow` x (or `soon`)
    pub cap: f32,
    pub grow: f32,
    /// A search that begins with few lines takes larger steps at first: `share`, `cap` and `grow` are so many times as large, and that goes down to 1 by
    /// the time that `calm` of the search is over. (Most lines come later, and what a wave costs is the same whether it brings 300 or 3,000)
    pub bold: f32,
    pub calm: f32,
    /// positions with fewer lines than `pair_n`, and any with no more than `seq` of the wave, pick them one after another
    pub pair_n: u32,
    pub seq: u32,
    /// a line that finds no room at a position with few lines takes the next best turn of one fighter: 0 never, 1 where a board
    /// is with the Neural Engine, 2 always
    pub other: u32,
    /// lines that a turn or a pair of turns has no room for: 2: the wave has fewer lines, 0: those of a turn go to the next best ones,
    /// 1: and those of a pair to other pairs of the position. (With 0 and 1 a position whose best answer has few lines yet is worth
    /// what the worse ones are, so that a danger looks small.)
    pub fill: u32,
    /// ... but room for so many of a wave's lines however few it had, once its lists are there. (Without it a turn that has just become the best one grows by one line
    /// a wave at first, then by two, and at positions where nothing else is as good the whole wave waits for that: Dec 23, 3 to 100 new lines a wave)
    pub soon: u32,
    /// All lines of a wave see the same averages, so all would go to the turns that are best at this moment, and on to the same few positions, which have no
    /// room for them. (Dec 23, at positions with few good turns: nine of ten.) One after another they go to all the turns that a fighter mixes, as the averages
    /// move. So a line that is under way counts for so much less than its turn's average, for the lines of the wave that come after it. Turns that are as
    /// good as each other share the wave as they shared the lines so far, and one that is clearly better gets all of it. (A limit by the part of the lines that a
    /// turn had so far sent most of a wave on to one that was known to be 0.07 worse, because the better one had had few lines so far: Dec 23, 14 hp a game lost)
    pub sink: f32,
    /// positions, those of them that have lists of turns, and turns (in eights) there is room for
    pub nodes: u32,
    pub grown: u32,
    pub acts: u32,
    /// boards whose numbers from the network are kept, and places in the table that finds them: powers of two
    pub ring: u32,
    pub known: u32,
}
/// What a line costs that is dropped, against one that ends at a new position: next to nothing (the live mini, Dec 22: 0.19 ms a
/// wave, 0.27 microseconds a new line, and the same whether 8,192 or 32,768 were asked for). For `Waves::toll`.
const DROPPED: f64 = 0.005;

impl WaveHow {
    /// Room for `nodes` positions, of which about two in five get lists.
    pub fn with_room(nodes: u32) -> WaveHow {
        let d = PvConfig::default();
        let grown = nodes / 2;
        WaveHow { c: d.c, fpu: d.fpu, even: d.even, width: 16384, share: 0.03, first: 32, several: 2, lap: true, both: false, pieces: [1, 2, 4, 4], cap: 0.3, grow: 0.3, bold: 3.3, calm: 0.4, pair_n: 64, seq: 4, other: 1, fill: 2, soon: 32, sink: 0.02, nodes, grown, acts: grown * 5 + 400_000, ring: 1 << 20, known: 1 << 20 }
    }
    pub(crate) fn buckets(&self) -> usize {
        (self.nodes as usize * 2 / KIDS).next_power_of_two()
    }
    /// Of the positions with lists, and of their turns (in eights), so many stay at most when the store is moved together.
    pub(crate) fn stay(&self) -> (usize, usize) {
        ((self.grown as usize / 4).max(1), (self.acts as usize / 16 * 5).max(64))
    }
    pub(crate) fn cfg(&self) -> WCfg {
        assert!(self.nodes < 1 << NODE_BITS && self.acts < ENDED && self.ring.is_power_of_two() && self.known.is_power_of_two() && self.ring as usize > 8 * WMAX && self.width as usize <= WIDEST);
        WCfg { c: self.c, fpu: self.fpu, even: self.even, cap: self.cap, share: self.share, first: self.first, pair_n: self.pair_n, seq: self.seq.min(16), max_nodes: self.nodes, max_grown: self.grown, max_acts: self.acts, ring: self.ring, known_mask: self.known - 1, kid_mask: self.buckets() as u32 - 1, round: 1, grow: self.grow, other: self.other, fill: self.fill, soon: self.soon, sink: self.sink, odds: [0.0; LISTS + 1] }
    }
}

/// A step of a wave, by its number in `gs_wave_stage` (wave.cpp).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What { Late, Mend, Open, Split, Walk, Next, Grow, Lists, Show, Leaf, Send, First, Second, Third, Back, Up }
/// One to be done: of which of the hand-over's waves, and its `WAsk::level`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Do { pub(crate) what: What, pub(crate) wave: u32, pub(crate) level: u32 }
/// The steps of a hand-over: those of a stage run at the same time, and each stage after the one before it. `asks`: its waves; with
/// `half` the first of them has gone down the tree in the hand-over before. With `WAsk::both` the last one is left like that, but
/// for `close`, which has only that one.
/// `lap`: `WaveHow::lap`.
pub(crate) fn stages(asks: &[WAsk], half: bool, close: bool, lap: bool) -> Vec<Vec<Do>> {
    let down = |k: usize| -> Vec<Do> { std::iter::once(Do { what: What::Open, wave: k as u32, level: 0 }).chain((0..asks[k].levels).map(|level| Do { what: What::Split, wave: k as u32, level })).collect() };
    let walk = |k: usize| Do { what: What::Walk, wave: k as u32, level: 0 };
    let rest = |k: usize| -> Vec<Vec<Do>> {
        let (a, mut v) = (&asks[k], Vec::new());
        let mut put = |what: What, pieces: u32| for p in 0..pieces { v.push(vec![Do { what, wave: k as u32, level: if pieces > 1 { p | pieces << 16 } else { 0 } }]); };
        put(What::Next, 1);
        put(What::Grow, a.pieces[0]);
        put(What::Lists, a.pieces[1]);
        put(What::Show, 1);
        put(What::Leaf, a.pieces[2]);
        put(What::First, 1);
        put(What::Second, 1);
        put(What::Third, 1);
        put(What::Back, a.pieces[3]);
        put(What::Up, 1);
        // (the boards for the Neural Engine are none of those that the network is at)
        if a.away > 0 {
            let (send, at) = (Do { what: What::Send, wave: k as u32, level: 0 }, v.iter().position(|s| s[0].what == What::First).unwrap());
            if lap { v[at].push(send) } else { v.insert(at, vec![send]) }
        }
        v
    };
    // the second half of one wave beside the first half of the next
    let pair = |r: Option<usize>, d: Option<usize>| -> Vec<Vec<Do>> {
        let mut all = r.map_or(Vec::new(), rest);
        // (who goes on alone has to find the lists of the wave before, and its new positions; `wave.h` says why the levels need not)
        let there = all.iter().rposition(|s| s[0].what == What::Leaf).map_or(0, |i| i + 1);
        let d = d.map_or(Vec::new(), |k| {
            let v = down(k);
            let at = v.len().max(there);
            v.into_iter().enumerate().chain(std::iter::once((at, walk(k)))).collect()
        });
        for (i, s) in d {
            if all.len() <= i { all.resize(i + 1, Vec::new()); }
            all[i].push(s);
        }
        all
    };
    let mut all: Vec<Vec<Do>> = Vec::new();
    if asks[0].both == 0 {
        for k in 0..asks.len() {
            let mut v = down(k).into_iter();
            // (a wave begins while what came back in the one before is put into the tree: it needs next to nothing of that)
            match all.last_mut() { Some(up) if lap => up.extend(v.next()), _ => all.push(v.next().into_iter().collect()) }
            all.extend(v.chain([walk(k)]).map(|s| vec![s]).chain(rest(k)));
        }
    } else if close {
        all = pair(Some(0), None);
    } else {
        let first = if half { None } else { Some(pair(None, Some(0))) };
        all = first.into_iter().chain((1..asks.len()).map(|k| pair(Some(k - 1), Some(k)))).flatten().collect();
    };
    if asks[0].late > 0 {
        // The Neural Engine's answers come beside the first two steps: a stage of their own is a wait for the whole GPU.
        let [late, mend] = [What::Late, What::Mend].map(|what| Do { what, wave: 0, level: 0 });
        if lap || asks[0].both != 0 {
            all[0].push(late);
            all[1].push(mend);
        } else { all.splice(0..0, [vec![late], vec![mend]]); }
    }
    all
}

/// The tree as it lies in memory.
pub struct Store<'a> {
    pub cfg: &'a mut WCfg,
    pub count: &'a mut WCount,
    pub nodes: &'a mut [WNode],
    pub pos: &'a mut [GPos],
    pub acts: &'a mut [GAct],
    pub kids: &'a mut [WKid],
    pub boards: &'a mut [WBoard],
    pub fresh: &'a mut GFresh,
}

/// Where the tree lies, and who sends the waves. It may know several maps, one at a time.
pub trait Sea {
    /// The map whose rules, tables and network count from now on. Nothing may be out.
    fn turn_to(&mut self, map: usize);
    fn store(&mut self) -> Store<'_>;
    fn tables(&mut self) -> &mut Tables;
    /// A new first position has been packed: the tables count as they are now.
    fn repack(&mut self) {}
    fn aims(&mut self) -> &mut GAims;
    /// Hands a wave over; with `plant` the first position of all goes through the network and gets its lists. With `WAsk::both`
    /// the wave has only gone down the tree once that is done: the rest goes with the next one, or with `close`.
    fn go(&mut self, ask: &WAsk, plant: bool);
    /// Hands over what is left of a wave that has only gone down. False: there is none.
    fn close(&mut self) -> bool { false }
    /// Waves that it takes in one hand-over (`WAsk::waves`), at most.
    fn several(&self) -> u32 { 1 }
    /// Whether the oldest hand-over is done, after a wait of up to `wait` seconds. Err: it took longer than one ever should.
    fn done(&mut self, wait: f64) -> Result<bool, Lost>;
    /// After a loss: whether nothing is out any more.
    fn back(&mut self) -> bool;
    /// Whether boards are still with the Neural Engine. The next hand-overs with a width of 0 take all of them in.
    fn away(&self) -> bool { false }
    /// Moves the tree together at the front of the store (`Waves::make_room`), but for the root's own lists; the table of children
    /// is empty. How many positions stayed, and where the turns after theirs begin. None: the core has to.
    #[cfg(gpusearch)]
    fn gather(&mut self, _: crate::gather::Gathering) -> Option<Result<(u32, u32), Lost>> { None }
    /// Of every 8 batches that the Neural Engine takes, so many may be this search's from now on (`share::Part::ane`).
    fn engine(&mut self, _of_8: u8) {}
    /// The core has nothing to do for a while: it works out boards that wait. False: none do.
    fn idle(&mut self) -> bool { false }
    /// Twice a second while nothing is asked: the memory stays at hand.
    fn stay_ready(&mut self) {}
    /// Of the hand-overs that came back since the last call: how many have told the GPU's time, and the seconds it worked on them. It
    /// waits for none: one that has not told yet counts with a later call.
    fn spent(&mut self) -> (usize, f64) { (0, 0.0) }
    /// For measuring: the seconds the GPU worked since the last call.
    fn worked(&mut self) -> f64 { 0.0 }
}

impl<C: Sea + ?Sized> Sea for Box<C> {
    fn turn_to(&mut self, map: usize) { (**self).turn_to(map) }
    fn store(&mut self) -> Store<'_> { (**self).store() }
    fn tables(&mut self) -> &mut Tables { (**self).tables() }
    fn repack(&mut self) { (**self).repack() }
    fn aims(&mut self) -> &mut GAims { (**self).aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) { (**self).go(ask, plant) }
    fn close(&mut self) -> bool { (**self).close() }
    fn several(&self) -> u32 { (**self).several() }
    fn done(&mut self, wait: f64) -> Result<bool, Lost> { (**self).done(wait) }
    fn back(&mut self) -> bool { (**self).back() }
    fn away(&self) -> bool { (**self).away() }
    #[cfg(gpusearch)]
    fn gather(&mut self, ask: crate::gather::Gathering) -> Option<Result<(u32, u32), Lost>> { (**self).gather(ask) }
    fn engine(&mut self, of_8: u8) { (**self).engine(of_8) }
    fn idle(&mut self) -> bool { (**self).idle() }
    fn stay_ready(&mut self) { (**self).stay_ready() }
    fn spent(&mut self) -> (usize, f64) { (**self).spent() }
    fn worked(&mut self) -> f64 { (**self).worked() }
}

/// The search in waves on this Mac's GPU. `beside`: 1, the core works out boards while it would only wait; 2, the Neural Engine does
/// too, with the models `MAP.whole.v512.mlmodelc` in folder `models`.
#[cfg(gpusearch)]
pub fn open(maps: Vec<(&'static PvNet, Tables)>, how: &WaveHow, beside: u32, models: &std::path::Path) -> Result<Box<dyn Sea + Send>, String> {
    let paths: Vec<String> = maps.iter().map(|m| models.join(format!("{}.whole.v{PLACE_VIEWS}.mlmodelc", m.0.map)).to_string_lossy().to_string()).collect();
    let mut o = crate::ocean::Ocean::open(maps, how)?;
    if beside > 0 {
        let missing = paths.iter().find(|p| !std::path::Path::new(p).exists());
        if let (2.., Some(p)) = (beside, missing) { eprintln!("gpu waves: {p} is not there: the Neural Engine is left alone"); }
        o.engine(if beside > 1 && missing.is_none() { &paths } else { &[] }, &Default::default())?;
    }
    Ok(Box::new(o))
}
#[cfg(not(gpusearch))]
pub fn open(_: Vec<(&'static PvNet, Tables)>, _: &WaveHow, _: u32, _: &std::path::Path) -> Result<Box<dyn Sea + Send>, String> { Err("built without the GPU search".into()) }

/// How long after its time a search still waits for the waves that are out.
const GRACE: Duration = Duration::from_millis(15);
/// While the others have the GPU, a search looks this often whether its part has changed.
const LOOK: f64 = 200e-6;
/// As long as the chip thinks a wave may take.
const PATIENT: f64 = f64::MAX;

/// Shots ahead of a moving target at the root (`pvsearch::Search::lead`).
pub type Lead<'a> = crate::flow::Lead<'a>;

/// What tells a search the time.
pub trait Clock: Sync {
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}
/// The machine's.
pub struct Machine;
impl Clock for Machine {
    fn now(&self) -> Instant { clock::now() }
    fn sleep(&self, time: Duration) { clock::pass(time.as_secs_f64()) }
}

/// A search and its tree.
pub struct Waves<C: Sea> {
    pub sea: C,
    /// (a test may have one of its own, which goes on only when everybody waits: `chipwaves.rs` of the bot)
    pub time: &'static dyn Clock,
    pub(crate) how: WaveHow,
    root: u32,
    /// whose first turn is given, and which (`begin_with`)
    first: Option<(i32, u32)>,
    out: usize,
    lost: bool,
    led: u32,
    // what `lead_turns` keeps from one time to the next at this root
    onward: Onward,
    /// what it and another tree of the same position tell each other (`twin.rs`)
    pub tops: Option<Box<Tops>>,
    /// seconds from one wave's end to the next one's, by the last ones: other searches' waves may lie between
    pace: f64,
    /// what it may use of the chip (`share`), and the GPU's time that it has left of that
    pub share: &'static Share,
    purse: Purse,
    since: Instant,
    /// when each hand-over that is out went, with how many waves, and when the last one came back
    began: VecDeque<(Instant, u32)>,
    ended: Instant,
    /// seconds the GPU works on a wave, by the last ones, and what was paid for those that have not told theirs yet
    cost: f64,
    paid: VecDeque<(f64, u32)>,
    /// how often the store was moved together, and the seconds it took
    pub moved: (u32, f64),
    /// how long that took the last time; before the first: longer than it should
    pub(crate) takes: f64,
    /// Positions, positions with lists and turns there were when a search began (`begins`) or the store was moved together after that, and how many it had taken
    /// by then
    held_then: [u32; 3],
    taken: [u32; 3],
    pub waves: u64,
    /// For tests: so many seconds longer it takes to move the store together.
    pub longer: f64,
    /// For measuring, as if time passed: what a wave costs, and each of its lines, what a `run` has, and what it used so far.
    pub toll: Option<[f64; 4]>,
    /// how many times as large as usual the steps are now
    pub(crate) bold: f32,
    /// the lines sent for one that does not end at a pair of the other half's (`WAsk::more`)
    pub(crate) more: f32,
    /// seconds the core stood waiting
    pub idle: f64,
    to: Vec<u32>,
    /// lines the tree began with at the last `advance`
    pub kept: u32,
    /// somebody else knows places in the tree: a search ends when the store is full, and he has it moved together (`gather_now`)
    pub(crate) held: bool,
}

/// What `Waves::audit` found.
#[derive(Clone, Debug, Default)]
pub struct Audit {
    pub positions: usize,
    pub lists: usize,
    pub over: usize,
    pub deep: usize,
    /// what the values are more than the network's for fighter 0: all together, without the sign, and at most
    pub off: [f64; 3],
    /// a turn's share, at most
    pub share: f64,
    pub faults: usize,
    pub first: Vec<String>,
}
impl Audit {
    fn wrong(&mut self, what: String) {
        self.faults += 1;
        if self.first.len() < 5 { self.first.push(what); }
    }
}

/// `Waves::kid`, for one who has the store at hand.
pub(crate) fn kid_of(k: &Store, node: u32, i: usize, j: usize) -> Option<usize> {
    let own = node | k.cfg.round << NODE_BITS;
    let mut h = crate::cpu::key_of(node, (i as u32) << 16 | j as u32) & k.cfg.kid_mask;
    loop {
        for (at, e) in k.kids[h as usize * KIDS..][..KIDS].iter().enumerate() {
            if e.from == own && (e.at[0] >> 24) as usize == i && (e.at[1] >> 24) as usize == j { return Some(h as usize * KIDS + at); }
            if e.from >> NODE_BITS != k.cfg.round { return None; }
        }
        h = (h + 1) & k.cfg.kid_mask;
    }
}
impl<C: Sea> Tree for Waves<C> {
    fn top(&self) -> u32 { self.root }
    fn next(&mut self, node: u32, i: usize, j: usize) -> Option<u32> {
        let at = self.kid(node, i, j)?;
        let k = self.sea.store();
        Some(k.kids[at].id - 1).filter(|id| k.nodes[*id as usize].len != 0)
    }
    fn numbers(&mut self, node: u32) -> (&mut u32, &mut f32, [&mut [GAct]; 2]) {
        let k = self.sea.store();
        let d = &mut k.nodes[node as usize];
        let l = tops::two(k.acts, d.at.map(|a| a as usize * ACT_STEP), d.len);
        (&mut d.n, &mut d.w, l)
    }
    fn add_turns(&mut self, x: usize, more: &[(u32, f32)]) { self.edit_root(|l| l[x].extend(more.iter().map(|t| Act::of(t.0, t.1, 0, 0.0)))); }
}
impl<C: Sea> Waves<C> {
    pub fn new(mut sea: C, how: &WaveHow) -> Waves<C> {
        let k = sea.store();
        assert!(k.nodes.len() >= how.nodes as usize && k.pos.len() >= how.grown as usize && k.acts.len() >= how.acts as usize * ACT_STEP && k.kids.len() == how.buckets() * KIDS);
        *k.cfg = how.cfg();
        Waves { sea, time: &Machine, how: *how, root: 0, first: None, out: 0, lost: false, led: 0, onward: Default::default(), tops: None, pace: 1e-3, share: &SHARE, purse: Purse::default(), since: clock::now(), began: VecDeque::new(), ended: clock::now(), cost: 0.0, paid: VecDeque::new(), moved: (0, 0.0), takes: 0.02, held_then: [0; 3], taken: [0; 3], waves: 0, idle: 0.0, longer: 0.0, toll: None, bold: 1.0, more: 1.0, to: Vec::new(), kept: 0, held: false }
    }
    pub fn lost(&self) -> bool { self.lost }
    /// Most lines of a wave from now on.
    pub fn set_width(&mut self, width: u32) { self.how.width = width.clamp(1, WIDEST as u32); }
    /// Waves in a hand-over from now on.
    pub fn set_several(&mut self, waves: u32) { self.how.several = waves.max(1); }
    /// Whether the search can be used: after a loss, once all that was out has ended. The tree is gone then.
    pub fn recover(&mut self) -> bool {
        if self.lost && self.sea.back() {
            (self.lost, self.out) = (false, 0);
            self.began.clear();
            self.paid.clear();
            self.sea.spent();
            let k = self.sea.store();
            k.boards.fill(WBoard::default());
            k.kids.fill(WKid::default());
            *k.fresh = GFresh::default();
        }
        !self.lost
    }

    /// Nothing is out any more, and no wave half done.
    pub(crate) fn wait(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        self.close();
        while self.out > 0 {
            let r = self.sea.done(until.map_or(PATIENT, |u| (u + GRACE).saturating_duration_since(self.time.now()).as_secs_f64()));
            self.lost |= r.is_err();
            if !r? { return Ok(false); }
            self.came();
        }
        Ok(true)
    }
    /// Nothing is out, and what it says can be true.
    pub(crate) fn at_rest(&mut self) -> bool { !self.lost && matches!(self.wait(None), Ok(true)) && self.sound() }
    /// The last wave's second half goes, if that is still to be done.
    fn close(&mut self) -> bool {
        let some = !self.lost && self.sea.close();
        if some {
            self.out += 1;
            self.began.push_back((self.time.now(), 0));
            self.paid.push_back((0.0, 0));
        }
        some
    }

    /// Hands a wave over and pays for it out of its part of the GPU's time, as much as the last ones took.
    fn send(&mut self, ask: &WAsk, plant: bool) {
        // (the levels the last waves went down to, and some more: a step with nothing to do costs a little too. The GPU may write there.)
        let ask = &WAsk { levels: (unsafe { std::ptr::read_volatile(&self.sea.store().count.reach) } + 5).clamp(10, LEVELS as u32), ..*ask };
        self.sea.go(ask, plant);
        self.out += 1;
        self.began.push_back((self.time.now(), ask.waves));
        let cost = self.cost * ask.waves as f64;
        self.purse.pays(cost);
        self.paid.push_back((cost, ask.waves));
    }
    /// The oldest wave is back. Those that have told how long the GPU worked on them have cost that and not what was paid.
    fn came(&mut self) {
        self.out -= 1;
        let now = self.time.now();
        let (from, waves) = self.began.pop_front().map_or((self.ended, 1), |(b, waves)| (b.max(self.ended), waves));
        // (one that hung for once must not end the moves after it early)
        if waves > 0 { self.pace += 0.3 * (now.saturating_duration_since(from).min(GRACE).as_secs_f64() / waves as f64 - self.pace); }
        self.ended = now;
        let (n, seconds) = self.sea.spent();
        if n > 0 {
            let (paid, waves) = self.paid.drain(..n.min(self.paid.len())).fold((0.0, 0), |(p, k), (q, w)| (p + q, k + w));
            self.purse.pays(seconds - paid);
            if waves > 0 { self.cost = seconds / waves as f64; }
        }
        // (some never tell: `worked` asked for them)
        while self.paid.len() > self.out + 8 { self.paid.pop_front(); }
    }
    /// It pays for work of the GPU's that was not a wave (the other half's, `joint`).
    pub(crate) fn pays(&mut self, seconds: f64) { self.purse.pays(seconds) }
    /// Its part of the chip now, and whether a wave may go.
    pub(crate) fn may(&mut self) -> (Part, bool) {
        let part = self.share.now();
        (part, self.purse.may(self.time.now().saturating_duration_since(self.since).as_secs_f64(), &part))
    }

    /// `wait`, until the Neural Engine has nothing of the tree's any more.
    fn settle(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        while self.wait(until)? {
            if !self.sea.away() { return Ok(true); }
            let ask = self.ask(0);
            self.send(&ask, false);
        }
        Ok(false)
    }

    /// Forgets the tree and starts one at `s`, a position of map `map`. Attacks at a fighter out of sight are aimed as `cfg` says.
    pub fn plant(&mut self, map: usize, s: &State, cfg: &PvConfig) -> Result<(), Not> { self.plant_by(map, s, cfg, None) }
    /// The same, but it gives up `GRACE` after `until`. Then there is no tree until one is planted.
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        if self.lost { return Err(Not::Lost); }
        if !self.settle(until)? { return Err(Not::Late); }
        self.sea.turn_to(map);
        let p = self.sea.tables().pack(s).map_err(Not::Covered)?;
        self.sea.repack();
        self.aim(s, cfg);
        self.forget();
        (self.root, self.led, self.moved, self.waves, self.idle, self.kept) = (0, 0, (0, 0.0), 0, 0.0, 0);
        let k = self.sea.store();
        k.pos[0] = p;
        k.nodes[0] = WNode { parent: NONE, place: NONE, grown: 1, ..WNode::default() };
        // (0 says "no lists" in the table of children)
        *k.count = WCount { nodes: 1, grown: 1, acts: 1, rows: k.count.rows, now: k.count.now, begun: k.count.begun, ..unsafe { std::mem::zeroed() } };
        let ask = self.ask(1);
        self.send(&ask, true);
        if !self.wait(until)? { return Err(Not::Late); }
        if !self.sound() { return Err(Not::Lost); }
        self.new_root();
        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        Ok(())
    }
    /// Whether the root's numbers can be true (`tree::can_be`). If not the search is lost, as after a silence.
    pub fn sound(&mut self) -> bool {
        let root = self.root as usize;
        let k = self.sea.store();
        let ok = k.nodes.get(root).is_some_and(|d| can_be(d.n, d.w, d.v, [0, 1].map(|x| { let from = d.at[x] as usize * ACT_STEP; k.acts.get(from..from + (d.len >> (16 * x) & 0xffff) as usize) })));
        if !ok && !self.lost { spoilt(); }
        self.lost |= !ok;
        ok
    }
    /// Empties the table of children.
    fn forget(&mut self) {
        let k = self.sea.store();
        k.cfg.round += 1;
        if k.cfg.round >> (32 - NODE_BITS) != 0 {
            k.kids.fill(WKid::default());
            k.cfg.round = 1;
        }
        // (boards of long ago are not to look like new ones once the count has gone round)
        if k.count.rows > 1 << 30 {
            k.boards.fill(WBoard::default());
            (k.count.rows, *k.fresh) = (0, GFresh::default());
        }
    }
    fn ask(&self, width: u32) -> WAsk {
        let (first_x, first_turn) = self.first.unwrap_or((-1, 0));
        let both = self.how.both && width > 0;
        WAsk { both: both as u32, pieces: if both { self.how.pieces.map(|p| p.max(1)) } else { [1; 4] }, bold: self.bold, more: self.more, first_x, first_turn, ..WAsk::new(self.root, width) }
    }
    /// The root's lists go where they have room to grow.
    fn new_root(&mut self) {
        let root = self.root as usize;
        let k = self.sea.store();
        for x in 0..2 {
            let (from, to, len) = (k.nodes[root].at[x] as usize, k.count.acts as usize, (k.nodes[root].len >> (16 * x) & 0xffff) as usize);
            k.acts.copy_within(from * ACT_STEP..from * ACT_STEP + len, to * ACT_STEP);
            k.nodes[root].at[x] = to as u32;
            k.count.acts += (ROOT_ROOM / ACT_STEP) as u32;
        }
    }
    /// Where attacks at a fighter out of sight are aimed from now on.
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) {
        let (tiles, corner) = aims_of(cfg, s);
        *self.sea.aims() = GAims::new(&tiles, corner);
    }

    pub(crate) fn lists(&mut self) -> [Vec<Act>; 2] {
        let root = self.root as usize;
        let k = self.sea.store();
        let d = k.nodes[root];
        [0, 1].map(|x| k.acts[d.at[x] as usize * ACT_STEP..][..(d.len >> (16 * x) & 0xffff) as usize].iter().map(|a| Act::of(a.code, a.prior, a.n, a.w)).collect())
    }
    /// Changes the root's lists; turns may be added at their ends.
    fn edit_root(&mut self, change: impl FnOnce(&mut [Vec<Act>; 2])) {
        let (root, mut l) = (self.root as usize, self.lists());
        change(&mut l);
        let k = self.sea.store();
        let d = &mut k.nodes[root];
        d.len = 0;
        for x in 0..2 {
            let n = l[x].len().min(ROOT_ROOM);
            for (a, b) in k.acts[d.at[x] as usize * ACT_STEP..][..n].iter_mut().zip(&l[x]) {
                *a = GAct { code: b.code(), prior: b.prior, n: b.n, w: b.w };
            }
            d.len |= (n as u32) << (16 * x);
        }
    }

    /// Lines until `lines` more have their result or `until` is past; `ahead` waves out at once. Returns how many it was.
    /// While others share the chip (`share`) its waves are fewer and smaller, and it hands none over while it has had its part of the
    /// GPU's time. The part may change with every wave.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        let ask = self.ask(self.how.width);
        let r = self.go(ask, lines, until, ahead, lead);
        if self.sound() { r } else { Err(Lost) }
    }
    fn go(&mut self, mut ask: WAsk, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>) -> Result<u32, Lost> {
        if self.lost { return Err(Lost); }
        if !self.wait(until)? { return Ok(0); }
        let mut from = self.visits();
        let mut to = from.saturating_add(lines);
        ask.stop = to;
        let mut full = 0;
        // (a line that the other half of a search does costs nothing here)
        let (mut real, begun) = (self.own_lines(), self.time.now());
        loop {
            if self.toll.is_some() && self.out == 0 {
                let n = self.own_lines();
                if let Some(t) = &mut self.toll { t[3] += t[1] * n.wrapping_sub(real) as f64; }
                real = n;
            }
            // (a wave that is out ends after the time is up by as long as is left of it)
            let left = until.map(|u| u.saturating_duration_since(self.time.now()).as_secs_f64());
            // (and with two at once the last one's second half comes after that)
            let ahead_of_it = self.began.iter().map(|b| b.1).sum::<u32>() as f64 + if ask.both != 0 { 1.0 } else { 0.5 };
            // (lines count as they go down: some may be dropped, so `visits` is only sure once nothing is out)
            let over = left.is_some_and(|l| l <= self.pace * ahead_of_it) || self.visits() >= to || self.toll.is_some_and(|t| t[3] >= t[2]);
            if over { self.close(); }
            let (part, may) = self.may();
            if self.out > 0 && (over || self.out >= if part.out >= 2 { ahead } else { 1 }) {
                let t = self.time.now();
                let r = self.sea.done(until.map_or(PATIENT, |u| (u + GRACE).saturating_duration_since(t).as_secs_f64()));
                self.lost |= r.is_err();
                if !r? { break; }
                self.idle += self.time.now().saturating_duration_since(t).as_secs_f64();
                self.came();
                continue;
            }
            if over { break; }
            if !may {
                let t = self.time.now();
                if !self.sea.idle() { self.time.sleep(Duration::from_secs_f64(self.purse.wait(&part).clamp(20e-6, LOOK).min(left.unwrap_or(LOOK)))); }
                self.idle += self.time.now().saturating_duration_since(t).as_secs_f64();
                continue;
            }
            ask.width = part.lines(self.how.width, self.how.width / 4);
            self.sea.engine(part.ane);
            // (one half of a search is told how far that is)
            if !self.held {
                let by_time = left.map_or(0.0, |l| { let t = self.time.now().saturating_duration_since(begun).as_secs_f64(); t / (t + l).max(1e-9) });
                let by_toll = self.toll.map_or(0.0, |t| t[3] / t[2]);
                let by_lines = (self.visits() - from) as f64 / lines.max(1) as f64;
                self.dare(by_time.max(by_toll).max(by_lines));
            }
            (ask.bold, ask.more) = (self.bold, self.more);
            if let Some(l) = lead.filter(|l| l.cfg.lead_at > 0) {
                let n = self.visits();
                if n >= l.cfg.lead_at && (self.led == 0 || n >= 2 * self.led) {
                    if !self.wait(until)? { break; }
                    self.lead_on(l, n);
                }
            }
            if self.tops.as_ref().is_some_and(|t| t.due(self.sea.store().count.lines)) {
                if !self.wait(until)? { break; }
                let had = self.visits();
                self.tell(false);
                // (what the other tree did is not one of its own lines)
                let more = self.visits().wrapping_sub(had);
                (from, to) = (from.wrapping_add(more), to.saturating_add(more));
                ask.stop = to;
            }
            // (the GPU may write there)
            if unsafe { std::ptr::read_volatile(&self.sea.store().count.full) } != 0 {
                if !self.settle(until)? || self.held { break; }
                // (what the time left is not enough for is done in the next move, whose tree is smaller too)
                let t = self.time.now();
                // (not where there would be no line at all: held up once, it would seem to take too long for ever after)
                if ask.first_x < 0 && self.visits() > from && until.is_some_and(|u| u.saturating_duration_since(t).as_secs_f64() < self.takes.min(0.03)) { break; }
                full += 1;
                if full > 8 || !self.make_room(None) { break; }
                self.takes = self.time.now().saturating_duration_since(t).as_secs_f64();
                ask.root = self.root;
                continue;
            }
            // (no more of them than the time is enough for, and one by one beside others, who want the GPU in between)
            let fit = left.map_or(f64::MAX, |l| l / self.pace.max(1e-6) - ahead_of_it + 1.0);
            ask.waves = if part.out >= 2 { self.how.several.min(self.sea.several()).min(fit as u32).max(1) } else { 1 };
            if self.toll.is_some() {
                let wide = self.wide() as f64;
                if let Some(t) = &mut self.toll { t[3] += ask.waves as f64 * (t[0] + DROPPED * t[1] * wide); }
            }
            self.send(&ask, false);
            self.waves += ask.waves as u64;
        }
        self.wait(until)?;
        Ok(self.visits() - from)
    }

    /// For who has other things to do beside it (`joint`), and never a wait: waves that are back are taken in, and one more goes if one may. With
    /// `hold` none does, and what is left of the last one is handed over. How many are out.
    pub(crate) fn turn(&mut self, until: Option<Instant>, ahead: usize, hold: bool) -> Result<usize, Lost> {
        if self.lost { return Err(Lost); }
        while self.out > 0 {
            let r = self.sea.done(0.0);
            self.lost |= r.is_err();
            if !r? { break; }
            self.came();
        }
        let left = until.map(|u| u.saturating_duration_since(self.time.now()).as_secs_f64());
        let on_the_way = self.began.iter().map(|b| b.1).sum::<u32>() as f64 + if self.how.both { 1.0 } else { 0.5 };
        if hold || left.is_some_and(|l| l <= self.pace * on_the_way) {
            self.close();
            return Ok(self.out);
        }
        let (part, may) = self.may();
        if !may || self.out >= if part.out >= 2 { ahead } else { ahead.min(1) } { return Ok(self.out); }
        // (the GPU may write there)
        if unsafe { std::ptr::read_volatile(&self.sea.store().count.full) } != 0 { return Ok(self.out); }
        self.sea.engine(part.ane);
        let ask = WAsk { width: part.lines(self.how.width, self.how.width / 4), stop: u32::MAX, waves: 1, ..self.ask(self.how.width) };
        self.send(&ask, false);
        self.waves += 1;
        Ok(self.out)
    }
    /// The root gets shots ahead of a moving target as its lines grow. Nothing may be out.
    pub(crate) fn lead(&mut self, lead: Option<&Lead>) {
        let Some(l) = lead.filter(|l| l.cfg.lead_at > 0) else { return };
        let n = self.visits();
        if n >= l.cfg.lead_at && (self.led == 0 || n >= 2 * self.led) {
            self.lead_on(l, n);
        }
    }
    fn lead_on(&mut self, l: &Lead, n: u32) {
        let mut onward = if self.led == 0 { Onward::default() } else { std::mem::take(&mut self.onward) };
        self.led = n;
        self.edit_root(|a| lead_turns(l.e, l.net, l.cfg, l.root, a, &mut onward));
        self.onward = onward;
    }

    /// `run`, but every line begins with turn `ours` of fighter `me`, and the other's first turns come in the shares they have
    /// now (`pvsearch::Search::ponder`). None: that turn is not one of the root's, or nothing was searched yet.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        if self.lost { return Err(Lost); }
        if !self.wait(until)? { return Ok(Some(0)); }
        if !self.begin_with(Some((me, ours))) { return Ok(None); }
        let r = self.go(self.ask(self.how.width), lines, until, ahead, None);
        self.begin_with(None);
        if self.sound() { r.map(Some) } else { Err(Lost) }
    }
    /// From now on every line begins with this turn of a fighter, and the other's first turns come in the shares that they have now. None: as ever. false: it is
    /// not one of the root's, or nothing was searched yet. Nothing may be out.
    pub(crate) fn begin_with(&mut self, first: Option<(usize, &RawTurn)>) -> bool {
        self.first = None;
        let Some((me, ours)) = first else { return true };
        let (n, l) = (self.visits(), self.lists());
        let Some(i) = l[me].iter().position(|a| a.turn() == *ours).filter(|_| n > 0) else { return false };
        let k = self.sea.store();
        let mut sum = 0;
        for (j, a) in l[1 - me].iter().enumerate() {
            k.cfg.odds[j] = sum as f32 / n as f32;
            sum += a.n;
            k.cfg.odds[j + 1] = sum as f32 / n as f32;
        }
        self.first = Some((me as i32, i as u32));
        true
    }

    /// The position the pair of the root's turns leads to, when it has lists.
    pub(crate) fn child(&mut self, i: usize, j: usize) -> Option<u32> {
        let at = self.kid(self.root, i, j)?;
        let e = self.sea.store().kids[at];
        (![0, ENDED].contains(&(e.at[0] & 0xff_ffff))).then_some(e.id - 1)
    }
    /// `kid` is asked for this one soon.
    pub(crate) fn soon(&mut self, node: u32, i: usize, j: usize) {
        let k = self.sea.store();
        let h = crate::cpu::key_of(node, (i as u32) << 16 | j as u32) & k.cfg.kid_mask;
        crate::flow::soon(&k.kids[h as usize * KIDS]);
    }
    /// It hears what the other tree did near the root, and the other way round. Nothing may be out. (`last`: the search is over)
    pub(crate) fn tell(&mut self, last: bool) {
        let Some(mut t) = self.tops.take() else { return };
        // (the GPU may still write there: then the search has ended without its last lines)
        if self.out > 0 { t.leave() } else
        if last { t.end(self) } else { let n = self.sea.store().count.lines; t.come(self, n) }
        self.tops = Some(t);
    }
    /// Where in the table of children stands what a pair of turns leads to from position `node`.
    pub(crate) fn kid(&mut self, node: u32, i: usize, j: usize) -> Option<usize> { kid_of(&self.sea.store(), node, i, j) }
    /// The same, and it is made if it is not there yet: a position worth `v`, where the game is over if `result` is not 0. None: there is no room.
    pub(crate) fn kid_too(&mut self, node: u32, i: usize, j: usize, v: f32, result: u32) -> Option<usize> {
        if let Some(at) = self.kid(node, i, j) { return Some(at); }
        let k = self.sea.store();
        if k.count.nodes >= k.cfg.max_nodes { return None; }
        let (own, pair) = (node | k.cfg.round << NODE_BITS, (i as u32) << 16 | j as u32);
        let mut h = crate::cpu::key_of(node, pair) & k.cfg.kid_mask;
        let at = loop {
            let free = k.kids[h as usize * KIDS..][..KIDS].iter().position(|e| e.from >> NODE_BITS != k.cfg.round);
            if let Some(f) = free { break h as usize * KIDS + f; }
            h = (h + 1) & k.cfg.kid_mask;
        };
        let id = k.count.nodes;
        k.count.nodes += 1;
        k.kids[at] = WKid { from: own, id: id + 1, at: [(i as u32) << 24 | if result != 0 { ENDED } else { 0 }, (j as u32) << 24] };
        // (the numbers of its two boards are those of long ago, so whoever comes there has the network read them)
        let gone = k.count.rows.wrapping_sub(k.cfg.ring);
        k.nodes[id as usize] = WNode { v, parent: node, pair, at: [gone; 2], place: at as u32, state: result, ..WNode::default() };
        Some(at)
    }
    /// The position this pair of turns leads to becomes the root, with all that was searched under it. false, and nothing
    /// changed: it is not in the tree, or no second line came there. (`plant` is next then.)
    pub fn advance(&mut self, turns: &[RawTurn; 2], cfg: &PvConfig) -> bool {
        if self.lost || !matches!(self.wait(None), Ok(true)) || !self.sound() { return false; }
        let l = self.lists();
        let [Some(i), Some(j)] = [0, 1].map(|x| l[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        self.move_to(i, j, cfg)
    }
    /// The same when only the position the game came to is known (`pvsearch::Search::advance_to`): of the pairs of turns that
    /// lead to `now`, the one most lines went through.
    pub fn advance_to(&mut self, e: &Engine, old_root: &State, now: &State, cfg: &PvConfig) -> bool {
        if self.lost || !matches!(self.wait(None), Ok(true)) || !self.sound() { return false; }
        let l = self.lists();
        let mut pairs: Vec<(u32, usize, usize)> = Vec::new();
        for i in (0..l[0].len()).filter(|i| l[0][*i].n > 0) {
            for j in (0..l[1].len()).filter(|j| l[1][*j].n > 0) {
                if let Some(id) = self.child(i, j) { pairs.push((self.sea.store().nodes[id as usize].n, i, j)); }
            }
        }
        pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
        for (_, i, j) in pairs {
            let mut s = *old_root;
            e.step(&mut s, &[l[0][i].turn(), l[1][j].turn()]);
            if s == *now { return self.move_to(i, j, cfg); }
        }
        false
    }
    pub(crate) fn move_to(&mut self, i: usize, j: usize, cfg: &PvConfig) -> bool {
        let Some(id) = self.child(i, j) else { return false };
        let k = self.sea.store();
        // (no room for the root's own lists: the store is moved together for the new root first)
        let tight = k.count.acts as usize + 2 * ROOT_ROOM / ACT_STEP > self.how.acts as usize;
        self.root = id;
        if tight && !(matches!(self.settle(None), Ok(true)) && self.make_room(None)) { return false; }
        self.led = 0;
        self.new_root();
        self.edit_root(|a| widen(a, cfg.even, cfg.even_root));
        self.kept = self.visits();
        true
    }

    /// Moves the tree together at the front of the store: what lies under the root and has lists stays, or of that the positions
    /// that the most lines went through. (The turns above a position that goes keep its lines and results; a line that comes there
    /// again asks for it again.) Nothing may be out. false: the store is as full as before.
    fn make_room(&mut self, first: Option<(usize, usize)>) -> bool {
        let t0 = clock::now();
        let root = self.root as usize;
        #[cfg(gpusearch)]
        if let Some(room) = self.make_room_there(first) {
            self.moved = (self.moved.0 + 1, self.moved.1 + clock::since(t0));
            return room;
        }
        let mut to = std::mem::take(&mut self.to);
        let (most, most_acts) = self.how.stay();
        let k = self.sea.store();
        let n = k.count.nodes as usize;
        to.clear();
        to.resize(n, NONE);
        // how many positions with lists lie under the root, by their lines, and how much their turns take
        let mut with = vec![(0usize, 0usize); 1 << 12];
        to[root] = 0;
        let by = first.map(|(x, turn)| (16 * (1 - x), turn as u32));
        for i in root + 1..n {
            let d = &k.nodes[i];
            if d.grown == 0 || d.len == 0 || to[d.parent as usize] == NONE { continue; }
            if d.parent as usize == root && by.is_some_and(|(s, t)| d.pair >> s & 0xffff != t) { continue; }
            to[i] = 0;
            let w = &mut with[(d.n as usize).min(4095)];
            *w = (w.0 + 1, w.1 + [0, 16].map(|s| (d.len >> s & 0xffff) as usize).iter().map(|l| l.div_ceil(ACT_STEP)).sum::<usize>());
        }
        let (mut least, mut sum) = (4096, (1usize, 0usize));
        while least > 0 && sum.0 + with[least - 1].0 <= most && sum.1 + with[least - 1].1 <= most_acts {
            least -= 1;
            sum = (sum.0 + with[least].0, sum.1 + with[least].1);
        }
        // (a position comes after the one before it, and has no more lines, so what stays hangs together; everything moves down)
        let (mut m, mut acts) = (0usize, 1usize);
        // The root's own lists lie behind the others: they are kept aside.
        let long = k.nodes[root].len;
        let own: [Vec<GAct>; 2] = [0, 1].map(|x| k.acts[k.nodes[root].at[x] as usize * ACT_STEP..][..(long >> (16 * x) & 0xffff) as usize].to_vec());
        let mut order: Vec<(u32, u32)> = Vec::new();
        for i in root..n {
            if to[i] == NONE || (i != root && (k.nodes[i].n as usize) < least) {
                to[i] = NONE;
                continue;
            }
            let mut d = k.nodes[i];
            to[i] = m as u32;
            if i == root { d.parent = NONE } else { d.parent = to[d.parent as usize] }
            k.nodes[m] = d;
            order.push((d.grown - 1, m as u32));
            m += 1;
        }
        // The lists and the positions of a wave lie in the order its threads came, not the positions' own: each kind is moved in
        // the order it lies in.
        order.sort_unstable();
        let mut lists: Vec<(u32, u32)> = Vec::with_capacity(2 * m);
        for (g, &(from, id)) in order.iter().enumerate() {
            k.pos[g] = k.pos[from as usize];
            k.nodes[id as usize].grown = g as u32 + 1;
            if id != 0 { lists.extend([0, 1].map(|x| (k.nodes[id as usize].at[x], id << 1 | x as u32))); }
        }
        lists.sort_unstable();
        for (from, what) in lists {
            let (id, x) = ((what >> 1) as usize, (what & 1) as usize);
            let len = (k.nodes[id].len >> (16 * x) & 0xffff) as usize;
            let room = len.div_ceil(ACT_STEP);
            k.acts.copy_within(from as usize * ACT_STEP..(from as usize + room) * ACT_STEP, acts * ACT_STEP);
            k.nodes[id].at[x] = acts as u32;
            acts += room;
        }
        for x in 0..2 {
            k.acts[acts * ACT_STEP..][..own[x].len()].copy_from_slice(&own[x]);
            k.nodes[0].at[x] = acts as u32;
            acts += ROOT_ROOM / ACT_STEP;
        }
        k.nodes[0].place = NONE;
        (k.count.nodes, k.count.grown, k.count.acts, k.count.full) = (m as u32, m as u32, acts as u32, 0);
        self.root = 0;
        self.forget();
        let k = self.sea.store();
        let (round, mask) = (k.cfg.round, k.cfg.kid_mask);
        for i in 1..m {
            let d = &mut k.nodes[i];
            let mut h = crate::cpu::key_of(d.parent, d.pair) & mask;
            let at = 'found: loop {
                for e in 0..KIDS {
                    let at = h as usize * KIDS + e;
                    if k.kids[at].from >> NODE_BITS != round { break 'found at; }
                }
                h = (h + 1) & mask;
            };
            k.kids[at] = WKid { from: d.parent | round << NODE_BITS, id: i as u32 + 1, at: [(d.pair >> 16) << 24 | d.at[0], (d.pair & 0xffff) << 24 | d.at[1]] };
            d.place = at as u32;
        }
        self.to = to;
        self.moved = (self.moved.0 + 1, self.moved.1 + clock::since(t0));
        self.enough(m)
    }

    /// Whether two more waves have room beside `m` positions with lists.
    fn enough(&mut self, m: usize) -> bool {
        m + 2 * (self.wide() as usize).min(WMAX) < self.how.grown as usize
    }
    /// How large the steps are when this part of the search is over (`WaveHow::bold`).
    pub(crate) fn dare(&mut self, over: f64) {
        let left = (1.0 - over as f32 / self.how.calm.max(1e-3)).clamp(0.0, 1.0);
        self.bold = self.how.bold.max(1.0).powf(left);
    }
    /// The lines of a wave that goes now (`wave_open`).
    pub(crate) fn wide(&mut self) -> u32 { ((self.bold * self.more * self.how.share * self.visits() as f32) as u32).max(self.how.first).min(self.how.width) }

    /// `make_room` where the store lies, if that can do it.
    #[cfg(gpusearch)]
    fn make_room_there(&mut self, first: Option<(usize, usize)>) -> Option<bool> {
        let root = self.root as usize;
        let k = self.sea.store();
        let d = k.nodes[root];
        let own: [Vec<GAct>; 2] = [0, 1].map(|x| k.acts[d.at[x] as usize * ACT_STEP..][..(d.len >> (16 * x) & 0xffff) as usize].to_vec());
        let (turn, mask) = first.map_or((0, 0), |(x, turn)| ((turn as u32) << (16 * (1 - x)), 0xffff << (16 * (1 - x))));
        let ask = crate::gather::Gathering { n: k.count.nodes, root: root as u32, turn, mask, ..Default::default() };
        self.forget();
        let (m, mut acts) = match self.sea.gather(ask)? {
            Ok(r) => r,
            Err(Lost) => {
                self.lost = true;
                return Some(false);
            }
        };
        let k = self.sea.store();
        for x in 0..2 {
            k.acts[acts as usize * ACT_STEP..][..own[x].len()].copy_from_slice(&own[x]);
            k.nodes[0].at[x] = acts;
            acts += (ROOT_ROOM / ACT_STEP) as u32;
        }
        (k.count.nodes, k.count.grown, k.count.acts, k.count.full) = (m, m, acts, 0);
        self.root = 0;
        Some(self.enough(m as usize))
    }

    /// Lines that went through the root.
    pub fn visits(&mut self) -> u32 {
        let root = self.root as usize;
        // (the GPU may be at work on it)
        unsafe { std::ptr::read_volatile(&self.sea.store().nodes[root].n) }
    }
    /// Each fighter's turns at the root with their lines and mean result (`pvsearch::Search::root`).
    pub fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] { self.lists().map(|l| l.iter().map(|a| (a.turn(), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect()) }
    /// The network's share for each of these turns.
    pub fn priors(&mut self) -> [Vec<f32>; 2] { self.lists().map(|l| l.iter().map(|a| a.prior).collect()) }
    /// The root's value for fighter 0 (`pvsearch::Search::value`).
    pub fn value(&mut self) -> f32 {
        let root = self.root as usize;
        let d = self.sea.store().nodes[root];
        if d.n > 0 { d.w / d.n as f32 } else { d.v }
    }
    /// The lines each turn at the root earned (`pvsearch::Search::root_earned`).
    pub fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] {
        let (n, l) = (self.visits(), self.lists());
        l.map(|a| earned(cfg, n, &a))
    }
    pub fn told(&mut self) -> WCount { *self.sea.store().count }
    /// The lines since the tree was planted without those that ended at a pair of the other half's (`joint`).
    pub(crate) fn own_lines(&mut self) -> u32 {
        let t = self.told();
        t.lines.wrapping_sub(t.lent)
    }
    /// With nothing out: whether the store has to be moved together before the next wave.
    pub(crate) fn full(&mut self) -> bool { self.told().full != 0 }
    /// What the store holds: positions, those with lists, and their turns.
    fn holds(&mut self) -> [u32; 3] {
        let t = self.told();
        [t.nodes, t.grown, t.acts]
    }
    /// A search begins, and `needed` says from now on how much room it has taken.
    pub(crate) fn begins(&mut self) { (self.held_then, self.taken) = (self.holds(), [0; 3]) }
    pub(crate) fn needed(&mut self) -> [u32; 3] {
        let now = self.holds();
        std::array::from_fn(|i| self.taken[i] + now[i].saturating_sub(self.held_then[i]))
    }
    /// Whether the store may have no room for `needed` and `more` times as much again.
    pub(crate) fn tight(&mut self, needed: [u32; 3], more: f64) -> bool {
        let (now, room) = (self.holds(), [self.how.nodes, self.how.grown, self.how.acts]);
        (0..3).any(|i| now[i] as f64 + (1.0 + more) * needed[i] as f64 > room[i] as f64)
    }

    /// For tests and for measuring, with nothing out: the root's place, and the store moved together now.
    pub fn at_root(&self) -> u32 { self.root }
    pub fn set_root(&mut self, root: u32) { self.root = root; }
    pub fn gather_now(&mut self) -> bool { self.gather_under(None) }
    /// The same, and of what comes after the root only that stays which comes after this turn of a fighter.
    pub(crate) fn gather_under(&mut self, first: Option<(usize, usize)>) -> bool {
        let t = clock::now();
        self.taken = self.needed();
        let room = matches!(self.settle(None), Ok(true)) && self.make_room(first);
        if self.longer > 0.0 { clock::pass(self.longer); }
        self.held_then = self.holds();
        self.takes = clock::since(t);
        room
    }
    /// For measuring: what the next hand-over of one wave would say, two at once or not.
    pub fn next_ask(&mut self, both: bool) -> WAsk {
        let reach = self.told().reach;
        WAsk { both: both as u32, pieces: if both { self.how.pieces } else { [1; 4] }, levels: if both { (reach + 5).clamp(10, LEVELS as u32) } else { LEVELS as u32 }, ..self.ask(self.how.width) }
    }
    /// For tests: nothing is out or with the Neural Engine any more.
    pub fn quiet(&mut self) -> bool { matches!(self.settle(None), Ok(true)) }
    /// For tests, with nothing out: whether the tree holds together. A position's lines are its turns' lines, and those of the
    /// positions after it no more than the lines of the turns that lead there.
    pub fn adds_up(&mut self) -> Result<(), String> {
        let root = self.root as usize;
        let k = self.sea.store();
        let n = k.count.nodes as usize;
        let (mut under, mut slots) = (vec![0u64; n], std::collections::HashSet::new());
        let mut used = vec![false; k.count.acts as usize];
        for i in 0..n {
            let d = &k.nodes[i];
            if d.grown != 0 && d.len != 0 {
                for x in 0..2 {
                    let len = (d.len >> (16 * x) & 0xffff) as usize;
                    let a = &k.acts[d.at[x] as usize * ACT_STEP..][..len];
                    let room = if i == root { ROOT_ROOM / ACT_STEP } else { len.div_ceil(ACT_STEP) };
                    for u in &mut used[d.at[x] as usize..][..room] {
                        if std::mem::replace(u, true) { return Err(format!("position {i}: its lists lie over others")); }
                    }
                    let (sum, w) = a.iter().fold((0u64, 0f64), |s, a| (s.0 + a.n as u64, s.1 + a.w as f64));
                    let shares: f32 = a.iter().map(|a| a.prior).sum();
                    if sum != d.n as u64 { return Err(format!("position {i}: {} lines, its turns {sum}", d.n)); }
                    if (w * [1.0, -1.0][x] - d.w as f64).abs() > 0.01 + d.n as f64 * 2e-3 { return Err(format!("position {i}: results {} and {w}", d.w)); }
                    if len == 0 || (i != root && (shares - 1.0).abs() > 2e-3) { return Err(format!("position {i}: shares {shares}, {len} turns")); }
                    if i > root && a.windows(2).any(|p| p[0].prior < p[1].prior) { return Err(format!("position {i}: turns out of order")); }
                }
            } else if d.n != 0 { return Err(format!("position {i}: {} lines and no lists", d.n)); }
            if d.state == AWAY { return Err(format!("position {i}: still away")); }
            if d.parent != NONE {
                if d.parent as usize >= i { return Err(format!("position {i}: after {}", d.parent)); }
                under[d.parent as usize] += 1 + d.n as u64;
                let e = k.kids[d.place as usize];
                if e.from != d.parent | k.cfg.round << NODE_BITS || e.id != i as u32 + 1 || (e.at[0] >> 24) != d.pair >> 16 || (e.at[1] >> 24) != d.pair & 0xffff || !slots.insert(d.place) { return Err(format!("position {i}: not where the table has it")); }
                // (nobody comes to a root from above any more: its lists moved away alone)
                if i > root && d.len != 0 && (e.at[0] & 0xff_ffff != d.at[0] || e.at[1] & 0xff_ffff != d.at[1]) || i > root && d.len == 0 && [e.at[0] & 0xff_ffff, e.at[1] & 0xff_ffff] != [if d.state == 0 { 0 } else { ENDED }, 0] { return Err(format!("position {i}: the table has other lists: {d:?} and {e:?}")); }
            }
        }
        // (what lies before the root is not counted any more)
        for (i, u) in under.iter().enumerate().skip(root) {
            // (its own lines are with the other half of the search: `joint.rs`)
            if k.nodes[i].spare == MOVED { continue; }
            if *u > k.nodes[i].n as u64 { return Err(format!("position {i}: {} lines, {u} after it", k.nodes[i].n)); }
        }
        Ok(())
    }
    /// For checks, with nothing out: `walks` ways down the tree from the root (at `s`), each position after another drawn by its lines,
    /// played with the engine itself and read by the network on this core. What the tree has there is held against that.
    pub fn audit(&mut self, e: &Engine, net: &PvNet, cfg: &PvConfig, s: &State, walks: usize, rng: &mut Rng) -> Audit {
        let (root, mut a) = (self.root as usize, Audit::default());
        let k = self.sea.store();
        let n = k.count.nodes as usize;
        let mut after: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
        for i in root + 1..n { after.entry(k.nodes[i].parent).or_default().push(i as u32); }
        let mut seen = std::collections::HashSet::new();
        let mut q = pvsearch::Search::new(e, net, PvConfig { even_root: cfg.even, lead_at: 0, ..*cfg });
        for _ in 0..walks {
            let (mut at, mut now, mut deep) = (root, *s, 0);
            loop {
                let d = k.nodes[at];
                if d.len == 0 { break; }
                let Some(kids) = after.get(&(at as u32)) else { break };
                // (every other way goes by the lines, and every other one to any position)
                let all: f64 = kids.iter().map(|c| k.nodes[*c as usize].n as f64 + 1.0).sum();
                let mut left = rng.unit() * all;
                let c = if rng.below(2) == 0 { kids[rng.below(kids.len())] } else { *kids.iter().find(|c| { left -= k.nodes[**c as usize].n as f64 + 1.0; left < 0.0 }).unwrap_or(&kids[0]) } as usize;
                let t = k.nodes[c];
                let code = |x: usize, i: u32| k.acts[d.at[x] as usize * ACT_STEP + i as usize].code;
                let pair = [RawTurn::unpack(code(0, t.pair >> 16)), RawTurn::unpack(code(1, t.pair & 0xffff))];
                e.step(&mut now, &pair);
                (at, deep) = (c, deep + 1);
                if !seen.insert(c) { continue; }
                a.positions += 1;
                a.deep = a.deep.max(deep);
                if let Some(z) = pvsearch::outcome(&now) {
                    a.over += 1;
                    if t.v != z || !(1..=3).contains(&t.state) { a.wrong(format!("position {c} at {deep}: the game is over, {z}; here {} and state {}", t.v, t.state)); }
                    break;
                }
                if (1..=3).contains(&t.state) { a.wrong(format!("position {c} at {deep}: the game goes on; here it is over, {}", t.v)); break; }
                q.clear();
                q.iterate(&now, 1);
                let off = (t.v - q.net_value()) as f64;
                a.off = [a.off[0] + off, a.off[1] + off.abs(), a.off[2].max(off.abs())];
                if off.abs() > 0.05 { a.wrong(format!("position {c} at {deep}: worth {:.4} by the network, here {:.4}", q.net_value(), t.v)); }
                if t.len == 0 { break; }
                a.lists += 1;
                for x in 0..2 {
                    let len = (t.len >> (16 * x) & 0xffff) as usize;
                    let here = &k.acts[t.at[x] as usize * ACT_STEP..][..len];
                    let own = q.root_acts()[x];
                    let far = here.iter().map(|b| own.iter().find(|o| o.code() == b.code).map_or(1.0, |o| (o.prior - b.prior).abs())).fold(0f32, f32::max) as f64;
                    a.share = a.share.max(far);
                    if len != own.len() || far > 0.05 { a.wrong(format!("position {c} at {deep}, fighter {x}: {len} turns, {} by the engine; a share is off by {far:.3}", own.len())); }
                }
            }
        }
        a
    }
    /// Every position by the turns that lead to it: (lines, results, value).
    pub fn by_path(&mut self) -> std::collections::HashMap<u64, (u32, f32, f32)> {
        let mix = |mut h: u64| { h = (h ^ h >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93); (h ^ h >> 29).wrapping_mul(0x9fb2_1c65_1e98_df25) ^ h >> 31 };
        let k = self.sea.store();
        let n = k.count.nodes as usize;
        let mut key = vec![1u64; n];
        let mut all = std::collections::HashMap::with_capacity(n);
        for i in 0..n {
            let d = &k.nodes[i];
            if d.parent != NONE {
                let up = &k.nodes[d.parent as usize];
                let (a, b) = (k.acts[up.at[0] as usize * ACT_STEP + (d.pair >> 16) as usize].code, k.acts[up.at[1] as usize * ACT_STEP + (d.pair & 0xffff) as usize].code);
                key[i] = mix(key[d.parent as usize] ^ mix((a as u64) << 32 | b as u64 + 1));
            }
            all.insert(key[i], (d.n, d.w, d.v));
        }
        all
    }
}

#[repr(C)]
struct WaveAt { cfg: *mut WCfg, count: *mut WCount, nodes: *mut WNode, pos: *mut GPos, acts: *mut GAct, kids: *mut WKid, boards: *mut WBoard, rows: *mut f32, fresh: *mut GFresh, seen: *mut [u32; 4], away: *mut WAway, filled: *mut u32, scratch: *mut u8, idx: *mut u16, val: *mut f32, cnt: *mut u16 }
extern "C" {
    static mut gs_wave_h2: u32;
    static mut gs_wave_salt: u32;
    fn gs_wave_sizes(k: i32) -> u32;
    fn gs_wave_plant(w: *const RawTables, at: *const WaveAt, a: *const WAsk, aim: *const GAims, out: *const f32);
    fn gs_wave_stage(w: *const RawTables, at: *const WaveAt, asks: *const WAsk, aim: *const GAims, steps: *const Do, n: u32, out: *const f32, y: *const f32, how: *mut u32);
    fn gs_wave_view(at: *const WaveAt, a: *const WAsk, i: u32) -> u32;
}
/// A place's bytes in each buffer, as C++ has them.
pub(crate) fn sizes_agree() -> bool {
    let z = [std::mem::size_of::<WNode>(), std::mem::size_of::<WKid>(), std::mem::size_of::<WBoard>(), std::mem::size_of::<WCfg>(), std::mem::size_of::<WAsk>(), std::mem::size_of::<WCount>(), WMAX];
    z.iter().enumerate().all(|(k, z)| unsafe { gs_wave_sizes(k as i32) } as usize == *z) && unsafe { gs_wave_sizes(8) as usize == WAVE_BITS && gs_wave_sizes(9) as usize == STEPS && [12, 13, 14, 15].map(|k| gs_wave_sizes(k) as usize) == [std::mem::size_of::<WAway>(), PLACES, PLACE_VIEWS, PLACES_MOST] }
}

/// Bytes of the waves' own memory, for two of them (`SC_ALL`).
#[cfg(gpusearch)]
pub(crate) fn own_bytes() -> usize { unsafe { gs_wave_sizes(7) as usize } }

/// This processor in the GPU's place.
pub struct Slow<'a> {
    maps: Vec<(&'a PvNet, Tables)>,
    now: usize,
    aim: GAims,
    cfg: Box<WCfg>,
    count: Box<WCount>,
    fresh: Box<GFresh>,
    nodes: Vec<WNode>,
    pos: Vec<GPos>,
    acts: Vec<GAct>,
    kids: Vec<WKid>,
    boards: Vec<WBoard>,
    rows: Vec<f32>,
    seen: Vec<[u32; 4]>,
    scratch: Vec<u128>,
    idx: Vec<u16>,
    val: Vec<f32>,
    cnt: Vec<u16>,
    out: Vec<f32>,
    x: Inputs,
    p: Pass,
    /// [0] not 0: the items of every step are taken in another order each time; [1]: so many threads share a step
    pub mixed: [u32; 2],
    /// For holding the GPU's tree against this one: what its network said of each board, by the board's name (`GSeen`), in place
    /// of this processor's own.
    pub told: Option<std::collections::HashMap<[u32; 2], Vec<f32>>>,
    /// ... how many of them that one never saw: the trees have parted
    pub unheard: u32,
    /// Called after every stage of a wave: a test puts the GPU's own shares in the place of this processor's.
    pub after: Option<Box<dyn FnMut(Store<'_>) + Send + 'a>>,
    /// A Neural Engine in play: a hand-over may fill so many of its places, and their answers are there so many hand-overs later.
    pub engine: Option<(usize, u32)>,
    /// waves in a hand-over, at most
    pub several: u32,
    lap: bool,
    /// For tests: while this is set nothing comes back, as from a GPU that fell silent.
    pub silent: Option<&'static std::sync::atomic::AtomicBool>,
    of_8: u8,
    away: Vec<WAway>,
    filled: Vec<u32>,
    y: Vec<f32>,
    /// of each place: the wave that takes its answers in, 0: it is free
    due: [u32; PLACES],
    wave: u32,
    /// the wave that has only gone down the tree
    half: Option<WAsk>,
}
impl<'a> Slow<'a> {
    pub fn new(mut maps: Vec<(&'a PvNet, Tables)>, how: &WaveHow) -> Slow<'a> {
        assert!(sizes_agree(), "a struct is laid out otherwise in C++");
        maps.iter_mut().for_each(|m| m.1.told = m.0.reads_since());
        assert!(maps.iter().all(|m| m.0.n_in == victris_engine::pvnet::IN), "a network of today's inputs");
        let views = 2 * WMAX;
        Slow {
            maps, now: 0, aim: GAims::default(), cfg: Box::new(how.cfg()), count: Box::new(unsafe { std::mem::zeroed() }), fresh: Box::default(),
            nodes: vec![WNode::default(); how.nodes as usize], pos: vec![GPos::default(); how.grown as usize], acts: vec![GAct::default(); how.acts as usize * ACT_STEP], kids: vec![WKid::default(); how.buckets() * KIDS],
            boards: vec![WBoard::default(); how.known as usize], rows: vec![0.0; how.ring as usize * OUT], seen: vec![[0; 4]; views], scratch: vec![0; unsafe { gs_wave_sizes(7) } as usize / 16 + 1],
            idx: vec![0; views * CAPIN], val: vec![0.0; views * CAPIN], cnt: vec![0; views], out: vec![0.0; views * OUT], x: Inputs::default(), p: Pass::default(), mixed: [0, 1], told: None, unheard: 0, after: None, engine: None, several: 1, lap: how.lap, silent: None, of_8: 8, away: vec![WAway::default(); PLACES * PLACE_VIEWS], filled: vec![0; PLACES], y: vec![0.0; PLACES * PLACE_VIEWS * OUT], due: [0; PLACES], wave: 0, half: None,
        }
    }
}
impl Slow<'_> {
    /// For measuring: the positions the tree has.
    pub fn nodes(&self) -> &[WNode] { &self.nodes[..self.count.nodes as usize] }
    fn at(&mut self) -> WaveAt {
        let net = self.maps[self.now].0;
        unsafe { (gs_wave_h2, gs_wave_salt) = (net.h2 as u32, self.now as u32) };
        WaveAt { cfg: &mut *self.cfg, count: &mut *self.count, nodes: self.nodes.as_mut_ptr(), pos: self.pos.as_mut_ptr(), acts: self.acts.as_mut_ptr(), kids: self.kids.as_mut_ptr(), boards: self.boards.as_mut_ptr(), rows: self.rows.as_mut_ptr(), fresh: &mut *self.fresh, seen: self.seen.as_mut_ptr(), away: self.away.as_mut_ptr(), filled: self.filled.as_mut_ptr(), scratch: self.scratch.as_mut_ptr() as *mut u8, idx: self.idx.as_mut_ptr(), val: self.val.as_mut_ptr(), cnt: self.cnt.as_mut_ptr() }
    }
    /// What the network says of board `v` of those that were looked at.
    fn read(&mut self, v: usize) -> [f32; OUT] {
        let mut to = [0.0; OUT];
        if let Some(t) = &self.told {
            let name = [self.seen[v][0], self.seen[v][1]];
            match t.get(&name) { Some(row) => to.copy_from_slice(row), None => self.unheard += 1 }
            return to;
        }
        let (k, x) = (self.cnt[v] as usize, &mut self.x);
        (x.n, x.n0, x.n1) = (k, k, k);
        x.idx[..k].copy_from_slice(&self.idx[v * CAPIN..][..k]);
        x.val[..k].copy_from_slice(&self.val[v * CAPIN..][..k]);
        self.maps[self.now].0.forward(x, &mut self.p);
        to[0] = self.p.g;
        to[1..][..CLASSES].copy_from_slice(&self.p.logits);
        to
    }
    fn stage_over(&mut self) {
        if let Some(mut f) = self.after.take() {
            f(self.store());
            self.after = Some(f);
        }
    }
    /// ... of all that are new.
    fn read_new(&mut self) {
        for r in 0..self.fresh.n as usize {
            let row = self.read(self.seen[r][3] as usize);
            self.out[r * OUT..][..OUT].copy_from_slice(&row);
        }
    }
    /// A hand-over: `asks` are its waves; the first one has gone down already when its number is not after `now`, the last one.
    fn hand(&mut self, mut asks: Vec<WAsk>, now: u32, close: bool) {
        self.wave += 1;
        let half = asks[0].now == now;
        // the last wave whose positions are worked out in it
        let last = if asks[0].both == 0 || close { asks.len() } else { asks.len() - 1 };
        if let Some((most, late)) = self.engine {
            // (the engine takes the boards of all searches in turn, so what one has there at once is its part)
            let room = PLACES * self.of_8.min(8) as usize / 8;
            let mut there = self.due.iter().filter(|d| **d != 0).count();
            let mut to = 0;
            for p in 0..PLACES {
                if self.due[p] != 0 && (self.due[p] <= self.wave || asks[0].width == 0) && (asks[0].late as usize) < PLACES_MOST {
                    let n = asks[0].late as usize;
                    (asks[0].from[n], asks[0].late) = (p as u32, n as u32 + 1);
                } else if last > 0 && self.due[p] == 0 && asks[last - 1].width != 0 && there < room && to < most.min(PLACES_MOST) {
                    there += 1;
                    let a = &mut asks[to % last];
                    to += 1;
                    (a.into[a.away as usize], a.away) = (p as u32, a.away + 1);
                    self.due[p] = self.wave + late;
                }
            }
        }
        for stage in stages(&asks, half, close, self.lap) {
            for s in &stage {
                match s.what {
                    What::First => self.read_new(),
                    What::Send => for i in 0..self.count.away.min(self.count.may) {
                        let (ask, at) = (&asks[s.wave as usize], self.at());
                        let v = unsafe { gs_wave_view(&at, ask, i) } as usize;
                        let place = ask.into[i as usize / PLACE_VIEWS] as usize * PLACE_VIEWS + i as usize % PLACE_VIEWS;
                        let row = self.read(v);
                        self.y[place * OUT..][..OUT].copy_from_slice(&row);
                    },
                    _ => {}
                }
            }
            let (w, at) = (self.maps[self.now].1.raw(), self.at());
            unsafe { gs_wave_stage(&w, &at, asks.as_ptr(), &self.aim, stage.as_ptr(), stage.len() as u32, self.out.as_ptr(), self.y.as_ptr(), self.mixed.as_mut_ptr()) };
            self.stage_over();
        }
        for p in &asks[0].from[..asks[0].late as usize] { self.due[*p as usize] = 0; }
        if last < asks.len() { self.half = asks.pop().map(|a| WAsk { away: 0, late: 0, ..a }); }
    }
    fn quiet(&self) -> bool { self.silent.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) }
    pub fn tree(&self) -> (&[WNode], &[GAct], &[WKid]) { (self.nodes(), &self.acts, &self.kids) }
}
impl Sea for Slow<'_> {
    fn turn_to(&mut self, map: usize) { self.now = map; }
    fn store(&mut self) -> Store<'_> { Store { cfg: &mut self.cfg, count: &mut self.count, nodes: &mut self.nodes, pos: &mut self.pos, acts: &mut self.acts, kids: &mut self.kids, boards: &mut self.boards, fresh: &mut self.fresh } }
    fn tables(&mut self) -> &mut Tables { &mut self.maps[self.now].1 }
    fn aims(&mut self) -> &mut GAims { &mut self.aim }
    fn several(&self) -> u32 { self.several }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        let now = self.count.now;
        let asks: Vec<WAsk> = self.half.take().into_iter().chain((1..=ask.waves).map(|k| WAsk { now: now.wrapping_add(k), ..*ask })).collect();
        if plant {
            let (w, at) = (self.maps[self.now].1.raw(), self.at());
            unsafe {
                gs_wave_plant(&w, &at, &asks[0], &self.aim, std::ptr::null());
                self.read_new();
                gs_wave_plant(&w, &at, &asks[0], &self.aim, self.out.as_ptr());
            }
            self.stage_over();
            return;
        }
        self.hand(asks, now, false);
    }
    fn close(&mut self) -> bool {
        let Some(half) = self.half.take() else { return false };
        self.hand(vec![half], self.count.now, true);
        true
    }
    fn away(&self) -> bool { self.due.iter().any(|d| *d != 0) }
    fn engine(&mut self, of_8: u8) { self.of_8 = of_8; }
    fn done(&mut self, _: f64) -> Result<bool, Lost> { if self.quiet() { Err(Lost) } else { Ok(true) } }
    fn back(&mut self) -> bool {
        if self.quiet() { return false; }
        self.due = [0; PLACES];
        self.half = None;
        true
    }
}
