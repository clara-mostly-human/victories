//! A solver whose heavy work is all the GPU's.
//!
//! A position's table is worked out by whole lines (`victris_gpu::lines`): the turns in play on
//! each side against every turn of the other. Each pair is played, and what it leads to looked
//! up, on the GPU. What is not in the tables becomes a position of its own one tick shorter, or,
//! in the last tick, a game the GPU works out at once. The CPU only solves the small games
//! between the turns in play, puts back what does better, and hands lines out.
//!
//! One thread keeps many positions going, so that a trip takes the lines of thousands of them.
//! The code that asks for a position's worth stands still meanwhile, on a stack of its own
//! (`Pause::solve`).

mod deep;
mod desk;
mod group;
mod holds;
mod index;
pub mod shelf;
mod shelves;
mod trios;
pub mod wave;
mod whys;
pub(crate) use index::soon;

use crate::feed::class_of_work;
use crate::flight::Rays;
use crate::onetick::{Cache, Worth};
use crate::window::{counts, Window, KILL};
use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Instant;
use victris_engine::rules::AttackKind;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};
use victris_gpu::duo::{MOST_TURNS, NEW};
use victris_gpu::last::LastGpu;
use victris_gpu::trio::{In3, Trio, MOST_BODIES, MOST_GROUPS};
use victris_gpu::twos::{Made, Twos};
use victris_gpu::lines::{GWin, Line, List, Miss, Windows, BACK, FULL, MISS, MIXED, OPEN};

/// How the work is split.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// threads, each with a queue to the GPU, and macOS's class of work for them (9: the slow
    /// cores only; 0: left as it is)
    pub threads: usize,
    pub qos: u32,
    /// helpers for each of them, that make the lists of turns (0: it makes them itself)
    pub listers: usize,
    /// the most solves a thread keeps going, and the most positions under them before no more
    /// are opened
    pub solves: usize,
    pub nodes: usize,
    /// trips on their way at a time, and pairs of turns in one: at the most, and at the least
    /// while others are on their way
    pub trips: usize,
    pub most: usize,
    pub least: usize,
    /// misses a trip has room for
    pub misses: usize,
    /// turns that come to the same are played once
    pub fold: bool,
    /// whole games of two ticks are the GPU's: rounds of them in a trip (0: they are not)
    pub rounds: usize,
    /// and how many the GPU has going at a time (each keeps its lines there, about 12 pages of
    /// 4 KB)
    pub duos: usize,
    /// whole games of three ticks are the GPU's too: so many at a time (0: they are not)
    pub trios: usize,
    /// the GPU makes the lists of turns for the games of two ticks it begins
    pub twos: bool,
    /// neighbouring shots of a move that a longer game rules out together (`group`; 0: none)
    pub group: usize,
    /// a group is asked about when it seems to come to no more than so much over the limit
    pub trust: f64,
    /// the shots a group rules out are looked at all the same, and what does not fit is told
    pub prove: bool,
    /// a shot settled by another's tiles is worked out on the CPU too
    pub sure: bool,
    /// games of two ticks are worked out only as far as it takes, too
    pub caps: bool,
    /// left-out turns a longer game asks about at first
    pub first_asks: usize,
    /// shots of a move looked at first, before the others of it wait for what those rest on
    pub first_paths: usize,
    /// shots are settled by the tiles their move's answer rests on, and a group with so many left or
    /// fewer is asked for one by one; 0: they are not
    pub tiles: u32,
    /// what is known of one position is used in those that are no better for the side it holds down
    pub holds: bool,
    /// tells what was asked for of every longer game
    pub roots: bool,
    /// ticks of the longest solve
    pub depth: u32,
    /// bytes for all of it, the GPU's working room too, the shared tables aside: positions that
    /// do not fit are worked out again
    pub mem: usize,
    /// bytes of it for the lists of turns
    pub codes: usize,
    /// a turn left out may be better than those in play by so many hp: a worth `d` ticks from
    /// the end is right to within `2 d - 3` times that
    pub slack: f64,
    /// bytes of a solve's stack
    pub stack: usize,
}

/// What the caller knows how to do.
pub struct Hooks<'a> {
    /// a seat's turns with so many ticks left, and all that the list depends on in one number
    pub turns: &'a (dyn Fn(&Engine, &State, usize, u32, &mut Vec<RawTurn>) + Sync),
    pub turns_key: &'a (dyn Fn(&Engine, &State, usize, u32) -> u64 + Sync),
    /// what the GPU needs to list turns two ticks from the end by itself
    pub twos: &'a (dyn Fn(&Engine) -> Option<Twos> + Sync),
    /// can no shot in the air be bad for the seat that fired it, over so many ticks?
    pub groups: &'a (dyn Fn(&Engine, &State, usize, u32) -> bool + Sync),
    /// the most a seat's shot fired now adds to its move over so many ticks, where that is sure
    pub shot: &'a (dyn Fn(&Engine, &State, usize, u32) -> Option<f64> + Sync),
    /// and one that is in the air already, or as many as it can have fired before
    pub hit: &'a (dyn Fn(&Engine, &State, usize, u32) -> Option<f64> + Sync),
    /// is one hit fewer never better for a side: the other lives through it all, or the side gets to no health pad
    /// (else a hit may end the game before it is healed)
    pub calm: &'a (dyn Fn(&Engine, &State, usize, u32) -> bool + Sync),
    /// the health pads a seat can get to in so many ticks
    pub pads: &'a (dyn Fn(&Engine, &State, usize, u32) -> i32 + Sync),
    /// a last tick, and a longer game, worked out on the CPU
    pub last: &'a (dyn Fn(&'static Engine, &State, usize) -> Worth + Sync),
    pub whole: &'a (dyn Fn(&'static Engine, &State, usize, u32) -> f64 + Sync),
    /// the same with nothing the GPU wrote: every game of two ticks is worked out once more with
    /// it, and what differs is told (`--mill-check 2`)
    pub proof: Option<&'a (dyn Fn(&'static Engine, &State, usize, u32) -> f64 + Sync)>,
    /// a game's worth and both sides' odds
    pub lp: fn(&[f64], usize, usize) -> (f64, Vec<f64>, Vec<f64>),
    /// the worths found so far, by every thread: of last ticks, and of longer games
    pub ones: &'a Cache,
    pub near: &'a Cache,
    /// the lists the GPU keeps are made again and compared
    pub check: bool,
}

/// A position's worth and how to get it.
#[derive(Clone, Default, Debug)]
pub struct Answer {
    pub v: f64,
    pub xs: Vec<(RawTurn, f32)>,
    pub ys: Vec<(RawTurn, f32)>,
}

/// What a run came to.
#[derive(Clone, Copy, Default, Debug)]
pub struct Report {
    pub trips: u64,
    pub lines: u64,
    pub cells: u64,
    /// pairs whose worth was in the table, that took no game, that were not there, that the CPU
    /// had to play, that there was no room for
    pub kinds: [u64; 5],
    /// pairs played, one for all that come to the same
    pub played: u64,
    /// why the CPU had to: by the bits of the GPU's flags (`F_..` in step.metal; 10: while the key was made)
    pub why: [u64; 11],
    /// positions solved, and the small games on the way
    pub nodes: u64,
    pub games: u64,
    /// last ticks worked out by the GPU, and by the CPU
    pub ones: u64,
    pub ones_cpu: u64,
    /// last ticks the GPU could not finish in the same trip: no list, no room, another reason;
    /// and of those without a sure turn: the small game failed, too many turns, too many rounds
    pub left: [u64; 6],
    /// positions the GPU could not hold
    pub whole: u64,
    /// lists of turns made: by the CPU, and by the GPU for last ticks (and how often there was
    /// no more room for those)
    pub lists: u64,
    /// positions the CPU led, by ticks left, their pairs, and the longest list of turns
    pub led: [u64; 8],
    pub led_cells: [u64; 8],
    pub longest: u64,
    pub ones_lists: u64,
    /// games of two ticks the GPU did from start to end, those it gave back (`Done::why`), rounds it played,
    /// trips for them, and last ticks it asked for
    pub duos: u64,
    pub duos_hard: [u64; 3],
    pub rounds: u64,
    pub duo_trips: u64,
    /// and those that had to start again, for want of pages
    pub taken_back: u64,
    /// games of three ticks the GPU did from start to end (their worth, a bound), those it gave
    /// back (by `Out::why`), and how many were there at each trip, added up
    pub trios: [u64; 2],
    pub trios_hard: [u64; 8],
    pub trios_there: u64,
    /// shots of longer games settled by the tiles their move's answer rests on; answers with such tiles, those that
    /// lack them for one of the moves, and where they are of a weaker answer; those of games of three ticks, and without
    pub settled: u64,
    /// longer games asked for, by their ticks: those nothing was known of from others, and those something was
    pub holds: [[u64; 2]; 8],
    pub whys: [u64; 5],
    /// shots settled by another of the same path, times that one waited for such a one, and that they then went on
    /// each for itself
    pub paths: [u64; 3],
    /// lines asked for of shots of which not all were, and how many they have
    pub few_lines: [u64; 2],
    /// under them: games of two ticks it began, questions, those answered from the tables or by
    /// a game on its way, looks, pairs of turns, positions, games that waited for lists; and
    /// what had to wait for a number or for pages, and pairs that came out differently
    pub born: u64,
    pub trio_asks: u64,
    pub trio_told: [u64; 2],
    pub trio_looks: u64,
    pub trio_cells: u64,
    pub trio_kids: u64,
    pub trio_needs: u64,
    pub trio_waits: [u64; 2],
    /// looks that ended for want of room: no pages, no parts, no questions, or there at the end
    pub trio_later: [u64; 4],
    /// questions the GPU answered from what is known of another position, those it looked up, and those where
    /// that was wrong (`Params::prove`)
    pub trio_held: [u64; 3],
    pub trio_odd: u64,
    /// games of two ticks of which a bound was enough, and those of them more was asked of
    pub capped: [u64; 2],
    /// at each trip of them, how many others were on their way (0, 1, 2 or more), and how many
    /// games were with the GPU, added up
    pub behind: [u64; 3],
    pub duos_there: u64,
    pub helped: u64,
    pub forgot: u64,
    /// how often the oldest lists of turns made here were cleared, and how many lists went
    pub cleared: u64,
    pub lists_gone: u64,
    /// lists for games of two ticks
    pub lists_short: u64,
    /// those the GPU made for itself, those it could not, and those that were checked
    pub lists_there: u64,
    pub lists_hard: u64,
    pub lists_checked: u64,
    /// longer games: shots ruled out by their group, groups asked about, groups that came to more
    pub grouped: [u64; 3],
    /// longer games: positions met, those asked for their worth and for a bound, bounds that
    /// were enough, looks at a game, turns put in play, shots left out with their move
    pub kids: u64,
    pub wants: [u64; 2],
    pub rests: u64,
    pub passes: u64,
    pub put_in: u64,
    pub idle: u64,
    /// sleeping positions that had to go, and the most bytes in use here and with the GPU
    pub dropped: u64,
    pub held: u64,
    pub gpu_bytes: u64,
    /// time the GPU worked on lines, on last ticks, and this thread waited for it, and worked
    pub lines_ms: f64,
    pub ones_ms: f64,
    pub wait_ms: f64,
    pub busy_ms: f64,
    /// how much of it on a core
    pub worked_ms: f64,
    /// what the helpers that make lists worked, all together
    pub listers_ms: f64,
    /// time before the first trip: the GPU's programs are made ready
    pub start_ms: f64,
}
impl Report {
    fn add(&mut self, o: &Report) {
        self.trips += o.trips;
        self.lines += o.lines;
        self.cells += o.cells;
        (0..5).for_each(|k| self.kinds[k] += o.kinds[k]);
        (0..11).for_each(|k| self.why[k] += o.why[k]);
        self.played += o.played;
        self.nodes += o.nodes;
        self.games += o.games;
        self.ones += o.ones;
        self.ones_cpu += o.ones_cpu;
        (0..6).for_each(|k| self.left[k] += o.left[k]);
        self.whole += o.whole;
        (0..3).for_each(|k| self.grouped[k] += o.grouped[k]);
        self.lists += o.lists;
        (0..8).for_each(|k| self.led[k] += o.led[k]);
        (0..8).for_each(|k| self.led_cells[k] += o.led_cells[k]);
        self.longest = self.longest.max(o.longest);
        self.ones_lists += o.ones_lists;
        self.duos += o.duos;
        (0..3).for_each(|k| self.duos_hard[k] += o.duos_hard[k]);
        self.rounds += o.rounds;
        self.duo_trips += o.duo_trips;
        self.taken_back += o.taken_back;
        (0..2).for_each(|k| self.trios[k] += o.trios[k]);
        (0..8).for_each(|k| self.trios_hard[k] += o.trios_hard[k]);
        self.trios_there += o.trios_there;
        self.settled += o.settled;
        (0..8).for_each(|k| (0..2).for_each(|i| self.holds[k][i] += o.holds[k][i]));
        self.whys.iter_mut().zip(o.whys).for_each(|(a, b)| *a += b);
        self.few_lines.iter_mut().zip(o.few_lines).for_each(|(a, b)| *a += b);
        self.paths.iter_mut().zip(o.paths).for_each(|(a, b)| *a += b);
        self.born += o.born;
        self.trio_asks += o.trio_asks;
        (0..2).for_each(|k| self.trio_told[k] += o.trio_told[k]);
        self.trio_looks += o.trio_looks;
        self.trio_cells += o.trio_cells;
        self.trio_kids += o.trio_kids;
        self.trio_needs += o.trio_needs;
        (0..2).for_each(|k| self.trio_waits[k] += o.trio_waits[k]);
        (0..4).for_each(|k| self.trio_later[k] += o.trio_later[k]);
        (0..3).for_each(|k| self.trio_held[k] += o.trio_held[k]);
        self.trio_odd += o.trio_odd;
        (0..2).for_each(|k| self.capped[k] += o.capped[k]);
        (0..3).for_each(|k| self.behind[k] += o.behind[k]);
        self.duos_there += o.duos_there;
        self.helped += o.helped;
        self.forgot += o.forgot;
        self.cleared += o.cleared;
        self.lists_gone += o.lists_gone;
        self.lists_short += o.lists_short;
        self.lists_there += o.lists_there;
        self.lists_hard += o.lists_hard;
        self.lists_checked += o.lists_checked;
        self.kids += o.kids;
        (0..2).for_each(|k| self.wants[k] += o.wants[k]);
        self.rests += o.rests;
        self.passes += o.passes;
        self.put_in += o.put_in;
        self.idle += o.idle;
        self.dropped += o.dropped;
        self.held += o.held;
        self.gpu_bytes += o.gpu_bytes;
        self.lines_ms += o.lines_ms;
        self.ones_ms += o.ones_ms;
        self.wait_ms += o.wait_ms;
        self.busy_ms += o.busy_ms;
        self.listers_ms += o.listers_ms;
        self.worked_ms += o.worked_ms;
        self.start_ms = self.start_ms.max(o.start_ms);
    }
}

/// A position handed in by a solve that stands still until its answer is there.
struct Ask {
    e: &'static Engine,
    s: State,
    x: usize,
    r: u32,
    /// turns to start from, on each side
    from: [Vec<RawTurn>; 2],
    to: *const Cell<Option<Answer>>,
    which: u32,
}

/// A solve's own position that waits: what it goes by, and the turns to start from.
struct Root {
    a: Ask,
    w: u32,
    keys: [u128; 2],
    from: [Vec<u32>; 2],
}

/// A solve's way to step aside.
pub struct Pause<'a> {
    y: &'a Yielder<(), ()>,
    out: &'a RefCell<Vec<Ask>>,
    which: u32,
}
impl Pause<'_> {
    /// What `s` is worth to seat `x` over `r` ticks (two or more).
    pub fn solve(&self, e: &'static Engine, s: &State, x: usize, r: u32, from: [Vec<RawTurn>; 2]) -> Answer {
        let to = Cell::new(None);
        self.out.borrow_mut().push(Ask { e, s: *s, x, r, from, to: &to, which: self.which });
        self.y.suspend(());
        to.take().expect("an answer")
    }
}

/// A quick one for small numbers.
#[derive(Default)]
struct Stir(u64);
impl Hasher for Stir {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(23) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// A cell that waits for what a pair of turns is worth.
#[derive(Clone, Copy)]
struct Up {
    node: u32,
    side: u8,
    line: u16,
    at: u32,
    g: i16,
    /// where the pair leaves the two (`whys::spot`)
    places: u32,
}

const NONE: u32 = u32::MAX;
/// positions a thread can hold with the GPU
const NODES: usize = 1 << 15;
/// and as many more for longer games: those that sleep, with all that is known of their pairs. (They need no room for
/// a game of two ticks with the GPU. A solve to seven ticks threw most of them away and did them again when they had
/// to share the first.)
const LONGER: usize = 3 << 15;

/// A position being solved.
struct Node {
    e: &'static Engine,
    w: u32,
    x: usize,
    r: u32,
    /// its key from our seat, and from theirs
    key: u128,
    other: u128,
    /// our turns and theirs
    turns: [List; 2],
    /// the turns in play, and for each its line: NAN not known yet, INFINITY waited for
    on: [Vec<u32>; 2],
    lines: [Vec<Vec<f64>>; 2],
    /// cells not known yet
    open: u32,
    /// the position it is under others (`deep`)
    kid: u32,
    /// the solve that asked for it
    root: Option<Ask>,
}

struct World {
    e: &'static Engine,
    win: Window<'static>,
    w: Option<u32>,
}

#[derive(Clone, Copy)]
struct Sent {
    node: u32,
    side: u8,
    line: u16,
    cells: u32,
    /// the turn that stays, and where in the other side's list the cells and their bodies start
    turn: u32,
    from: u32,
    from_body: u32,
    bodies: u32,
}

enum Slot {
    Free,
    Lines { asked: Vec<Sent>, cells: u32 },
    Duos { longer: bool },
    /// its misses are still being seen to
    News,
}

/// Bounds kept, a power of two.
const BOUNDS: usize = 1 << 20;
/// and of turns that did best.
const TOPS: usize = 1 << 18;
/// and of what answers rest on.
const WHYS: usize = 1 << 19;

struct Mill<'a> {
    p: Plan,
    h: &'a Hooks<'a>,
    gpu: LastGpu,
    masks: [u32; 2],
    windows: Windows,
    worlds: Vec<World>,
    nodes: Vec<Option<Box<Node>>>,
    free: Vec<u32>,
    /// the same for longer games
    longer: Vec<u32>,
    alive: usize,
    /// longer games: by their number, the positions met under them, and which has which key
    deeps: Vec<Option<Box<deep::Deep>>>,
    kids: Vec<deep::Kid>,
    known: Vec<deep::Worthy>,
    free_kids: Vec<u32>,
    by_key: index::Index,
    /// cells of all their lines, bytes there is room for, and those asleep, the longest first
    cells: usize,
    room: usize,
    sleepers: VecDeque<(u32, u64)>,
    clock: u64,
    infos: HashMap<u32, std::rc::Rc<deep::Info>, BuildHasherDefault<Stir>>,
    /// the position under others a game of two ticks is, by its number
    duo_of: Vec<u32>,
    /// positions that wait to be opened: of two ticks, and longer ones by ticks left
    duo_kids: VecDeque<u32>,
    to_open: Vec<VecDeque<u32>>,
    /// the turns that did best in games of two ticks
    tops: Vec<(u64, [u32; 2])>,
    /// lists of turns with the GPU, by world and `turns_key`
    lists: HashMap<(u32, u64), List, BuildHasherDefault<Stir>>,
    shelves: shelves::Shelves,
    /// the turns that did best lately, by ticks left and side
    best: Vec<[u32; 2]>,
    /// lines to ask for, by ticks left
    asks: Vec<VecDeque<Sent>>,
    pending: usize,
    ready: Vec<u32>,
    slots: Vec<Slot>,
    flying: VecDeque<usize>,
    /// misses to see to, by slot: which, and the cells that wait for them
    news: VecDeque<(usize, std::vec::IntoIter<(u32, Up)>)>,
    woken: Vec<u32>,
    /// helpers that make lists, what they are asked for next, the lists on their way, and the
    /// positions that wait for them: of two ticks, and longer ones
    desk: Option<&'a desk::Desk>,
    jobs: Vec<desk::Job>,
    asked: std::collections::HashSet<desk::Key, BuildHasherDefault<Stir>>,
    ahead: [VecDeque<(u32, Box<deep::Seen>)>; 2],
    /// lists have come that they were not looked through for
    came: [bool; 3],
    /// solves' own positions that wait for theirs
    roots: Vec<Root>,
    /// for the next trip of the games of two ticks: new ones, and lines that waited for the CPU;
    /// how many games are with the GPU, and trips
    to_duos: Vec<u32>,
    to_duos_new: usize,
    duos: usize,
    duo_trips: usize,
    /// the pages they are likely to need, and whether all of them wait for one
    duo_pages: usize,
    /// trips in a row that finished nothing
    idle_trips: u32,
    stuck: bool,
    /// those that gave their pages back and start again
    later: Vec<u32>,
    /// games of three ticks that are with the GPU, by their number, and the numbers nobody has
    trios: Vec<Option<trios::There>>,
    free_trios: Vec<u32>,
    /// what goes to them with the next trip, and the games of two ticks under them that wait for
    /// lists, or for pages
    to_trios: Vec<In3>,
    parked: VecDeque<(u32, Box<deep::Seen>)>,
    parked_pages: VecDeque<u32>,
    /// bounds of games of two ticks, by key: at least, at most
    bounds: Vec<(u128, f64, f64)>,
    /// what the answers of games of three and more ticks rest on
    whys: whys::Whys,
    why_not: [u64; 8],
    holds: holds::Holds,
    n: Report,
    list: Vec<RawTurn>,
    sum: Vec<f64>,
}

impl<'a> Mill<'a> {
    fn new(p: Plan, h: &'a Hooks<'a>, desk: Option<&'a desk::Desk>) -> Result<Mill<'a>, String> {
        let mut gpu = LastGpu::open()?;
        let masks = gpu.look_in(h.ones.memory(), h.near.memory());
        gpu.make_room(NODES + LONGER, 1 << 23);
        (gpu.tiles, gpu.depth, gpu.kill) = (p.tiles > 0, p.depth, KILL.load(std::sync::atomic::Ordering::Relaxed));
        if p.rounds > 0 {
            gpu.duo_room(NODES, 12 * p.duos);
        }
        // (the first positions' numbers are the GPU's, for the games of two ticks it begins itself)
        let trios = if p.rounds > 0 { p.trios.min(NODES / 8) } else { 0 };
        let born: Vec<u32> = (0..if trios > 0 { NODES as u32 / 4 } else { 0 }).collect();
        if trios > 0 {
            gpu.trio_room(trios, &born, p.slack as f32, p.trust as f32, p.first_asks as u32, p.tiles, if !p.holds { 0 } else if p.prove { 2 } else { 1 });
        }
        let nodes = (0..NODES + LONGER).map(|_| None).collect();
        let free = (born.len() as u32..NODES as u32).rev().collect();
        let room = p.mem / p.threads.max(1);
        Ok(Mill { p, h, gpu, desk, jobs: Vec::new(), asked: Default::default(), ahead: Default::default(), came: [false; 3], roots: Vec::new(), cells: 0, room, sleepers: VecDeque::new(), clock: 0, masks, windows: Windows::default(), worlds: Vec::new(), nodes, trios: (0..trios).map(|_| None).collect(), free_trios: (0..trios as u32).rev().collect(), to_trios: Vec::new(), parked: Default::default(), parked_pages: Default::default(), free, longer: (NODES as u32..(NODES + LONGER) as u32).rev().collect(), alive: 0, deeps: Vec::new(), kids: Vec::new(), known: Vec::new(), duo_of: Vec::new(), free_kids: Vec::new(), by_key: Default::default(), infos: Default::default(), duo_kids: VecDeque::new(), to_open: (0..20).map(|_| VecDeque::new()).collect(), tops: vec![(0, [NONE; 2]); TOPS], lists: Default::default(), shelves: shelves::Shelves::new(p.codes / p.threads.max(1)), best: vec![[NONE; 2]; 20], asks: (0..20).map(|_| VecDeque::new()).collect(), pending: 0, ready: Vec::new(), slots: (0..p.trips.clamp(1, 8)).map(|_| Slot::Free).collect(), flying: VecDeque::new(), news: VecDeque::new(), woken: Vec::new(), to_duos: Vec::new(), to_duos_new: 0, duos: 0, duo_trips: 0, duo_pages: 0, idle_trips: 0, stuck: false, later: Vec::new(), bounds: vec![(0, 0.0, 0.0); BOUNDS], whys: whys::Whys::new(if p.tiles > 0 { WHYS } else { 1 }), why_not: [0; 8], holds: Default::default(), n: Report::default(), list: Vec::new(), sum: Vec::new() })
    }

    fn world(&mut self, e: &'static Engine) -> usize {
        if let Some(i) = self.worlds.iter().position(|w| std::ptr::eq(w.e, e)) {
            return i;
        }
        let win = Window::new(e);
        let w = world(&mut self.gpu, &mut self.windows, e, &win);
        if let (Some(w), true) = (w, self.p.twos && !self.trios.is_empty()) {
            if let Some(t) = (self.h.twos)(e) {
                self.gpu.put_twos(w, &t);
            }
        }
        self.worlds.push(World { e, win, w });
        self.worlds.len() - 1
    }

    /// What a list of turns goes by, and the most shots in a group of it.
    fn list_key(&self, w: u32, e: &Engine, s: &State, seat: usize, r: u32) -> (desk::Key, usize) {
        let most = if r > 2 && self.p.group > 1 && (self.h.groups)(e, s, seat, r) { self.p.group.min(group::MOST) } else { 0 };
        ((w, (self.h.turns_key)(e, s, seat, r) | (most as u64) << 58), most)
    }
    /// A list of turns with the GPU.
    fn list_of(&mut self, w: u32, e: &Engine, s: &State, seat: usize, r: u32) -> List {
        let (k, most) = self.list_key(w, e, s, seat, r);
        let had = self.lists.get(&k).copied();
        if let (Some(l), false) = (had, self.h.check) {
            return l;
        }
        let mut list = std::mem::take(&mut self.list);
        let info = desk::make(self.h, e, s, seat, r, most, &mut list);
        if let Some(l) = had {
            let groups = info.as_ref().map_or(&[][..], |i| &i.codes[list.len()..]);
            let codes: Vec<u32> = list.iter().map(|t| t.pack().unwrap()).chain(groups.iter().copied()).collect();
            assert_eq!(codes, self.gpu.codes(l.at as usize, l.n as usize), "a list of turns that is not what its key says: {s:?}");
            self.list = list;
            return l;
        }
        let l = self.keep_list(k, e, &list, info);
        self.list = list;
        l
    }
    fn keep_list(&mut self, k: desk::Key, e: &Engine, list: &[RawTurn], info: Option<deep::Info>) -> List {
        let groups = info.as_ref().map_or(&[][..], |i| &i.codes[list.len()..]);
        let more = info.as_ref().map_or(Vec::new(), |i| i.told(list.len(), (k.1 >> 58) as u32));
        let short = info.is_none();
        let at = self.shelf(short, 3 * (list.len() + groups.len()) + more.len());
        let l = self.gpu.put_list(e, at, list, groups, &more);
        self.on_shelf(short, k, l, l.room() + more.len());
        if short && !self.trios.is_empty() {
            self.gpu.put_two(trios::list_word(k), l);
        }
        self.lists.insert(k, l);
        if let Some(i) = info {
            assert_eq!(l.bodies, i.bodies());
            self.infos.insert(l.at, std::rc::Rc::new(i));
        }
        self.n.longest = self.n.longest.max(l.n as u64);
        self.n.lists += 1;
        self.n.lists_short += short as u64;
        l
    }

    /// Starts on a position; its number. None: the GPU cannot hold it.
    fn open(&mut self, e: &'static Engine, w: u32, s: &State, x: usize, r: u32, keys: [u128; 2]) -> Option<u32> {
        let l = [self.list_of(w, e, s, x, r), self.list_of(w, e, s, 1 - x, r)];
        let n = self.slot();
        if !self.gpu.put_node(n, e, s, w, x, r - 1, l, true) {
            self.give(n);
            return None;
        }
        self.hold(n, e, w, x, r, keys, l);
        Some(n)
    }
    /// A free number for a position.
    fn slot(&mut self) -> u32 {
        self.free.pop().expect("more positions than there is room for")
    }
    /// The same for a longer game, and a number that is free again.
    fn slot_long(&mut self) -> u32 {
        self.longer.pop().unwrap_or_else(|| self.slot())
    }
    fn give(&mut self, n: u32) {
        if n as usize >= NODES { &mut self.longer } else { &mut self.free }.push(n);
    }
    #[allow(clippy::too_many_arguments)]
    fn hold(&mut self, n: u32, e: &'static Engine, w: u32, x: usize, r: u32, keys: [u128; 2], l: [List; 2]) {
        self.alive += 1;
        self.n.led[(r as usize).min(7)] += 1;
        self.nodes[n as usize] = Some(Box::new(Node { e, w, x, r, key: keys[0], other: keys[1], turns: l, on: Default::default(), lines: Default::default(), open: 0, kid: NONE, root: None }));
    }

    /// Puts a turn in play: its line is asked for.
    fn play(&mut self, n: u32, side: usize, turn: u32) {
        let q = self.nodes[n as usize].as_mut().unwrap();
        let cells = q.turns[1 - side].n;
        q.on[side].push(turn);
        q.lines[side].push(vec![f64::NAN; cells as usize]);
        q.open += cells;
        let line = q.on[side].len() as u16 - 1;
        let bodies = q.turns[1 - side].bodies;
        self.asks[(q.r as usize).min(19)].push_back(Sent { node: n, side: side as u8, line, cells, turn, from: 0, from_body: 0, bodies });
        self.pending += cells as usize;
    }

    /// The first turns in play: those given that are on the list, else the one that did best
    /// lately.
    fn start(&mut self, n: u32, from: [Vec<u32>; 2]) {
        for side in 0..2 {
            let q = self.nodes[n as usize].as_ref().unwrap();
            let l = self.gpu.codes(q.turns[side].at as usize, q.turns[side].n as usize);
            let find = |c: &u32| l.iter().position(|q| q == c).map(|i| i as u32);
            let mut on: Vec<u32> = from[side].iter().filter_map(find).collect();
            if on.is_empty() {
                on.push(find(&self.best[(q.r as usize).min(19)][side]).unwrap_or(0));
            }
            for t in on {
                self.play(n, side, t);
            }
        }
    }

    /// A solve's own position: always worked out, for its turns and their odds.
    fn root(&mut self, mut a: Ask) {
        let i = self.world(a.e);
        near_aims(a.e, &mut a.s, a.r);
        let q = &self.worlds[i];
        let look = q.win.look(&a.s, a.r);
        let keys = [q.win.key_of(&a.s, a.x, &look).0, q.win.key_of(&a.s, 1 - a.x, &look).0];
        let w = q.w;
        let from = a.from.each_ref().map(|l| l.iter().filter_map(|t| t.pack()).collect());
        if let (Some(w), true) = (w, a.r > 2) {
            if !self.ask_lists(&(a.e, w, a.x, a.s), a.r) {
                return self.roots.push(Root { a, w, keys, from });
            }
        }
        self.root_now(a, w, keys, from);
    }
    /// Those that waited for their lists of turns.
    fn more_roots(&mut self) {
        if !std::mem::take(&mut self.came[2]) {
            return;
        }
        for q in std::mem::take(&mut self.roots) {
            if self.ask_lists(&(q.a.e, q.w, q.a.x, q.a.s), q.a.r) {
                self.root_now(q.a, Some(q.w), q.keys, q.from);
            } else {
                self.roots.push(q);
            }
        }
    }
    fn root_now(&mut self, mut a: Ask, w: Option<u32>, keys: [u128; 2], from: [Vec<u32>; 2]) {
        let mut n = None;
        if let (Some(w), true) = (w, a.r > 2) {
            match self.deep_root(a, w, keys, from.clone()) {
                Some(back) => a = back,
                None => return,
            }
        } else if let Some(w) = w {
            n = self.open(a.e, w, &a.s, a.x, a.r, keys);
        }
        match n {
            Some(n) => {
                self.nodes[n as usize].as_mut().unwrap().root = Some(a);
                self.start(n, from);
            }
            None => {
                // (only its worth: a solve that needs the odds works it out itself)
                self.n.whole += 1;
                let v = (self.h.whole)(a.e, &a.s, a.x, a.r);
                // SAFETY: the solve stands still until it is woken
                unsafe { (*a.to).set(Some(Answer { v, ..Default::default() })) };
                self.woken.push(a.which);
            }
        }
    }

    fn know(&self, keys: [u128; 2], v: f64) {
        self.h.near.put(keys[0], Worth { v, floor: [0; 2] });
        self.h.near.put(keys[1], Worth { v: -v, floor: [0; 2] });
    }

    /// Writes a cell; a position with none left open can go on.
    fn fill(&mut self, u: Up, v: f64) {
        let q = self.nodes[u.node as usize].as_mut().unwrap();
        let c = &mut q.lines[u.side as usize][u.line as usize][u.at as usize];
        debug_assert!(!c.is_finite());
        *c = u.g as f64 + v;
        q.open -= 1;
        if q.open == 0 {
            self.ready.push(u.node);
        }
    }

    /// All lines of the turns in play are known: solves the game between them, and puts back on
    /// each side the turn that does best against it, or is done.
    fn go_on(&mut self, n: u32) {
        let q = self.nodes[n as usize].as_ref().unwrap();
        let (a, b) = (q.on[0].len(), q.on[1].len());
        let mut m = Vec::with_capacity(a * b);
        for l in &q.lines[0] {
            m.extend(q.on[1].iter().map(|j| l[*j as usize]));
        }
        self.n.games += 1;
        let (v, gx, gy) = (self.h.lp)(&m, a, b);
        let mut put = [None; 2];
        for z in 0..2 {
            let (odds, sign) = if z == 0 { (&gy, 1.0) } else { (&gx, -1.0) };
            let sum = &mut self.sum;
            sum.clear();
            sum.resize(q.turns[z].n as usize, 0.0);
            for (l, w) in q.lines[1 - z].iter().zip(odds).filter(|k| *k.1 > 1e-12) {
                let w = sign * w;
                sum.iter_mut().zip(l).for_each(|(s, c)| *s += w * c);
            }
            q.on[z].iter().for_each(|i| sum[*i as usize] = f64::NEG_INFINITY);
            let top = sum.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if top > sign * v + self.p.slack {
                put[z] = sum.iter().position(|s| *s == top).map(|i| i as u32);
            }
        }
        if put == [None; 2] {
            return self.done(n, v, &gx, &gy);
        }
        for z in 0..2 {
            if let Some(t) = put[z] {
                self.play(n, z, t);
            }
        }
    }

    fn done(&mut self, n: u32, v: f64, gx: &[f64], gy: &[f64]) {
        let q = self.nodes[n as usize].take().unwrap();
        self.n.nodes += 1;
        for (z, odds) in [gx, gy].into_iter().enumerate() {
            let top = (0..odds.len()).max_by(|a, b| odds[*a].total_cmp(&odds[*b])).unwrap();
            self.best[(q.r as usize).min(19)][z] = self.gpu.codes(q.turns[z].at as usize, q.turns[z].n as usize)[q.on[z][top] as usize];
        }
        self.know([q.key, q.other], v);
        if let Some(a) = &q.root {
            let mix = |z: usize, odds: &[f64]| {
                let l = self.gpu.codes(q.turns[z].at as usize, q.turns[z].n as usize);
                q.on[z].iter().zip(odds).filter(|k| *k.1 > 1e-9).map(|(i, w)| (RawTurn::unpack(l[*i as usize]), *w as f32)).collect()
            };
            let answer = Answer { v, xs: mix(0, gx), ys: mix(1, gy) };
            // SAFETY: the solve stands still until it is woken
            unsafe { (*a.to).set(Some(answer)) };
            self.woken.push(a.which);
        }
        self.give(n);
        self.alive -= 1;
        if q.kid != NONE {
            let top = [0, 1].map(|z| self.best[(q.r as usize).min(19)][z]);
            self.kid_is(q.kid, v, Some(top));
        }
    }

    /// Sends the lines asked for, the shortest games first, while slots are free.
    fn send(&mut self) -> Result<(), String> {
        // (the lists the GPU has made: none may be in use when they go)
        if self.gpu.lists_made().1 {
            if !self.flying.is_empty() {
                return Ok(());
            }
            self.n.ones_lists += self.gpu.lists_made().0 as u64;
            self.gpu.forget_lists();
            self.n.forgot += 1;
        }
        // (the lists made here: the oldest go, but those in use)
        if self.shelves.full {
            if !self.flying.is_empty() {
                return Ok(());
            }
            self.clear_shelves();
        }
        // (a second trip of them follows on the first while there is much to do)
        loop {
            if self.stuck {
                if self.duo_trips > 0 {
                    break;
                }
                self.stuck = false;
                self.some_back();
            }
            let room = (self.p.duos - self.duos).min(self.duo_kids.len() + self.ahead[0].len() + self.later.len());
            let longer = self.trios.len() - self.free_trios.len();
            let most = if self.duos + room > 512 || longer > 64 { 2 } else { 1 };
            if self.duos + room + longer == 0 || self.duo_trips >= most {
                break;
            }
            let Some(s) = self.slots.iter().position(|s| matches!(s, Slot::Free)) else { break };
            self.to_duos_new = 0;
            self.open_duos(room);
            self.duos += self.to_duos_new;
            if self.duos + longer == 0 {
                break;
            }
            if longer > 0 {
                self.lists_for_born();
            }
            let codes = if longer > 0 { self.shelf_there(s) } else { [0; 2] };
            self.gpu.send_duos(s, &self.to_duos, self.best[2], self.masks, self.p.most, self.p.misses, self.p.rounds, self.p.slack as f32, (longer > 0).then_some((&self.to_trios[..], codes)))?;
            self.to_duos.clear();
            self.to_trios.clear();
            self.n.trios_there += longer as u64;
            self.n.behind[self.flying.len().min(2)] += 1;
            self.n.duos_there += self.duos as u64;
            self.duo_trips += 1;
            self.n.duo_trips += 1;
            self.slots[s] = Slot::Duos { longer: longer > 0 };
            self.flying.push_back(s);
        }
        while self.pending > 0 && (self.pending >= self.p.least || self.flying.len() == self.duo_trips) {
            let Some(s) = self.slots.iter().position(|s| matches!(s, Slot::Free)) else { break };
            let (mut asked, mut lines, mut cells) = (Vec::new(), Vec::new(), 0u32);
            'all: for r in 0..self.asks.len() {
                while let Some(l) = self.asks[r].front() {
                    if cells > 0 && cells as usize + l.cells as usize > self.p.most {
                        break 'all;
                    }
                    let l = self.asks[r].pop_front().unwrap();
                    lines.push(Line { node: l.node, theirs: l.side == 1, turn: l.turn, cells: l.cells, bodies: l.bodies, from: l.from, from_body: l.from_body });
                    cells += l.cells;
                    self.n.led_cells[r.min(7)] += l.cells as u64;
                    asked.push(l);
                }
            }
            if asked.is_empty() {
                break;
            }
            self.pending -= cells as usize;
            self.gpu.send_lines(s, &lines, self.masks, self.p.misses, self.p.fold, true, false)?;
            self.n.trips += 1;
            self.n.lines += lines.len() as u64;
            self.n.cells += cells as u64;
            self.slots[s] = Slot::Lines { asked, cells };
            self.flying.push_back(s);
        }
        Ok(())
    }

    /// Waits for the trip that has been away longest, and takes what it brought.
    fn take(&mut self) -> Result<(), String> {
        let s = self.flying.pop_front().expect("a trip");
        let t0 = Instant::now();
        let ms = self.gpu.wait(s)?;
        self.n.wait_ms += t0.elapsed().as_secs_f64() * 1e3;
        match std::mem::replace(&mut self.slots[s], Slot::Free) {
            Slot::Free | Slot::News => unreachable!(),
            Slot::Lines { asked, cells } => {
                self.n.lines_ms += ms;
                self.lines_in(s, asked, cells)
            }
            Slot::Duos { longer } => {
                self.n.lines_ms += ms;
                self.duos_in(s);
                if longer {
                    self.trios_in(s, ms);
                }
                Ok(())
            }
        }
    }

    /// What became of the games of two ticks.
    fn duos_in(&mut self, s: usize) {
        self.duo_trips -= 1;
        let b = self.gpu.duos_back(s);
        self.stuck |= b.head.rounds == 0 && b.head.waiting > 0;
        self.n.duos += b.head.born_done as u64;
        self.n.rounds += b.head.rounds as u64;
        self.n.lines += b.head.lines as u64;
        self.n.cells += b.head.cells as u64;
        self.n.played += b.head.played as u64;
        self.n.ones += b.head.ones as u64;
        self.n.games += b.head.games as u64;
        self.n.helped += b.help.len() as u64;
        self.to_duos.extend(b.again);
        for h in b.help {
            let (w, x) = h.world_x();
            let e = self.worlds.iter().find(|q| q.w == Some(w)).unwrap().e;
            let v = (self.h.last)(e, &h.state(e), x);
            self.n.ones_cpu += 1;
            self.h.ones.put(h.key(), v);
            if h.other() != 0 {
                self.h.ones.put(h.other(), Worth { v: -v.v, floor: [v.floor[1], v.floor[0]] });
            }
        }
        let done = b.done.to_vec();
        for (i, d) in done.iter().enumerate() {
            // (what comes a little later is read ahead)
            if let Some(d) = done.get(i + 12) {
                let k = self.duo_of[d.node() as usize] as usize;
                soon(&self.known[k]);
                self.soon_kid(k as u32);
            }
            if let Some(d) = done.get(i + 6) {
                let key = self.kids[self.duo_of[d.node() as usize] as usize].key();
                self.by_key.soon(key);
                soon(&self.tops[key as usize & (TOPS - 1)]);
                soon(&self.bounds[key as usize & (BOUNDS - 1)]);
            }
            self.duos -= 1;
            let Some(v) = d.worth() else {
                self.n.duos_hard[d.why.clamp(1, 3) as usize - 1] += 1;
                self.duo_by_lines(d.node());
                continue;
            };
            self.n.nodes += 1;
            self.n.duos += 1;
            self.best[2] = d.top;
            if self.h.proof.is_some() {
                self.prove_duo(self.duo_of[d.node() as usize], d.bound().unwrap_or((v, v)), &d);
            }
            if let Some((lo, hi)) = d.bound() {
                self.duo_bound(d.node(), lo, hi, v, d.top);
                continue;
            }
            self.duo_pages -= LastGpu::duo_needs(&self.gpu.node_of(d.node()).2);
            self.give(d.node());
            self.alive -= 1;
            self.kid_is(self.duo_of[d.node() as usize], v, Some(d.top));
        }
    }

    fn lines_in(&mut self, s: usize, asked: Vec<Sent>, cells: u32) -> Result<(), String> {
        // (pairs that wait: which miss, and the cell)
        let (mut news, mut by_hand): (Vec<(u32, Up)>, Vec<Up>) = Default::default();
        let mut deep: Vec<(Up, f64)> = Vec::new();
        {
            let back = self.gpu.lines_back(s, cells, self.p.misses);
            self.n.played += back.played as u64;
            let mut first = 0;
            for l in &asked {
                if self.is_deep(l.node) {
                    // (runs of cells there was no room for: asked for again, and only those, since
                    // the others may be on their way still)
                    let mut full: Vec<(u32, u32)> = Vec::new();
                    for k in 0..l.cells {
                        let c = back.cell(first + k as usize);
                        self.n.kinds[c.what as usize] += 1;
                        let up = Up { node: l.node, side: l.side, line: l.line, at: l.from + k, g: c.g, places: c.floor[0] as u16 as u32 | (c.floor[1] as u16 as u32) << 16 };
                        if !self.waits(&up) {
                            continue;
                        }
                        if let Some(v) = c.worth() {
                            deep.push((up, v));
                        } else if c.what == FULL {
                            match full.last_mut() {
                                Some(f) if f.0 + f.1 == up.at => f.1 += 1,
                                _ => full.push((up.at, 1)),
                            }
                        } else if c.what == MISS {
                            news.push((c.v as u32, up));
                        } else {
                            (0..11).for_each(|k| self.n.why[k] += c.v >> k & 1);
                            by_hand.push(up);
                        }
                    }
                    for (from, cells) in full {
                        let r = self.ticks(l.node).min(19);
                        let on = self.bodies_of(l.node, 1 - l.side as usize, from, cells);
                        self.asks[r].push_back(Sent { cells, from, from_body: on.0, bodies: on.1, ..*l });
                        self.pending += cells as usize;
                    }
                    first += l.cells as usize;
                    continue;
                }
                let q = self.nodes[l.node as usize].as_mut().unwrap();
                let line = &mut q.lines[l.side as usize][l.line as usize];
                let (mut got, mut full) = (0, false);
                for (k, to) in line.iter_mut().enumerate() {
                    let c = back.cell(first + k);
                    self.n.kinds[c.what as usize] += 1;
                    if !to.is_nan() {
                        continue;
                    }
                    if let Some(v) = c.worth() {
                        *to = v;
                        got += 1;
                        continue;
                    }
                    if c.what == FULL {
                        full = true;
                        continue;
                    }
                    *to = f64::INFINITY;
                    let up = Up { node: l.node, side: l.side, line: l.line, at: k as u32, g: c.g, places: 0 };
                    if c.what == MISS {
                        news.push((c.v as u32, up));
                    } else {
                        (0..11).for_each(|k| self.n.why[k] += c.v >> k & 1);
                        by_hand.push(up);
                    }
                }
                q.open -= got;
                if q.open == 0 {
                    self.ready.push(l.node);
                }
                if full {
                    self.asks[(q.r as usize).min(19)].push_back(*l);
                    self.pending += l.cells as usize;
                }
                first += l.cells as usize;
            }
        }
        for (u, v) in deep {
            self.put_worth(u, v);
        }
        let back = self.gpu.lines_back(s, cells, self.p.misses);
        for q in back.misses.iter().zip(0..).filter(|m| m.0.rep == m.1).map(|m| m.0) {
            self.n.ones += (q.what != OPEN) as u64;
            match (q.what, q.val) {
                (BACK, 0x2000) => self.n.left[0] += 1,
                (BACK, 0x4000) => self.n.left[1] += 1,
                (BACK, _) => self.n.left[2] += 1,
                (MIXED, k) => self.n.left[2 + k.clamp(1, 3) as usize] += 1,
                _ => {}
            }
        }
        if !news.is_empty() {
            self.slots[s] = Slot::News;
            self.news.push_back((s, news.into_iter()));
        }
        for u in by_hand {
            self.play_by_hand(u);
        }
        Ok(())
    }

    /// Sees to some of the misses the lines brought, so that the GPU need not wait for all.
    fn some_news(&mut self) {
        let Some((s, mut l)) = self.news.pop_front() else { return };
        let some: Vec<(u32, Up, Miss)> = l.by_ref().take(64).map(|(m, a)| (m, a, self.gpu.miss(s, m as usize))).collect();
        for (_, a, k) in &some {
            if self.is_deep(a.node) {
                self.by_key.soon(k.key());
                self.h.near.soon(k.key());
            }
        }
        for (m, a, k) in some {
            let keys = [k.key(), k.other()];
            if self.is_deep(a.node) {
                let known = (k.side[1] == 3).then(|| f64::from_bits(k.side[0]));
                self.place(a, keys, known, whys::spot(a.places, k.val as usize & 7), |_| k.about());
            } else {
                let q = self.nodes[a.node as usize].as_ref().unwrap();
                let (e, x) = (q.e, q.x);
                // (a last tick the GPU could not work out: once, though many may wait for it)
                let v = match self.h.ones.get(keys[0]) {
                    Some(w) => w.v,
                    None => {
                        let w = (self.h.last)(e, &self.gpu.miss_state(s, m as usize, e), x);
                        self.n.ones_cpu += 1;
                        self.h.ones.put(keys[0], w);
                        self.h.ones.put(keys[1], Worth { v: -w.v, floor: [w.floor[1], w.floor[0]] });
                        w.v
                    }
                };
                self.fill(a, v);
            }
        }
        if l.len() > 0 {
            self.news.push_front((s, l));
        } else {
            self.slots[s] = Slot::Free;
        }
    }

    /// A pair of turns the GPU sent back.
    fn play_by_hand(&mut self, mut u: Up) {
        let deep = self.is_deep(u.node);
        let (e, w, x, d, was, s, much);
        if deep {
            (e, w, x, d, was, s, much) = self.pair_of(&u);
        } else {
            let q = self.nodes[u.node as usize].as_ref().unwrap();
            (e, w, x, d) = (q.e, q.w, q.x, q.r - 1);
            let stay = q.on[u.side as usize][u.line as usize];
            let at = if u.side == 0 { [stay, u.at] } else { [u.at, stay] };
            let mut p = [RawTurn::IDLE; 2];
            for z in 0..2 {
                p[if z == 0 { x } else { 1 - x }] = RawTurn::unpack(self.gpu.codes(q.turns[z].at as usize, q.turns[z].n as usize)[at[z] as usize]);
            }
            was = self.gpu.node(u.node);
            let mut t = was;
            e.step(&mut t, &p);
            (s, much) = (t, None);
        }
        if let Some(v) = much {
            return self.put_worth(u, v);
        }
        let lead = |s: &State| counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp);
        u.g = (lead(&s) - lead(&was)) as i16;
        if s.result.is_some() {
            return if deep { self.put_worth(u, u.g as f64) } else { self.fill(u, 0.0) };
        }
        let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
        let look = win.look(&s, d);
        if let Some(v) = win.settled(&s, x, &look) {
            return self.fill(u, v as f64);
        }
        let keys = [win.key_of(&s, x, &look).0, win.key_of(&s, 1 - x, &look).0];
        if deep {
            let look = win.look(&s, 1);
            let near = match win.settled(&s, x, &look) {
                Some(v) => v as f64,
                None => self.h.ones.get(win.key_of(&s, x, &look).0).map_or(0.0, |v| v.v),
            };
            return self.place(u, keys, None, 0, |_| near);
        }
        let v = match self.h.ones.get(keys[0]) {
            Some(k) => k.v,
            None => {
                self.n.ones_cpu += 1;
                let k = (self.h.last)(e, &s, x);
                self.h.ones.put(keys[0], k);
                self.h.ones.put(keys[1], Worth { v: -k.v, floor: [k.floor[1], k.floor[0]] });
                k.v
            }
        };
        self.fill(u, v);
    }
}

/// Runs `work` on every solve of the plan: each call goes on taking jobs until there are none
/// left, and asks for worths through its `Pause`.
pub fn run(p: &Plan, h: &Hooks, work: &(dyn Fn(&Pause) + Sync)) -> Result<Report, String> {
    let mut sum = Report::default();
    let all: Vec<Result<Report, String>> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..p.threads.max(1))
            .map(|_| {
                scope.spawn(move || {
                    class_of_work(p.qos);
                    let t0 = Instant::now();
                    let desk = desk::Desk::default();
                    let desk = &desk;
                    std::thread::scope(|by| {
                        let _shut = desk::Shut(desk);
                        for _ in 0..p.listers {
                            by.spawn(move || {
                                class_of_work(p.qos);
                                desk.serve(h)
                            });
                        }
                        let mut m = Mill::new(*p, h, (p.listers > 0).then_some(desk))?;
                        m.n.start_ms = t0.elapsed().as_secs_f64() * 1e3;
                        let mut r = one(m, work)?;
                        r.listers_ms = desk.busy_ms();
                        Ok(r)
                    })
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    for r in all {
        sum.add(&r?);
    }
    Ok(sum)
}

/// What the calling thread has worked so far, in ms: less than the time that went by when other
/// programs want the cores too.
fn worked_ms() -> f64 {
    #[repr(C)]
    struct Time {
        s: i64,
        ns: i64,
    }
    extern "C" {
        fn clock_gettime(clock: i32, to: *mut Time) -> i32;
    }
    // (this thread's own clock)
    let clock = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut t = Time { s: 0, ns: 0 };
    // SAFETY: it writes the time there
    unsafe { clock_gettime(clock, &mut t) };
    t.s as f64 * 1e3 + t.ns as f64 / 1e6
}

fn one(mut m: Mill, work: &(dyn Fn(&Pause) + Sync)) -> Result<Report, String> {
    let t0 = Instant::now();
    let out: RefCell<Vec<Ask>> = RefCell::new(Vec::new());
    let out = &out;
    let mut all: Vec<Coroutine<(), (), (), DefaultStack>> = Vec::new();
    let (mut going, mut dry) = (0usize, false);
    // (MILL_LOG=1: what goes on, every ten seconds)
    let log = std::env::var("MILL_LOG").is_ok();
    let (mut then, mut was) = (Instant::now(), m.n);
    let mut worked = worked_ms();
    let work0 = worked;
    let mut next_look = 0;
    loop {
        if log && then.elapsed().as_secs() >= 10 {
            let ms = then.elapsed().as_secs_f64() * 1e3;
            let n = m.n;
            eprintln!("{:5.0} s: gpu {:.0}%, thread {:.0}% ({:.0}% on a core), {:.0} trips/s, {:.0} k games of 2 ticks, {:.0} at a time, {} wait; {} longer done, {} bounds, {} of 3 ticks there, {} games wait for lists, {} lists made, {} of them short, {} by the GPU; now {:?} by ticks, {} queued, {} positions held; {} MB here, {} dropped, {} MB with the GPU", t0.elapsed().as_secs_f64(), (n.lines_ms - was.lines_ms) / ms * 100.0, 100.0 - (n.wait_ms - was.wait_ms) / ms * 100.0, (worked_ms() - worked) / ms * 100.0, (n.trips + n.duo_trips - was.trips - was.duo_trips) as f64 / ms * 1e3, (n.duos - was.duos) as f64 / 1e3, (n.duos_there - was.duos_there) as f64 / (n.duo_trips - was.duo_trips).max(1) as f64, m.duo_kids.len(), (n.nodes + n.born).wrapping_sub(n.duos).wrapping_sub(was.nodes + was.born).wrapping_add(was.duos), n.rests - was.rests, m.trios.len() - m.free_trios.len(), m.parked.len(), n.lists - was.lists, n.lists_short - was.lists_short, n.lists_there - was.lists_there, m.by_ticks(), m.to_open.iter().map(|l| l.len()).sum::<usize>(), m.by_key.len(), m.held() >> 20, n.dropped - was.dropped, m.gpu.bytes().iter().sum::<u64>() >> 20);
            let (looks, done) = (n.trio_looks - was.trio_looks, (n.trios[0] + n.trios[1] - was.trios[0] - was.trios[1]).max(1));
            eprintln!("        {} rounds, {:.1} games of 3 ticks done in each, {:.1} looked at, {:.1} of them without room {:?}; {:.1} looks, {:.1} questions and {:.1} of 2 ticks a game; {:.0} last ticks a round, {:?} free (pages, kids, numbers), {:?} known from others", n.rounds - was.rounds, done as f64 / (n.rounds - was.rounds).max(1) as f64, looks as f64 / (n.rounds - was.rounds).max(1) as f64, (n.trio_waits[1] - was.trio_waits[1]) as f64 / (n.rounds - was.rounds).max(1) as f64, [0, 1, 2, 3].map(|k| n.trio_later[k] - was.trio_later[k]), looks as f64 / done as f64, (n.trio_asks - was.trio_asks) as f64 / done as f64, (n.born - was.born) as f64 / done as f64, (n.ones - was.ones) as f64 / (n.rounds - was.rounds).max(1) as f64, m.gpu.trio_free(), [0, 1, 2].map(|k| n.trio_held[k] - was.trio_held[k]));
            if was.trips + was.duo_trips == 0 {
                let mut b: Vec<(u64, usize)> = m.gpu.bytes().into_iter().zip(0..).filter(|b| b.0 >> 22 > 0).collect();
                b.sort_by(|a, b| b.cmp(a));
                eprintln!("the GPU's buffers, MB: {}; a position here is {} bytes, its state {}", b.iter().map(|b| format!("{}: {}", b.1, b.0 >> 20)).collect::<Vec<_>>().join(", "), deep::KID, std::mem::size_of::<State>());
            }
            (then, was, worked) = (Instant::now(), n, worked_ms());
        }
        // solves that have their answer go on, and new ones start
        loop {
            let which = match m.woken.pop() {
                Some(i) => i,
                None if !dry && all.len() < m.p.solves.max(1) && m.alive <= m.p.nodes => {
                    let which = all.len() as u32;
                    let stack = DefaultStack::new(m.p.stack).map_err(|e| e.to_string())?;
                    // SAFETY: the coroutines end, or are dropped, before what they borrow does
                    all.push(unsafe { Coroutine::with_stack_unchecked(stack, move |y: &Yielder<(), ()>, ()| work(&Pause { y, out, which })) });
                    going += 1;
                    which
                }
                None => break,
            };
            if let CoroutineResult::Return(()) = all[which as usize].resume(()) {
                going -= 1;
                dry = true;
            }
            for a in out.borrow_mut().drain(..) {
                m.root(a);
            }
        }
        while let Some(n) = m.ready.pop() {
            if m.is_deep(n) {
                m.deep_on(n);
            } else {
                m.go_on(n);
            }
        }
        if !m.woken.is_empty() {
            continue;
        }
        if m.n.trips + m.n.duo_trips >= next_look {
            // (the GPU's room grows to what the trips need, and stays)
            next_look = m.n.trips + m.n.duo_trips + 64;
            let gpu = m.gpu.bytes().iter().sum::<u64>();
            m.n.gpu_bytes = gpu;
            m.room = (m.p.mem / m.p.threads.max(1)).saturating_sub(gpu as usize).max(100 << 20);
        }
        m.n.held = m.n.held.max(m.held() as u64);
        m.make_room();
        m.open_more();
        if !m.ready.is_empty() || !m.woken.is_empty() {
            continue;
        }
        m.send()?;
        if !m.news.is_empty() {
            m.some_news();
            if m.flying.front().is_some_and(|s| m.gpu.ready(*s)) {
                m.take()?;
            }
            continue;
        }
        if m.flying.is_empty() {
            if going == 0 {
                break;
            }
            if let Some(d) = m.desk.filter(|_| !m.asked.is_empty()) {
                d.help(m.h);
                continue;
            }
            return Err(format!("{going} solves wait for nothing"));
        }
        m.take()?;
    }
    if m.h.check && !m.trios.is_empty() {
        assert_eq!(m.gpu.trio_free(), m.gpu.trio_all(), "the games the GPU led gave back all they had");
    }
    m.n.ones_lists += m.gpu.lists_made().0 as u64;
    m.n.busy_ms = t0.elapsed().as_secs_f64() * 1e3 - m.n.wait_ms;
    m.n.worked_ms = worked_ms() - work0;
    Ok(m.n)
}

/// The lines of fire the GPU has on its table go this far across and down (a thin line of a
/// long solve is told apart by an aim that far off).
const SPAN: i32 = 72;

/// Shots in the air that were aimed too far off for that table (some bots aim a thousand tiles
/// away) get a nearer aim that crosses the same tiles in each of the next `r` ticks, off walls
/// too: until then it is the same shot. One for which there is none stays as it is, for the CPU.
fn near_aims(e: &Engine, s: &mut State, r: u32) {
    use victris_engine::geom::{ray_point, Ray, SUB};
    use victris_engine::step::fly_on;
    let n = s.n_projectiles as usize;
    for p in &mut s.projectiles[..n] {
        let (x, y) = (p.target[0] - p.origin[0], p.target[1] - p.origin[1]);
        let far = x.abs().max(y.abs());
        if far <= SPAN || p.speed <= 0 || p.max_travel < 100_000_000 || p.traveled % (p.speed * SUB as i32) != 0 {
            continue;
        }
        let (mut flight, mut q, mut on) = (Vec::new(), *p, Vec::new());
        for _ in 0..r {
            let goes = fly_on(&e.map, &mut q, &mut on);
            flight.push((goes, q.pos, q.bounces_left, std::mem::take(&mut on)));
            if !goes {
                break;
            }
        }
        let aimed = |d: [i32; 2]| {
            let mut q = *p;
            q.target = [p.origin[0] + d[0], p.origin[1] + d[1]];
            let at = ray_point(&Ray::new(q.origin, q.target), p.traveled as i64);
            q.exact_pos = [at[0] as i32, at[1] as i32];
            q
        };
        let mut same = |d: &[i32; 2]| {
            let mut q = aimed(*d);
            d[0].abs().max(d[1].abs()) <= SPAN && flight.iter().all(|(goes, pos, left, tiles)| fly_on(&e.map, &mut q, &mut on) == *goes && on == *tiles && (!goes || q.pos == *pos && q.bounces_left == *left))
        };
        let near = (1..=SPAN).rev().flat_map(|k| {
            let at = |v: i32, by: i32| if v.abs() == far { k * v.signum() } else { (v as f64 * k as f64 / far as f64).round() as i32 + by };
            [0, 1, -1].map(|by| [at(x, by), at(y, by)])
        });
        let found = near.into_iter().find(|d| same(d));
        if let Some(d) = found {
            *p = aimed(d);
        }
    }
}

/// The number of this engine's world with the GPU, its window put there. None: the GPU cannot
/// hold it.
/// The lines of shots with this speed, as far as the GPU has them.
fn far_rays(speed: i32) -> Option<&'static Rays> {
    static ALL: std::sync::OnceLock<(i32, Rays)> = std::sync::OnceLock::new();
    let r = ALL.get_or_init(|| (speed, Rays::new(speed, SPAN)));
    (r.0 == speed).then_some(&r.1)
}
pub fn world(gpu: &mut LastGpu, all: &mut Windows, e: &'static Engine, win: &Window) -> Option<u32> {
    let l = win.laid();
    let speed = l.arms[0][3];
    // (more than one gun, or a shot no table knows: the CPU's)
    let guns = e.rules.attacks.iter().filter(|a| matches!(a.kind, AttackKind::Projectile { .. })).count();
    let rays = if l.arms[0][0] < 0 { None } else { Some(Rays::of(speed)?) };
    if guns > 1 {
        return None;
    }
    let w = gpu.world(e)?;
    let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |p| p.amount);
    let g = GWin { seed: l.seed, arms: l.arms.map(|a| [a[1], a[2], a[3]]), at: l.arms.map(|a| a[0]), fuse: l.fuse, late: l.late, slam: l.slam, heal, lo: l.lo, hi: l.hi, walls: !l.around.is_empty() as i32, speed: if rays.is_some() { speed } else { 0 }, ..Default::default() };
    static LEGS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let legs: &[u8] = rays.and_then(|_| far_rays(speed)).map_or(&[], |r| LEGS.get_or_init(|| r.bytes()));
    gpu.put_window(all, w, g, &l.around, &l.reach, legs);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onetick::{tests::{positions, turns}, Cache, Worth};
    use victris_gpu::lines::{Line, CPU, DONE, EVEN, HIT, MISS, SURE};

    /// Shots aimed a thousand tiles away, and the nearer aims the GPU's table has for them.
    #[test]
    fn a_nearer_aim_is_the_same_shot() {
        use victris_engine::step::{fired, fly_on};
        let mut dice = 12345u64;
        let mut next = |n: u64| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((dice >> 33) % n) as i32
        };
        let (mut near, mut far, mut ticks) = (0, 0, 0);
        for name in victris_engine::shipped::MAP_NAMES {
            let e = Engine::shipped(name);
            let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
            for i in 0..60 {
                let aim = match i {
                    0 => [1001, -751],
                    1 => [-751, -1001],
                    2 => [-1001, -876],
                    3 => [-1003, -251],
                    _ => [next(2007) - 1003, next(2007) - 1003],
                };
                if aim[0].abs().max(aim[1].abs()) <= SPAN {
                    continue;
                }
                for _ in 0..40 {
                    let from = [next(e.map.w as u64), next(e.map.h as u64)];
                    if e.map.is_wall(from) {
                        continue;
                    }
                    let mut s = e.new_match(1);
                    let mut p = fired(&e.rules, gun, from, aim).unwrap();
                    let (mut a, mut b) = (Vec::new(), Vec::new());
                    // (some have flown a while already)
                    let ahead = next(4);
                    if (0..ahead).any(|_| !fly_on(&e.map, &mut p, &mut a)) {
                        continue;
                    }
                    s.projectiles[0] = p;
                    s.n_projectiles = 1;
                    let r = 3 + next(6);
                    near_aims(&e, &mut s, r as u32);
                    let mut q = s.projectiles[0];
                    let far_off = |p: &victris_engine::state::Projectile| (p.target[0] - p.origin[0]).abs().max((p.target[1] - p.origin[1]).abs()) > SPAN;
                    if far_off(&q) {
                        far += 1;
                        continue;
                    }
                    near += 1;
                    for _ in 0..r {
                        let on = [fly_on(&e.map, &mut p, &mut a), fly_on(&e.map, &mut q, &mut b)];
                        assert_eq!((on[0], &a), (on[1], &b), "{name} {from:?} {aim:?}");
                        if !on[0] {
                            break;
                        }
                        assert_eq!((p.pos, p.bounces_left), (q.pos, q.bounces_left));
                        ticks += 1;
                    }
                }
            }
        }
        println!("{near} shots with a nearer aim, {far} with none; {ticks} ticks of flight the same");
        assert!(near > 25 * far, "{near} {far}");
    }

    /// A last tick with every shot there is: each body with every tile near where it can end as
    /// a target, one kept for each set of the other's bodies it takes something from.
    fn full(e: &Engine, s: &State, x: usize) -> crate::onetick::Tick {
        let one = crate::onetick::OneTick::new(e);
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        let mut l = [x, 1 - x].map(|seat| {
            let f = &s.fighters[seat];
            let mut l = turns(e, s, seat);
            l.retain(|t| !matches!(t.attack, victris_engine::turn::AttackIn::Named { attack, .. } if attack as usize == gun));
            if f.cd_attack[gun] <= 0 && f.state == victris_engine::state::FState::Idle && f.alive && s.fighters[1 - seat].alive {
                for t in l.clone().into_iter().filter(|t| t.attack == victris_engine::turn::AttackIn::None) {
                    let mut st = *s;
                    st.fighters[1 - seat].pos = [-50, -50];
                    st.n_projectiles = 0;
                    let mut pair = [RawTurn::IDLE; 2];
                    pair[seat] = t;
                    e.step(&mut st, &pair);
                    let p = st.fighters[seat].pos;
                    for dy in -14..=14 {
                        for dx in -14..=14 {
                            if [dx, dy] != [0, 0] {
                                l.push(t.with_attack(gun as u8, [p[0] + dx, p[1] + dy]));
                            }
                        }
                    }
                }
            }
            l
        });
        let [ours, theirs] = &mut l;
        let t = one.play(s, x, ours, theirs);
        let pick = |l: &mut Vec<RawTurn>, body: &[u32], takes: &[i32]| {
            let (n, mut seen, mut i) = (takes.len() / l.len(), std::collections::HashSet::new(), 0);
            l.retain(|_| {
                i += 1;
                seen.insert((body[i - 1], takes[(i - 1) * n..i * n].to_vec()))
            });
        };
        pick(ours, &t.rows, &t.ta);
        pick(theirs, &t.cols, &t.tb);
        one.play(s, x, ours, theirs)
    }

    /// How far `v` is from what our best mix holds in this game, or from what theirs gives away,
    /// whichever is more.
    fn bracket(g: &[i32], nr: usize, nc: usize, v: f64) -> f64 {
        let low = *g.iter().min().unwrap() as f64;
        let w = nr + nc + 1;
        let mut t = vec![vec![0.0f64; w]; nr + 1];
        for i in 0..nr {
            (0..nc).for_each(|j| t[i][j] = g[i * nc + j] as f64 - low + 1.0);
            t[i][nc + i] = 1.0;
            t[i][w - 1] = 1.0;
        }
        (0..nc).for_each(|j| t[nr][j] = -1.0);
        let mut basis: Vec<usize> = (nc..nc + nr).collect();
        for go in 0..100_000 {
            let on = (0..w - 1).filter(|j| t[nr][*j] < -1e-10);
            let Some(en) = (if go < 200 { on.min_by(|a, b| t[nr][*a].total_cmp(&t[nr][*b])) } else { on.min() }) else { break };
            let lv = (0..nr).filter(|i| t[*i][en] > 1e-10).min_by(|a, b| (t[*a][w - 1] / t[*a][en]).total_cmp(&(t[*b][w - 1] / t[*b][en])).then(basis[*a].cmp(&basis[*b]))).unwrap();
            let p = t[lv][en];
            t[lv].iter_mut().for_each(|c| *c /= p);
            let row = t[lv].clone();
            for i in (0..=nr).filter(|i| *i != lv) {
                let f = t[i][en];
                if f != 0.0 {
                    t[i].iter_mut().zip(&row).for_each(|(c, r)| *c -= f * r);
                }
            }
            basis[lv] = en;
        }
        let total = t[nr][w - 1];
        let mut y = vec![0.0; nc];
        (0..nr).filter(|i| basis[*i] < nc).for_each(|i| y[basis[i]] = t[i][w - 1] / total);
        let x: Vec<f64> = (0..nr).map(|i| t[nr][nc + i] / total).collect();
        let holds = (0..nc).map(|j| (0..nr).map(|i| x[i] * g[i * nc + j] as f64).sum::<f64>()).fold(f64::INFINITY, f64::min);
        let gives = (0..nr).map(|i| (0..nc).map(|j| y[j] * g[i * nc + j] as f64).sum::<f64>()).fold(f64::NEG_INFINITY, f64::max);
        (v - holds).abs().max((v - gives).abs())
    }

    /// Whole lines from real positions, cell by cell: the tick's gain, where it leads, both
    /// keys, and what the tables say. Needs a GPU: cargo test --features gpu
    #[test]
    fn the_gpu_plays_and_looks_up_a_line_as_the_cpu_does() {
        let mut gpu = LastGpu::open().unwrap();
        let (last, near) = (Cache::new_ones(16), Cache::new(16));
        let masks = gpu.look_in(last.memory(), near.memory());
        let mut all: Vec<(&'static Engine, victris_engine::State)> = Vec::new();
        positions(|e, s| {
            let e = match all.last() {
                Some(l) if l.0.map.name == e.map.name => l.0,
                _ => Box::leak(Box::new(e.clone())),
            };
            all.push((e, *s));
        });
        let mut windows = Windows::default();
        let (mut cells, mut kinds, mut settled, mut found) = (0u64, [0u64; 5], 0u64, 0u64);
        let mut played = [0u64; 2];
        for (turn, part) in all.chunks(40).enumerate() {
            let x = turn % 2;
            let d = [1, 2, 3, 7][turn / 2 % 4];
            let (mut n_codes, mut lines, mut lists) = (0, Vec::new(), Vec::new());
            for (n, (e, s)) in part.iter().enumerate() {
                let win = Window::new(e);
                let w = world(&mut gpu, &mut windows, e, &win).expect("a map the GPU holds");
                let l = [turns(e, s, x), turns(e, s, 1 - x)];
                let at = l.each_ref().map(|l| {
                    let l = gpu.put_list(e, n_codes, l, &[], &[]);
                    n_codes += l.room();
                    l
                });
                assert!(gpu.put_node(n as u32, e, s, w, x, d, at, true));
                for k in 0..4usize {
                    let theirs = k % 2 == 1;
                    let own = &l[theirs as usize];
                    lines.push(Line { node: n as u32, theirs, turn: (k * 7919 % own.len()) as u32, cells: l[!theirs as usize].len() as u32, bodies: at[!theirs as usize].bodies, from: 0, from_body: 0 });
                }
                lists.push(l);
            }
            // (some of the answers are put in the tables between the first two and the others)
            for (fold, keys_only) in [(false, true), (true, true), (false, false), (true, false)] {
                let most = 1 << 20;
                let n = gpu.send_lines(0, &lines, masks, most, fold, false, keys_only).unwrap();
                gpu.wait(0).unwrap();
                let back = gpu.lines_back(0, n, most);
                let misses = back.misses;
                played[fold as usize] += back.played as u64;
                let mut first = 0;
                for l in &lines {
                    let (e, s) = &part[l.node as usize];
                    let win = Window::new(e);
                    let lead = |s: &victris_engine::State| counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp);
                    for k in 0..l.cells as usize {
                        let c = back.cell(first + k);
                        let (a, b) = if l.theirs { (k, l.turn as usize) } else { (l.turn as usize, k) };
                        let mut pair = [victris_engine::turn::RawTurn::IDLE; 2];
                        pair[x] = lists[l.node as usize][0][a];
                        pair[1 - x] = lists[l.node as usize][1][b];
                        let mut st = *s;
                        e.step(&mut st, &pair);
                        cells += 1;
                        kinds[c.what as usize] += 1;
                        if c.what == CPU {
                            continue;
                        }
                        let what = format!("{} {d} ticks, seat {x}, {:?} from {:?}", e.map.name, pair, s);
                        assert_eq!(c.g as i32, lead(&st) - lead(s), "{what}");
                        if st.result.is_some() {
                            assert_eq!((c.what, c.v), (EVEN, 0), "{what}");
                            continue;
                        }
                        let look = win.look(&st, d);
                        let want = win.settled(&st, x, &look);
                        let keys = [win.key_of(&st, x, &look).0, win.key_of(&st, 1 - x, &look).0];
                        if keys_only {
                            assert_eq!(c.what, MISS, "{what}");
                            let m = c.v as usize;
                            let q = &misses[m];
                            assert_eq!([q.key(), q.other()], keys, "{what}");
                            assert_eq!(q.here, lead(&st));
                            assert_eq!(q.side, [x, 1 - x].map(|i| victris_gpu::last::side_key(&st, i)));
                            let mut to = gpu.miss_state(0, m, e);
                            (to.seed, to.rng) = (st.seed, st.rng);
                            assert!(fold || victris_gpu::same_state(&to, &st), "{what}: {to:?} for {st:?}");
                            if fold && keys[0] % 3 == 0 {
                                let t = if d == 1 { &last } else { &near };
                                t.put(keys[0], Worth { v: (keys[0] % 1000) as f64 / 7.0, floor: [-5, 9] });
                            }
                        } else if let Some(v) = want {
                            settled += 1;
                            assert_eq!((c.what, c.v as i64), (EVEN, v as i64), "{what}");
                        } else {
                            let t = if d == 1 { &last } else { &near };
                            match t.get(keys[0]) {
                                Some(w) => {
                                    found += 1;
                                    assert_eq!((c.what, f64::from_bits(c.v), c.floor), (HIT, w.v, [-5, 9]), "{what}");
                                }
                                None => assert_eq!(c.what, MISS, "{what}"),
                            }
                        }
                    }
                    first += l.cells as usize;
                }
            }
        }
        // last ticks worked out in the same trip: once without the lists, then with them
        let (mut sure, mut back_of) = ([0u64; 5], [0u64; 2]);
        let (mut most, mut lost) = (0f64, 0u64);
        for (turn, (e, s)) in all.iter().step_by(9).enumerate() {
            let (last, near) = (Cache::new_ones(16), Cache::new(4));
            let masks = gpu.look_in(last.memory(), near.memory());
            let win = Window::new(e);
            let w = world(&mut gpu, &mut windows, e, &win).unwrap();
            let l = [turns(e, s, 0), turns(e, s, 1)];
            let at = [gpu.put_list(e, 0, &l[0], &[], &[]), gpu.put_list(e, 200_000, &l[1], &[], &[])];
            gpu.put_node(0, e, s, w, 0, 1, at, true);
            let lines: Vec<Line> = (0..3).map(|k| Line { node: 0, theirs: k % 2 == 1, turn: (k * 7) % at[k as usize % 2].n, cells: at[1 - k as usize % 2].n, bodies: at[1 - k as usize % 2].bodies, from: 0, from_body: 0 }).collect();
            for pass in 0..2 {
                let n = gpu.send_lines(0, &lines, masks, 1 << 16, true, true, false).unwrap();
                gpu.wait(0).unwrap();
                let back = gpu.lines_back(0, n, 1 << 16);
                let misses = back.misses.to_vec();
                for k in 0..n as usize {
                    let c = back.cell(k);
                    assert!(c.what == HIT || c.what == EVEN || (c.what == MISS && misses[c.v as usize].what == MIXED), "{c:?}");
                    back_of[pass] += (c.what == HIT) as u64;
                }
                for (m, q) in misses.iter().enumerate().filter(|m| m.1.rep as usize == m.0 && (m.1.what != SURE || m.0 % 5 == turn % 5)) {
                    let st = gpu.miss_state(0, m, e);
                    let gains = full(e, &st, 0);
                    let (floor, ceiling) = gains.bounds();
                    if q.what == MIXED {
                        assert!(floor < ceiling);
                        sure[1] += 1;
                    } else if q.what == DONE {
                        assert!(floor < ceiling);
                        let (n, m) = (gains.rows.len(), gains.cols.len());
                        let v = f64::from_bits(q.side[0]);
                        most = most.max(bracket(&gains.gains(), n, m, v));
                        for (k, sign) in [(q.key(), 1.0), (q.other(), -1.0)] {
                            // (another key can have taken its slot)
                            let Some(w) = last.get(k) else { lost += 1; continue };
                            assert_eq!((w.v, w.floor), (v * sign, if sign > 0.0 { [floor, -ceiling] } else { [-ceiling, floor] }));
                        }
                        sure[4] += 1;
                    } else if q.what == SURE {
                        assert_eq!((floor, ceiling), (q.val as i32, q.val as i32), "{} pass {pass} miss {m}, here {}: {st:?}", e.map.name, q.here);
                        for (k, v) in [(q.key(), q.val as i32), (q.other(), -q.val as i32)] {
                            let Some(w) = last.get(k) else { lost += 1; continue };
                            assert_eq!((w.v, w.floor), (v as f64, [v, -v]));
                        }
                        sure[0] += 1;
                    } else {
                        panic!("{q:?}");
                    }
                }
            }
        }
        eprintln!("last ticks in the same trip: {sure:?} (sure, mixed, -, -, mixed and done), farthest from the worth {most:e}, {lost} overwritten, found on each pass {back_of:?}; lists {:?}", gpu.lists_made());
        assert!(sure[0] > 200 && sure[4] > 10 && most < 1e-6 && lost * 20 < sure[0]);
        eprintln!("{} positions, {cells} pairs: {kinds:?} (found, whole, missing, the CPU's), {settled} settled, {found} found; played {played:?} (each, one of a kind)", all.len());
        assert!(kinds[CPU as usize] * 20 < cells && settled > 1000 && found > 1000);
    }
}
