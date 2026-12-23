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
    /// Pairs of turns that lead to the same position (at the same tick) lead to one shared node (`Search::line_shared`). 1: yes; 2: the same code without joining any (a check: plays as 0 does);
    /// 3: the GPU search's rule: the first line to join a position ends there with its mean, and a line's own result goes all the way up.
    pub share: u8,
    /// Lead shots (`Search::lead`): once this many lines ran through the root, and again each
    /// time that number doubles, each fighter's most searched shots at the other get copies
    /// aimed at the tiles the other could be standing on after its move. 0: the shot is only
    /// ever aimed at the tile the other stands on now.
    pub lead_at: u32,
    /// how many of a fighter's shots get the copies
    pub lead_turns: usize,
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
    /// Every position is read by the network as each fighter knows it (`pvnet::encode_known`):
    /// out of sight a fighter's value and turn shares come from the other as it last saw it and
    /// the ticks since, never from where the other is in the line. For a network taught that
    /// way (`GameLog::samples_known`). What is known at the root is `Search::root_known`.
    pub known: bool,
}

/// What `lists_at` needs of the config: each fighter's blind aims and whether it has the shots
/// past a corner.
#[derive(Clone, Copy)]
struct Aims {
    tiles: [Aim; 2],
    corner: [u8; 2],
}

/// Tiles an attack at a fighter out of sight may be aimed at.
pub type Aim = [Option<P>; 3];

impl Default for PvConfig {
    fn default() -> PvConfig {
        PvConfig { c: 1.5, even: 0.05, even_root: 0.05, fpu: 0.2, depth: 80, max_nodes: 400_000, share: 0, lead_at: 0, lead_turns: 3, blind: [false; 2], blind_tiles: [[None; 3]; 2], corner: [0; 2], known: false }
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
#[repr(C)]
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

    /// Whether a solver has ruled the turn out (`Search::hold_to`): no line takes it any more.
    #[inline]
    fn shut(&self) -> bool {
        self.w < 0.5 * SHUT
    }

    /// Lines through the turn; none for one that is ruled out.
    #[inline]
    fn lines(&self) -> u32 {
        if self.shut() { 0 } else { self.n }
    }

    /// What those lines brought.
    #[inline]
    fn brought(&self) -> f32 {
        if self.shut() { 0.0 } else { self.w }
    }
}

/// The results of a turn that is ruled out: so low that it is never picked, whatever its share.
/// (It stays in its list, since the positions under it are named by its place there.)
const SHUT: f32 = -1e30;

/// A turn as it was before a solver's word on it, and whether it was asked about.
#[derive(Clone, Copy)]
struct Was {
    prior: f32,
    n: u32,
    w: f32,
    ruled: bool,
}

/// A solver at work beside a search (`Search::guide`). The search says which positions many of its
/// lines pass through (`Ask`), the solver which turns of them, of both fighters, are worth a line
/// (`Told`), and the search keeps to those from then on. Nobody waits for the other.
#[derive(Default)]
pub struct Guide {
    /// a position is asked about once this many lines ran through it, and again (with the lines it
    /// has by then) each time they have grown eightfold; those further from the root than `deep` ticks are not
    pub least: u32,
    pub deep: u32,
    /// asked of every new position by the thread that reads it with the network: a stored answer,
    /// with the ticks it was solved for
    pub look: Option<Look>,
    /// asked of every new position in the same way: what an earlier search with this network found there
    pub recall: Option<Recall>,
    asks: std::sync::Mutex<Vec<Ask>>,
    told: std::sync::Mutex<Vec<Told>>,
    news: std::sync::atomic::AtomicUsize,
    /// the turns of the root as they are now, and how often that list has changed
    root: std::sync::Mutex<(u32, [Vec<RawTurn>; 2])>,
    /// lines through each of them so far, in the same order
    lines: std::sync::Mutex<[Vec<u32>; 2]>,
}

/// Looks a position up among the solved ones (`Guide::look`).
pub type Look = Box<dyn Fn(&State) -> Option<(u32, [Keep; 2])> + Send + Sync>;
/// Finds what an earlier search made of a position (`Guide::recall`).
pub type Recall = Box<dyn Fn(&State) -> Option<Start> + Send + Sync>;

/// What a search found at a position, for a later one to start from (`Guide::recall`).
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub lines: u32,
    /// the mean result for fighter 0
    pub value: f32,
    /// per fighter: a turn, its share of the lines and what they brought it on average
    pub turns: [Vec<(RawTurn, f32, f32)>; 2],
}

/// A position inside the tree that many lines went through (`Search::busiest`).
pub struct Busy {
    /// ticks below the root
    pub ahead: u32,
    /// lines of this search and of the tree it went on from, without those of a `Start`
    pub lines: u32,
    pub at: std::sync::Arc<State>,
    pub result: Start,
}

/// A position the solver is asked about.
pub struct Ask {
    pub node: u32,
    /// ticks below the root
    pub ticks: u32,
    pub lines: u32,
    /// the position and the turns of both fighters there (only the first time)
    pub at: Option<(std::sync::Arc<State>, [Vec<RawTurn>; 2])>,
}

/// The solver's word on a position.
pub struct Told {
    /// its place in the tree (0: the root)
    pub node: u32,
    /// ticks it was solved for: a deeper answer replaces another, a shallower one does not
    pub ticks: u32,
    /// per fighter
    pub keep: [Keep; 2],
    /// what holds at positions further on, by `same_position`: as soon as a line gets there
    pub further: Vec<(u64, [Keep; 2])>,
}

/// What a solver leaves of one fighter's turns at a position.
#[derive(Clone, Debug, Default)]
pub enum Keep {
    /// nothing is said of them
    #[default]
    All,
    /// for the turns in the order they were given whether it is worth a line, and turns that were
    /// not in the list and belong to it
    Open(Vec<bool>, Vec<RawTurn>),
    /// these alone, by the network's shares
    Among(Vec<RawTurn>),
    /// these alone, with their shares
    Only(Vec<(RawTurn, f32)>),
}

impl Guide {
    pub fn new(least: u32, deep: u32, look: Option<Look>) -> Guide {
        Guide { least: least.max(1), deep, look, ..Default::default() }
    }

    /// The positions asked about since the last call.
    pub fn asks(&self) -> Vec<Ask> {
        std::mem::take(&mut *grab(&self.asks))
    }

    pub fn tell(&self, t: Told) {
        let mut l = grab(&self.told);
        l.push(t);
        self.news.store(l.len(), std::sync::atomic::Ordering::Release);
    }

    /// The root's turns if that list has changed since it had the number `seen` (0 at first).
    pub fn root(&self, seen: u32) -> Option<(u32, [Vec<RawTurn>; 2])> {
        let r = grab(&self.root);
        (r.0 != seen).then(|| (r.0, r.1.clone()))
    }

    /// For a search whose tree is kept elsewhere (`victris_gpusearch`): the root's turns, given out where the lists have grown.
    pub fn show(&self, lists: [Vec<RawTurn>; 2]) {
        let mut r = grab(&self.root);
        if r.0 == 0 || [0, 1].iter().any(|x| r.1[*x].len() != lists[*x].len()) {
            *r = (r.0 + 1, lists);
        }
    }
    /// For the same: the lines through each of them.
    pub fn went(&self, lines: [Vec<u32>; 2]) {
        *grab(&self.lines) = lines;
    }
    /// For the same: what the solver said since the last call.
    #[inline]
    pub fn heard(&self) -> Vec<Told> {
        if self.news.load(std::sync::atomic::Ordering::Acquire) == 0 {
            return Vec::new();
        }
        let mut l = grab(&self.told);
        self.news.store(0, std::sync::atomic::Ordering::Release);
        std::mem::take(&mut *l)
    }

    /// The lines through each of the root's turns, a few hundred lines ago; none for one that is ruled out.
    pub fn lines(&self) -> [Vec<u32>; 2] {
        grab(&self.lines).clone()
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
    /// with `PvConfig::share`: the results of the lines through here added up (for fighter 0), what the position is known
    /// again by, and how many pairs of turns lead here
    w: f32,
    key: u64,
    ways: u32,
    /// the number of the reading (`Reads`) its turn lists are made from, when `rest` is there but empty
    read: u32,
    /// `Search::guide`: the lines it had when it was last asked about; the ticks it was solved for,
    /// and its turns as they were before that
    asked: u32,
    held: u32,
    was: Option<Box<[Vec<Was>; 2]>>,
    /// the lines of an earlier search it started with (`Start`)
    before: u32,
}

impl Node {
    /// A new position whose reading is number `id` in `Reads`.
    fn read(g: [f32; 2], id: u32) -> Node {
        Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v: ((g[0] - g[1]) * 0.5).tanh(), kids: Vec::new(), state: None, rest: Some(Box::default()), known: None, w: 0.0, key: 0, ways: 1, read: id, asked: 0, held: 0, was: None, before: 0 }
    }

    /// Goes on from what an earlier search found here, as if its lines had been this one's.
    fn begin(&mut self, st: &Start) {
        for (x, acts) in self.acts.iter_mut().enumerate() {
            for (t, share, value) in &st.turns[x] {
                let i = acts.iter().position(|a| a.turn() == *t).or_else(|| {
                    // (brought in by a solver then, or an aim that is not on offer now)
                    let kind = class_of(t);
                    let prior = acts.iter().filter(|a| class_of(&a.turn()) == kind).map(|a| a.prior).fold(0.0, f32::max).max(0.2 / acts.len().max(1) as f32);
                    acts.push(Act::new(t, prior)?);
                    Some(acts.len() - 1)
                });
                if let Some(a) = i.map(|i| &mut acts[i]) {
                    a.n = (share * st.lines as f32).round() as u32;
                    a.w = value * a.n as f32;
                }
            }
        }
        (self.n, self.v, self.before) = (st.lines, st.value, st.lines);
    }

    /// What the search found here.
    fn result(&self) -> Start {
        let n = self.kept().max(1) as f32;
        let turns = [0, 1].map(|x| self.acts[x].iter().filter(|a| a.lines() > 0).map(|a| (a.turn(), a.lines() as f32 / n, a.brought() / a.lines() as f32)).collect());
        Start { lines: self.kept(), value: self.acts[0].iter().map(|a| a.brought()).sum::<f32>() / n, turns }
    }

    /// The lines through turns that are not ruled out.
    fn kept(&self) -> u32 {
        if self.was.is_some() { self.acts[0].iter().map(|a| a.lines()).sum() } else { self.n }
    }

    /// The mean result here, the network's own value counted as one line.
    fn mean(&self) -> f32 {
        (self.v + self.w) / (1.0 + self.n as f32)
    }
}

/// `PvConfig::share`: the position by its key, and for every pair of turns that has a position under it the lines that went
/// that way and what they added to the counts above.
#[derive(Default)]
struct Shared {
    at: HashMap<u64, u32, BuildHasherDefault<KeyHasher>>,
    way: HashMap<u64, (u32, f32), BuildHasherDefault<KeyHasher>>,
    /// `share` 4: the position first seen with these inputs
    inputs: HashMap<u64, u64, BuildHasherDefault<KeyHasher>>,
}

/// `s` without what does not count (see `same_position`), for a comparison field by field.
fn cleared(s: &State) -> State {
    let mut s = *s;
    s.next_projectile_id = 0;
    for f in s.fighters.iter_mut() { if f.state == FState::Idle { f.state_end = 0; } }
    for i in 0..s.projectiles.len() { if i >= s.n_projectiles as usize { s.projectiles[i] = crate::state::EMPTY_PROJECTILE; } s.projectiles[i].id = 0; }
    let none = crate::state::EMPTY_AREA;
    for i in 0..s.areas.len() { if i >= s.n_areas as usize { s.areas[i] = none; } s.areas[i].id = 0; s.areas[i].origin = none.origin; s.areas[i].launched_tick = 0; if s.n_areas == 0 { s.areas[i] = crate::state::EMPTY_AREA; } }
    for p in s.pads.iter_mut() { if p.available { p.respawn_tick = 0; } }
    s
}

/// A number for the whole position: everything the engine plays on from (the tick too), without the numbers shots and areas
/// were given, slots not in use, and times that are over. The network's inputs will not do: they leave out shots that are
/// not near a fighter yet.
pub fn same_position(s: &State) -> u64 {
    let mut k = 0x243F_6A88_85A3_08D3u64;
    let mut add = |v: i32| k = (k.rotate_left(23) ^ v as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    add(s.tick);
    add(s.zone_radius);
    for f in &s.fighters {
        for v in [f.pos[0] as i32, f.pos[1] as i32, f.hp, f.state as i32, if f.state == FState::Idle { 0 } else { f.state_end }, f.cd_move, f.cd_dash, f.cd_shout, f.ticks_outside, f.invulnerable as i32, f.alive as i32, f.damage_dealt, f.power_until] { add(v); }
        for v in f.cd_attack { add(v); }
    }
    add(s.n_projectiles as i32);
    for p in s.projectiles() {
        for v in [p.owner as i32, p.attack as i32, p.origin[0] as i32, p.origin[1] as i32, p.target[0] as i32, p.target[1] as i32, p.traveled, p.max_travel, p.pos[0] as i32, p.pos[1] as i32, p.exact_pos[0] as i32, p.exact_pos[1] as i32, p.speed, p.damage, p.bounces_left] { add(v); }
    }
    add(s.n_areas as i32);
    for a in s.areas() {
        for v in [a.owner as i32, a.attack as i32, a.pos[0] as i32, a.pos[1] as i32, a.explodes_tick, a.radius, a.damage, a.slow] { add(v); }
    }
    for p in &s.pads { add(if p.available { -1 } else { p.respawn_tick }); }
    k ^ k >> 32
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
struct Rank(u32);
#[cfg(target_os = "macos")]
extern "C" {
    fn qos_class_self() -> u32;
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}
impl Rank {
    #[cfg(target_os = "macos")]
    fn mine() -> Rank { Rank(unsafe { qos_class_self() }) }
    #[cfg(target_os = "macos")]
    fn take(self) { if self.0 != 0 { unsafe { pthread_set_qos_class_self_np(self.0, 0); } } }
    #[cfg(not(target_os = "macos"))]
    fn mine() -> Rank { Rank(0) }
    #[cfg(not(target_os = "macos"))]
    fn take(self) {}
}

/// Most chips a `Reader` reads on.
pub const CHIPS: usize = 2;

/// When a chip had a batch out: since when it has, and for how long it had before.
#[derive(Default)]
struct Spell { since: Option<std::time::Instant>, had: std::time::Duration }

/// A position waiting in a batch.
/// (`s`, the position, only when its turn lists are made as soon as its answers are back)
struct Held { line: u32, key: u64, s: Option<Box<State>>, between: Option<std::sync::Arc<State>> }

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
            let v = ((o[0][0] - o[1][0]) * 0.5).tanh();
            // alone, a thread leaves the turn lists until a line is played on from the position
            let child = match &h.s {
                None => Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: Some(Box::new(rest)), known: None, w: 0.0, key: 0, ways: 1, read: 0, asked: 0, held: 0, was: None, before: 0 },
                Some(s) => Node { acts: lists_at(e, net, None, s, even, aim, &rest, pass, buf), n: 0, sum: 0.0, fly: 0, v, kids: Vec::new(), state: None, rest: None, known: None, w: 0.0, key: 0, ways: 1, read: 0, asked: 0, held: 0, was: None, before: 0 },
            };
            seen.push(Seen { line: h.line, key: h.key, value: v, child: Some(child), between: h.between, word: None });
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
            grab(outs).push(Seen { line: job.line, key: job.key, value: v, child: None, between, word: None });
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
        unsafe { *self.items[k][i].get() = Some(Held { line: job.line, key: job.key, s: lists.then(|| Box::new(s)), between }) };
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
    asked: u64,
    pass: [Pass; 2],
    reads: std::rc::Rc<std::cell::RefCell<Reads>>,
    /// the lines `go` has still to play, and what it waits for: the pair of turns that leads there and the inputs' key
    left: u32,
    asks: (u64, [u64; 2]),
    shared: Shared,
    /// `share` 4: repeats of the inputs that were the same position, that were not, all positions asked for; joins compared field by field, and those equal in every field
    pub joined: [u64; 5],
    x: [Inputs; 2],
    buf: Vec<RawTurn>,
    /// length of every line searched, by ticks (the last slot holds that and longer)
    pub depth_hist: [u64; 64],
    /// lines through the root when its lead shots were last added (0: not yet for this root)
    led: u32,
    /// `model_opponent`: the seat whose turn shares come from a second network
    model: Model<'a>,
    /// With `PvConfig::known`: what the fighters know of each other at the root, set by the
    /// caller before a search from a new root (None: `Known::start`). A root kept from an
    /// earlier search keeps what was known along the line that led to it.
    pub root_known: Option<Known>,
    /// a solver at work beside this search
    guide: Option<std::sync::Arc<Guide>>,
    /// with a solver beside it: lines that passed a position that many ticks ahead, all and those
    /// where the position was held to its word (the last slot: that many and more)
    pub passed: [[u64; 2]; 16],
    /// new positions by ticks ahead, and those the store had (`Guide::look`)
    pub found: [[u64; 2]; 16],
    /// positions that went on from an earlier search, by ticks ahead (`Guide::recall`)
    pub recalled: [u64; 16],
    /// the root's lines when `Guide::lines` was last written
    shown: u32,
    /// `Told::further`
    further: HashMap<u64, [Keep; 2], BuildHasherDefault<KeyHasher>>,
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

/// What the network made of the positions read lately. Different pairs of turns often lead to the same position (on the open map
/// a third of all positions a search reads it has read before), and the network reads a position by its inputs alone, so equal
/// inputs need no second reading; they are known again by 128 bits. A reading is numbered (from 1), and its second hidden layers
/// stay in `rest`, a ring, until `room` more were made: a position keeps its reading's number, not a copy, and its turn lists are
/// made from there. Once the lists of one position with these inputs are asked for, the numbers for each kind of turn take the
/// layers' place. Everything comes out as without the table, to the last bit.
struct Reads {
    seats: Vec<[Seat; 2]>,
    rest: Vec<f32>,
    /// by place in the ring: it holds the numbers for each kind of turn, no longer the hidden layers
    made: Vec<bool>,
    room: u32,
    /// the number the next reading gets
    next: u32,
    /// readings made, and positions that needed none
    n: [u64; 2],
}

/// One reading's inputs, both scores and its number.
#[derive(Clone, Copy, Default)]
#[repr(align(32))]
struct Seat {
    key: [u64; 2],
    g: [f32; 2],
    id: u32,
}

/// This thread's readings by `net`: every search on the thread shares them, so a kept tree's numbers (`Node::read`) hold in the next search.
fn reads_of(nodes: usize, net: &PvNet) -> std::rc::Rc<std::cell::RefCell<Reads>> {
    thread_local!(static ALL: std::cell::RefCell<Vec<(usize, std::rc::Rc<std::cell::RefCell<Reads>>)>> = const { std::cell::RefCell::new(Vec::new()) });
    let at = net.w.as_ptr() as usize;
    ALL.with(|all| {
        let mut all = all.borrow_mut();
        if let Some((_, r)) = all.iter().find(|(a, _)| *a == at) { return r.clone(); }
        let r = std::rc::Rc::new(std::cell::RefCell::new(Reads::new(nodes.max(1 << 17), net.h2)));
        all.push((at, r.clone()));
        r
    })
}

impl Reads {
    /// A table for a search of up to `nodes` positions, of a network whose second hidden layer has `h2` units.
    fn new(nodes: usize, h2: usize) -> Reads {
        let n = nodes.next_power_of_two().clamp(1 << 10, std::env::var("PLACES").ok().and_then(|v| v.parse().ok()).unwrap_or(1 << 16));
        Reads { seats: vec![Default::default(); 2 * n], rest: vec![0.0; n * 2 * h2], made: vec![false; n], room: n as u32, next: 1, n: [0; 2] }
    }

    /// Both scores and the number of the reading of these inputs, when it was made lately.
    fn known(&mut self, key: [u64; 2]) -> Option<([f32; 2], u32)> {
        let at = key[0] as usize & (self.seats.len() - 1);
        let t = self.seats[at].iter().find(|t| t.id > 0 && t.key == key)?;
        self.n[1] += 1;
        Some((t.g, t.id))
    }

    /// Keeps the reading of these inputs that the network left in `pass`; its scores and its number.
    fn keep(&mut self, key: [u64; 2], pass: &[Pass; 2], h2: usize) -> ([f32; 2], u32) {
        let (g, id) = ([pass[0].g, pass[1].g], self.next);
        self.next += 1;
        self.n[0] += 1;
        let k = self.place(id).unwrap();
        for f in 0..2 {
            self.rest[(2 * k + f) * h2..(2 * k + f + 1) * h2].copy_from_slice(&pass[f].a2[..h2]);
        }
        self.made[k] = false;
        // the older of the two seats goes
        let at = key[0] as usize & (self.seats.len() - 1);
        let seats = &mut self.seats[at];
        seats[(seats[1].id < seats[0].id) as usize] = Seat { key, g, id };
        (g, id)
    }

    /// The place in the ring of reading `id`; None once another has taken it.
    fn place(&self, id: u32) -> Option<usize> {
        (self.next - id <= self.room).then(|| (id & (self.room - 1)) as usize)
    }

    fn key(x: &[Inputs; 2]) -> [u64; 2] {
        let mut k = [0x243F_6A88_85A3_08D3u64, 0x1319_8A2E_0370_7344];
        for x in x {
            for (i, v) in x.idx[..x.n].iter().zip(&x.val[..x.n]) {
                let w = (*i as u64) << 32 | v.to_bits() as u64;
                k[0] = (k[0].rotate_left(23) ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                k[1] = (k[1].rotate_left(29) ^ w).wrapping_mul(0xD6E8_FEB8_6659_FD93);
            }
            // where one view ends and the other begins counts too
            k[0] = (k[0] ^ x.n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            k[1] = (k[1] ^ x.n as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        }
        [k[0] ^ k[0] >> 32, k[1] ^ k[1] >> 32]
    }
}

/// A new position for the tree: the network's value of it, and what is needed to make its
/// turn lists later (`lists_at`).
/// With `model` (a second network and a seat) that seat's turn shares will come from the
/// second network (`Search::model_opponent`): its second hidden layer is kept after the two.
fn sight_at(e: &Engine, net: &PvNet, model: Model, s: &State, known: Option<Known>, x: &mut Inputs, pass: &mut Pass) -> Node {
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
    Node { acts: [Vec::new(), Vec::new()], n: 0, sum: 0.0, fly: 0, v: ((g[0] - g[1]) * 0.5).tanh(), kids: Vec::new(), state: None, rest: Some(rest), known: known.map(Box::new), w: 0.0, key: 0, ways: 1, read: 0, asked: 0, held: 0, was: None, before: 0 }
}

/// `sight_at` for a search on one thread: a position whose inputs were read lately is not read again, and `rest` stays empty
/// (`Node::read` says where the hidden layers are).
fn sight_kept(e: &Engine, net: &PvNet, s: &State, x: &mut [Inputs; 2], pass: &mut [Pass; 2], r: &mut Reads) -> Node {
    for f in 0..2 {
        encode(e, s, f, &mut x[f]);
    }
    let key = Reads::key(x);
    let (g, id) = r.known(key).unwrap_or_else(|| {
        net.hidden_two(x, pass);
        r.keep(key, pass, net.h2)
    });
    Node::read(g, id)
}

/// Where each fighter aims an attack at the other out of sight (`PvConfig::blind`): the tile the
/// other stood on at the search's root, the last a fighter can be taken to know of it.
fn aims(cfg: &PvConfig, root: &State) -> Aims {
    let tiles = [0, 1].map(|f| match (cfg.blind[f], cfg.blind_tiles[f].iter().any(Option::is_some)) {
        (false, _) => [None; 3],
        (true, true) => cfg.blind_tiles[f],
        (true, false) => [Some(root.fighters[1 - f].pos), None, None],
    });
    Aims { tiles, corner: cfg.corner }
}

/// `aims` as its parts: each fighter's tiles, and whether it has the shots past a corner.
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
        let flat = 1.0 / list.len() as f32;
        for a in list.iter_mut() {
            a.prior = (1.0 - even) * a.prior / total.max(1e-9) + even * flat;
        }
        acts[f] = list;
    }
    acts
}

/// Both fighters' turns at `s` with the network's shares, as a search with `cfg` has them there.
pub fn shares(e: &Engine, net: &PvNet, cfg: &PvConfig, s: &State) -> [Vec<(RawTurn, f32)>; 2] {
    let (mut x, mut pass, mut buf) = (Inputs::default(), Pass::default(), Vec::new());
    let nd = sight_at(e, net, None, s, None, &mut x, &mut pass);
    let rest = nd.rest.unwrap_or_default();
    lists_at(e, net, None, s, cfg.even, aims(cfg, s), &rest, &mut pass, &mut buf).map(|l| l.iter().map(|a| (a.turn(), a.prior)).collect())
}

/// A solver's word on the root of a tree that is kept elsewhere (`victris_gpusearch`), as `Search::hold_to` has it for its own.
/// A turn that is ruled out keeps its lines and results, since some may still be under way there: only its share says that no
/// line takes it any more.
#[derive(Clone, Debug, Default)]
pub struct Ruled {
    ticks: u32,
    /// the shares as they would be without it, turn by turn
    free: [Vec<f32>; 2],
    /// what was said of each turn; None: nothing yet
    says: [Vec<Option<bool>>; 2],
    /// whether the last word names the only turns there are to be (`Keep::Among`, `Keep::Only`), or refuses some of those asked about
    strict: [bool; 2],
}

/// The share of a turn that is ruled out: so low that it is never picked, whatever it brought.
pub const NEVER: f32 = -1e30;

impl Ruled {
    /// Whether anything was said.
    pub fn any(&self) -> bool {
        self.ticks > 0
    }
    /// Whether turn `i` of fighter `x` is ruled out.
    pub fn out(&self, x: usize, i: usize) -> bool {
        self.says[x].get(i) == Some(&Some(false))
    }
    /// The turns of fighter `x` left standing, in the order of the list (`Search::settled`): None where nothing was said of them.
    /// A turn that joined the list after the solver's last question (a shot ahead, `lead_turns`) stands: nobody refused it.
    pub fn settled(&self, x: usize, len: usize) -> Option<Vec<bool>> {
        if self.says[x].is_empty() {
            return None;
        }
        let l: Vec<bool> = (0..len).map(|i| if self.strict[x] { self.says[x].get(i) == Some(&Some(true)) } else { !self.out(x, i) }).collect();
        l.contains(&true).then_some(l)
    }

    /// How many turns of fighter `x`, from the list's start, the last word says something of.
    pub fn asked(&self, x: usize) -> usize {
        self.says[x].iter().rposition(|s| s.is_some()).map_or(0, |i| i + 1)
    }

    /// The lists as they would be without it.
    pub fn lift(&self, acts: &mut [Vec<Act>; 2]) {
        for x in 0..2 {
            acts[x].iter_mut().zip(&self.free[x]).for_each(|(a, p)| a.prior = *p);
        }
    }

    /// The lists by the last word, after `lift` and what was changed in between (turns may have joined them).
    pub fn put(&mut self, acts: &mut [Vec<Act>; 2]) {
        if !self.any() {
            return;
        }
        for x in 0..2 {
            self.free[x] = acts[x].iter().map(|a| a.prior).collect();
            if self.says[x].is_empty() {
                continue;
            }
            let left: f32 = (0..acts[x].len()).filter(|i| !self.out(x, *i)).map(|i| acts[x][i].prior).sum();
            for i in 0..acts[x].len() {
                acts[x][i].prior = if self.out(x, i) { NEVER } else { acts[x][i].prior / left.max(1e-9) };
            }
        }
    }

    /// Takes a word in; the lists have to be as `put` left them. False: it is shallower than the one before, or not on these lists.
    pub fn hold(&mut self, acts: &mut [Vec<Act>; 2], t: &Told) -> bool {
        if t.ticks < self.ticks || (0..2).any(|x| matches!(&t.keep[x], Keep::Open(l, _) if l.len() > acts[x].len())) {
            return false;
        }
        self.lift(acts);
        self.ticks = t.ticks.max(1);
        for (x, keep) in t.keep.iter().enumerate() {
            let (open, more): (Vec<bool>, Vec<RawTurn>) = match keep {
                Keep::All => continue,
                Keep::Open(open, more) => (open.clone(), more.clone()),
                Keep::Among(l) => (vec![false; acts[x].len()], l.clone()),
                Keep::Only(l) => (vec![false; acts[x].len()], l.iter().map(|m| m.0).collect()),
            };
            if open.iter().all(|o| !o) && more.is_empty() {
                continue;
            }
            let mut says: Vec<Option<bool>> = (0..acts[x].len()).map(|i| open.get(i).copied()).collect();
            for m in &more {
                match acts[x].iter().position(|a| a.turn() == *m) {
                    Some(i) => says[i] = Some(true),
                    None => {
                        // (the network does not tell aims apart: its share is that of its kind)
                        let kind = class_of(m);
                        let prior = acts[x].iter().filter(|a| class_of(&a.turn()) == kind).map(|a| a.prior).fold(0.0, f32::max).max(0.2 / acts[x].len() as f32);
                        let Some(act) = Act::new(m, prior) else { continue };
                        acts[x].push(act);
                        says.push(Some(true));
                    }
                }
            }
            self.says[x] = says;
            self.strict[x] = matches!(keep, Keep::Among(_) | Keep::Only(_));
        }
        self.put(acts);
        true
    }
}

/// The copies of `Search::lead`, added to a root's lists.
pub fn lead_turns(e: &Engine, cfg: &PvConfig, root: &State, acts: &mut [Vec<Act>; 2]) {
    let Some(shot) = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })) else { return };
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
        // the shots at the other fighter's tile, most searched first
        let mut shots: Vec<usize> = (0..acts[x].len())
            .filter(|&i| {
                let a = &acts[x][i];
                a.n > 0 && matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == shot && t == at)
            })
            .collect();
        if shots.is_empty() {
            continue;
        }
        shots.sort_by_key(|&i| std::cmp::Reverse(acts[x][i].n));
        shots.truncate(cfg.lead_turns);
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
        if aims.len() == 1 {
            continue;
        }
        let mut added = false;
        for i in shots {
            let a = acts[x][i];
            let from = if moves(&a.turn()) { after(x, &a.turn()) } else { root.fighters[x].pos };
            for &(to, share) in &aims[1..] {
                if to == from {
                    continue;
                }
                let turn = RawTurn { attack: AttackIn::Named { attack: shot as u8, target: TargetIn::Tile(to) }, ..a.turn() };
                if acts[x].iter().any(|b| b.turn() == turn) {
                    continue;
                }
                let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                acts[x].push(act);
                added = true;
            }
        }
        if added {
            let total: f32 = acts[x].iter().map(|a| a.prior).sum();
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

/// `select_in`'s loop, 16 turns at a time: the same steps on every turn, and the first of equal ones wins, as there.
#[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
fn best_of(list: &[Act], unseen: f32, c: f32, root_n: f32) -> usize {
    use std::arch::x86_64::*;
    let mut best = (f32::MIN, 0);
    // SAFETY: an `Act` is four 4-byte numbers in the order written (`repr(C)`), and the masks leave out all past the list's end
    unsafe {
        let (one, c, root_n, unseen) = (_mm512_set1_ps(1.0), _mm512_set1_ps(c), _mm512_set1_ps(root_n), _mm512_set1_ps(unseen));
        let pick = |k: i32| _mm512_setr_epi32(k, k + 4, k + 8, k + 12, k + 16, k + 20, k + 24, k + 28, 0, 0, 0, 0, 0, 0, 0, 0);
        let at = [pick(1), pick(2), pick(3)];
        let mut i = 0;
        while i < list.len() {
            let left = (list.len() - i).min(16);
            let from = list.as_ptr().add(i) as *const f32;
            let z: [__m512; 4] = std::array::from_fn(|k| {
                let n = (4 * left).saturating_sub(16 * k).min(16);
                _mm512_maskz_loadu_ps(((1u32 << n) - 1) as __mmask16, from.wrapping_add(16 * k))
            });
            let field = |k: usize| {
                let (lo, hi) = (_mm512_permutex2var_ps(z[0], at[k], z[1]), _mm512_permutex2var_ps(z[2], at[k], z[3]));
                _mm512_shuffle_f32x4::<0b01_00_01_00>(lo, hi)
            };
            let (prior, n, w) = (field(0), _mm512_castps_si512(field(1)), field(2));
            let seen = _mm512_test_epi32_mask(n, n);
            let n = _mm512_cvtepu32_ps(n);
            let q = _mm512_mask_div_ps(unseen, seen, w, n);
            let u = _mm512_add_ps(q, _mm512_div_ps(_mm512_mul_ps(_mm512_mul_ps(c, prior), root_n), _mm512_add_ps(one, n)));
            let here = ((1u32 << left) - 1) as __mmask16;
            let top = _mm512_mask_reduce_max_ps(here, u);
            if top > best.0 {
                best = (top, i + _mm512_mask_cmp_ps_mask::<_CMP_EQ_OQ>(here, u, _mm512_set1_ps(top)).trailing_zeros() as usize);
            }
            i += 16;
        }
    }
    best.1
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
    /// `Guide::look`
    word: Option<(u32, [Keep; 2])>,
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
fn work(e: &Engine, net: &PvNet, model: Model, beside: Option<&Guide>, root: &State, even: f32, aim: Aims, job: Job, x: &mut Inputs, pass: &mut Pass, buf: &mut Vec<RawTurn>) -> Seen {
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
    let mut word = None;
    let (value, child) = match outcome(&s) {
        Some(v) => (v, None),
        None => {
            word = beside.and_then(|g| g.look.as_ref()?(&s));
            // the turn lists too, at once: this thread has the position and the time, and the
            // tree's owner is the one that must not be kept
            let mut child = sight_at(e, net, model, &s, job.known.map(|k| k.next(e, &s)), x, pass);
            if let Some(rest) = child.rest.take() {
                child.acts = lists_at(e, net, model, &s, even, aim, &rest, pass, buf);
            }
            if let Some(st) = beside.filter(|_| word.is_none()).and_then(|g| g.recall.as_ref()?(&s)) {
                child.begin(&st);
            }
            (child.v, Some(child))
        }
    };
    Seen { line: job.line, key: job.key, value, child, between, word }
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
        Search { e, net, cfg, aim: Aims { tiles: [[None; 3]; 2], corner: [0; 2] }, nodes: Vec::new(), index: Index::default(), path: Vec::new(), asked: 0, reads: reads_of(cfg.max_nodes, net), left: 0, asks: (0, [0; 2]), shared: Shared::default(), joined: [0; 5], pass: Default::default(), x: Default::default(), buf: Vec::new(), depth_hist: [0; 64], led: 0, model: None, root_known: None, guide: None, passed: [[0; 2]; 16], found: [[0; 2]; 16], recalled: [0; 16], shown: 0, further: Default::default() }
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

    /// Positions the network read, and those found among the ones read lately.
    pub fn counts(&self) -> [u64; 2] {
        self.reads.borrow().n
    }

    /// Lines that ran through the root so far.
    pub fn visits(&self) -> u32 {
        self.nodes.first().map(|n| n.n).unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.further.clear();
        self.nodes.clear();
        self.index.clear();
        self.shared = Shared { inputs: Default::default(), ..Default::default() };
        self.led = 0;
    }

    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }

    fn sight(&mut self, s: &State, known: Option<Known>) -> Node {
        if self.model.is_none() && known.is_none() && 2 * crate::pvnet::CLASSES <= 2 * self.net.h2 {
            return sight_kept(self.e, self.net, s, &mut self.x, &mut self.pass, &mut self.reads.borrow_mut());
        }
        sight_at(self.e, self.net, self.model, s, known, &mut self.x[0], &mut self.pass[0])
    }

    /// Makes the turn lists of position `node`, which stands at `s`.
    fn lists(&mut self, node: usize, s: &State, even: f32) {
        if let Some(rest) = self.nodes[node].rest.take() {
            const N: usize = crate::pvnet::CLASSES;
            let (h2, read) = (self.net.h2, self.nodes[node].read);
            let reads = &mut *self.reads.borrow_mut();
            let mut numbers = [[0.0f32; N]; 2];
            let from: &[f32] = if read == 0 {
                &rest
            } else if let Some(k) = reads.place(read) {
                let held = &mut reads.rest[k * 2 * h2..(k + 1) * 2 * h2];
                if !reads.made[k] {
                    self.net.numbers_two([&held[..h2], &held[h2..]], &mut numbers);
                    held[..N].copy_from_slice(&numbers[0]);
                    held[N..2 * N].copy_from_slice(&numbers[1]);
                    reads.made[k] = true;
                }
                &held[..2 * N]
            } else {
                // its place was taken: read again, which gives the same
                for f in 0..2 {
                    encode(self.e, s, f, &mut self.x[f]);
                }
                self.net.hidden_two(&self.x, &mut self.pass);
                self.net.numbers_two([&self.pass[0].a2[..h2], &self.pass[1].a2[..h2]], &mut numbers);
                numbers.as_flattened()
            };
            self.nodes[node].acts = lists_at(self.e, self.net, self.model, s, even, self.aim, from, &mut self.pass[0], &mut self.buf);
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
            if let Some(st) = self.guide.as_ref().and_then(|g| g.recall.as_ref()?(root)) {
                self.nodes[0].begin(&st);
                self.recalled[0] += 1;
            }
        } else if self.nodes[0].rest.is_some() {
            self.lists(0, root, self.cfg.even);
            widen(&mut self.nodes[0].acts, self.cfg.even, self.cfg.even_root);
        }
    }

    fn select(&self, node: usize, x: usize) -> usize {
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
        self.led = self.nodes[0].n.max(1);
        lead_turns(self.e, &self.cfg, root, &mut self.nodes[0].acts);
        self.show_root();
    }

    /// Has a solver work beside this search from the next lines on (`Guide`).
    pub fn guide(&mut self, g: std::sync::Arc<Guide>) {
        self.guide = Some(g);
    }

    /// The root's turns, for the solver beside the search.
    fn show_root(&self) {
        let (Some(g), Some(nd)) = (&self.guide, self.nodes.first()) else { return };
        let mut r = grab(&g.root);
        if r.0 == 0 || [0, 1].iter().any(|x| r.1[*x].len() != nd.acts[*x].len()) {
            *r = (r.0 + 1, [0, 1].map(|x| nd.acts[x].iter().map(|a| a.turn()).collect()));
        }
    }

    /// Asks the solver beside the search about `node`, `ticks` below the root, where that is due.
    #[inline]
    fn ask(&mut self, node: usize, ticks: usize) {
        let Some(g) = &self.guide else { return };
        let nd = &mut self.nodes[node];
        if ticks == 0 || ticks as u32 > g.deep || nd.n < nd.asked.saturating_mul(8) {
            return;
        }
        let Some(state) = &nd.state else { return };
        if nd.asked == 0 && nd.held == 0 && !self.further.is_empty() {
            // (known already from the position before it)
            if let Some(keep) = self.further.remove(&same_position(state)) {
                nd.asked = u32::MAX / 8;
                return self.hold_to(Told { node: node as u32, ticks: 1, keep, further: Vec::new() });
            }
        }
        if nd.n < g.least {
            return;
        }
        // (never waiting: the next line through here asks again)
        let Ok(mut l) = g.asks.try_lock() else { return };
        let at = (nd.asked == 0).then(|| (state.clone(), [0, 1].map(|x| nd.acts[x].iter().map(|a| a.turn()).collect())));
        l.push(Ask { node: node as u32, ticks: ticks as u32, lines: nd.n, at });
        nd.asked = nd.n;
    }

    /// Takes in what the solver beside the search has found since.
    #[inline]
    fn listen(&mut self) {
        let Some(g) = &self.guide else { return };
        if let Some(nd) = self.nodes.first().filter(|nd| nd.n.abs_diff(self.shown) >= 512) {
            *grab(&g.lines) = [0, 1].map(|x| nd.acts[x].iter().map(|a| a.lines()).collect());
            self.shown = nd.n;
        }
        if g.news.load(std::sync::atomic::Ordering::Acquire) == 0 {
            return;
        }
        let l = {
            let mut l = grab(&g.told);
            g.news.store(0, std::sync::atomic::Ordering::Release);
            std::mem::take(&mut *l)
        };
        for t in l {
            self.hold_to(t);
        }
    }

    /// From here on lines take only the turns `t` leaves at its position. What earlier lines through
    /// the others brought stays in the counts above; the turns themselves are as they were should
    /// a later word open them again.
    fn hold_to(&mut self, t: Told) {
        let root = t.node == 0;
        self.further.extend(t.further);
        let Some(nd) = self.nodes.get_mut(t.node as usize) else { return };
        if nd.rest.is_some() || t.ticks < nd.held || (0..2).any(|x| matches!(&t.keep[x], Keep::Open(l, _) if l.len() > nd.acts[x].len())) {
            return;
        }
        nd.held = t.ticks;
        let was = nd.was.get_or_insert_with(Default::default);
        for (x, keep) in t.keep.into_iter().enumerate() {
            let (open, more, shares) = match keep {
                Keep::All => continue,
                Keep::Open(open, more) => (open, more, Vec::new()),
                Keep::Among(l) => (vec![false; nd.acts[x].len()], l, Vec::new()),
                Keep::Only(l) => (vec![false; nd.acts[x].len()], l.iter().map(|m| m.0).collect(), l),
            };
            if open.iter().all(|o| !o) && more.is_empty() {
                continue;
            }
            let (acts, was) = (&mut nd.acts[x], &mut was[x]);
            for (a, w) in acts.iter_mut().zip(was.iter()) {
                a.prior = w.prior;
                if a.shut() {
                    (a.n, a.w) = (w.n, w.w);
                }
            }
            // (turns that joined the list since)
            for a in &acts[was.len()..] {
                was.push(Was { prior: a.prior, n: 0, w: 0.0, ruled: false });
            }
            let mut open: Vec<Option<bool>> = (0..acts.len()).map(|i| open.get(i).copied()).collect();
            for m in &more {
                match acts.iter().position(|a| a.turn() == *m) {
                    Some(i) => open[i] = Some(true),
                    None => {
                        // (the network does not tell aims apart: its share is that of its kind)
                        let kind = class_of(m);
                        let prior = acts.iter().filter(|a| class_of(&a.turn()) == kind).map(|a| a.prior).fold(0.0, f32::max).max(0.2 / acts.len() as f32);
                        let Some(act) = Act::new(m, prior) else { continue };
                        acts.push(act);
                        was.push(Was { prior, n: 0, w: 0.0, ruled: false });
                        open.push(Some(true));
                    }
                }
            }
            let mut left = 0.0;
            for ((a, w), o) in acts.iter_mut().zip(was.iter_mut()).zip(&open) {
                w.ruled = o.is_some();
                if *o == Some(false) {
                    (w.n, w.w) = (a.n, a.w);
                    (a.prior, a.n, a.w) = (0.0, a.n.max(1), SHUT);
                } else {
                    if let Some(s) = shares.iter().find(|s| s.0 == a.turn()) {
                        a.prior = s.1;
                    }
                    left += a.prior;
                }
            }
            for a in acts.iter_mut() {
                a.prior /= left.max(1e-9);
            }
        }
        if root {
            self.show_root();
        }
    }

    /// The root's turns of fighter `x` the solver beside the search has left standing, in the order
    /// of `root()`; None where it said nothing of them.
    pub fn settled(&self, x: usize) -> Option<Vec<bool>> {
        let nd = self.nodes.first()?;
        let was = &nd.was.as_ref()?[x];
        let l: Vec<bool> = nd.acts[x].iter().enumerate().map(|(i, a)| !a.shut() && was.get(i).is_some_and(|w| w.ruled)).collect();
        l.contains(&true).then_some(l)
    }

    /// What the search found at the root, for a later one to start from.
    pub fn result(&self) -> Option<Start> {
        self.nodes.first().filter(|n| n.kept() > 0).map(|n| n.result())
    }

    /// The positions inside the tree the most lines went through, among those `least` or more did and
    /// no stored answer (`Told::ticks` of 5 or more) covers.
    pub fn busiest(&self, count: usize, least: u32) -> Vec<Busy> {
        let mut out = Vec::new();
        let mut now = vec![0u32];
        for ahead in 1..=self.cfg.depth {
            // (a position has no more lines than the one it came from)
            now = now.iter().flat_map(|n| self.nodes[*n as usize].kids.iter().map(|k| k.1)).filter(|n| self.nodes[*n as usize].n >= least.saturating_add(self.nodes[*n as usize].before)).collect();
            if now.is_empty() {
                break;
            }
            for n in &now {
                let nd = &self.nodes[*n as usize];
                if let (Some(s), true) = (&nd.state, nd.held < 5) {
                    out.push((nd.n - nd.before, *n, ahead, s));
                }
            }
        }
        out.sort_by_key(|k| std::cmp::Reverse(k.0));
        out.truncate(count);
        out.into_iter().map(|(lines, n, ahead, s)| Busy { ahead, lines, at: s.clone(), result: self.nodes[n as usize].result() }).collect()
    }

    /// Positions a solver's word is held to, and all in the tree.
    pub fn held(&self) -> [usize; 2] {
        [self.nodes.iter().filter(|n| n.held > 0).count(), self.nodes.len()]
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
            if self.cfg.share > 0 { self.line_shared(root); } else { self.line(root, None); }
        }
    }

    /// `line` where equal positions share one node. A pair of turns not tried yet whose position the search already has
    /// is joined to it, and the line goes on down from there, so every line still ends at a position not read before (or
    /// the end of a game). Turns are picked by the lines that went that way; what a line adds above a position with more
    /// than one way in is what brings that way's mean to the position's own mean, which counts the lines of every way.
    fn line_shared(&mut self, root: &State) {
        let mut node = 0usize;
        self.path.clear();
        let mut kept: (usize, Option<usize>) = (0, None);
        // the end of the line: its result, and whether a position stands there
        let end: f32 = loop {
            if self.nodes[node].rest.is_some() {
                let s = self.play(root, kept);
                self.lists(node, &s, self.cfg.even);
                if node > 0 {
                    self.nodes[node].state = Some(std::sync::Arc::new(s));
                    kept = (self.path.len(), Some(node));
                }
            }
            let (i0, i1) = (self.select(node, 0), self.select(node, 1));
            self.path.push((node as u32, i0 as u16, i1 as u16));
            let key = (node as u64) << 32 | (i0 as u64) << 16 | i1 as u64;
            if let Some(&child) = self.index.get(&key) {
                node = child as usize;
            } else {
                let s = self.play(root, kept);
                if let Some(v) = outcome(&s) { break v }
                let k = same_position(&s);
                if self.cfg.share == 4 {
                    for f in 0..2 { encode(self.e, &s, f, &mut self.x[f]); }
                    let i = Reads::key(&self.x)[0] ^ s.tick as u64;
                    self.joined[2] += 1;
                    match self.shared.inputs.get(&i) {
                        None => { self.shared.inputs.insert(i, k); }
                        Some(o) if *o == k => self.joined[0] += 1,
                        Some(_) => self.joined[1] += 1,
                    }
                }
                let full = self.nodes.len() >= self.cfg.max_nodes;
                match self.shared.at.get(&k).filter(|_| self.cfg.share != 2) {
                    Some(&id) => {
                        self.index.insert(key, id);
                        self.nodes[node].kids.push(((i0 as u32) << 16 | i1 as u32, id));
                        self.nodes[id as usize].ways += 1;
                        if self.cfg.share == 4 {
                            if let Some(t) = &self.nodes[id as usize].state {
                                self.joined[3] += 1;
                                self.joined[4] += (cleared(t) == cleared(&s)) as u64;
                            }
                        }
                        if self.cfg.share == 3 { break self.nodes[id as usize].mean(); }
                        node = id as usize;
                        if self.nodes[node].state.is_none() && self.nodes[node].rest.is_none() { self.nodes[node].state = Some(std::sync::Arc::new(s)); }
                    }
                    None => {
                        let mut child = self.sight(&s, None);
                        child.key = k;
                        let v = child.v;
                        if !full {
                            let id = self.nodes.len() as u32;
                            self.index.insert(key, id);
                            self.shared.at.insert(k, id);
                            self.nodes[node].kids.push(((i0 as u32) << 16 | i1 as u32, id));
                            self.nodes.push(child);
                        }
                        break v;
                    }
                }
            }
            if self.nodes[node].state.is_some() { kept = (self.path.len(), Some(node)); }
            if self.path.len() as u32 >= self.cfg.depth { break self.nodes[node].v }
        };
        self.depth_hist[self.path.len().min(63)] += 1;
        let mut value = end;
        for k in (0..self.path.len()).rev() {
            let (n, i0, i1) = self.path[k];
            let key = (n as u64) << 32 | (i0 as u64) << 16 | i1 as u64;
            if let Some(&child) = self.index.get(&key) {
                let c = &self.nodes[child as usize];
                let way = self.shared.way.entry(key).or_insert((0, 0.0));
                if c.ways > 1 && self.cfg.share != 3 { value = ((way.0 + 1) as f32 * c.mean() - way.1).clamp(-1.0, 1.0); }
                way.0 += 1;
                way.1 += value;
            }
            let nd = &mut self.nodes[n as usize];
            nd.n += 1;
            nd.w += value;
            let a = &mut nd.acts[0][i0 as usize];
            a.n += 1;
            a.w += value;
            let b = &mut nd.acts[1][i1 as usize];
            b.n += 1;
            b.w -= value;
        }
    }

    /// The position at the end of `path`, played on from the kept one furthest down it.
    fn play(&mut self, root: &State, kept: (usize, Option<usize>)) -> State {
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
        s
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
        let theirs: Vec<f64> = self.nodes[0].acts[1 - me].iter().map(|a| a.lines() as f64).collect();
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
        let theirs: Vec<f64> = self.nodes[0].acts[1 - me].iter().map(|a| a.lines() as f64).collect();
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
        let late = |n: u32| n % 32 == 0 && until.map(|u| std::time::Instant::now() >= u).unwrap_or(false);
        let mut first = first;
        self.show_root();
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
        let beside = self.guide.clone();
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
                        let seen = work(e, net, model, beside.as_deref(), root, even, blind, job, &mut x, &mut pass, &mut buf);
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
                self.listen();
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
                            let seen = work(e, net, model, beside.as_deref(), root, even, blind, job, &mut self.x[0], &mut self.pass[0], &mut self.buf);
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
                if b.take(e, net, even, aim, outs, answered, &mut self.pass[0], &mut self.buf) { if let Some(t) = quiet.take() { waited += t.elapsed(); } idle = 0; strikes = 0; heard = std::time::Instant::now(); continue; }
                let mut played = 0;
                while played < if helped { 1 } else { 16 } {
                    let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                    let Some(job) = job else { break };
                    asked.fetch_sub(1, Ordering::Relaxed);
                    b.play(helped, e, net, root, even, aim, job, outs, answered, &mut self.x[0], &mut self.pass[0], &mut self.buf);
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
            if self.guide.is_some() {
                self.ask(node, path.len());
                let p = &mut self.passed[path.len().min(15)];
                p[0] += 1;
                p[1] += (self.nodes[node].held > 0) as u64;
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
        let Seen { line, key, value, child, between, word } = seen;
        if child.is_some() && self.guide.is_some() {
            let f = &mut self.found[fl.paths[line as usize].len().min(15)];
            f[0] += 1;
            f[1] += word.is_some() as u64;
            self.recalled[fl.paths[line as usize].len().min(15)] += child.as_ref().is_some_and(|c| c.before > 0) as u64;
        }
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
                if let Some((ticks, keep)) = word {
                    self.hold_to(Told { node: id, ticks, keep, further: Vec::new() });
                }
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
        self.line_until(root, first, false).unwrap()
    }

    /// `line`; with `leave` it stops where a position needs the network (None): its inputs are in `x`, and `read` ends the line.
    fn line_until(&mut self, root: &State, first: Option<(usize, usize)>, leave: bool) -> Option<f32> {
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
                        if leave {
                            for f in 0..2 {
                                encode(self.e, &s, f, &mut self.x[f]);
                            }
                            let inputs = Reads::key(&self.x);
                            match { let k = self.reads.borrow_mut().known(inputs); k } {
                                Some((g, id)) => self.child(key, Node::read(g, id)),
                                None => {
                                    self.asks = (key, inputs);
                                    return None;
                                }
                            }
                        } else {
                            let known = self.nodes[self.path.last().unwrap().0 as usize].known.as_deref().map(|k| k.next(self.e, &s));
                            let child = self.sight(&s, known);
                            self.child(key, child)
                        }
                    }
                }
            }
        };
        self.back(value);
        Some(value)
    }

    /// Puts the new position under the pair of turns `key` names, if there is room; its value.
    fn child(&mut self, key: u64, child: Node) -> f32 {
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

    /// Counts the line in `path` and its result.
    fn back(&mut self, value: f32) {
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
    }

    /// `iterate` in steps, for many searches whose positions the network reads together (`PvNet::hidden_many`): `start`, then `go`
    /// until it is true; each time it is false the network must read `wants` and `read` be given the answer. The same lines, one
    /// after the other, as `iterate`. Without `PvConfig::known`, `share` and `model_opponent`.
    pub fn start(&mut self, root: &State, count: u32) {
        assert!(self.model.is_none() && !self.cfg.known && self.cfg.share == 0);
        self.aim = aims(&self.cfg, root);
        self.left = if root.result.is_some() { 0 } else { count };
        if self.left > 0 {
            self.ready(root);
        }
    }

    pub fn go(&mut self, root: &State) -> bool {
        while self.left > 0 {
            self.left -= 1;
            self.room(self.cfg.max_nodes);
            self.lead_when_due(root);
            if self.line_until(root, None, true).is_none() {
                return false;
            }
        }
        true
    }

    /// The inputs of the position `go` stopped at.
    pub fn wants(&self) -> &[Inputs; 2] {
        &self.x
    }

    /// What the network made of them.
    pub fn read(&mut self, pass: &[Pass; 2]) {
        let (key, inputs) = self.asks;
        let (g, id) = self.reads.borrow_mut().keep(inputs, pass, self.net.h2);
        let value = self.child(key, Node::read(g, id));
        self.back(value);
    }

    /// The root's lists as they stand (for holding trees kept elsewhere against them: `victris_gpusearch`).
    pub fn root_acts(&self) -> [&[Act]; 2] {
        self.nodes.first().map_or([&[]; 2], |nd| [&nd.acts[0], &nd.acts[1]])
    }

    /// Each fighter's turns at the root with their visits and mean result (from its own side).
    pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        let list = |x: usize| match self.nodes.first() {
            Some(nd) => nd.acts[x].iter().map(|a| (a.turn(), a.lines(), if a.lines() > 0 { a.w / a.n as f32 } else { 0.0 })).collect(),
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

    /// Scratch (loss study): the tree down to `depth` ticks, positions with at least `least` lines through them, one a line:
    /// id, lines, network's value and mean for `x`, both turn lists [code, lines, share] (ours first), children [i, j, id, lines, mean].
    pub fn dump(&self, x: usize, least: u32, depth: u32) -> String {
        use std::fmt::Write;
        let side = if x == 0 { 1.0 } else { -1.0 };
        let (mut out, mut now) = (String::new(), vec![0u32]);
        for _ in 0..depth {
            let mut next = Vec::new();
            for id in now {
                let nd = &self.nodes[id as usize];
                let list = |f: usize| nd.acts[f].iter().map(|a| format!("[{},{},{}]", a.code, a.n, a.prior)).collect::<Vec<_>>().join(",");
                let mut kids = Vec::new();
                for &(pair, c) in &nd.kids {
                    let (i0, i1) = (pair >> 16, pair & 0xffff);
                    let (i, j) = if x == 0 { (i0, i1) } else { (i1, i0) };
                    let k = &self.nodes[c as usize];
                    let m = side * (k.v + k.acts[0].iter().map(|a| a.w).sum::<f32>()) / (1 + k.n) as f32;
                    kids.push(format!("[{i},{j},{c},{},{m},{}]", 1 + k.n, side * k.v));
                    if k.n >= least { next.push(c); }
                }
                writeln!(out, "{{\"id\":{id},\"n\":{},\"ours\":[{}],\"theirs\":[{}],\"kids\":[{}]}}", nd.n, list(x), list(1 - x), kids.join(",")).unwrap();
            }
            now = next;
        }
        out
    }

    /// Scratch (loss study): each fighter's turns at the root with the share the network gave them.
    pub fn root_shares(&self) -> [Vec<(RawTurn, f32)>; 2] {
        let list = |x: usize| self.nodes.first().map(|nd| nd.acts[x].iter().map(|a| (a.turn(), a.prior)).collect()).unwrap_or_default();
        [list(0), list(1)]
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
            Some(nd) if nd.was.is_some() => nd.acts[0].iter().map(|a| a.brought()).sum::<f32>() / nd.acts[0].iter().map(|a| a.lines()).sum::<u32>().max(1) as f32,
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
        self.nodes.first().and_then(|nd| nd.acts[x].iter().max_by_key(|a| a.lines()).map(|a| a.turn())).unwrap_or(RawTurn::IDLE)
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
            let sum: f32 = c.v + c.acts[0].iter().map(|a| a.brought()).sum::<f32>();
            t.cells[i * cols + j] = (side * sum / (1 + c.kept()) as f32, 1 + c.n);
        }
        t
    }

    /// One cell of `root_cells`: fighter `x`'s turn `i` against the other fighter's turn `j`.
    fn cell(&self, x: usize, i: usize, j: usize) -> (f32, u32) {
        let (i0, i1) = if x == 0 { (i, j) } else { (j, i) };
        match self.index.get(&((i0 as u64) << 16 | i1 as u64)) {
            Some(&child) => {
                let c = &self.nodes[child as usize];
                let sum: f32 = c.v + c.acts[0].iter().map(|a| a.brought()).sum::<f32>();
                (if x == 0 { sum } else { -sum } / (1 + c.kept()) as f32, 1 + c.n)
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
        let ways = std::mem::take(&mut self.shared.way);
        self.shared.at.clear();
        let mut new_of = vec![u32::MAX; if self.cfg.share > 0 { old.len() } else { 0 }];
        let mut at = 0;
        while at < order.len() {
            let id = order[at] as usize;
            let kids = std::mem::take(&mut old[id].kids);
            let mut renamed = Vec::with_capacity(kids.len());
            for (pair, child) in kids {
                if old[child as usize].n < least {
                    continue;
                }
                let mut new_id = order.len() as u32;
                if self.cfg.share > 0 && new_of[child as usize] != u32::MAX {
                    new_id = new_of[child as usize];
                    old[child as usize].ways += 1;
                } else {
                    order.push(child);
                    if self.cfg.share > 0 {
                        new_of[child as usize] = new_id;
                        old[child as usize].ways = 1;
                    }
                }
                renamed.push((pair, new_id));
                self.index.insert((at as u64) << 32 | pair as u64, new_id);
                if self.cfg.share > 0 {
                    self.shared.way.insert((at as u64) << 32 | pair as u64, ways.get(&((id as u64) << 32 | pair as u64)).copied().unwrap_or((0, 0.0)));
                    self.shared.at.insert(old[child as usize].key, new_id);
                }
            }
            old[id].kids = renamed;
            at += 1;
        }
        let mut slots: Vec<Option<Node>> = old.into_iter().map(Some).collect();
        self.nodes = order.iter().filter_map(|id| slots[*id as usize].take()).collect();
        // (their places are others now, and they may stand nearer to the root)
        self.nodes.iter_mut().for_each(|n| n.asked = 0);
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
