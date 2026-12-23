//! A search led by the learned network alone (`pvnet`): no scripted play-out, no hp sums, no
//! hand-set move shares. Every line ends in the network's chance to win (or in the game's real
//! result when the line reaches one), and the network's reading of what each fighter does at a
//! position decides where the search looks first. Lines are as long as the network's
//! confidence makes them: a position where one turn is clearly right costs one visit a tick, so
//! the search reaches the positions the network rates and spends its visits finding ways into
//! them.
//!
//! Both fighters move at once. Each position keeps, per fighter, its own list of turns with
//! visit counts and results; each fighter picks by its own list (as `mcts` does), and the pair
//! of picks leads to the next position.

use crate::geom::P;
use crate::pvnet::{class_of, encode, encode_known, turns_full, Inputs, Known, Pass, PvNet};
use crate::rules::AttackKind;
use crate::state::{FState, State};
use crate::movemap::GOS;
use crate::observe::can_see;
use crate::setupbook::{Book, On};
use crate::stayout::{go_of, Gos};
use crate::turn::{AttackIn, RawTurn, TargetIn};
use crate::Engine;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Clone, Copy, Debug)]
pub struct PvConfig {
    /// how strongly the network's turn shares pull visits before results come in
    pub c: f32,
    /// share of every position's turn weights spread evenly, so no turn is shut out
    pub even: f32,
    /// the same at the root (self-play raises it to look wider)
    pub even_root: f32,
    /// a turn not yet tried counts as the position's own value less this
    pub fpu: f32,
    /// a line never runs longer than this many ticks
    pub depth: u32,
    /// The most positions the tree holds. When it is full the half the fewest lines ran
    /// through is dropped (`Search::room`); a position with its turn lists made takes about
    /// 3 kB, one without about 0.5 kB.
    pub max_nodes: usize,
    /// Lead shots (`Search::lead`): once this many lines ran through the root, and again each
    /// time that number doubles, each fighter's most searched shots at the other get copies
    /// aimed at the tiles the other could be standing on after its move. 0: the shot is only
    /// ever aimed at the tile the other stands on now.
    pub lead_at: u32,
    /// how many of a fighter's shots get the copies
    pub lead_turns: usize,
    /// With the lead shots, at a fighter out of sight: the most searched steps get shots at every tile the other can be on after its own turn,
    /// past corners and off a wall, however far off, also where no line reaches the tile it stands on now.
    pub lanes: bool,
    /// With `lanes`: the share of a step's shots is split among them by each one's odds to hit, counted over the ticks it flies with the other going by the
    /// network's shares, in place of the share of the lines that go to the tile it is aimed at this tick (`by_odds`). 1: the other never learns of the shot;
    /// 2: once the shot comes into its sight it gets out of the way if a step or dash can. 0: off.
    pub odds: u8,
    /// At every position, for either fighter: one that sees a shot which would hit it where it stands has its shares on the turns that still
    /// get it out of the way (`ways_out`), if there are any. `even` of the shares stays spread over all its turns, so that a hit may still be
    /// taken where it pays.
    pub dodge: bool,
    /// With `dodge`: who sees a shot that would miss it where it stands doesn't step or dash into its line either, where it could not get out again in time
    /// (`ways_past`). Without it nearly half of the hits that `dodge` leaves in the lines of the search begin that way.
    pub dodge_into: bool,
    /// With the lead shots: so many copies more of each, aimed at any tile of the map, so along any line a shot can fly (`lines_of_fire`):
    /// the ones that hit for most of the moves the search expects of the other. 0: none.
    pub rays: usize,
    /// With the lead shots: so many of a fighter's most searched frost throws get copies thrown at the tiles around the other (`frost_beside`).
    /// 0: none.
    pub frosts: usize,
    /// Shots and frost bursts at a fighter out of sight are on offer too (`pvnet::turns_with`):
    /// either side may fire at where the other stands though it cannot see it, as the engine
    /// allows. Off: an attack is offered only with the target in sight at the start of the tick.
    /// Indexed by fighter, so a search may give the blind attack to one side only.
    pub blind: [bool; 2],
    /// Where a fighter's blind attacks may be aimed, up to three tiles (a search over a guess at
    /// a hidden opponent gets every guess's tile, so the searches over the guesses offer the same
    /// shots and their shares add up). None in all three: the tile the other stood on at the root.
    pub blind_tiles: [Aim; 2],
    /// Shots at a fighter out of sight that a ray can still reach are on offer
    /// (`pvnet::turns_full`). Indexed by fighter: the searching side's own to take them, the
    /// other side's so the search knows where it can be hit.
    pub corner: [u8; 2],
    /// The frost burst is on offer where the rules take it, seen from the tile the turn ends on (`pvnet::REACH`): a step nearer
    /// brings an opponent 8 tiles off into its range. Both fighters, at every position.
    pub reach: bool,
    /// Two kinds of turn the list left out are on offer (`pvnet::WHOLE`): a shot or a frost with the dash that brings a hidden
    /// opponent into view, and the step onto the other's own tile, plain or with the repulsor. Both fighters, at every position.
    pub whole: bool,
    /// Every position is read by the network as each fighter knows it (`pvnet::encode_known`):
    /// out of sight a fighter's value and turn shares come from the other as it last saw it and
    /// the ticks since, never from where the other is in the line. For a network taught that
    /// way (`GameLog::samples_known`). What is known at the root is `Search::root_known`.
    pub known: bool,
    /// Moves a fighter may make at the root (`stayout::Gos`): its other turns there get no lines.
    /// 0: every move. Only the root is held to it; further on both play as ever.
    pub root_gos: [Gos; 2],
    /// What each move costs a fighter at the root beyond what the search sees, in the network's value
    /// (`stayout::StayOut::price`): taken off its turns' results where the root picks. What the root
    /// tells of its turns stays as found.
    pub root_price: [[f32; GOS]; 2],
    /// The same for a move together with an attack, by the attack's place in the rules' list, on top of
    /// the move's own: less than nothing for a turn that wins more than the search sees.
    pub root_with: [[[f32; GOS]; ATTACKS]; 2],
    /// winning setups in every position of the tree (the search on the processor only)
    pub tactics: Option<Tactics>,
}

/// Room for the rules' attacks in `PvConfig::root_with`.
pub const ATTACKS: usize = 4;

impl PvConfig {
    /// What turn `t` of fighter `x` costs at the root (`root_price`, `root_with`).
    pub fn price(&self, x: usize, t: &RawTurn) -> f32 {
        let go = go_of(t);
        let with = match t.attack {
            AttackIn::Named { attack, .. } => self.root_with[x].get(attack as usize).map_or(0.0, |w| w[go]),
            _ => 0.0,
        };
        self.root_price[x][go] + with
    }
    /// Whether some turn of fighter `x` has a price at the root.
    pub fn priced(&self, x: usize) -> bool {
        self.root_price[x].iter().chain(self.root_with[x].iter().flatten()).any(|p| *p != 0.0)
    }
}

/// What `sight_at` and `lists_at` need of the config: each fighter's blind aims, whether it has the
/// shots past a corner, and the setups.
#[derive(Clone, Copy)]
struct Aims {
    tiles: [Aim; 2],
    corner: [u8; 2],
    tactics: Option<Tactics>,
}

/// Winning setups that are on where the two see each other, in every position of the tree: the network does not know them.
#[derive(Clone, Copy)]
pub struct Tactics {
    pub book: &'static Book,
    /// What an hp a setup wins adds to the network's value for the side it is on for (and one of the
    /// other's takes off), before the `tanh`: the network does not know them. 0: nothing.
    pub value: f32,
    /// The share of a fighter's turn weights that goes to the turns of the setup that is on for it,
    /// so that lines try it. 0: only the network's own.
    pub share: f32,
}

impl std::fmt::Debug for Tactics {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} setups, value {}, share {}", self.book.lines, self.value, self.share)
    }
}

impl Tactics {
    /// The setup that is on for fighter `f`, if the two see each other.
    fn on(&self, e: &Engine, s: &State, f: usize) -> Option<On<'static>> {
        self.book.on(s, f).filter(|_| can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos))
    }

    /// What the setups that are on add to the network's value for fighter 0, before the `tanh`.
    fn adds(&self, e: &Engine, s: &State) -> f32 {
        let hp = |f: usize| self.on(e, s, f).map_or(0.0, |t| t.entry.net);
        if self.value != 0.0 { (hp(0) - hp(1)) * self.value } else { 0.0 }
    }

    /// Gives the setup's turns their share of `list`, and puts those in that are not there.
    fn offered(&self, e: &Engine, s: &State, f: usize, list: &mut Vec<Act>) {
        let Some(on) = (self.share > 0.0).then(|| self.on(e, s, f)).flatten() else { return };
        list.iter_mut().for_each(|a| a.prior *= 1.0 - self.share);
        for (odds, t) in self.book.turns(&on) {
            let Some(act) = Act::new(&t, odds * self.share) else { continue };
            match list.iter_mut().find(|a| a.code == act.code) {
                Some(a) => a.prior += act.prior,
                None => list.push(act),
            }
        }
    }
}

/// Tiles an attack at a fighter out of sight may be aimed at.
pub type Aim = [Option<P>; 3];

impl Default for PvConfig {
    fn default() -> PvConfig {
        PvConfig { c: 1.5, even: 0.05, even_root: 0.05, fpu: 0.2, depth: 80, max_nodes: 400_000, lead_at: 0, lead_turns: 3, lanes: false, odds: 0, dodge: false, dodge_into: false, rays: 0, frosts: 0, blind: [false; 2], blind_tiles: [[None; 3]; 2], corner: [0; 2], reach: false, whole: false, known: false, root_gos: [0; 2], root_price: [[0.0; GOS]; 2], root_with: [[[0.0; GOS]; ATTACKS]; 2], tactics: None }
    }
}

/// The hash of a tree key (position, both turns): one multiplication, folded. The table is
/// only ever looked up by key, never walked, so how it hashes changes nothing a search does;
/// the standard hasher is built to resist chosen keys and took several times as long.
#[derive(Clone, Copy, Default)]
pub struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(self.0 ^ *b as u64);
        }
    }
    fn write_u64(&mut self, k: u64) {
        let x = (self.0 ^ k).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = x ^ (x >> 32);
    }
}

type Index = HashMap<u64, u32, BuildHasherDefault<KeyHasher>>;

/// One turn a fighter may take at a position, with the search's counts for it. Sixteen bytes:
/// a tree of 150,000 positions holds some three million of these and they are most of what
/// it weighs. The turn itself is kept packed (`RawTurn::pack`); spelled out it took 28 of an
/// `Act`'s 40 bytes and is only read for the one turn a line plays. (Measured 2026-11-24 with
/// `pvbench`: the smaller lists make the search no faster, a line waits once for a list to
/// arrive from memory however long it is, but the tree takes far less room.)
#[derive(Clone, Copy, Debug)]
pub struct Act {
    code: u32,
    pub prior: f32,
    pub n: u32,
    /// summed results, from this fighter's side (-1 lost to 1 won)
    pub w: f32,
}

impl Act {
    /// None for a turn that does not pack (`RawTurn::pack`); no turn the search makes is one.
    fn new(turn: &RawTurn, prior: f32) -> Option<Act> {
        debug_assert!(turn.pack().is_some(), "a turn that does not pack: {turn:?}");
        turn.pack().map(|code| Act { code, prior, n: 0, w: 0.0 })
    }

    #[inline]
    pub fn turn(&self) -> RawTurn {
        RawTurn::unpack(self.code)
    }

    /// The turn as it is packed, and an entry from its parts (for trees kept elsewhere: `victris_gpusearch`).
    pub fn code(&self) -> u32 {
        self.code
    }
    pub fn of(code: u32, prior: f32, n: u32, w: f32) -> Act {
        Act { code, prior, n, w }
    }
}

struct Node {
    acts: [Vec<Act>; 2],
    n: u32,
    /// the results of those lines for fighter 0, added up (as `Act::w` over its turns)
    sum: f32,
    /// of those lines, the ones under way
    fly: u32,
    /// the network's value of this position for fighter 0
    v: f32,
    kids: Vec<(u32, u32)>,
    /// The position itself, kept from the first time a line is played on from here. A line
    /// then starts from the kept position nearest its end and plays only the turns after it,
    /// where it used to play every turn from the root again: on a line of four or five
    /// ticks all but the last were positions the search had already been through.
    state: Option<std::sync::Arc<State>>,
    /// While the turn lists are not made (`acts` empty): the network's second hidden layer for
    /// both views, from which `lists_at` makes them. A new position needs only its value;
    /// its lists are read the first time a line is played on from it, and about half the
    /// positions of a tree never see that line.
    rest: Option<Box<[f32]>>,
    /// with `PvConfig::known`: what the fighters know of each other here
    known: Option<Box<Known>>,
}

/// Reads many positions at once on another part of the chip, the GPU (`Search::iterate_batched`).
/// A slot holds the views of one batch (two a position) from `put` until its answers are taken.
pub trait Reader: Sync {
    fn slots(&self) -> usize;
    /// positions (two views each) a slot holds
    fn room(&self) -> usize;
    fn put(&self, slot: usize, view: usize, x: &Inputs);
    fn go(&self, slot: usize, views: usize);
    fn done(&self, slot: usize) -> bool;
    /// a batch came back broken: its answers never will be
    fn failed(&self) -> bool;
    /// chips it reads on, at most `CHIPS`: each has `Batching::deep` batches out at once
    fn chips(&self) -> usize { 1 }
    /// the chip a slot belongs to
    fn chip(&self, _slot: usize) -> usize { 0 }
    /// positions this slot holds, at most `room`
    fn fits(&self, _slot: usize) -> usize { self.room() }
    /// how long a batch takes on a chip, against the others: the next batch goes where it would be back first
    fn cost(&self, _chip: usize) -> f32 { 1.0 }
    /// the view's score and its number for each kind of turn
    fn out(&self, slot: usize, view: usize, to: &mut [f32; 1 + crate::pvnet::CLASSES]);
}

/// A thread's place in the Mac's queue for the cores. A thread started by another gets the
/// ordinary one, not its starter's: the bot's search would wait for helpers that anything else
/// on the machine can push off their cores.
#[derive(Clone, Copy)]
pub struct Rank(u32);
#[cfg(target_os = "macos")]
extern "C" {
    fn qos_class_self() -> u32;
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}
impl Rank {
    #[cfg(target_os = "macos")]
    pub fn mine() -> Rank { Rank(unsafe { qos_class_self() }) }
    #[cfg(target_os = "macos")]
    pub fn take(self) { if self.0 != 0 { unsafe { pthread_set_qos_class_self_np(self.0, 0); } } }
    #[cfg(not(target_os = "macos"))]
    pub fn mine() -> Rank { Rank(0) }
    #[cfg(not(target_os = "macos"))]
    pub fn take(self) {}
}

/// Most chips a `Reader` reads on.
pub const CHIPS: usize = 2;

/// When a chip had a batch out: since when it has, and for how long it had before.
#[derive(Default)]
struct Spell { since: Option<std::time::Instant>, had: std::time::Duration }

/// A position waiting in a batch.
/// (`s`, the position, only when its turn lists are made as soon as its answers are back)
struct Held { line: u32, key: u64, adds: f32, s: Option<Box<State>>, between: Option<std::sync::Arc<State>> }

/// The batch being filled, the slots free, and the answers back but not yet taken.
struct Fill { cur: Option<usize>, n: usize, free: Vec<usize>, back: Vec<(usize, usize, usize)> }

struct Batches<'r> {
    r: &'r dyn Reader,
    /// send a batch once it has this many positions and the reader has fewer than `deep` under way
    least: usize,
    deep: usize,
    /// the search is over: whoever still waits for a free slot gives its position up
    over: std::sync::atomic::AtomicBool,
    fill: std::sync::Mutex<Fill>,
    items: Vec<Vec<std::cell::UnsafeCell<Option<Held>>>>,
    written: Vec<std::sync::atomic::AtomicUsize>,
    closed: Vec<std::sync::atomic::AtomicUsize>,
    left: Vec<std::sync::atomic::AtomicUsize>,
    /// 0 filling or free, 1 sent, 2 answers taken up
    phase: Vec<std::sync::atomic::AtomicUsize>,
    /// when each slot's batch went to the reader, in nanoseconds from `born`
    went: Vec<std::sync::atomic::AtomicU64>,
    born: std::time::Instant,
    /// batches closed and not back, by chip
    flying: [std::sync::atomic::AtomicUsize; CHIPS],
    spells: [std::sync::Mutex<Spell>; CHIPS],
    sent_to: [std::sync::atomic::AtomicUsize; CHIPS],
    sent: std::sync::atomic::AtomicUsize,
    /// groups of answers back, so that a thread with nothing to do need not take the lock to see there are none
    ready: std::sync::atomic::AtomicUsize,
}
unsafe impl Sync for Batches<'_> {}

impl<'r> Batches<'r> {
    fn new(r: &'r dyn Reader, least: usize, deep: usize) -> Batches<'r> {
        use std::sync::atomic::AtomicUsize;
        let k = r.slots();
        let zeros = || (0..k).map(|_| AtomicUsize::new(0)).collect::<Vec<_>>();
        Batches {
            r, least: least.min(r.room()), deep, over: false.into(),
            fill: std::sync::Mutex::new(Fill { cur: None, n: 0, free: (0..k).collect(), back: Vec::new() }),
            items: (0..k).map(|_| (0..r.room()).map(|_| std::cell::UnsafeCell::new(None)).collect()).collect(),
            written: zeros(), closed: zeros(), left: zeros(), phase: zeros(), went: (0..k).map(|_| Default::default()).collect(), born: std::time::Instant::now(), flying: Default::default(), spells: Default::default(), sent_to: Default::default(), sent: AtomicUsize::new(0), ready: AtomicUsize::new(0),
        }
    }
    /// Whether any batch is out.
    fn any_out(&self) -> bool {
        self.flying.iter().any(|f| f.load(std::sync::atomic::Ordering::Relaxed) > 0)
    }
    /// When the oldest batch the reader has now went to it (None: it has none). A batch closed
    /// but still waiting for a position from a thread that lost its core has not gone.
    fn out_since(&self) -> Option<std::time::Instant> {
        use std::sync::atomic::Ordering::SeqCst;
        let oldest = (0..self.phase.len()).filter(|&k| self.phase[k].load(SeqCst) == 1).map(|k| self.went[k].load(SeqCst)).min()?;
        Some(self.born + std::time::Duration::from_nanos(oldest))
    }
    /// Batches out on `chip` before and after one more, or one fewer; keeps its spells.
    fn count(&self, chip: usize, up: bool) {
        use std::sync::atomic::Ordering::SeqCst;
        let mut s = grab(&self.spells[chip]);
        if up {
            if self.flying[chip].fetch_add(1, SeqCst) == 0 { s.since = Some(std::time::Instant::now()); }
        } else if self.flying[chip].fetch_sub(1, SeqCst) == 1 {
            if let Some(t) = s.since.take() { s.had += t.elapsed(); }
        }
    }
    /// A free slot for the next batch: on the chip where it would be back first.
    fn pick(&self, f: &mut Fill) -> Option<usize> {
        if self.r.chips() == 1 { return f.free.pop(); }
        let when = |c: usize| (self.flying[c].load(std::sync::atomic::Ordering::Relaxed) + 1) as f32 * self.r.cost(c);
        let i = (0..f.free.len()).min_by(|a, b| when(self.r.chip(f.free[*a])).total_cmp(&when(self.r.chip(f.free[*b]))))?;
        Some(f.free.swap_remove(i))
    }
    /// Sends slot `k` when it is closed and all its positions are written (once).
    fn send(&self, k: usize) {
        use std::sync::atomic::Ordering::SeqCst;
        let n = self.closed[k].load(SeqCst);
        if n > 0 && self.written[k].load(SeqCst) == n && self.closed[k].compare_exchange(n, 0, SeqCst, SeqCst).is_ok() {
            self.left[k].store(n, SeqCst);
            self.sent.fetch_add(1, SeqCst);
            self.sent_to[self.r.chip(k)].fetch_add(1, SeqCst);
            self.went[k].store(self.born.elapsed().as_nanos() as u64, SeqCst);
            self.r.go(k, 2 * n);
            self.phase[k].store(1, SeqCst);
        }
    }
    /// Closes the batch being filled if it is worth sending now.
    fn close(&self, least: usize) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        if (0..self.r.chips()).all(|c| self.flying[c].load(SeqCst) >= self.deep) { return false; }
        // (a look without the lock would do as well; this one is rare)
        let mut f = grab(&self.fill);
        let Some(k) = f.cur else { return false };
        if f.n < least.min(self.r.fits(k)) || self.flying[self.r.chip(k)].load(SeqCst) >= self.deep { return false; }
        self.count(self.r.chip(k), true);
        self.closed[k].store(f.n, SeqCst);
        f.cur = None;
        f.n = 0;
        drop(f);
        self.send(k);
        true
    }
    /// Takes up answers that are back: at most eight positions, turned into tree positions.
    fn take(&self, e: &Engine, net: &PvNet, even: f32, aim: Aims, outs: &std::sync::Mutex<Vec<Seen>>, answered: &std::sync::atomic::AtomicUsize, pass: &mut Pass, buf: &mut Vec<RawTurn>) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        use crate::pvnet::CLASSES;
        for k in 0..self.phase.len() {
            if self.phase[k].load(SeqCst) == 1 && self.r.done(k) && self.phase[k].compare_exchange(1, 2, SeqCst, SeqCst).is_ok() {
                self.count(self.r.chip(k), false);
                let n = self.left[k].load(SeqCst);
                let mut f = grab(&self.fill);
                for a in (0..n).step_by(8) { f.back.push((k, a, (a + 8).min(n))); }
                self.ready.fetch_add(n.div_ceil(8), SeqCst);
            }
        }
        if self.ready.load(SeqCst) == 0 { return false; }
        let Some((k, a, b)) = grab(&self.fill).back.pop() else { return false };
        self.ready.fetch_sub(1, SeqCst);
        let mut o = [[0.0f32; 1 + CLASSES]; 2];
        let mut rest = [0.0f32; 2 * CLASSES];
        let mut seen: Vec<Seen> = Vec::with_capacity(8);
        for i in a..b {
            let h = unsafe { (*self.items[k][i].get()).take().unwrap() };
            for f in 0..2 {
                self.r.out(k, 2 * i + f, &mut o[f]);
                rest[f * CLASSES..(f + 1) * CLASSES].copy_from_slice(&o[f][1..]);
            }
            let v = ((o[0][0] - o[1][0]) * 0.5 + h.adds).tanh();
            // alone, a thread leaves the turn lists until a line is played on from the position
            let child = match &h.s {
                None => Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: Some(Box::new(rest)), known: None },
                Some(s) => Node { acts: lists_at(e, net, None, s, even, aim, &rest, pass, buf), n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: None, known: None },
            };
            seen.push(Seen { line: h.line, key: h.key, value: v, child: Some(child), between: h.between });
        }
        let m = seen.len();
        grab(outs).append(&mut seen);
        answered.fetch_add(m, SeqCst);
        if self.left[k].fetch_sub(m, SeqCst) == m {
            self.written[k].store(0, SeqCst);
            self.phase[k].store(0, SeqCst);
            grab(&self.fill).free.push(k);
        }
        true
    }
    /// Plays a job out and puts the position it leads to in the batch being filled; with `lists`
    /// its turn lists are made as soon as its answers are back.
    fn play(&self, lists: bool, e: &Engine, net: &PvNet, root: &State, even: f32, aim: Aims, job: Job, outs: &std::sync::Mutex<Vec<Seen>>, answered: &std::sync::atomic::AtomicUsize, x: &mut Inputs, pass: &mut Pass, buf: &mut Vec<RawTurn>) {
        use std::sync::atomic::Ordering::SeqCst;
        let mut s = match &job.base { Some(state) => **state, None => *root };
        let mut between = None;
        if job.steps == 2 {
            e.step(&mut s, &job.pairs[0]);
            between = Some(std::sync::Arc::new(s));
        }
        e.step(&mut s, &job.pairs[1]);
        if let Some(v) = outcome(&s) {
            grab(outs).push(Seen { line: job.line, key: job.key, value: v, child: None, between });
            answered.fetch_add(1, SeqCst);
            return;
        }
        let (k, i) = loop {
            let mut f = grab(&self.fill);
            if f.cur.is_none() { f.cur = self.pick(&mut f); f.n = 0; }
            if let Some(k) = f.cur {
                let i = f.n;
                f.n += 1;
                if f.n == self.r.fits(k) {
                    self.count(self.r.chip(k), true);
                    self.closed[k].store(f.n, SeqCst);
                    f.cur = None;
                    f.n = 0;
                }
                break (k, i);
            }
            drop(f);
            if self.over.load(SeqCst) { return; }
            if !self.take(e, net, even, aim, outs, answered, pass, buf) { std::hint::spin_loop(); }
        };
        for f in 0..2 {
            encode(e, &s, f, x);
            self.r.put(k, 2 * i + f, x);
        }
        unsafe { *self.items[k][i].get() = Some(Held { line: job.line, key: job.key, adds: aim.tactics.map_or(0.0, |t| t.adds(e, &s)), s: lists.then(|| Box::new(s)), between }) };
        self.written[k].fetch_add(1, SeqCst);
        self.send(k);
    }
}

/// How a search in batches runs (`Search::iterate_batched`).
#[derive(Clone, Copy, Debug)]
pub struct Batching<'a> {
    /// lines under way at once
    pub flight: usize,
    /// a batch goes once it has this many positions and fewer than `deep` are out
    pub least: usize,
    pub deep: usize,
    /// give up on the reader when a batch is out and nothing has come back for this long
    pub patience: std::time::Duration,
    /// lines still out this long after `until` are not waited for any longer; zero: `until` is
    /// kept to the microsecond and the lines out (half a percent of a move's) are always left out
    pub grace: std::time::Duration,
    /// what a turn is credited with for a line still under way through it, between two marks:
    /// 1, a lost game; 0, the turn's result so far, so that only its count goes up. Lost games
    /// spread the lines wider, and with many under way over turns that are worse.
    pub loss: f32,
    /// a line under way counts, at every position above its last pair of turns, as the average
    /// result of the pair it took there, not of each fighter's turn whatever the other did. Its
    /// result will be close to that, so the choices made meanwhile hardly miss it. Without it the
    /// two fighters' choices go in step (`Search::in_step`): each turn meets fewer of the
    /// other's. (`loss` then holds for a line's last pair only)
    pub by_pair: bool,
    /// a line that came to a pair of turns another line is having read starts again from the root
    /// once that position is there. Otherwise it goes on down from the new position, and the
    /// lines that waited there spread over its turns by the network's odds alone.
    pub again: bool,
    /// the entry limit: no more than 1 + `cap` x its lines so far are under way through a position
    /// (the root apart). A line that comes to a full one waits, and starts again from the root
    /// when the next batch is back. 0: no limit.
    pub cap: f32,
    /// threads that may work now, the tree's owner among them: looked at all the time, so whoever
    /// holds it can take threads away and give them back while the search runs. 0 counts as 1,
    /// and there are never more than the search was started with. None: all of those.
    pub cores: Option<&'a std::sync::atomic::AtomicUsize>,
}

impl Default for Batching<'_> {
    fn default() -> Self {
        Batching { flight: 512, least: 128, deep: 2, patience: std::time::Duration::from_millis(60), grace: std::time::Duration::from_millis(10), loss: ON_ITS_WAY, by_pair: false, again: false, cap: 0.0, cores: None }
    }
}

/// What a search in batches did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batched {
    pub lines: u32,
    pub batches: usize,
    /// the reader was given up on (`Batching::patience`, or a batch came back broken): its slots
    /// may still be written to, so it must not be used again before all of them are back. The
    /// tree is whole: the lines that were out are taken back as if they had never started.
    pub gave_up: bool,
    /// the time was up and the last lines were not back yet (`Batching::grace`): they were taken
    /// back in the same way, and the same holds for the slots. Nothing is wrong with the reader.
    pub cut: bool,
    /// how long the tree's owner had nothing to do but wait for a batch
    pub waited: std::time::Duration,
    /// how often a line had to wait: for a position another line was having read, or at a full one
    pub waits: u32,
    /// by chip: how long it had a batch out, and batches sent to it
    pub had: [std::time::Duration; CHIPS],
    pub sent_to: [usize; CHIPS],
}

pub struct Search<'a> {
    e: &'a Engine,
    net: &'a PvNet,
    pub cfg: PvConfig,
    /// `aims` at the root of the latest call
    aim: Aims,
    nodes: Vec<Node>,
    index: Index,
    path: Vec<(u32, u16, u16)>,
    pass: Pass,
    x: Inputs,
    buf: Vec<RawTurn>,
    /// length of every line searched, by ticks (the last slot holds that and longer)
    pub depth_hist: [u64; 64],
    /// lines through the root when its lead shots were last added (0: not yet for this root)
    led: u32,
    onward: Onward,
    /// `model_opponent`: the seat whose turn shares come from a second network
    model: Model<'a>,
    /// With `PvConfig::known`: what the fighters know of each other at the root, set by the
    /// caller before a search from a new root (None: `Known::start`). A root kept from an
    /// earlier search keeps what was known along the line that led to it.
    pub root_known: Option<Known>,
}

/// A second network and the seat it gives the turn shares for.
type Model<'a> = Option<(&'a PvNet, usize)>;

/// `Search::root_cells`: the root as a table, `rows` turns of one fighter by `cols` of the
/// other, row by row; a cell is (mean result for the rows' fighter, lines through the pair).
pub struct RootCells {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<(f32, u32)>,
}

/// One of our turns as `Search::weigh` left it.
#[derive(Clone, Copy, Debug)]
pub struct WeighedTurn {
    pub turn: RawTurn,
    /// its result against the mix it was chosen by: `trust` of the turns the search expects of
    /// the other fighter and the rest their best answer to our usual play
    pub worth: f32,
    /// its mean against the turns the search expects of the other fighter
    pub expected: f32,
    /// its result against their best answer to our usual play, and that answer (one turn of
    /// theirs, the same for every turn weighed)
    pub worst: f32,
    pub worst_to: RawTurn,
    /// lines under the turn
    pub lines: u32,
}

/// One of our turns in the table `Search::mixed` solved.
#[derive(Clone, Copy, Debug)]
pub struct MixTurn {
    pub turn: RawTurn,
    /// its visits and mean result in the search so far
    pub visits: u32,
    pub mean: f32,
    /// how often the solved table plays it
    pub share: f32,
    /// the answer in the table that leaves it least, and what that is
    pub worst_to: RawTurn,
    pub worst: f32,
}

/// A search's tree on its own, to keep between ticks (`Search::into_tree`, `Search::start_from`).
pub struct Tree {
    nodes: Vec<Node>,
    index: Index,
}

impl Tree {
    /// Lines that ran through the root.
    pub fn visits(&self) -> u32 {
        self.nodes.first().map(|n| n.n).unwrap_or(0)
    }
}

/// A finished game's result for fighter 0.
pub fn outcome(s: &State) -> Option<f32> {
    s.result.map(|r| match r.winner {
        Some(1) => 1.0,
        Some(_) => -1.0,
        None => 0.0,
    })
}

/// A new position for the tree: the network's value of it, and what is needed to make its
/// turn lists later (`lists_at`).
/// With `model` (a second network and a seat) that seat's turn shares will come from the
/// second network (`Search::model_opponent`): its second hidden layer is kept after the two.
fn sight_at(e: &Engine, net: &PvNet, model: Model, s: &State, known: Option<Known>, aim: Aims, x: &mut Inputs, pass: &mut Pass) -> Node {
    let h2 = net.h2;
    let mut g = [0.0f32; 2];
    let extra = model.map(|(m, _)| m.h2).unwrap_or(0);
    let mut rest = vec![0.0f32; 2 * h2 + extra].into_boxed_slice();
    for f in 0..2 {
        match &known {
            Some(k) => encode_known(e, s, f, k, x),
            None => encode(e, s, f, x),
        }
        net.hidden(x, pass);
        g[f] = pass.g;
        rest[f * h2..(f + 1) * h2].copy_from_slice(&pass.a2[..h2]);
        if let Some((m, _)) = model.filter(|(_, seat)| *seat == f) {
            m.hidden(x, pass);
            rest[2 * h2..].copy_from_slice(&pass.a2[..extra]);
        }
    }
    let v = ((g[0] - g[1]) * 0.5 + aim.tactics.map_or(0.0, |t| t.adds(e, s))).tanh();
    Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: Some(rest), known: known.map(Box::new) }
}

/// Where each fighter aims an attack at the other out of sight (`PvConfig::blind`): the tile the
/// other stood on at the search's root, the last a fighter can be taken to know of it.
fn aims(cfg: &PvConfig, root: &State) -> Aims {
    let tiles = [0, 1].map(|f| match (cfg.blind[f], cfg.blind_tiles[f].iter().any(Option::is_some)) {
        (false, _) => [None; 3],
        (true, true) => cfg.blind_tiles[f],
        (true, false) => [Some(root.fighters[1 - f].pos), None, None],
    });
    let bit = |on: bool, b: u8| if on { b } else { 0 };
    let more = bit(cfg.reach, crate::pvnet::REACH) + bit(cfg.whole, crate::pvnet::WHOLE) + bit(cfg.dodge, crate::pvnet::DODGE) + bit(cfg.dodge && cfg.dodge_into, crate::pvnet::INTO);
    Aims { tiles, corner: cfg.corner.map(|c| c + more), tactics: cfg.tactics }
}

/// `aims` as its parts: each fighter's tiles, and `pvnet::turns_full`'s `corner`, with the bits of `reach`, `whole`, `dodge` and `dodge_into`.
pub fn aims_of(cfg: &PvConfig, root: &State) -> ([Aim; 2], [u8; 2]) {
    let a = aims(cfg, root);
    (a.tiles, a.corner)
}

/// The turn lists of the position `s` whose second hidden layers `sight_at` left in `rest`:
/// each fighter's turns with the network's shares (`even` of them spread evenly).
fn lists_at(e: &Engine, net: &PvNet, model: Model, s: &State, even: f32, aim: Aims, rest: &[f32], pass: &mut Pass, buf: &mut Vec<RawTurn>) -> [Vec<Act>; 2] {
    let h2 = net.h2;
    let mut acts: [Vec<Act>; 2] = [Vec::new(), Vec::new()];
    for f in 0..2 {
        match model.filter(|(_, seat)| *seat == f) {
            Some((m, _)) => {
                pass.a2[..m.h2].copy_from_slice(&rest[2 * h2..2 * h2 + m.h2]);
                m.numbers(pass);
            }
            // (a position read in a batch comes with the numbers themselves)
            None if rest.len() == 2 * crate::pvnet::CLASSES && h2 != crate::pvnet::CLASSES => {
                pass.logits.copy_from_slice(&rest[f * crate::pvnet::CLASSES..(f + 1) * crate::pvnet::CLASSES]);
            }
            None => {
                pass.a2[..h2].copy_from_slice(&rest[f * h2..(f + 1) * h2]);
                net.numbers(pass);
            }
        }
        turns_full(e, s, f, &aim.tiles[f], aim.corner[f], buf);
        let logits = &pass.logits;
        let mut top = f32::MIN;
        let mut list: Vec<Act> = Vec::with_capacity(buf.len());
        // Turns of one kind (`class_of`) that differ only in their aim (blind attacks at more
        // than one tile) share that kind's share, rather than each getting all of it.
        let mut same = [0u16; 256];
        for t in buf.iter() {
            same[class_of(t) & 255] += 1;
        }
        for t in buf.iter() {
            let c = class_of(t);
            let number = logits[c] - (same[c & 255].max(1) as f32).ln();
            let Some(act) = Act::new(t, number) else { continue };
            top = top.max(number);
            list.push(act);
        }
        let mut total = 0.0f32;
        for a in list.iter_mut() {
            a.prior = (a.prior - top).exp();
            total += a.prior;
        }
        if let Some(out) = if aim.corner[f] & crate::pvnet::DODGE != 0 { ways_past(e, s, f, aim.corner[f] & crate::pvnet::INTO != 0) } else { None } {
            let saved: f32 = list.iter().filter(|a| out[feet(&a.turn())]).map(|a| a.prior).sum();
            if saved > 1e-6 * total {
                list.iter_mut().filter(|a| !out[feet(&a.turn())]).for_each(|a| a.prior = 0.0);
                total = saved;
            }
        }
        let flat = 1.0 / list.len() as f32;
        for a in list.iter_mut() {
            a.prior = (1.0 - even) * a.prior / total.max(1e-9) + even * flat;
        }
        if let Some(t) = aim.tactics {
            t.offered(e, s, f, &mut list);
        }
        acts[f] = list;
    }
    acts
}

/// What a turn does with its feet: 0 stay, 1 to 8 a step, 9 to 16 a dash.
pub fn feet(t: &RawTurn) -> usize {
    match (t.dash, t.mv) {
        (crate::turn::DirIn::Dir(d), _) => 9 + (d as usize & 7),
        (_, crate::turn::DirIn::Dir(d)) => 1 + (d as usize & 7),
        _ => 0,
    }
}

/// `PvConfig::dodge`: which of fighter `f`'s 17 ways to use its feet this tick (`feet`) still get it past every shot of the other that is in its sight now,
/// the other standing: with that alone, or with one step or one dash more as soon as it is ready. None: no such shot would hit it where it stands, or
/// nothing it can do gets it out.
pub fn ways_out(e: &Engine, s: &State, f: usize) -> Option<[bool; 17]> {
    ways_past(e, s, f, false)
}

/// `ways_out`, and with `into` (`PvConfig::dodge_into`) also where no such shot would hit it as it stands: the ways that are not among them then are those
/// that take it into the line of a shot it sees, too late to leave it again. None: all of them get it past.
pub fn ways_past(e: &Engine, s: &State, f: usize, into: bool) -> Option<[bool; 17]> {
    const DEEP: usize = 9;
    let (rules, map, me) = (&e.rules, &e.map, &s.fighters[f]);
    if s.n_projectiles == 0 || me.state != FState::Idle || me.invulnerable {
        return None;
    }
    // the tiles those shots cross, tick by tick
    let mut crossed: Vec<(usize, P)> = Vec::new();
    let mut tiles = Vec::new();
    for p in s.projectiles() {
        if p.owner as usize == f || !crate::observe::can_see(rules, map, me.pos, p.pos) {
            continue;
        }
        let mut p = *p;
        for k in 0..DEEP {
            let flies = crate::step::fly_on(map, &mut p, &mut tiles);
            crossed.extend(tiles.iter().map(|t| (k, *t)));
            if !flies {
                break;
            }
        }
    }
    if crossed.is_empty() || !into && !crossed.iter().any(|c| c.1 == me.pos) {
        return None;
    }
    // is a fighter on `at` from tick `a` to before tick `b` missed?
    let clear = |at: P, a: usize, b: usize| !crossed.iter().any(|c| c.1 == at && c.0 >= a && c.0 < b);
    let there = s.fighters[1 - f];
    let step = |at: P, d: u8| {
        let to = [at[0] + crate::geom::DIR_VEC[d as usize][0], at[1] + crate::geom::DIR_VEC[d as usize][1]];
        (!map.step_blocked(at, d) && !(there.alive && there.pos == to)).then_some(to)
    };
    // (a dash against a wall goes nowhere, but no shot hits it in that tick either)
    let dash = |at: P, d: u8| {
        let mut to = at;
        for _ in 0..rules.dash_distance {
            match step(to, d) {
                Some(next) => to = next,
                None => break,
            }
        }
        to
    };
    // from tick `k` on, on `at`, its step ready at tick `m`, its dash at tick `n`
    let later = |at: P, k: usize, m: usize, n: usize| {
        let (m, n) = (m.max(k), n.max(k));
        clear(at, k, DEEP)
            || clear(at, k, m) && (0..8).any(|d| step(at, d).is_some_and(|to| clear(to, m, DEEP)))
            || clear(at, k, n) && (0..8).any(|d| clear(dash(at, d), n + 1, DEEP))
    };
    let (walks, dashes) = (me.cd_move.max(0) as usize, me.cd_dash.max(0) as usize);
    let mut out = [false; 17];
    out[0] = clear(me.pos, 0, 1) && later(me.pos, 1, walks, dashes);
    for d in 0..8u8 {
        out[1 + d as usize] = match step(me.pos, d) {
            Some(to) if walks == 0 => clear(to, 0, 1) && later(to, 1, rules.move_cooldown.max(0) as usize, dashes),
            _ => out[0],
        };
        // no shot hits a fighter in the tick of its dash
        out[9 + d as usize] = if dashes == 0 {
            let up = 1 + rules.dash_recovery.max(0) as usize;
            later(dash(me.pos, d), 1, walks.max(up), rules.dash_cooldown.max(0) as usize)
        } else {
            out[0]
        };
    }
    (out.contains(&true) && !(into && out == [true; 17])).then_some(out)
}

/// `PvConfig::frosts`: copies of fighter `x`'s most searched frost throws at the other's tile, thrown at the eight tiles around it, so that the
/// blast still covers the tile but shuts another way out. True when one was added.
fn frost_beside(e: &Engine, cfg: &PvConfig, root: &State, x: usize, acts: &mut Vec<Act>) -> bool {
    if cfg.frosts == 0 {
        return false;
    }
    let Some((frost, reach)) = e.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind { AttackKind::Area { range, .. } => Some((i, range)), _ => None }) else { return false };
    let at = root.fighters[1 - x].pos;
    let mut throws: Vec<usize> = (0..acts.len())
        .filter(|&i| {
            let a = &acts[i];
            a.n > 0 && matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == frost && t == at)
        })
        .collect();
    throws.sort_by_key(|&i| std::cmp::Reverse(acts[i].n));
    throws.truncate(cfg.frosts);
    let mut added = false;
    for i in throws {
        let (turn, prior) = (acts[i].turn(), acts[i].prior);
        let from = {
            let mut pair = [RawTurn::IDLE; 2];
            pair[x] = RawTurn { attack: AttackIn::None, ..turn };
            let mut s = *root;
            e.step(&mut s, &pair);
            s.fighters[x].pos
        };
        for d in crate::geom::DIR_VEC {
            let to = crate::geom::add(at, d);
            // on the map, in reach and in line of sight as the throw asks, and still covering the tile
            if to == from || e.map.is_wall(to) || crate::geom::chebyshev(from, to) > reach || !e.map.has_line_of_sight(from, to) || !e.map.in_blast(to, 1, at) {
                continue;
            }
            let turn = RawTurn { attack: AttackIn::Named { attack: frost as u8, target: TargetIn::Tile(to) }, ..turn };
            if acts.iter().any(|b| b.turn() == turn) {
                continue;
            }
            let Some(act) = Act::new(&turn, prior / 9.0) else { continue };
            acts.push(act);
            added = true;
        }
    }
    added
}

/// `PvConfig::rays`: the lines a shot from `from` can fly along that no aim at one of `stands` gives and that hit fighter `o` for at least as
/// much of what it is expected to do (`expected`: the tiles it goes to this turn, with their shares) as the best of those. A line hits it on a
/// tile it sweeps in the turn it is fired, when the other does not know of it yet, or when it sweeps in the next turn every tile the other can
/// then be on. The aim that stands for a line is the nearest tile of the map on it. Each comes with the share of the moves it hits.
fn lines_of_fire(e: &Engine, cfg: &PvConfig, root: &State, o: usize, from: P, expected: &[(P, f32)], stands: &[P]) -> Vec<(P, f32)> {
    // where it can be a turn later from each of the tiles
    let mut list = Vec::new();
    turns_full(e, root, o, &[], 0, &mut list);
    let go = |s: &State, t: &RawTurn| {
        let mut pair = [RawTurn::IDLE; 2];
        pair[o] = *t;
        let mut n = *s;
        e.step(&mut n, &pair);
        n
    };
    let mut then: Vec<Option<Vec<P>>> = vec![None; expected.len()];
    for t in list.iter().filter(|t| matches!(t.attack, AttackIn::None)) {
        let s = go(root, t);
        let Some(j) = expected.iter().position(|v| v.0 == s.fighters[o].pos) else { continue };
        if then[j].is_some() || s.result.is_some() {
            continue;
        }
        let mut next = Vec::new();
        turns_full(e, &s, o, &[], 0, &mut next);
        let mut at: Vec<P> = next.iter().filter(|t| matches!(t.attack, AttackIn::None)).map(|t| go(&s, t).fighters[o].pos).collect();
        at.sort_unstable();
        at.dedup();
        then[j] = Some(at);
    }
    let speed = e.rules.attacks.iter().find_map(|a| match a.kind { AttackKind::Projectile { speed, .. } => Some(speed as i64 * crate::geom::SUB), _ => None }).unwrap_or(0);
    let mut buf = crate::geom::ShotBuf::new();
    // which of the expected tiles a line hits, as bits
    let mut hits = |to: P| -> u64 {
        let ray = crate::geom::Ray::new(from, to);
        let mut swept: [Vec<P>; 2] = Default::default();
        'fly: for (k, tiles) in swept.iter_mut().enumerate() {
            crate::geom::shot_tiles(&ray, k as i64 * speed, (k as i64 + 1) * speed, &mut buf);
            for rt in buf.as_slice() {
                if e.map.is_wall(rt.tile) {
                    break 'fly;
                }
                tiles.push(rt.tile);
            }
        }
        expected.iter().zip(&then).enumerate().filter(|(_, (v, n))| swept[0].contains(&v.0) || n.as_ref().is_some_and(|n| n.iter().all(|p| swept[1].contains(p)))).fold(0, |b, (j, _)| b | 1 << (j & 63))
    };
    let worth = |b: u64| expected.iter().enumerate().filter(|(j, _)| b >> (j & 63) & 1 == 1).map(|v| v.1 .1).sum::<f32>();
    let mut known: Vec<u64> = stands.iter().filter(|p| **p != from).map(|p| hits(*p)).collect();
    let best = known.iter().map(|b| worth(*b)).fold(0.0, f32::max);
    let mut found: Vec<(P, f32)> = Vec::new();
    let gcd = |mut a: i32, mut b: i32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a.abs()
    };
    for y in 0..e.map.h {
        for x in 0..e.map.w {
            if gcd(x - from[0], y - from[1]) != 1 {
                continue;
            }
            let b = hits([x, y]);
            let w = worth(b);
            if b != 0 && w >= best && !known.contains(&b) {
                known.push(b);
                found.push(([x, y], w));
            }
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(cfg.rays);
    found
}

/// `PvConfig::odds`: what was worked out for this root, so that it is done once. Empty for a new root.
#[derive(Default)]
pub struct Onward {
    /// 32 ways each fighter may go on, once they were asked for
    ways: [Vec<Vec<RawTurn>>; 2],
    /// the odds to hit of each fighter's shots
    odds: [Vec<(RawTurn, f32)>; 2],
}

/// Can fighter `o` keep the shot `id` from hitting it (the other standing): by standing, or by one step or one dash as soon as it can make it? `known`: the
/// answers so far for this shot, by tick and fighter (many ways lead to the same place).
pub fn gets_out(e: &Engine, s: &State, o: usize, id: u32, deep: usize, known: &mut Vec<(i32, crate::state::Fighter, bool)>) -> bool {
    let me = s.fighters[o];
    if let Some(a) = known.iter().find(|a| a.0 == s.tick as i32 && a.1 == me) {
        return a.2;
    }
    let mut events = Vec::new();
    // does the shot miss from `v` on, the first turn being `t`, for `k` more ticks?
    let mut misses = |mut v: State, t: RawTurn, k: usize| {
        for n in 0..=k {
            let mut pair = [RawTurn::IDLE; 2];
            pair[o] = if n == 0 { t } else { RawTurn::IDLE };
            events.clear();
            e.step_events(&mut v, &pair, &mut events);
            if events.iter().enumerate().any(|(n, y)| matches!(y, crate::events::Event::Hit { .. }) && matches!(events.get(n + 1), Some(crate::events::Event::ProjectileEnd { projectile, .. }) if *projectile == id)) {
                return false;
            }
            if v.result.is_some() || !v.projectiles().iter().any(|p| p.id == id) {
                break;
            }
        }
        true
    };
    let mut out = misses(*s, RawTurn::IDLE, deep);
    if !out {
        // it is hit where it stands: a step, then a dash, each at the first tick it is ready (if the shot is not there by then)
        'ways: for dash in [false, true] {
            let mut v = *s;
            for k in 0..=deep {
                let f = &v.fighters[o];
                if f.state == FState::Idle && (if dash { f.cd_dash } else { f.cd_move }) == 0 {
                    for d in 0..8u8 {
                        let t = if dash { RawTurn { dash: crate::turn::DirIn::Dir(d), ..RawTurn::IDLE } } else { RawTurn::step(d) };
                        if misses(v, t, deep - k) {
                            out = true;
                            break 'ways;
                        }
                    }
                    break;
                }
                e.step(&mut v, &[RawTurn::IDLE; 2]);
                if v.result.is_some() || v.fighters[o].hp < me.hp || !v.projectiles().iter().any(|p| p.id == id) {
                    break;
                }
            }
        }
    }
    known.push((s.tick as i32, me, out));
    out
}

/// `PvConfig::odds`: for each of the steps, what all its shots together have as their share is split among them by the odds that each hits (`even_root`
/// of it evenly). The odds: 32 ways the other may go on from the root by the network's shares, knowing nothing of the shot, and the shot flown
/// against each of them until it ends (at most 8 ticks).
#[allow(clippy::too_many_arguments)]
fn by_odds(e: &Engine, net: &PvNet, cfg: &PvConfig, root: &State, x: usize, shot: usize, steps: &[RawTurn], acts: &mut [Act], onward: &mut Onward) {
    const WAYS: usize = 32;
    const DEEP: usize = 8;
    let o = 1 - x;
    if onward.ways[o].is_empty() {
        // where the other can be, tick by tick, each place read by the network once
        let mut rng = Rng::new(root.tick as u64 * 977 + x as u64 + 1);
        let mut at: Vec<State> = vec![*root; WAYS];
        let mut ways: Vec<Vec<RawTurn>> = vec![Vec::new(); WAYS];
        for k in 0..DEEP {
            let mut read: Vec<(crate::state::Fighter, Vec<(RawTurn, f32)>, f32)> = Vec::new();
            for (n, s) in at.iter_mut().enumerate() {
                if s.result.is_some() {
                    continue;
                }
                let i = read.iter().position(|r| r.0 == s.fighters[o]).unwrap_or_else(|| {
                    let mut se = Search::new(e, net, PvConfig::default());
                    se.iterate(s, 0);
                    let mut l: Vec<(RawTurn, f32)> = Vec::new();
                    for (t, p) in se.nodes[0].acts[o].iter().map(|a| (a.turn(), a.prior)) {
                        let t = RawTurn { attack: AttackIn::None, ..t };
                        match l.iter_mut().find(|a| a.0 == t) {
                            Some(a) => a.1 += p.max(0.0),
                            None => l.push((t, p.max(0.0))),
                        }
                    }
                    let all = l.iter().map(|a| a.1).sum::<f32>().max(1e-9);
                    l.iter_mut().for_each(|a| a.1 /= all);
                    read.push((s.fighters[o], l, rng.unit() as f32));
                    read.len() - 1
                });
                // the ways that stand at the same place are spread over its turns evenly
                let here = &mut read[i];
                here.2 = (here.2 + 0.618_034).fract();
                let mut c = here.2;
                let t = here.1.iter().find(|a| { c -= a.1; c <= 0.0 }).or(here.1.last()).map_or(RawTurn::IDLE, |a| a.0);
                ways[n].push(t);
                let mut pair = [t; 2];
                pair[x] = if k == 0 { steps[0] } else { RawTurn::IDLE };
                e.step(s, &pair);
            }
        }
        onward.ways[o] = ways;
    }
    let ways = &onward.ways[o];
    let found = &mut onward.odds[x];
    let sees = cfg.odds > 1;
    let mut events = Vec::new();
    for step in steps {
        let list: Vec<usize> = (0..acts.len())
            .filter(|&i| {
                let t = acts[i].turn();
                t.mv == step.mv && t.dash == step.dash && matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == shot)
            })
            .collect();
        if list.len() < 2 {
            continue;
        }
        let odds: Vec<f32> = list.iter().map(|&i| {
            let turn = acts[i].turn();
            if let Some(a) = found.iter().find(|a| a.0 == turn) {
                return a.1;
            }
            let mut known = Vec::new();
            let hits = ways.iter().filter(|w| {
                let (mut s, mut mine) = (*root, None);
                for k in 0..DEEP {
                    if s.result.is_some() {
                        break;
                    }
                    if let (true, Some(id)) = (sees && k > 0, mine) {
                        if s.projectiles().iter().any(|p| p.id == id && crate::observe::can_see(&e.rules, &e.map, s.fighters[o].pos, p.pos)) {
                            return !gets_out(e, &s, o, id, DEEP - k, &mut known);
                        }
                    }
                    let mut pair = [w.get(k).copied().unwrap_or(RawTurn::IDLE); 2];
                    pair[x] = if k == 0 { turn } else { RawTurn::IDLE };
                    events.clear();
                    e.step_events(&mut s, &pair, &mut events);
                    for (n, v) in events.iter().enumerate() {
                        match v {
                            crate::events::Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                            crate::events::Event::Hit { .. } => {
                                if let Some(crate::events::Event::ProjectileEnd { projectile, .. }) = events.get(n + 1) {
                                    if Some(*projectile) == mine {
                                        return true;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if mine.is_none() || !s.projectiles().iter().any(|p| Some(p.id) == mine) {
                        break;
                    }
                }
                false
            }).count() as f32 / WAYS as f32;
            found.push((turn, hits));
            hits
        }).collect();
        let sum: f32 = odds.iter().sum();
        if sum <= 0.0 {
            continue;
        }
        let all: f32 = list.iter().map(|&i| acts[i].prior).sum();
        let (wide, flat) = (cfg.even_root, 1.0 / list.len() as f32);
        for (&i, o) in list.iter().zip(&odds) {
            acts[i].prior = all * ((1.0 - wide) * o / sum + wide * flat);
        }
    }
}

/// The copies of `Search::lead`, added to a root's lists.
pub fn lead_turns(e: &Engine, net: Option<&PvNet>, cfg: &PvConfig, root: &State, acts: &mut [Vec<Act>; 2], onward: &mut Onward) {
    let Some(shot) = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })) else { return };
    let speed = match e.rules.attacks[shot].kind {
        AttackKind::Projectile { speed, bounces, .. } if bounces > 0 => speed,
        _ => 0,
    };
    // where fighter `x` stands after the movement of `turn`, the other standing still
    let after = |x: usize, turn: &RawTurn| -> [i32; 2] {
        let mut pair = [RawTurn::IDLE; 2];
        pair[x] = RawTurn { attack: AttackIn::None, ..*turn };
        let mut s = *root;
        e.step(&mut s, &pair);
        s.fighters[x].pos
    };
    let moves = |t: &RawTurn| t.mv != RawTurn::IDLE.mv || t.dash != RawTurn::IDLE.dash;
    for x in 0..2 {
        let o = 1 - x;
        let at = root.fighters[o].pos;
        let f = &root.fighters[x];
        let dark = cfg.lanes && f.state == FState::Idle && f.cd_attack[shot] == 0 && !crate::observe::can_see(&e.rules, &e.map, f.pos, at);
        // the shots at the other fighter's tile, most searched first (`lanes`, out of sight: every step, with a shot or without)
        let mut shots: Vec<usize> = (0..acts[x].len())
            .filter(|&i| {
                let a = &acts[x][i];
                // (not one ruled out by `hold_root`, which has lines only from an older root)
                a.n > 0 && a.prior >= 0.0 && (dark || matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == shot && t == at))
            })
            .collect();
        let mut added = frost_beside(e, cfg, root, x, &mut acts[x]);
        shots.sort_by_key(|&i| std::cmp::Reverse(acts[x][i].n));
        if dark {
            // (many have the same number of lines: the larger share first, then the code, so that it does not hang on the order they stand in)
            shots.sort_by(|&i, &j| acts[x][j].n.cmp(&acts[x][i].n).then(acts[x][j].prior.total_cmp(&acts[x][i].prior)).then(acts[x][i].code().cmp(&acts[x][j].code())));
            // a step once, by its most searched turn
            let mut steps: Vec<RawTurn> = Vec::new();
            shots.retain(|&i| {
                let t = RawTurn { attack: AttackIn::None, ..acts[x][i].turn() };
                let new = !steps.contains(&t);
                if new {
                    steps.push(t);
                }
                new
            });
        }
        shots.truncate(cfg.lead_turns);
        let steps: Vec<RawTurn> = if dark && cfg.odds > 0 { shots.iter().map(|&i| RawTurn { attack: AttackIn::None, ..acts[x][i].turn() }).collect() } else { Vec::new() };
        // the tiles the other fighter can be on after its move, each with the share of its lines that went there
        let mut aims: Vec<([i32; 2], f32)> = vec![(at, 0.0)];
        let theirs = &acts[o];
        let lines: u32 = theirs.iter().map(|a| a.n).sum();
        let mut done: Vec<(RawTurn, [i32; 2])> = Vec::new();
        for a in theirs.iter() {
            let to = if moves(&a.turn()) {
                let mv = RawTurn { attack: AttackIn::None, ..a.turn() };
                match done.iter().find(|d| d.0 == mv) {
                    Some(d) => d.1,
                    None => {
                        let to = after(o, &mv);
                        done.push((mv, to));
                        to
                    }
                }
            } else {
                at
            };
            let share = a.n as f32 / lines.max(1) as f32;
            match aims.iter_mut().find(|t| t.0 == to) {
                Some(t) => t.1 += share,
                None => aims.push((to, share)),
            }
        }
        let expected = if cfg.rays > 0 { aims.clone() } else { Vec::new() };
        let f = &root.fighters[o];
        if aims.len() == 1 && f.alive && f.state == FState::Idle {
            // it cannot move this tick but can before a shot from farther off arrives
            for dir in 0..8u8 {
                if !e.map.step_blocked(at, dir) {
                    aims.push((crate::geom::add(at, crate::geom::DIR_VEC[dir as usize]), 0.0));
                }
            }
            aims[0].1 = 0.0;
            let even = 1.0 / aims.len() as f32;
            for t in aims.iter_mut() {
                t.1 = even;
            }
        } else {
            let (wide, flat) = (cfg.even_root, 1.0 / aims.len() as f32);
            for t in aims.iter_mut() {
                t.1 = (1.0 - wide) * t.1 + wide * flat;
            }
        }
        if aims.len() == 1 && !dark {
            shots.clear();
        }
        if dark {
            // (nor on the order of the other's turns, where it goes to two tiles equally often)
            aims.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        for i in shots {
            let a = acts[x][i];
            let from = if moves(&a.turn()) { after(x, &a.turn()) } else { root.fighters[x].pos };
            for &(to, share) in &aims[!dark as usize..] {
                if to == from {
                    continue;
                }
                let to = if dark {
                    let Some(aim) = e.map.shot_aim(from, to).or_else(|| e.map.shot_aim_off_wall(from, to, speed)) else { continue };
                    aim
                } else {
                    to
                };
                let turn = RawTurn { attack: AttackIn::Named { attack: shot as u8, target: TargetIn::Tile(to) }, ..a.turn() };
                if acts[x].iter().any(|b| b.turn() == turn) {
                    continue;
                }
                let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                acts[x].push(act);
                added = true;
            }
            if cfg.rays > 0 && !dark {
                let stands: Vec<P> = aims.iter().map(|t| t.0).collect();
                for (to, share) in lines_of_fire(e, cfg, root, o, from, &expected, &stands) {
                    let turn = RawTurn { attack: AttackIn::Named { attack: shot as u8, target: TargetIn::Tile(to) }, ..a.turn() };
                    if acts[x].iter().any(|b| b.turn() == turn) {
                        continue;
                    }
                    let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                    acts[x].push(act);
                    added = true;
                }
            }
        }
        if let (false, Some(net)) = (steps.is_empty(), net) {
            by_odds(e, net, cfg, root, x, shot, &steps, &mut acts[x], onward);
            added = true;
        }
        if added {
            let total: f32 = acts[x].iter().map(|a| a.prior.max(0.0)).sum();
            for a in acts[x].iter_mut() {
                a.prior /= total.max(1e-9);
            }
        }
    }
}

/// `Search::root_earned` for one fighter's turns `acts` at a root that `n` lines ran through.
pub fn earned(cfg: &PvConfig, n: u32, acts: &[Act]) -> Vec<(RawTurn, f32)> {
    let (even, wide) = (cfg.even, cfg.even_root);
    let flat = 1.0 / acts.len().max(1) as f32;
    // the share this turn would have anywhere but at the root
    let share = |a: &Act| (1.0 - even) * ((a.prior - wide * flat) / (1.0 - wide).max(1e-6)).max(0.0) + even * flat;
    let root_n = (n.max(1) as f32).sqrt();
    let top = (0..acts.len()).max_by_key(|i| acts[*i].n).unwrap_or(0);
    if acts.is_empty() || acts[top].n == 0 {
        return acts.iter().map(|a| (a.turn(), 0.0)).collect();
    }
    let bound = acts[top].w / acts[top].n as f32 + cfg.c * share(&acts[top]) * root_n / (1.0 + acts[top].n as f32);
    acts.iter()
        .enumerate()
        .map(|(i, a)| {
            if i == top || a.n == 0 {
                return (a.turn(), a.n as f32);
            }
            let gap = bound - a.w / a.n as f32;
            let earned = if gap > 1e-6 { (cfg.c * share(a) * root_n / gap - 1.0).clamp(0.0, a.n as f32) } else { a.n as f32 };
            (a.turn(), earned)
        })
        .collect()
}

/// A root's lists made as wide as a root's are: from `even` of the shares spread evenly to `wide`.
pub fn widen(acts: &mut [Vec<Act>; 2], even: f32, wide: f32) {
    if (wide - even).abs() > 1e-6 {
        for list in acts.iter_mut() {
            let flat = 1.0 / list.len() as f32;
            for a in list.iter_mut() {
                let raw = ((a.prior - even * flat) / (1.0 - even)).max(0.0);
                a.prior = (1.0 - wide) * raw + wide * flat;
            }
        }
    }
}

/// The share of a turn that is ruled out at the root: no line takes it.
pub const OUT: f32 = -1e9;

/// Holds the root's lists to `gos` (`PvConfig::root_gos`): the shares of the turns ruled out go to the
/// others in proportion. Nothing changes where no turn is left, or where it was done before.
pub fn hold_root(acts: &mut [Vec<Act>; 2], gos: &[Gos; 2]) {
    for x in 0..2 {
        let keeps = |a: &Act| gos[x] >> go_of(&a.turn()) & 1 != 0;
        if gos[x] == 0 || !acts[x].iter().any(keeps) {
            continue;
        }
        let (mut kept, mut gone) = (0.0, 0.0);
        for a in acts[x].iter() {
            *if keeps(a) { &mut kept } else { &mut gone } += a.prior.max(0.0);
        }
        let more = if gone > 0.0 && kept > 0.0 { (kept + gone) / kept } else { 1.0 };
        for a in acts[x].iter_mut() {
            a.prior = if keeps(a) { a.prior * more } else { OUT };
        }
    }
}

/// The turn of fighter `x` the next line through `nd` takes.
fn select_in(nd: &Node, x: usize, cfg: &PvConfig) -> usize {
    let list = &nd.acts[x];
    if list.len() == 1 {
        return 0;
    }
    let root_n = (nd.n.max(1) as f32).sqrt();
    let unseen = if x == 0 { nd.v } else { -nd.v } - cfg.fpu;
    #[cfg(target_arch = "aarch64")]
    if list.len() >= 8 {
        return select_wide(list, cfg.c, root_n, unseen);
    }
    select_plain(list, cfg.c, root_n, unseen)
}

/// `select_in`'s turn, four turns at a time: the same sums in the same order, so the same turn.
#[cfg(target_arch = "aarch64")]
fn select_wide(list: &[Act], c: f32, root_n: f32, unseen: f32) -> usize {
    use std::arch::aarch64::*;
    const { assert!(std::mem::size_of::<Act>() == 16 && std::mem::offset_of!(Act, prior) == 4 && std::mem::offset_of!(Act, n) == 8 && std::mem::offset_of!(Act, w) == 12) };
    let whole = list.len() / 4;
    // (NEON is part of every aarch64 processor)
    let (top, at) = unsafe {
        let (one, zero, vc, vr, vu) = (vdupq_n_f32(1.0), vdupq_n_f32(0.0), vdupq_n_f32(c), vdupq_n_f32(root_n), vdupq_n_f32(unseen));
        let (mut top, mut at) = (vdupq_n_f32(f32::MIN), vdupq_n_u32(0));
        let mut i = vcombine_u32(vcreate_u32(1 << 32), vcreate_u32(2 | 3 << 32));
        let four = vdupq_n_u32(4);
        for k in 0..whole {
            let v = vld4q_f32(list.as_ptr().add(4 * k) as *const f32);
            let n = vcvtq_f32_u32(vreinterpretq_u32_f32(v.2));
            let q = vbslq_f32(vcgtq_f32(n, zero), vdivq_f32(v.3, n), vu);
            let u = vaddq_f32(q, vdivq_f32(vmulq_f32(vmulq_f32(vc, v.1), vr), vaddq_f32(one, n)));
            let up = vcgtq_f32(u, top);
            (top, at) = (vbslq_f32(up, u, top), vbslq_u32(up, i, at));
            i = vaddq_u32(i, four);
        }
        let (mut a, mut b) = ([0.0f32; 4], [0u32; 4]);
        vst1q_f32(a.as_mut_ptr(), top);
        vst1q_u32(b.as_mut_ptr(), at);
        (a, b)
    };
    let mut best = (f32::MIN, 0usize);
    for l in 0..4 {
        if top[l] > best.0 || (top[l] == best.0 && (at[l] as usize) < best.1) {
            best = (top[l], at[l] as usize);
        }
    }
    for (i, a) in list.iter().enumerate().skip(4 * whole) {
        let q = if a.n > 0 { a.w / a.n as f32 } else { unseen };
        let u = q + c * a.prior * root_n / (1.0 + a.n as f32);
        if u > best.0 {
            best = (u, i);
        }
    }
    best.1
}

/// `select_plain` for the root of fighter `x` with a price on its turns (`PvConfig::price`).
fn select_dear(list: &[Act], cfg: &PvConfig, x: usize, root_n: f32, unseen: f32) -> usize {
    let mut best = (f32::MIN, 0);
    for (i, a) in list.iter().enumerate() {
        let q = if a.n > 0 { a.w / a.n as f32 } else { unseen };
        let u = q - cfg.price(x, &a.turn()) + cfg.c * a.prior * root_n / (1.0 + a.n as f32);
        if u > best.0 {
            best = (u, i);
        }
    }
    best.1
}

fn select_plain(list: &[Act], c: f32, root_n: f32, unseen: f32) -> usize {
    let mut best = (f32::MIN, 0);
    for (i, a) in list.iter().enumerate() {
        let q = if a.n > 0 { a.w / a.n as f32 } else { unseen };
        let u = q + c * a.prior * root_n / (1.0 + a.n as f32);
        if u > best.0 {
            best = (u, i);
        }
    }
    best.1
}

/// Work for a thread that does not own the tree (`Search::iterate_threads`): play the last
/// `steps` pairs of `pairs` from the position `base` (None: the root) and read the position
/// they lead to. `key` names the last pair in the tree, `line` the line that asked.
struct Job {
    line: u32,
    key: u64,
    base: Option<std::sync::Arc<State>>,
    pairs: [[RawTurn; 2]; 2],
    steps: u8,
    /// what the fighters know in the position the last pair is played from (`PvConfig::known`)
    known: Option<Known>,
}

/// A `Job` done: the line's result, the new position (with its turn lists) unless the pair
/// ended the game, and when two pairs were played the position between them, to keep.
struct Seen {
    line: u32,
    key: u64,
    value: f32,
    child: Option<Node>,
    between: Option<std::sync::Arc<State>>,
}

/// The lines under way while several threads search: each one's path so far (slots are used
/// again), for every pair of turns that is being played out the lines that came to the same
/// pair meanwhile and wait for its position, and the work not handed out yet.
struct Flight {
    paths: Vec<Vec<(u32, u16, u16)>>,
    /// what each step of a path was counted with, for both fighters, until its result is in
    marks: Vec<Vec<[f32; 2]>>,
    loss: f32,
    by_pair: bool,
    again: bool,
    cap: f32,
    /// lines that wait because of `cap`
    held: Vec<u32>,
    /// the turns at the root are given (`Batching::again` and `cap` keep them)
    fixed: bool,
    /// how often a line had to wait: for a position another line was having read, or at a full one
    waits: u32,
    free: Vec<u32>,
    waiting: HashMap<u64, Vec<u32>, BuildHasherDefault<KeyHasher>>,
    active: usize,
    out: Vec<Job>,
}

/// What a thread that does not own the tree does with a `Job`.
fn work(e: &Engine, net: &PvNet, model: Model, root: &State, even: f32, aim: Aims, job: Job, x: &mut Inputs, pass: &mut Pass, buf: &mut Vec<RawTurn>) -> Seen {
    let mut s = match &job.base {
        Some(state) => **state,
        None => *root,
    };
    let mut between = None;
    if job.steps == 2 {
        e.step(&mut s, &job.pairs[0]);
        between = Some(std::sync::Arc::new(s));
    }
    e.step(&mut s, &job.pairs[1]);
    let (value, child) = match outcome(&s) {
        Some(v) => (v, None),
        None => {
            // the turn lists too, at once: this thread has the position and the time, and the
            // tree's owner is the one that must not be kept
            let mut child = sight_at(e, net, model, &s, job.known.map(|k| k.next(e, &s)), aim, x, pass);
            if let Some(rest) = child.rest.take() {
                child.acts = lists_at(e, net, model, &s, even, aim, &rest, pass, buf);
            }
            (child.v, Some(child))
        }
    };
    Seen { line: job.line, key: job.key, value, child, between }
}

/// Pondering's first pair of turns (`Search::ponder`): ours fixed, theirs spread over their
/// turns in proportion to `theirs`.
struct FirstTurns {
    me: usize,
    mine: usize,
    theirs: Vec<f64>,
    total: f64,
    given: Vec<u32>,
    lines: u32,
}

impl FirstTurns {
    /// The next line's first pair: the opponent turn furthest behind its share.
    fn next(&mut self) -> (usize, usize) {
        let mut best = (f64::MIN, 0usize);
        for (i, n) in self.theirs.iter().enumerate() {
            let behind = n / self.total * (self.lines + 1) as f64 - self.given[i] as f64;
            if *n > 0.0 && behind > best.0 {
                best = (behind, i);
            }
        }
        self.given[best.1] += 1;
        self.lines += 1;
        if self.me == 0 { (self.mine, best.1) } else { (best.1, self.mine) }
    }
}

/// A lock taken by trying again and again, never by sleeping (the two short lists the
/// threads of `iterate_threads` pass work and results through): it is held for well under a
/// microsecond at a time, and a thread put to sleep over it takes many times that to wake.
fn grab<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    let mut tries = 0u32;
    loop {
        match m.try_lock() {
            Ok(g) => return g,
            Err(std::sync::TryLockError::Poisoned(p)) => return p.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                tries += 1;
                if tries % 512 == 0 {
                    std::thread::yield_now();
                } else {
                    std::hint::spin_loop();
                }
            }
        }
    }
}

/// While a line's result is still out (`iterate_threads`), the turns it took count as one
/// lost line each, so the lines started meanwhile look elsewhere; the count is put right
/// when the result is in.
const ON_ITS_WAY: f32 = 1.0;


impl<'a> Search<'a> {
    pub fn new(e: &'a Engine, net: &'a PvNet, cfg: PvConfig) -> Search<'a> {
        Search { e, net, cfg, aim: Aims { tiles: [[None; 3]; 2], corner: [0; 2], tactics: None }, nodes: Vec::new(), index: Index::default(), path: Vec::new(), pass: Pass::default(), x: Inputs::default(), buf: Vec::new(), depth_hist: [0; 64], led: 0, onward: Default::default(), model: None, root_known: None }
    }

    /// Searches with fighter `seat`'s turn shares taken from `net` (a fixed opponent whose
    /// network is known, as the live one is to an exploiter); the values stay this search's
    /// own. Call before the first search: a kept tree holds shares from the old setting.
    pub fn model_opponent(&mut self, net: &'a PvNet, seat: usize) {
        self.model = Some((net, seat));
        self.clear();
    }

    /// Takes the tree out, to keep while the search itself (which borrows the engine and the
    /// network) is dropped.
    pub fn into_tree(self) -> Tree {
        Tree { nodes: self.nodes, index: self.index }
    }

    /// Continues from a kept tree. Follow with `advance` or `advance_to` to move its root to
    /// the position now on the board.
    pub fn start_from(&mut self, tree: Tree) {
        self.nodes = tree.nodes;
        self.index = tree.index;
        self.led = 0;
    }

    /// Lines that ran through the root so far.
    pub fn visits(&self) -> u32 {
        self.nodes.first().map(|n| n.n).unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.index.clear();
        self.led = 0;
    }

    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }

    fn sight(&mut self, s: &State, known: Option<Known>) -> Node {
        sight_at(self.e, self.net, self.model, s, known, self.aim, &mut self.x, &mut self.pass)
    }

    /// Makes the turn lists of position `node`, which stands at `s`.
    fn lists(&mut self, node: usize, s: &State, even: f32) {
        if let Some(rest) = self.nodes[node].rest.take() {
            self.nodes[node].acts = lists_at(self.e, self.net, self.model, s, even, self.aim, &rest, &mut self.pass, &mut self.buf);
        }
    }

    /// The root ready to be searched from and read: made when there is none, and its turn
    /// lists made when the tree moved to a position no line had been played on from.
    fn ready(&mut self, root: &State) {
        if self.nodes.is_empty() {
            let known = self.cfg.known.then(|| self.root_known.unwrap_or_else(|| Known::start(self.e, root)));
            let nd = self.sight(root, known);
            self.nodes.push(nd);
            self.lists(0, root, self.cfg.even_root);
        } else if self.nodes[0].rest.is_some() {
            self.lists(0, root, self.cfg.even);
            widen(&mut self.nodes[0].acts, self.cfg.even, self.cfg.even_root);
        }
        hold_root(&mut self.nodes[0].acts, &self.cfg.root_gos);
    }

    fn select(&self, node: usize, x: usize) -> usize {
        if node == 0 && self.cfg.priced(x) {
            let nd = &self.nodes[0];
            let unseen = if x == 0 { nd.v } else { -nd.v } - self.cfg.fpu;
            return select_dear(&nd.acts[x], &self.cfg, x, (nd.n.max(1) as f32).sqrt(), unseen);
        }
        select_in(&self.nodes[node], x, &self.cfg)
    }

    /// Lead shots, when they are due (`PvConfig::lead_at`).
    #[inline]
    fn lead_when_due(&mut self, root: &State) {
        if self.cfg.lead_at > 0 {
            let n = self.nodes[0].n;
            if n >= self.cfg.lead_at && (self.led == 0 || n >= 2 * self.led) {
                self.lead(root);
            }
        }
    }

    /// Lead shots. A shot is aimed when it is fired, after both fighters moved, and flies on
    /// along that aim: aimed at the tile the other fighter stood on, it misses one that
    /// stepped aside this tick or does before it arrives. The turn lists (`pvnet::turns`) aim
    /// every shot at the other's tile, so the search could neither fire ahead of a moving
    /// target nor expect that of the opponent. Here each fighter's most searched shots at the
    /// root (`PvConfig::lead_turns` of them) get copies aimed at every tile the other fighter's
    /// own turns can take it to this tick, or, when it cannot move this tick, every tile one
    /// step from it. A copy starts with its shot's share times the share of the search's lines
    /// in which the other fighter went to that tile (`even_root` of that spread evenly), so
    /// the lines go first to the aims the search itself expects; from there the copies are
    /// turns like any other and earn their lines by their results. Nothing says when to lead
    /// or which way.
    ///
    /// Only the root gets them: deeper in a line the shot is aimed as before. The network's
    /// kinds of turn do not tell aims apart (`pvnet::class_of`), so a lead shot is saved and
    /// learned as the shot it is a copy of.
    pub fn lead(&mut self, root: &State) {
        self.aim = aims(&self.cfg, root);
        if self.nodes.is_empty() || self.nodes[0].rest.is_some() {
            return;
        }
        if self.led == 0 {
            self.onward = Default::default();
        }
        self.led = self.nodes[0].n.max(1);
        lead_turns(self.e, Some(self.net), &self.cfg, root, &mut self.nodes[0].acts, &mut self.onward);
        hold_root(&mut self.nodes[0].acts, &self.cfg.root_gos);
    }

    /// Runs `count` lines from `root`.
    pub fn iterate(&mut self, root: &State, count: u32) {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() {
            return;
        }
        self.ready(root);
        for _ in 0..count {
            self.room(self.cfg.max_nodes);
            self.lead_when_due(root);
            self.line(root, None);
        }
    }

    /// Searching while waiting for the next tick: `count` lines from `root` that all begin
    /// with the turn fighter `me` has already sent, so the work lands under the positions the
    /// game can now move to and `advance_to` finds it there. The opponent's first turn is
    /// spread over its turns in proportion to the visits they already have (not by what does
    /// best against our turn, which it cannot know). False when `ours` is not one of the
    /// root's turns or nothing was searched from `root` yet: nothing is done then.
    pub fn ponder(&mut self, root: &State, me: usize, ours: &RawTurn, count: u32) -> bool {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() || self.nodes.is_empty() {
            return false;
        }
        let Some(mine) = self.nodes[0].acts[me].iter().position(|a| a.turn() == *ours) else { return false };
        let theirs: Vec<f64> = self.nodes[0].acts[1 - me].iter().map(|a| a.n as f64).collect();
        let total: f64 = theirs.iter().sum();
        if total <= 0.0 {
            return false;
        }
        let mut given = vec![0u32; theirs.len()];
        for j in 0..count {
            // the opponent turn furthest behind its share
            let mut best = (f64::MIN, 0usize);
            for (i, n) in theirs.iter().enumerate() {
                let behind = n / total * (j + 1) as f64 - given[i] as f64;
                if *n > 0.0 && behind > best.0 {
                    best = (behind, i);
                }
            }
            given[best.1] += 1;
            let first = if me == 0 { (mine, best.1) } else { (best.1, mine) };
            self.room(self.cfg.max_nodes);
            self.line(root, Some(first));
        }
        true
    }

    /// The turn fighter `1 - me` does best with when it has been told that fighter `me` plays
    /// `ours` this tick: `lines` more lines that all begin with `ours`, the other fighter's
    /// first turn chosen by what it has brought against that one turn (the lines that began
    /// with the pair) and no longer by what it brought against everything `me` might do.
    /// Every turn of the other fighter is first tried once against `ours` (the network's
    /// value of the position the pair leads to), highest share first, then the search's
    /// usual rule picks among them. Returns the turn that got the most of those lines
    /// (`best_answer`).
    ///
    /// No bot can do this in a game: both move at once. It is for self-play and for judging.
    /// A search that plays one fixed turn where the right play is a mix (stand or step off
    /// the edge while a dash with repulsor is on; which way to step out of a slow area) loses
    /// nothing to an opponent that mixes too, and a great deal to one that guesses it. Told
    /// the turn, the other side always guesses right, so what a habit costs when it is read
    /// shows in the result. None when `ours` is not one of the root's turns or nothing was
    /// searched from `root` yet.
    pub fn answer(&mut self, root: &State, me: usize, ours: &RawTurn, lines: u32) -> Option<RawTurn> {
        self.aim = aims(&self.cfg, root);
        let got = self.answers(root, me, ours, lines)?;
        Some(Self::best_answer(&got).0)
    }

    /// The answer the lines of `answers` settled on: the turn that got the most of the new
    /// lines (equal: the higher mean), with its mean result for the answering fighter. Not
    /// the turn with the most lines in all: the lines a pair had before are mostly a count
    /// of how usual the two turns are, and after a long search no answer could overtake the
    /// usual turn's.
    pub fn best_answer(got: &[(RawTurn, u32, f32, u32)]) -> (RawTurn, f32) {
        let mut best = (0u32, f32::MIN, RawTurn::IDLE);
        for (i, g) in got.iter().enumerate() {
            if i == 0 || g.3 > best.0 || (g.3 == best.0 && g.2 > best.1) {
                best = (g.3, g.2, g.0);
            }
        }
        (best.2, best.1)
    }

    /// `answers` without the count of new lines: each turn of fighter `1 - me` with all the
    /// lines that began with it against `ours` and their mean result for that fighter.
    pub fn answer_lines(&mut self, root: &State, me: usize, ours: &RawTurn, lines: u32) -> Option<Vec<(RawTurn, u32, f32)>> {
        self.aim = aims(&self.cfg, root);
        Some(self.answers(root, me, ours, lines)?.into_iter().map(|g| (g.0, g.1, g.2)).collect())
    }

    /// The work of `answer`, and what it found: each turn of fighter `1 - me` (in the order
    /// of `root()`) with the lines that began with it against `ours` (those of the search
    /// before and the new ones), their mean result for that fighter, and how many of them
    /// are new. With a single turn to answer with nothing is searched.
    pub fn answers(&mut self, root: &State, me: usize, ours: &RawTurn, lines: u32) -> Option<Vec<(RawTurn, u32, f32, u32)>> {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() || self.nodes.is_empty() {
            return None;
        }
        let mine = self.nodes[0].acts[me].iter().position(|a| a.turn() == *ours)?;
        let other = 1 - me;
        let count = self.nodes[0].acts[other].len();
        if count == 0 {
            return None;
        }
        if count == 1 {
            return Some(vec![(self.nodes[0].acts[other][0].turn(), 0, 0.0, 0)]);
        }
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| self.nodes[0].acts[other][*b].prior.total_cmp(&self.nodes[0].acts[other][*a].prior));
        let prior: Vec<f32> = self.nodes[0].acts[other].iter().map(|a| a.prior).collect();
        let turns: Vec<RawTurn> = self.nodes[0].acts[other].iter().map(|a| a.turn()).collect();
        let side = if other == 0 { 1.0 } else { -1.0 };
        // what each turn has brought against `ours` so far: (lines, summed results for the other fighter).
        // Kept here and not read back from the tree, where a pair that ends the game has no position.
        let mut got: Vec<(u32, f32)> = (0..count)
            .map(|j| {
                let c = self.cell(other, j, mine);
                (c.1, c.0 * c.1 as f32)
            })
            .collect();
        let before: Vec<u32> = got.iter().map(|g| g.0).collect();
        let mut total: u32 = got.iter().map(|g| g.0).sum();
        let mut next = 0usize;
        for _ in 0..lines {
            while next < count && got[order[next]].0 > 0 {
                next += 1;
            }
            let j = if next < count {
                order[next]
            } else {
                let root_n = (total.max(1) as f32).sqrt();
                let mut best = (f32::MIN, 0usize);
                for j in 0..count {
                    let u = got[j].1 / got[j].0 as f32 + self.cfg.c * prior[j] * root_n / (1.0 + got[j].0 as f32);
                    if u > best.0 {
                        best = (u, j);
                    }
                }
                best.1
            };
            self.room(self.cfg.max_nodes);
            let value = self.line(root, Some(if me == 0 { (mine, j) } else { (j, mine) }));
            got[j].0 += 1;
            got[j].1 += side * value;
            total += 1;
        }
        Some((0..count).map(|j| (turns[j], got[j].0, if got[j].0 > 0 { got[j].1 / got[j].0 as f32 } else { f32::MIN }, got[j].0 - before[j])).collect())
    }

    /// The turns of fighter `x` that the search rates the same as its most visited one, that
    /// turn first: at least a tenth of its visits and a mean result no more than `margin`
    /// below its own; at most four, by visits. What `safest` compares: with fewer than two
    /// it has nothing to do. Empty before anything was searched.
    pub fn rated_same(&self, x: usize, margin: f32) -> Vec<(RawTurn, u32, f32)> {
        if self.nodes.is_empty() {
            return Vec::new();
        }
        let acts = &self.root()[x];
        let Some(top) = acts.iter().max_by_key(|a| a.1).copied() else {
            return Vec::new();
        };
        let mut same: Vec<(RawTurn, u32, f32)> = acts.iter().filter(|a| a.0 != top.0 && a.1 > 0 && a.1 as u64 * 10 >= top.1 as u64 && a.2 >= top.2 - margin).copied().collect();
        same.sort_by(|a, b| b.1.cmp(&a.1));
        same.truncate(3);
        same.insert(0, top);
        same
    }

    /// Where the search rates several turns of fighter `x` the same, how often to play each:
    /// the turns of `rated_same` set against the other fighter's answers in a small table,
    /// and the table solved as the game it is (both choose at once, one side's gain the
    /// other's loss). The other fighter's columns: its two most visited turns and, for each
    /// of our turns, the answer that does best against that one turn (`answers`, half of
    /// `lines` shared among our turns). The other half of `lines` goes to the cells evenly,
    /// each line beginning with the cell's pair. Solved by regret matching, the average
    /// taken. Returns our turns with their shares (the most visited first; alone with share
    /// 1 when nothing else rates the same, and then no line is run) and the table's worth.
    ///
    /// Why: the search's counts settle where every turn worth playing has the same mean
    /// result (stand on the edge or step off it while a dash with repulsor is on: both
    /// -0.26), which is the worth of the position to a fighter that plays those turns as a
    /// mix. Sending the most visited one every time is not that fighter: an opponent that
    /// answers the habit (slams whenever we are on the edge) gets the habit's worst cell
    /// (-0.60), every time. The solved shares are the mix that leaves no answer better than
    /// the table's worth. The caller draws the turn; nothing here is random.
    pub fn mixed(&mut self, root: &State, x: usize, lines: u32, margin: f32) -> (Vec<MixTurn>, f32) {
        self.aim = aims(&self.cfg, root);
        let same = self.rated_same(x, margin);
        let Some(top) = same.first().copied() else {
            return (Vec::new(), 0.0);
        };
        let plain = |t: (RawTurn, u32, f32), share: f32| MixTurn { turn: t.0, visits: t.1, mean: t.2, share, worst_to: RawTurn::IDLE, worst: t.2 };
        let other = 1 - x;
        if same.len() < 2 || root.result.is_some() || self.nodes[0].acts[other].len() < 2 {
            return (vec![plain(top, 1.0)], top.2);
        }
        let rows = same.len();
        // their answers to each of our turns: (turn, lines, mean for them, new lines), in the order of the root
        let each = (lines / 2 / rows as u32).max(1);
        let mut got: Vec<Vec<(RawTurn, u32, f32, u32)>> = Vec::with_capacity(rows);
        for cand in &same {
            match self.answers(root, x, &cand.0, each) {
                Some(g) => got.push(g),
                None => return (vec![plain(top, 1.0)], top.2),
            }
        }
        // the columns: their two most visited turns, and the best answer to each of our turns
        let theirs = &self.root()[other];
        let mut by_visits: Vec<usize> = (0..theirs.len()).collect();
        by_visits.sort_by(|a, b| theirs[*b].1.cmp(&theirs[*a].1));
        let mut cols: Vec<usize> = by_visits.into_iter().take(2).collect();
        for g in &got {
            let best = Self::best_answer(g).0;
            if let Some(j) = g.iter().position(|a| a.0 == best) {
                if !cols.contains(&j) {
                    cols.push(j);
                }
            }
        }
        let n = cols.len();
        // each cell: (lines, summed result for us), from the answers; then the other half of the lines, evenly
        let mut cell: Vec<(u32, f32)> = Vec::with_capacity(rows * n);
        for g in &got {
            for &j in &cols {
                cell.push(if g[j].1 > 0 { (g[j].1, -g[j].2 * g[j].1 as f32) } else { (0, 0.0) });
            }
        }
        let mine: Vec<usize> = same.iter().map(|c| self.nodes[0].acts[x].iter().position(|a| a.turn() == c.0).unwrap_or(0)).collect();
        let side = if x == 0 { 1.0 } else { -1.0 };
        let more = (lines - (lines / 2).min(lines)) / (rows * n) as u32;
        for i in 0..rows {
            for (k, &j) in cols.iter().enumerate() {
                // a cell never tried gets at least one line
                let count = if cell[i * n + k].0 == 0 { more.max(1) } else { more };
                for _ in 0..count {
                    self.room(self.cfg.max_nodes);
                    let value = self.line(root, Some(if x == 0 { (mine[i], j) } else { (j, mine[i]) }));
                    cell[i * n + k].0 += 1;
                    cell[i * n + k].1 += side * value;
                }
            }
        }
        let m: Vec<f32> = cell.iter().map(|c| c.1 / c.0.max(1) as f32).collect();
        // regret matching by both sides, the average strategies: the table's solution
        let (mut ra, mut rb) = (vec![0.0f32; rows], vec![0.0f32; n]);
        let (mut sa, mut sb) = (vec![0.0f32; rows], vec![0.0f32; n]);
        let strat = |r: &[f32]| -> Vec<f32> {
            let tot: f32 = r.iter().map(|v| v.max(0.0)).sum();
            r.iter().map(|v| if tot > 0.0 { v.max(0.0) / tot } else { 1.0 / r.len() as f32 }).collect()
        };
        for it in 0..20_000u32 {
            let (pa, pb) = (strat(&ra), strat(&rb));
            let ua: Vec<f32> = (0..rows).map(|i| (0..n).map(|k| pb[k] * m[i * n + k]).sum()).collect();
            let ub: Vec<f32> = (0..n).map(|k| (0..rows).map(|i| -pa[i] * m[i * n + k]).sum()).collect();
            let va: f32 = (0..rows).map(|i| pa[i] * ua[i]).sum();
            for i in 0..rows {
                ra[i] = (ra[i] + ua[i] - va).max(0.0);
                sa[i] += pa[i] * it as f32;
            }
            for k in 0..n {
                rb[k] = (rb[k] + ub[k] + va).max(0.0);
                sb[k] += pb[k] * it as f32;
            }
        }
        let (ta, tb): (f32, f32) = (sa.iter().sum(), sb.iter().sum());
        let (pa, pb): (Vec<f32>, Vec<f32>) = (sa.iter().map(|v| v / ta).collect(), sb.iter().map(|v| v / tb).collect());
        let worth: f32 = (0..rows).map(|i| pa[i] * (0..n).map(|k| pb[k] * m[i * n + k]).sum::<f32>()).sum();
        let turns: Vec<RawTurn> = cols.iter().map(|&j| got[0][j].0).collect();
        let out = (0..rows)
            .map(|i| {
                let (mut worst, mut to) = (f32::MAX, RawTurn::IDLE);
                for k in 0..n {
                    if m[i * n + k] < worst {
                        (worst, to) = (m[i * n + k], turns[k]);
                    }
                }
                MixTurn { turn: same[i].0, visits: same[i].1, mean: same[i].2, share: pa[i], worst_to: to, worst }
            })
            .collect();
        (out, worth)
    }

    /// `iterate` on `threads` threads: lines until `count` are done or the time `until` has
    /// come, whichever is first; returns the lines done. One thread (or none to spare) is
    /// `iterate` itself, line for line. With more, the calling thread owns the tree: it alone
    /// chooses each line's turns, adds positions and counts results, so the tree stays in
    /// one core's cache and has no lock. The other threads get the part of a line that does
    /// not touch the tree: the last turns played on the engine and the new position read by
    /// the network, its turn lists included (they have the time; the owner is the one that
    /// must not be kept). A line whose result is still out counts as lost for the turns it
    /// took, so the lines under way spread over the tree; a line that comes to a pair of
    /// turns already being played out waits for that position and goes on from it. With
    /// nothing to choose and nothing back, the owner plays a pair out itself. The result is
    /// not the same from run to run.
    ///
    /// Measured on four cores (arena-21, 150 ms a position), against one thread: 1.3 to 1.45
    /// times the lines on two threads, 1.7 to 2.0 on three, 1.85 to 2.3 on four. The owner is
    /// the limit: about two microseconds of a line are its own (the turns chosen down the
    /// tree, the results counted back). A line is worth what one thread's is: at 25,600
    /// lines three threads lost 0.00111 a decision (+-0.00017) against a deep search's own
    /// results, one thread 0.00108 (480 decisions from real games).
    ///
    /// The first version had every thread walk the one tree under a lock. That gave 1.3 to
    /// 1.6 times on three threads while a line cost five and a half microseconds, and 0.89
    /// once the line was cheap: what was done under the lock had become half of a line, and
    /// cost three times as much with the positions' counts moving between cores.
    pub fn iterate_threads(&mut self, root: &State, count: u32, threads: usize, until: Option<std::time::Instant>) -> u32 {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() {
            return 0;
        }
        self.ready(root);
        self.run(root, count, threads, until, None)
    }

    /// `ponder` on `threads` threads, until `count` lines are done or the time `until` has
    /// come; the lines done, or None where `ponder` would return false.
    pub fn ponder_threads(&mut self, root: &State, me: usize, ours: &RawTurn, count: u32, threads: usize, until: Option<std::time::Instant>) -> Option<u32> {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() || self.nodes.is_empty() {
            return None;
        }
        let mine = self.nodes[0].acts[me].iter().position(|a| a.turn() == *ours)?;
        let theirs: Vec<f64> = self.nodes[0].acts[1 - me].iter().map(|a| a.n as f64).collect();
        let total: f64 = theirs.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let given = vec![0u32; theirs.len()];
        Some(self.run(root, count, threads, until, Some(FirstTurns { me, mine, theirs, total, given, lines: 0 })))
    }

    fn run(&mut self, root: &State, count: u32, threads: usize, until: Option<std::time::Instant>, first: Option<FirstTurns>) -> u32 {
        use std::collections::VecDeque;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Mutex;
        // (before every line: one that meets tiles for the first time can take 50 ms, `MapData::work_out_shots`)
        let late = |_: u32| until.map(|u| std::time::Instant::now() >= u).unwrap_or(false);
        let mut first = first;
        if threads <= 1 {
            let mut done = 0u32;
            while done < count && !late(done) {
                self.room(self.cfg.max_nodes);
                if first.is_none() {
                    self.lead_when_due(root);
                }
                let pair = first.as_mut().map(|f| f.next());
                self.line(root, pair);
                done += 1;
            }
            return done;
        }
        // Room is made here, before any line is under way (a line under way names positions
        // by their place in the tree): from three quarters full, so the run seldom fills it.
        self.room(self.cfg.max_nodes / 4 * 3);
        // This thread owns the tree: it alone chooses turns, adds positions and reports
        // results, so the tree stays in one core's cache and needs no lock. What it hands
        // out is the part of a line that does not touch the tree: playing the last turns on
        // the engine and reading the new position with the network.
        let (e, net, even, model, blind) = (self.e, self.net, self.cfg.even, self.model, self.aim);
        let jobs: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
        let outs: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
        let (asked, answered, stop) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
        let mut done = 0u32;
        std::thread::scope(|sc| {
            for _ in 1..threads {
                sc.spawn(|| {
                    let (mut x, mut pass, mut buf) = (Inputs::default(), Pass::default(), Vec::new());
                    let mut idle = 0u32;
                    loop {
                        let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                        let Some(job) = job else {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            idle += 1;
                            if idle % 2048 == 0 {
                                std::thread::yield_now();
                            } else {
                                std::hint::spin_loop();
                            }
                            continue;
                        };
                        asked.fetch_sub(1, Ordering::Relaxed);
                        idle = 0;
                        let seen = work(e, net, model, root, even, blind, job, &mut x, &mut pass, &mut buf);
                        grab(&outs).push(seen);
                        answered.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
            // lines under way at once: enough that the others' work comes and goes in batches
            // (4 a thread gave a tenth fewer lines, 16 a few percent more), and a line chosen
            // with up to 17 others' results still out lost no more a decision than one
            // thread's line (measured at 25,600 lines with 1, 2, 4 and 8 a thread)
            let limit = 8 * (threads - 1) + 1;
            let mut fl = Flight { paths: Vec::new(), marks: Vec::new(), loss: ON_ITS_WAY, by_pair: false, again: false, cap: 0.0, held: Vec::new(), fixed: false, waits: 0, free: Vec::new(), waiting: HashMap::default(), active: 0, out: Vec::new() };
            let mut taken: Vec<Seen> = Vec::new();
            let (mut started, mut closing) = (0u32, false);
            loop {
                let mut moved = false;
                if answered.load(Ordering::Relaxed) > 0 {
                    std::mem::swap(&mut *grab(&outs), &mut taken);
                    answered.fetch_sub(taken.len(), Ordering::Relaxed);
                    moved = !taken.is_empty();
                    for seen in taken.drain(..) {
                        done += self.land(root, seen, &mut fl);
                    }
                }
                while !closing && fl.active < limit {
                    if started >= count || late(started) {
                        closing = true;
                        break;
                    }
                    if first.is_none() {
                        self.lead_when_due(root);
                    }
                    let pair = first.as_mut().map(|f| f.next());
                    started += 1;
                    let line = match fl.free.pop() {
                        Some(l) => l,
                        None => {
                            fl.paths.push(Vec::new());
                            fl.marks.push(Vec::new());
                            fl.paths.len() as u32 - 1
                        }
                    };
                    fl.active += 1;
                    done += self.descend(root, line, 0, pair, &mut fl);
                    moved = true;
                }
                if !fl.out.is_empty() {
                    let n = fl.out.len();
                    grab(&jobs).extend(fl.out.drain(..));
                    asked.fetch_add(n, Ordering::Relaxed);
                }
                if closing && fl.active == 0 {
                    break;
                }
                if !moved {
                    // nothing to choose and nothing back yet: this thread plays a pair out itself
                    let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                    match job {
                        Some(job) => {
                            asked.fetch_sub(1, Ordering::Relaxed);
                            let seen = work(e, net, model, root, even, blind, job, &mut self.x, &mut self.pass, &mut self.buf);
                            done += self.land(root, seen, &mut fl);
                        }
                        None => std::hint::spin_loop(),
                    }
                }
            }
            stop.store(true, Ordering::Relaxed);
        });
        done
    }

    /// `iterate_threads` with the new positions read in batches by `reader`: up to `how.flight`
    /// lines are under way at once. The owner chooses turns as before; the other threads play
    /// the last turns, write the network's inputs, and make the turn lists when a batch is back.
    /// On one thread the owner does it all. Not for a search with `known` or a modelled opponent.
    pub fn iterate_batched(&mut self, root: &State, count: u32, threads: usize, until: Option<std::time::Instant>, reader: &dyn Reader, how: Batching) -> Batched {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() {
            return Batched::default();
        }
        self.ready(root);
        self.run_batched(root, count, threads, until, None, reader, how)
    }

    /// `ponder` in batches; None where `ponder` would return false.
    pub fn ponder_batched(&mut self, root: &State, me: usize, ours: &RawTurn, count: u32, threads: usize, until: Option<std::time::Instant>, reader: &dyn Reader, how: Batching) -> Option<Batched> {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() || self.nodes.is_empty() {
            return None;
        }
        let mine = self.nodes[0].acts[me].iter().position(|a| a.turn() == *ours)?;
        let theirs: Vec<f64> = self.nodes[0].acts[1 - me].iter().map(|a| a.n as f64).collect();
        let total: f64 = theirs.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let given = vec![0u32; theirs.len()];
        Some(self.run_batched(root, count, threads, until, Some(FirstTurns { me, mine, theirs, total, given, lines: 0 }), reader, how))
    }

    fn run_batched(&mut self, root: &State, count: u32, threads: usize, until: Option<std::time::Instant>, first: Option<FirstTurns>, reader: &dyn Reader, how: Batching) -> Batched {
        use std::collections::VecDeque;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Mutex;
        assert!(!self.cfg.known && self.model.is_none());
        let mut first = first;
        let Batching { flight, least, deep, patience, grace, loss, by_pair, again, cap, cores } = how;
        // whether thread `i` (the owner is 0) may work now
        let may = |i: usize| i == 0 || (i < threads && cores.is_none_or(|c| i < c.load(std::sync::atomic::Ordering::Relaxed)));
        self.room(self.cfg.max_nodes / 4 * 3);
        let late = |n: u32| n % 32 == 0 && until.map(|u| std::time::Instant::now() >= u).unwrap_or(false);
        let (e, net, even, aim) = (self.e, self.net, self.cfg.even, self.aim);
        let jobs: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
        let outs: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
        let (asked, answered, stop) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
        let b = Batches::new(reader, least, deep);
        let mut done = 0u32;
        let (mut gave_up, mut cut) = (false, false);
        let mut waited = std::time::Duration::ZERO;
        let mut waits = 0;
        std::thread::scope(|sc| {
            let (stop, b, jobs, outs, asked, answered, may) = (&stop, &b, &jobs, &outs, &asked, &answered, &may);
            let rank = Rank::mine();
            let others: Vec<_> = (1..threads).map(|i| {
                sc.spawn(move || {
                    rank.take();
                    let (mut x, mut pass, mut buf) = (Inputs::default(), Pass::default(), Vec::new());
                    let mut idle = 0u32;
                    while !stop.load(Ordering::Relaxed) {
                        // (nothing of the search is in this thread's hands between two rounds)
                        if !may(i) { std::thread::park_timeout(std::time::Duration::from_millis(2)); continue; }
                        if b.take(e, net, even, aim, outs, answered, &mut pass, &mut buf) { idle = 0; continue; }
                        let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                        if let Some(job) = job {
                            asked.fetch_sub(1, Ordering::Relaxed);
                            b.play(true, e, net, root, even, aim, job, outs, answered, &mut x, &mut pass, &mut buf);
                            b.close(b.least);
                            idle = 0;
                            continue;
                        }
                        // nothing to play: what there is goes off, if the reader has nothing else
                        idle += 1;
                        if idle > 64 && !b.any_out() { b.close(1); }
                        if idle % 4096 == 0 { std::thread::yield_now(); } else { std::hint::spin_loop(); }
                    }
                }).thread().clone()
            }).collect();
            let mut fl = Flight { paths: Vec::new(), marks: Vec::new(), loss, by_pair, again, cap, held: Vec::new(), fixed: first.is_some(), waits: 0, free: Vec::new(), waiting: HashMap::default(), active: 0, out: Vec::new() };
            let mut taken: Vec<Seen> = Vec::new();
            let (mut started, mut closing) = (0u32, false);
            // answers since the held lines were last let go
            let mut landed = 0;
            let mut idle = 0u32;
            // the tree is full: no new line until those out are back, then room is made
            let mut full = false;
            // when something last came back, or the first batch went out
            let mut heard = std::time::Instant::now();
            let (mut strikes, mut struck) = (0u32, heard);
            // since when there has been nothing to do
            let mut quiet: Option<std::time::Instant> = None;
            loop {
                let helped = threads > 1 && may(1);
                if answered.load(Ordering::Relaxed) > 0 {
                    std::mem::swap(&mut *grab(&outs), &mut taken);
                    answered.fetch_sub(taken.len(), Ordering::Relaxed);
                    if let Some(t) = quiet.take() { waited += t.elapsed(); }
                    // (the other threads take the answers up too: this is how the owner hears of those)
                    if threads > 1 { heard = std::time::Instant::now(); strikes = 0; }
                    landed += taken.len();
                    for seen in taken.drain(..) { done += self.land(root, seen, &mut fl); }
                }
                // (once a batch, or when the held ones are all there is: each try costs a walk down)
                if !fl.held.is_empty() && (landed >= least || fl.held.len() == fl.active) { landed = 0; done += self.let_go(root, &mut fl); }
                let mut some = 0;
                if full && fl.active == 0 {
                    self.room(self.cfg.max_nodes);
                    full = false;
                }
                while !closing && !full && fl.active < flight && some < 16 {
                    if self.nodes.len() >= self.cfg.max_nodes { full = true; break; }
                    if started >= count { closing = true; break; }
                    if late(started) { (closing, cut) = (true, grace.is_zero()); break; }
                    if first.is_none() { self.lead_when_due(root); }
                    let pair = first.as_mut().map(|f| f.next());
                    started += 1;
                    some += 1;
                    let line = fl.free.pop().unwrap_or_else(|| { fl.paths.push(Vec::new()); fl.marks.push(Vec::new()); fl.paths.len() as u32 - 1 });
                    fl.active += 1;
                    done += self.descend(root, line, 0, pair, &mut fl);
                }
                if !fl.out.is_empty() {
                    let n = fl.out.len();
                    grab(&jobs).extend(fl.out.drain(..));
                    asked.fetch_add(n, Ordering::Relaxed);
                }
                if closing && fl.active == 0 { cut = false; break; }
                if cut { break; }
                if helped && (some > 0 || answered.load(Ordering::Relaxed) > 0) { continue; }
                // nothing to choose and nothing back (or no other thread): this one does the others' work too
                if b.take(e, net, even, aim, outs, answered, &mut self.pass, &mut self.buf) { if let Some(t) = quiet.take() { waited += t.elapsed(); } idle = 0; strikes = 0; heard = std::time::Instant::now(); continue; }
                let mut played = 0;
                while played < if helped { 1 } else { 16 } {
                    let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                    let Some(job) = job else { break };
                    asked.fetch_sub(1, Ordering::Relaxed);
                    b.play(helped, e, net, root, even, aim, job, outs, answered, &mut self.x, &mut self.pass, &mut self.buf);
                    b.close(b.least);
                    played += 1;
                }
                if played > 0 || some > 0 { if let Some(t) = quiet.take() { waited += t.elapsed(); } idle = 0; continue; }
                idle += 1;
                if quiet.is_none() { quiet = Some(std::time::Instant::now()); }
                if idle > 4 && !b.any_out() && b.close(1) { heard = std::time::Instant::now(); }
                if idle % 64 == 0 {
                    let now = std::time::Instant::now();
                    // (quiet only counts from when a batch went out: making room in a full tree can
                    // take longer than the patience, with nothing out meanwhile)
                    let out = b.out_since().is_some_and(|t| now > t.max(heard) + patience);
                    // (with all lines out nobody looks at the time above, so not only when closing)
                    let last = until.map(|u| now > u + grace).unwrap_or(false);
                    let over = out || last;
                    // (seen twice: this thread itself may just have been kept waiting for its core)
                    if !over { strikes = 0; } else if last || strikes == 0 || now > struck + std::time::Duration::from_millis(2) { (strikes, struck) = (strikes + 1, now); }
                    if reader.failed() || strikes >= 2 {
                        cut = last && !reader.failed() && !out;
                        gave_up = !cut;
                        break;
                    }
                }
                std::hint::spin_loop();
            }
            b.over.store(true, Ordering::SeqCst);
            stop.store(true, Ordering::Relaxed);
            // (one that was not to work may be asleep)
            for t in &others { t.unpark(); }
            waits = fl.waits;
            if gave_up || cut {
                // the lines still out never started
                for (path, marks) in fl.paths.iter().zip(fl.marks.iter()) { self.take_back(path, marks); }
            }
        });
        let had = [0, 1].map(|c| { let s = grab(&b.spells[c]); s.had + s.since.map(|t| t.elapsed()).unwrap_or_default() });
        Batched { lines: done, batches: b.sent.load(Ordering::Relaxed), gave_up, cut, waited, waits, had, sent_to: [0, 1].map(|c| b.sent_to[c].load(Ordering::Relaxed)) }
    }

    /// A line under way that did not end was never there.
    fn take_back(&mut self, path: &[(u32, u16, u16)], marks: &[[f32; 2]]) {
        for (&(n, i0, i1), m) in path.iter().zip(marks) {
            let nd = &mut self.nodes[n as usize];
            nd.n -= 1;
            nd.fly -= 1;
            nd.sum = if nd.n == 0 { 0.0 } else { nd.sum - m[0] };
            for (x, i) in [(0, i0), (1, i1)] {
                let a = &mut nd.acts[x][i as usize];
                a.n -= 1;
                a.w = if a.n == 0 { 0.0 } else { a.w - m[x] };
            }
        }
    }

    /// The lines the entry limit stopped start again from the root. Returns the lines that ended.
    fn let_go(&mut self, root: &State, fl: &mut Flight) -> u32 {
        let held = std::mem::take(&mut fl.held);
        // (all of them out of the counts first: they would stop each other)
        let firsts: Vec<_> = held.iter().map(|&line| {
            let o = line as usize;
            let first = fl.fixed.then(|| { let t = fl.paths[o][0]; (t.1 as usize, t.2 as usize) });
            self.take_back(&fl.paths[o], &fl.marks[o]);
            fl.paths[o].clear();
            fl.marks[o].clear();
            first
        }).collect();
        let mut ended = 0;
        for (line, first) in held.into_iter().zip(firsts) { ended += self.descend(root, line, 0, first, fl); }
        ended
    }

    /// The position the turns of `path` lead to from `root`, from the kept position nearest its end.
    fn state_at(&self, root: &State, path: &[(u32, u16, u16)]) -> std::sync::Arc<State> {
        let kept = (1..path.len()).rev().find_map(|k| self.nodes[path[k].0 as usize].state.as_deref().map(|s| (s, k)));
        let (from, k) = kept.unwrap_or((root, 0));
        // (played out where it will be kept: every copy of a position is 1.4 KB)
        let mut at = std::sync::Arc::new(*from);
        let s = std::sync::Arc::get_mut(&mut at).unwrap();
        for &(n, i0, i1) in &path[k..] {
            let nd = &self.nodes[n as usize];
            self.e.step(s, &[nd.acts[0][i0 as usize].turn(), nd.acts[1][i1 as usize].turn()]);
        }
        at
    }

    /// A line under way (`iterate_threads`) goes down the tree from `node`, by the counts
    /// alone and counting itself lost for the turns it takes until its result is in. It
    /// stops at a pair of turns not tried from its position: the pair is handed out to be
    /// played, or, when another line's pair is being played already, the line waits for that
    /// position. Returns 1 when the line ended here (it reached the longest line allowed).
    fn descend(&mut self, root: &State, line: u32, mut node: usize, first: Option<(usize, usize)>, fl: &mut Flight) -> u32 {
        let mut path = std::mem::take(&mut fl.paths[line as usize]);
        let ended: Option<f32> = loop {
            if self.nodes[node].rest.is_some() {
                // the first line played on from this position: its state is kept, its turn lists made
                let s = self.state_at(root, &path);
                self.lists(node, &s, self.cfg.even);
                if node > 0 {
                    self.nodes[node].state = Some(s);
                }
            }
            let (i0, i1) = match first {
                Some(pair) if node == 0 => pair,
                _ => (self.select(node, 0), self.select(node, 1)),
            };
            path.push((node as u32, i0 as u16, i1 as u16));
            let nd = &mut self.nodes[node];
            nd.n += 1;
            nd.fly += 1;
            let (v, loss, fpu) = (nd.v, fl.loss, self.cfg.fpu);
            let mark = |a: &mut Act, unseen: f32| {
                let so_far = if a.n > 0 { a.w / a.n as f32 } else { unseen };
                let m = if loss >= 1.0 { -1.0 } else { (1.0 - loss) * so_far - loss };
                a.n += 1;
                a.w += m;
                m
            };
            let mut m = [mark(&mut nd.acts[0][i0], v - fpu), mark(&mut nd.acts[1][i1], -v - fpu)];
            let key = (node as u64) << 32 | (i0 as u64) << 16 | i1 as u64;
            let child = self.index.get(&key).copied();
            if let Some(c) = child.filter(|_| fl.by_pair) {
                let c = &self.nodes[c as usize];
                let to_come = (c.v + c.sum) / (1 + c.n) as f32;
                let nd = &mut self.nodes[node];
                nd.acts[0][i0].w += to_come - m[0];
                nd.acts[1][i1].w += -to_come - m[1];
                m = [to_come, -to_come];
            }
            self.nodes[node].sum += m[0];
            fl.marks[line as usize].push(m);
            match child {
                Some(child) => {
                    node = child as usize;
                    if path.len() as u32 >= self.cfg.depth {
                        break Some(self.nodes[node].v);
                    }
                    let nd = &self.nodes[node];
                    if fl.cap > 0.0 && nd.fly as f32 >= 1.0 + fl.cap * (nd.n - nd.fly) as f32 {
                        fl.held.push(line);
                        fl.waits += 1;
                        break None;
                    }
                }
                None => {
                    if let Some(others) = fl.waiting.get_mut(&key) {
                        others.push(line);
                        fl.waits += 1;
                    } else {
                        fl.waiting.insert(key, Vec::new());
                        let nd = &self.nodes[node];
                        let last = [nd.acts[0][i0].turn(), nd.acts[1][i1].turn()];
                        let known = nd.known.as_deref().copied();
                        // from this position's kept state; when it has none yet, from the one
                        // above with both pairs (the state between comes back to be kept)
                        let job = if node == 0 || nd.state.is_some() {
                            Job { line, key, base: nd.state.clone().filter(|_| node > 0), pairs: [last, last], steps: 1, known }
                        } else {
                            let (above, j0, j1) = path[path.len() - 2];
                            let up = &self.nodes[above as usize];
                            if above > 0 && up.state.is_none() {
                                let state = self.state_at(root, &path[..path.len() - 1]);
                                self.nodes[node].state = Some(state.clone());
                                Job { line, key, base: Some(state), pairs: [last, last], steps: 1, known }
                            } else {
                                let before = [up.acts[0][j0 as usize].turn(), up.acts[1][j1 as usize].turn()];
                                Job { line, key, base: up.state.clone().filter(|_| above > 0), pairs: [before, last], steps: 2, known }
                            }
                        };
                        fl.out.push(job);
                    }
                    break None;
                }
            }
        };
        fl.paths[line as usize] = path;
        match ended {
            Some(value) => {
                self.report(line, value, fl);
                1
            }
            None => 0,
        }
    }

    /// A line under way ends with `value` for fighter 0: its turns get the result in place of
    /// the loss they were counted with, and its slot is free.
    fn report(&mut self, line: u32, value: f32, fl: &mut Flight) {
        let (path, marks) = (&mut fl.paths[line as usize], &mut fl.marks[line as usize]);
        self.depth_hist[path.len().min(63)] += 1;
        for (&(n, i0, i1), m) in path.iter().zip(marks.iter()) {
            let nd = &mut self.nodes[n as usize];
            nd.sum += value - m[0];
            nd.fly -= 1;
            nd.acts[0][i0 as usize].w += value - m[0];
            nd.acts[1][i1 as usize].w += -value - m[1];
        }
        path.clear();
        marks.clear();
        fl.free.push(line);
        fl.active -= 1;
    }

    /// A pair of turns has been played out by another thread: its position joins the tree,
    /// the line that asked ends with its value, and the lines that waited for the position go
    /// on down from it. Returns the lines that ended.
    fn land(&mut self, root: &State, seen: Seen, fl: &mut Flight) -> u32 {
        let Seen { line, key, value, child, between } = seen;
        if let Some(state) = between {
            let nd = &mut self.nodes[(key >> 32) as usize];
            if nd.state.is_none() {
                nd.state = Some(state);
            }
        }
        let mut at: Option<u32> = None;
        if let Some(child) = child {
            if self.nodes.len() < self.cfg.max_nodes {
                let id = self.nodes.len() as u32;
                self.index.insert(key, id);
                self.nodes[(key >> 32) as usize].kids.push(((key & 0xffff_ffff) as u32, id));
                self.nodes.push(child);
                at = Some(id);
            }
        }
        self.report(line, value, fl);
        let mut ended = 1;
        for other in fl.waiting.remove(&key).unwrap_or_default() {
            match at {
                Some(_) if fl.again => {
                    let first = fl.fixed.then(|| { let t = fl.paths[other as usize][0]; (t.1 as usize, t.2 as usize) });
                    self.take_back(&fl.paths[other as usize], &fl.marks[other as usize]);
                    fl.paths[other as usize].clear();
                    fl.marks[other as usize].clear();
                    ended += self.descend(root, other, 0, first, fl);
                }
                Some(id) if (fl.paths[other as usize].len() as u32) < self.cfg.depth => ended += self.descend(root, other, id as usize, None, fl),
                Some(id) => {
                    self.report(other, self.nodes[id as usize].v, fl);
                    ended += 1;
                }
                None => {
                    self.report(other, value, fl);
                    ended += 1;
                }
            }
        }
        ended
    }

    /// One line from `root` to a new position or the end of the game; `first` fixes both
    /// fighters' turns at the root. Returns the line's result for fighter 0.
    fn line(&mut self, root: &State, first: Option<(usize, usize)>) -> f32 {
        let mut node = 0usize;
        self.path.clear();
        // the position furthest down the line whose state is kept: the turns played to reach it, and the position
        let mut kept: (usize, Option<usize>) = (0, None);
        let mut capped: Option<f32> = None;
        // down the tree by the counts alone, to a pair of turns not tried from its position (or the longest line allowed)
        let key = loop {
            if self.nodes[node].rest.is_some() {
                // the first line played on from this position: the position itself, from the
                // kept one above it, is kept from here on, and its turn lists are made
                let mut s = match kept.1 {
                    Some(n) => **self.nodes[n].state.as_ref().unwrap(),
                    None => *root,
                };
                for k in kept.0..self.path.len() {
                    let (n, i0, i1) = self.path[k];
                    let nd = &mut self.nodes[n as usize];
                    if k > 0 && nd.state.is_none() {
                        nd.state = Some(std::sync::Arc::new(s));
                    }
                    let pair = [nd.acts[0][i0 as usize].turn(), nd.acts[1][i1 as usize].turn()];
                    self.e.step(&mut s, &pair);
                }
                self.lists(node, &s, self.cfg.even);
                if node > 0 {
                    self.nodes[node].state = Some(std::sync::Arc::new(s));
                    kept = (self.path.len(), Some(node));
                }
            }
            let (i0, i1) = match first {
                Some(pair) if node == 0 => pair,
                _ => (self.select(node, 0), self.select(node, 1)),
            };
            self.path.push((node as u32, i0 as u16, i1 as u16));
            let key = (node as u64) << 32 | (i0 as u64) << 16 | i1 as u64;
            match self.index.get(&key) {
                Some(&child) => {
                    node = child as usize;
                    if self.nodes[node].state.is_some() {
                        kept = (self.path.len(), Some(node));
                    }
                    if self.path.len() as u32 >= self.cfg.depth {
                        capped = Some(self.nodes[node].v);
                        break key;
                    }
                }
                None => break key,
            }
        };
        let value = match capped {
            Some(v) => v,
            None => {
                // the turns after the kept position, on the engine; a pair that has a position
                // under it did not end the game, so only the last turn can
                let mut s = match kept.1 {
                    Some(n) => **self.nodes[n].state.as_ref().unwrap(),
                    None => *root,
                };
                for k in kept.0..self.path.len() {
                    let (n, i0, i1) = self.path[k];
                    let nd = &mut self.nodes[n as usize];
                    if k > 0 && nd.state.is_none() {
                        nd.state = Some(std::sync::Arc::new(s));
                    }
                    let pair = [nd.acts[0][i0 as usize].turn(), nd.acts[1][i1 as usize].turn()];
                    self.e.step(&mut s, &pair);
                }
                match outcome(&s) {
                    Some(v) => v,
                    None => {
                        let known = self.nodes[self.path.last().unwrap().0 as usize].known.as_deref().map(|k| k.next(self.e, &s));
                        let child = self.sight(&s, known);
                        let v = child.v;
                        if self.nodes.len() < self.cfg.max_nodes {
                            let (n, i0, i1) = *self.path.last().unwrap();
                            let id = self.nodes.len() as u32;
                            self.index.insert(key, id);
                            self.nodes[n as usize].kids.push(((i0 as u32) << 16 | i1 as u32, id));
                            self.nodes.push(child);
                        }
                        v
                    }
                }
            }
        };
        self.depth_hist[self.path.len().min(63)] += 1;
        for k in 0..self.path.len() {
            let (n, i0, i1) = self.path[k];
            let nd = &mut self.nodes[n as usize];
            nd.n += 1;
            let a = &mut nd.acts[0][i0 as usize];
            a.n += 1;
            a.w += value;
            nd.sum += value;
            let b = &mut nd.acts[1][i1 as usize];
            b.n += 1;
            b.w -= value;
        }
        value
    }

    /// The root's lists as they stand (for holding trees kept elsewhere against them: `victris_gpusearch`).
    pub fn root_acts(&self) -> [&[Act]; 2] {
        self.nodes.first().map_or([&[]; 2], |nd| [&nd.acts[0], &nd.acts[1]])
    }

    /// Each fighter's turns at the root with their visits and mean result (from its own side).
    pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        let list = |x: usize| match self.nodes.first() {
            Some(nd) => nd.acts[x].iter().map(|a| (a.turn(), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect(),
            None => vec![(RawTurn::IDLE, 0, 0.0)],
        };
        [list(0), list(1)]
    }

    /// Whether every position's lines and results are those of its turns, for both fighters: no
    /// line is counted twice, or left counted as under way (for tests).
    pub fn adds_up(&self) -> Result<(), String> {
        for (i, nd) in self.nodes.iter().enumerate().filter(|x| x.1.n > 0) {
            for x in 0..2 {
                let (n, w) = nd.acts[x].iter().fold((0, 0.0f64), |s, a| (s.0 + a.n, s.1 + a.w as f64));
                let sum = if x == 0 { nd.sum } else { -nd.sum } as f64;
                if n != nd.n || (w - sum).abs() > 1e-3 + 1e-5 * n as f64 {
                    return Err(format!("position {i}, fighter {x}: {n} lines worth {w}, but {} worth {sum}", nd.n));
                }
            }
        }
        Ok(())
    }

    /// How far the two fighters' turns at the most searched positions go together, in nats: 0 when
    /// each met the other's turns in the shares those were chosen, more when they went in step.
    /// (positions with `least` lines or more, weighted by their lines; for tests of the search)
    pub fn in_step(&self, least: u32) -> f64 {
        let (mut sum, mut all) = (0.0, 0.0);
        for nd in self.nodes.iter().filter(|nd| nd.n >= least && !nd.kids.is_empty()) {
            let n: f64 = nd.kids.iter().map(|k| self.nodes[k.1 as usize].n as f64 + 1.0).sum();
            let mut by = [HashMap::<u32, f64>::new(), HashMap::new()];
            for &(pair, child) in &nd.kids {
                let c = self.nodes[child as usize].n as f64 + 1.0;
                *by[0].entry(pair >> 16).or_default() += c;
                *by[1].entry(pair & 0xffff).or_default() += c;
            }
            let mi: f64 = nd.kids.iter().map(|&(pair, child)| { let c = self.nodes[child as usize].n as f64 + 1.0; c / n * (c * n / (by[0][&(pair >> 16)] * by[1][&(pair & 0xffff)])).ln() }).sum();
            sum += n * mi;
            all += n;
        }
        sum / f64::max(all, 1.0)
    }

    /// Each fighter's turns at the root with the visits each one earned: its visits less the
    /// ones it only got because the root was made to look wider than the search looks
    /// anywhere else (`even_root` above `even`, as self-play asks). A turn other than the most
    /// visited keeps at most the visits that bring its upper bound, counted with its ordinary
    /// share, level with the most visited turn's. What is left is what the search found, not
    /// what it was told to try: a network taught the plain visits learns the extra width as if
    /// it were a finding, and its shares stay blurred however many generations it trains.
    pub fn root_earned(&self) -> [Vec<(RawTurn, f32)>; 2] {
        [0, 1].map(|x| self.nodes.first().map_or(vec![(RawTurn::IDLE, 0.0)], |nd| earned(&self.cfg, nd.n, &nd.acts[x])))
    }

    /// The search's value of the root for fighter 0: the mean result of every line.
    pub fn value(&self) -> f32 {
        match self.nodes.first() {
            Some(nd) if nd.n > 0 => nd.acts[0].iter().map(|a| a.w).sum::<f32>() / nd.n as f32,
            Some(nd) => nd.v,
            None => 0.0,
        }
    }

    /// The network's own value of the root for fighter 0, before any search.
    pub fn net_value(&self) -> f32 {
        self.nodes.first().map(|n| n.v).unwrap_or(0.0)
    }

    /// The most visited turn of fighter `x`.
    pub fn best(&self, x: usize) -> RawTurn {
        self.nodes.first().and_then(|nd| nd.acts[x].iter().max_by_key(|a| a.n).map(|a| a.turn())).unwrap_or(RawTurn::IDLE)
    }

    /// Every position in the tree, for measuring: (ticks below the root, lines through it, the
    /// position). The same position reached by two orders of turns is in the tree twice, and
    /// is listed twice.
    pub fn positions(&self, root: &State) -> Vec<(u32, u32, State)> {
        let mut out = Vec::with_capacity(self.nodes.len());
        if self.nodes.is_empty() {
            return out;
        }
        let mut stack: Vec<(usize, u32, State)> = vec![(0, 0, *root)];
        while let Some((node, depth, s)) = stack.pop() {
            let nd = &self.nodes[node];
            out.push((depth, nd.n, s));
            for &(pair, child) in &nd.kids {
                let mut c = s;
                self.e.step(&mut c, &[nd.acts[0][(pair >> 16) as usize].turn(), nd.acts[1][(pair & 0xffff) as usize].turn()]);
                stack.push((child as usize, depth + 1, c));
            }
        }
        out
    }

    /// More lines that begin with given pairs of the root's turns (fighter 0's and fighter 1's, by their places in `root()`), the pair with the fewest
    /// lines first, until each has `floor` of them, `lines` are run or `until` has come. Returns how many it was. (`mixturn`)
    pub fn fill_pairs(&mut self, root: &State, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<std::time::Instant>) -> u32 {
        self.aim = aims(&self.cfg, root);
        if self.nodes.is_empty() || root.result.is_some() {
            return 0;
        }
        let mut have: Vec<u32> = pairs.iter().map(|p| self.pair(p.0, p.1).1).collect();
        let mut done = 0;
        while done < lines && (done % 16 != 0 || until.is_none_or(|u| std::time::Instant::now() < u)) {
            let Some(k) = (0..pairs.len()).filter(|k| have[*k] < floor).min_by_key(|k| have[*k]) else { break };
            self.room(self.cfg.max_nodes);
            self.line(root, Some(pairs[k]));
            done += 1;
            // (a pair that ends the game has no position, and one line says all there is to say)
            have[k] = match self.pair(pairs[k].0, pairs[k].1).1 {
                0 => u32::MAX,
                n => n,
            };
        }
        done
    }

    /// The mean result for fighter 0 of the lines that began with its turn `i` and fighter 1's turn `j`, and how many it was.
    pub fn pair(&self, i: usize, j: usize) -> (f32, u32) {
        self.cell(0, i, j)
    }

    /// The root as a table for fighter `x`: its turns down (in the order of `root()`), the
    /// other fighter's across. A cell holds the mean result for `x` of every line that began
    /// with that pair of turns, and how many lines that was (0: the pair was never tried).
    pub fn root_cells(&self, x: usize) -> RootCells {
        let Some(nd) = self.nodes.first() else {
            return RootCells { rows: 0, cols: 0, cells: Vec::new() };
        };
        let (rows, cols) = (nd.acts[x].len(), nd.acts[1 - x].len());
        let side = if x == 0 { 1.0 } else { -1.0 };
        let mut t = RootCells { rows, cols, cells: vec![(0.0, 0); rows * cols] };
        for &(pair, child) in &nd.kids {
            let (i0, i1) = ((pair >> 16) as usize, (pair & 0xffff) as usize);
            let (i, j) = if x == 0 { (i0, i1) } else { (i1, i0) };
            let c = &self.nodes[child as usize];
            // the line that made the position brought the network's value of it; every line
            // since is in the position's own counts
            let sum: f32 = c.v + c.acts[0].iter().map(|a| a.w).sum::<f32>();
            t.cells[i * cols + j] = (side * sum / (1 + c.n) as f32, 1 + c.n);
        }
        t
    }

    /// One cell of `root_cells`: fighter `x`'s turn `i` against the other fighter's turn `j`.
    fn cell(&self, x: usize, i: usize, j: usize) -> (f32, u32) {
        let (i0, i1) = if x == 0 { (i, j) } else { (j, i) };
        match self.index.get(&((i0 as u64) << 16 | i1 as u64)) {
            Some(&child) => {
                let c = &self.nodes[child as usize];
                let sum: f32 = c.v + c.acts[0].iter().map(|a| a.w).sum::<f32>();
                (if x == 0 { sum } else { -sum } / (1 + c.n) as f32, 1 + c.n)
            }
            None => (0.0, 0),
        }
    }

    /// Chooses fighter `x`'s turn at the root as one of two choices made at the same moment.
    ///
    /// `iterate` scores each fighter's turns on their own: a turn's mean is over the lines
    /// that began with it, whatever the other fighter was trying on those lines. The two
    /// sides move together as the search goes (while we try standing still they settle on the
    /// answer to standing still; by the time they try it often we have moved on to the answer
    /// to that), so a turn of ours can keep a good mean although it does badly against a turn
    /// the search itself expects from them, and a turn of theirs that would wreck our most
    /// visited turn can end with next to no visits. The search's value of the position is
    /// sound; what it cannot give is one turn to play out of a position where the right play
    /// depends on theirs.
    ///
    /// Here the root is taken as the table it is: our turns down, theirs across, a cell the
    /// mean of the lines that began with that pair. The turns of ours the search took
    /// seriously (2% of the visits or more, the eight most visited at most) are compared by
    /// their result against one mix of the other fighter's turns:
    ///  - `trust` of it is what the search expects of them: the shares of its visits;
    ///  - the rest (none at trust 1, the setting that tested best) is their one best answer
    ///    to our usual play. They cannot see our turn, but
    ///    they can know what we usually do: the answer is the turn of theirs that does best
    ///    against our turns in the shares the search gave them, found by a search of its own
    ///    (a third of `lines`; the rule the search uses everywhere: the result so far plus
    ///    the network's share for a turn little tried). It is one turn for the whole table,
    ///    not a separate perfect counter to each turn of ours: against a counter to
    ///    everything nothing is worth doing, against the one punishment of our usual play the
    ///    best turn is whatever does best when it comes.
    /// The lines go where they settle the choice: every turn in the running gets the same
    /// number, each line through the pair whose few lines weigh most on the turn's result,
    /// then the worse half of the turns drops out and the rest share the next round (so the
    /// last two are compared on the most lines). The most visited turn, the search's own
    /// choice, stays in the running to the end, and another turn takes its place only when
    /// it is better by three standard errors of the difference (from the spread of the lines
    /// run here and the lines behind each pair): where the right turn hangs on theirs the
    /// gap is many times that, and a gap inside the noise is no reason to leave the turn the
    /// whole search stands behind. Returns the turns, the one to play first.
    pub fn weigh(&mut self, root: &State, x: usize, lines: u32, trust: f32) -> Vec<WeighedTurn> {
        self.aim = aims(&self.cfg, root);
        let plain = |s: &Search, n: u32| {
            let v = if x == 0 { s.value() } else { -s.value() };
            vec![WeighedTurn { turn: s.best(x), worth: v, expected: v, worst: v, worst_to: RawTurn::IDLE, lines: n }]
        };
        if self.nodes.is_empty() || root.result.is_some() {
            return plain(self, 0);
        }
        self.ready(root);
        let nd = &self.nodes[0];
        let total: u32 = nd.acts[x].iter().map(|a| a.n).sum();
        if total == 0 || nd.acts[x].len() == 1 {
            return plain(self, total);
        }
        // our turns worth weighing, the most visited first
        let mut ours: Vec<usize> = (0..nd.acts[x].len()).filter(|i| nd.acts[x][*i].n as u64 * 50 >= total as u64).collect();
        ours.sort_by_key(|i| std::cmp::Reverse(nd.acts[x][*i].n));
        ours.truncate(8);
        let rows = ours.len();
        if rows < 2 {
            return plain(self, total);
        }
        // how often we play each of them, as the search has it
        let mine: Vec<f32> = ours.iter().map(|i| nd.acts[x][*i].n as f32).collect();
        let mine_total: f32 = mine.iter().sum();
        let mine: Vec<f32> = mine.iter().map(|n| n / mine_total).collect();
        // the other fighter's turns: the shares the search gave them, and the network's
        let their_total: u32 = nd.acts[1 - x].iter().map(|a| a.n).sum();
        let expected: Vec<f32> = nd.acts[1 - x].iter().map(|a| a.n as f32 / their_total.max(1) as f32).collect();
        let prior: Vec<f32> = nd.acts[1 - x].iter().map(|a| a.prior).collect();
        let cols = expected.len();
        let value = if x == 0 { self.value() } else { -self.value() };
        let trust = trust.clamp(0.0, 1.0);
        let pair = |i: usize, j: usize| if x == 0 { (i, j) } else { (j, i) };
        // the table, our weighed turns by all of theirs: (mean result for us, lines). A pair
        // that ends the game is known outright and takes no lines.
        const KNOWN: u32 = u32::MAX / 4;
        let mut tab: Vec<Vec<(f32, u32)>> = Vec::with_capacity(rows);
        for &i in &ours {
            let row = (0..cols)
                .map(|j| {
                    let (i0, i1) = pair(i, j);
                    let mut s = *root;
                    self.e.step(&mut s, &[self.nodes[0].acts[0][i0].turn(), self.nodes[0].acts[1][i1].turn()]);
                    match outcome(&s) {
                        Some(v) => (if x == 0 { v } else { -v }, KNOWN),
                        None => self.cell(x, i, j),
                    }
                })
                .collect();
            tab.push(row);
        }
        let mut left = lines;
        // the lines run here, pair by pair: how many, their sum and their squares
        #[derive(Clone, Copy, Default)]
        struct Spread(f32, f32, f32);
        impl Spread {
            fn add(&mut self, v: f32) {
                self.0 += 1.0;
                self.1 += v;
                self.2 += v * v;
            }
        }
        let mut spread = vec![Spread::default(); rows * cols];
        // their best answer to our usual play
        let mut answer: Option<usize> = None;
        if trust < 1.0 {
            let budget = lines / 3;
            // a turn of theirs against our usual play: (our mean result over the pairs seen, lines)
            let column = |tab: &Vec<Vec<(f32, u32)>>, j: usize| {
                let (mut sum, mut seen, mut n) = (0.0f32, 0.0f32, 0u32);
                for r in 0..rows {
                    let c = tab[r][j];
                    if c.1 > 0 {
                        sum += mine[r] * c.0;
                        seen += mine[r];
                        n += if c.1 == KNOWN { 0 } else { c.1 };
                    }
                }
                (if seen > 0.0 { sum / seen } else { 0.0 }, seen, n)
            };
            for _ in 0..budget {
                let all: u32 = (0..cols).map(|j| column(&tab, j).2).sum();
                let root_n = (all.max(1) as f32).sqrt();
                let mut best = (f32::MIN, usize::MAX);
                for j in 0..cols {
                    if (0..rows).all(|r| tab[r][j].1 == KNOWN) {
                        continue;
                    }
                    let (mean, seen, n) = column(&tab, j);
                    // from their side: our result turned over
                    let q = if seen > 0.0 { -mean } else { -value - self.cfg.fpu };
                    let u = q + self.cfg.c * prior[j] * root_n / (1.0 + n as f32);
                    if u > best.0 {
                        best = (u, j);
                    }
                }
                if best.1 == usize::MAX {
                    break;
                }
                let j = best.1;
                // against the turn of ours whose few lines weigh most on the answer's result
                let r = (0..rows).filter(|r| tab[*r][j].1 != KNOWN).max_by(|a, b| (mine[*a] / (tab[*a][j].1 as f32 + 0.5)).partial_cmp(&(mine[*b] / (tab[*b][j].1 as f32 + 0.5))).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
                let v = self.line(root, Some(pair(ours[r], j)));
                spread[r * cols + j].add(v);
                tab[r][j] = self.cell(x, ours[r], j);
                left -= 1;
            }
            // the answer: best for them, among the turns tried enough against most of our play
            let enough = (budget / 16).max(4);
            let mut best = (f32::MAX, usize::MAX);
            for j in 0..cols {
                let (mean, seen, n) = column(&tab, j);
                let known = (0..rows).all(|r| tab[r][j].1 == KNOWN);
                if seen >= 0.5 && (n >= enough || known) && mean < best.0 {
                    best = (mean, j);
                }
            }
            if best.1 != usize::MAX {
                answer = Some(best.1);
            }
        }
        // the mix our turns are compared against
        let mut mix: Vec<f32> = expected.clone();
        if let Some(j) = answer {
            for m in mix.iter_mut() {
                *m *= trust;
            }
            mix[j] += 1.0 - trust;
        }
        let score = |tab: &Vec<Vec<(f32, u32)>>, r: usize, mix: &[f32]| {
            let (mut sum, mut weight) = (0.0f32, 0.0f32);
            for j in 0..cols {
                if tab[r][j].1 > 0 {
                    sum += mix[j] * tab[r][j].0;
                    weight += mix[j];
                }
            }
            if weight > 0.0 { sum / weight } else { value }
        };
        // rounds of halving: the turns in the running share a round's lines evenly
        let mut running: Vec<usize> = (0..rows).collect();
        let mut dropped: Vec<Vec<usize>> = Vec::new();
        let rounds = (rows as f32).log2().ceil().max(1.0) as u32;
        let a_round = left / rounds;
        for round in 0..rounds {
            let each = a_round / running.len() as u32;
            for &r in &running {
                for _ in 0..each {
                    // the pair whose few lines weigh most on this turn's result
                    let mut best = (0.0f32, usize::MAX);
                    for j in 0..cols {
                        let c = tab[r][j];
                        if c.1 != KNOWN && mix[j] > 0.0 {
                            let u = mix[j] / (c.1 as f32 + 0.5);
                            if u > best.0 {
                                best = (u, j);
                            }
                        }
                    }
                    if best.1 == usize::MAX {
                        break;
                    }
                    let v = self.line(root, Some(pair(ours[r], best.1)));
                    spread[r * cols + best.1].add(v);
                    tab[r][best.1] = self.cell(x, ours[r], best.1);
                }
            }
            running.sort_by(|a, b| score(&tab, *b, &mix).partial_cmp(&score(&tab, *a, &mix)).unwrap_or(std::cmp::Ordering::Equal));
            // the last round leaves its turns in the order they came out
            if round + 1 < rounds && running.len() > 2 {
                let keep = (running.len() + 1) / 2;
                // the most visited turn (row 0) is never dropped
                if let Some(at) = running.iter().position(|r| *r == 0) {
                    if at >= keep {
                        running.swap(keep - 1, at);
                    }
                }
                dropped.push(running.split_off(keep));
            }
        }
        // Does the best turn beat the most visited one by more than the noise? The spread of
        // one line's result about its pair's mean, pooled over the pairs run here; a turn's
        // result is its pairs' means by the mix, each mean as sure as its lines are many.
        if running[0] != 0 {
            let (mut within, mut free) = (0.0f32, 0.0f32);
            for c in &spread {
                if c.0 >= 2.0 {
                    within += c.2 - c.1 * c.1 / c.0;
                    free += c.0 - 1.0;
                }
            }
            let var = if free >= 8.0 { within / free } else { 1.0 };
            let unsure = |r: usize| {
                let weight: f32 = (0..cols).filter(|j| tab[r][*j].1 > 0).map(|j| mix[j]).sum();
                (0..cols).filter(|j| tab[r][*j].1 > 0 && tab[r][*j].1 != KNOWN).map(|j| (mix[j] / weight.max(1e-9)).powi(2) * var / tab[r][j].1 as f32).sum::<f32>()
            };
            let gap = score(&tab, running[0], &mix) - score(&tab, 0, &mix);
            if gap < 3.0 * (unsure(running[0]) + unsure(0)).sqrt() {
                let at = running.iter().position(|r| *r == 0).unwrap_or(0);
                running[..=at].rotate_right(1);
            }
        }
        running.extend(dropped.into_iter().rev().flatten());
        running
            .into_iter()
            .map(|r| {
                let mean = score(&tab, r, &expected);
                let (worst, worst_to) = match answer {
                    Some(j) if tab[r][j].1 > 0 => (tab[r][j].0, self.nodes[0].acts[1 - x][j].turn()),
                    Some(j) => (mean, self.nodes[0].acts[1 - x][j].turn()),
                    None => (mean, RawTurn::IDLE),
                };
                WeighedTurn { turn: self.nodes[0].acts[x][ours[r]].turn(), worth: score(&tab, r, &mix), expected: mean, worst, worst_to, lines: tab[r].iter().filter(|c| c.1 != KNOWN).map(|c| c.1).sum() }
            })
            .collect()
    }

    /// Keeps what was searched under the position the game actually moved to, when the turns
    /// that led there are not known (a live bot sees the new position, not the opponent's
    /// turn): of the pairs of turns searched from `old_root`, the most visited one that leads
    /// to `now` becomes the root. False (and an empty search) when none does.
    pub fn advance_to(&mut self, old_root: &State, now: &State) -> bool {
        let mut best: Option<(u32, RawTurn, RawTurn)> = None;
        if let Some(nd) = self.nodes.first() {
            for &(pair, child) in &nd.kids {
                let (t0, t1) = (nd.acts[0][(pair >> 16) as usize].turn(), nd.acts[1][(pair & 0xffff) as usize].turn());
                let n = self.nodes[child as usize].n;
                if best.map(|b| n > b.0).unwrap_or(true) {
                    let mut s = *old_root;
                    self.e.step(&mut s, &[t0, t1]);
                    if s == *now {
                        best = Some((n, t0, t1));
                    }
                }
            }
        }
        match best {
            Some((_, t0, t1)) => self.advance(&t0, &t1),
            None => {
                self.clear();
                false
            }
        }
    }

    /// Keeps what was searched under the pair of turns that was played: that position becomes
    /// the root. False (and an empty search) when the pair was never tried.
    pub fn advance(&mut self, t0: &RawTurn, t1: &RawTurn) -> bool {
        let found = self.nodes.first().and_then(|nd| {
            let i0 = nd.acts[0].iter().position(|a| a.turn() == *t0)?;
            let i1 = nd.acts[1].iter().position(|a| a.turn() == *t1)?;
            self.index.get(&((i0 as u64) << 16 | i1 as u64)).copied()
        });
        let Some(start) = found else {
            self.clear();
            return false;
        };
        self.led = 0;
        self.keep_under(start, 0);
        // the new root looks as wide as a root does (one whose turn lists are not made yet
        // gets them, as wide, from `ready`)
        if self.nodes[0].rest.is_none() {
            widen(&mut self.nodes[0].acts, self.cfg.even, self.cfg.even_root);
        }
        true
    }

    /// The tree cut down to the position `start` and what is under it, leaving out every
    /// position fewer than `least` lines ran through (and so everything under those). The
    /// turns that led to a position left out keep their counts and results: a line that takes
    /// them again finds no position there and makes it anew.
    fn keep_under(&mut self, start: u32, least: u32) {
        let mut old = std::mem::take(&mut self.nodes);
        self.index.clear();
        // copy the kept part in the order found: each position's children follow it
        let mut order: Vec<u32> = vec![start];
        let mut at = 0;
        while at < order.len() {
            let id = order[at] as usize;
            let kids = std::mem::take(&mut old[id].kids);
            let mut renamed = Vec::with_capacity(kids.len());
            for (pair, child) in kids {
                if old[child as usize].n < least {
                    continue;
                }
                let new_id = order.len() as u32;
                order.push(child);
                renamed.push((pair, new_id));
                self.index.insert((at as u64) << 32 | pair as u64, new_id);
            }
            old[id].kids = renamed;
            at += 1;
        }
        let mut slots: Vec<Option<Node>> = old.into_iter().map(Some).collect();
        self.nodes = order.iter().filter_map(|id| slots[*id as usize].take()).collect();
        let_go(slots, order.len());
    }

    /// Done with this search: a big tree is freed on another thread, since that takes about 15 ms
    /// for 100,000 positions, all of it the move's.
    pub fn end(mut self) {
        let_go(std::mem::take(&mut self.nodes), 0);
    }

    /// Room for new positions when the tree holds `full` of them or more: it is cut down to
    /// the half of `PvConfig::max_nodes` that the most lines ran through (a position is kept
    /// with everything above it, since no position has more lines than the one it came
    /// from). What goes is the part the search had all but stopped looking at; its results
    /// stay in the counts of the turns that led there.
    ///
    /// Without this a full tree took no new positions: every further line ended where an
    /// earlier one had, and the rest of the tick's thinking, and all of the pondering, added
    /// nothing. At 300 ms a tick with pondering the tree fills within two ticks.
    fn room(&mut self, full: usize) {
        if self.nodes.len() < full.max(2) {
            return;
        }
        let target = (self.cfg.max_nodes / 2).max(1);
        if self.nodes.len() <= target {
            return;
        }
        let mut lines: Vec<u32> = self.nodes.iter().map(|nd| nd.n).collect();
        // the fewest lines a kept position has: more than the first one that does not fit
        let (_, first_out, _) = lines.select_nth_unstable_by(target, |a, b| b.cmp(a));
        let least = *first_out + 1;
        self.keep_under(0, least);
    }
}

/// Frees what is left of a tree, on another thread when that is a lot (`kept`: how many of its
/// positions are not in it any more).
fn let_go<T: Send + 'static>(left: Vec<T>, kept: usize) {
    if left.len() - kept.min(left.len()) > 20_000 {
        // (when no thread can be had, what it was given is freed here)
        let _ = std::thread::Builder::new().spawn(move || drop(left));
    }
}

/// A small fast random number source for self-play and training (xorshift).
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// uniform in [0, 1)
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Picks from `visits` for self-play: the most visited turn, or with chance `wander` one drawn
/// in proportion to visits.
pub fn pick(visits: &[(RawTurn, u32)], wander: f64, rng: &mut Rng) -> RawTurn {
    let total: u64 = visits.iter().map(|v| v.1 as u64).sum();
    if total == 0 {
        return visits.first().map(|v| v.0).unwrap_or(RawTurn::IDLE);
    }
    if rng.unit() < wander {
        let mut at = (rng.unit() * total as f64) as u64;
        for (t, n) in visits {
            if at < *n as u64 {
                return *t;
            }
            at -= *n as u64;
        }
    }
    visits.iter().max_by_key(|v| v.1).map(|v| v.0).unwrap_or(RawTurn::IDLE)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// `select_wide` picks the turn `select_plain` picks, with ties and turns never tried among them.
    #[test]
    #[cfg(target_arch = "aarch64")]
    fn four_at_a_time_is_one_at_a_time() {
        let mut rng = Rng::new(5);
        for round in 0..200_000 {
            let len = 8 + rng.below(60);
            let list: Vec<Act> = (0..len)
                .map(|_| {
                    let most = 1 << rng.below(16);
                    let n = if rng.below(3) == 0 { 0 } else { rng.below(most) as u32 };
                    Act { code: 0, prior: rng.below(12) as f32 / 40.0, n, w: if n == 0 { 0.0 } else { ((rng.below(9) as f32 - 4.0) / 4.0) * n as f32 } }
                })
                .collect();
            let (root_n, unseen) = ((1.0 + rng.below(4000) as f32).sqrt(), rng.unit() as f32 - 0.5);
            assert_eq!(select_wide(&list, 1.5, root_n, unseen), select_plain(&list, 1.5, root_n, unseen), "round {round}");
        }
        println!("Node {} State {} Job {} Seen {} Held {} Inputs {}", std::mem::size_of::<Node>(), std::mem::size_of::<State>(), std::mem::size_of::<Job>(), std::mem::size_of::<Seen>(), std::mem::size_of::<Held>(), std::mem::size_of::<Inputs>());
    }
}
