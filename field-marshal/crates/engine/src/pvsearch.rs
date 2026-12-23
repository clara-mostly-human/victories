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
use crate::pvnet::{class_of, encode, encode_known, turns_full, Inputs, Known, Pass, PvNet, DODGE, INTO};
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
    /// Only this fighter's root is that wide, the other's keeps `even`: what a side tries out itself says nothing of what the other does. None: both are.
    pub wide_only: Option<usize>,
    /// In this share of the lines through a position a fighter takes one of its usual turns by chance, drawn from its own counts there, in place of its best one. Both take their best turn by the
    /// same counts, so without this they fall into step, some pairs of turns never meet, and where both must mix the mean is that of play in step, not the solution's. 0: always the best.
    pub shake: f32,
    /// The same only at positions so many lines ran through.
    pub shake_from: u32,
    /// The chance turns are drawn from the solution of the position's own table (what the pairs of its most searched turns came to so far, solved again each time the lines there double) in place of
    /// each side's counts.
    pub settle: bool,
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
    /// With the lead shots, at a fighter out of sight: the most searched steps get shots at every tile the other can be on after its own turn,
    /// past corners and off a wall, however far off, also where no line reaches the tile it stands on now.
    /// By fighter.
    pub lanes: [bool; 2],
    /// With `lanes`: the share of a step's shots is split among them by each one's odds to hit, counted over the ticks it flies with the other going by the
    /// network's shares, in place of the share of the lines that go to the tile it is aimed at this tick (`Search::by_odds`). By fighter. 1: the other
    /// never learns of the shot; 2: once the shot comes into its sight it gets out of the way if a step or dash can.
    pub odds: [u8; 2],
    /// At every position, for either fighter: one that sees a shot which would hit it where it stands has its shares on the turns that still get it out
    /// of the way (`ways_out`), if there are any; `even` of the shares stays spread over all its turns, so that a hit may still be taken where it pays.
    pub dodge: bool,
    /// With `dodge`: who sees a shot that would miss it where it stands doesn't step or dash into its line either, where it could not get out again in time
    /// (`ways_past`; commit 557731dcf). Without it nearly half of the hits that `dodge` leaves in the lines of the search begin that way.
    pub dodge_into: bool,
    /// Out of sight one aim often covers several tiles the other can go to. Its copy (`Search::lead`) starts with 0: the share of whichever comes first in
    /// the list, 1: that of the likeliest of them (the scouts' rule), 2: the shares of all of them together.
    pub sum_aims: u8,
    /// With the lead shots: so many copies more of each, aimed at any tile of the map, so along any line a shot can fly (`Search::lines_of_fire`):
    /// the ones that hit for most of the moves the search expects of the other. 0: none.
    pub rays: usize,
    /// With the lead shots: so many of a fighter's most searched frost throws get copies thrown at the tiles around the other (`Search::frost_beside`). 0: none.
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
    /// The frost burst is on offer where the rules take it, seen from the tile the turn ends on (`pvnet::REACH`): a step nearer brings an opponent 8 tiles off
    /// into its range. Both fighters, at every position.
    pub reach: bool,
    /// Two kinds of turn the list left out are on offer (`pvnet::WHOLE`): a shot or a frost with the dash that brings a hidden opponent into view, and the step onto the
    /// other's own tile, plain or with the repulsor. Both fighters, at every position.
    pub whole: bool,
    /// Every position is read by the network as each fighter knows it (`pvnet::encode_known`):
    /// out of sight a fighter's value and turn shares come from the other as it last saw it and
    /// the ticks since, never from where the other is in the line. For a network taught that
    /// way (`GameLog::samples_known`). What is known at the root is `Search::root_known`.
    pub known: bool,
    /// With `Search::attack`: this share of the lines through a position has the known opponent do what its network says it does (each turn as often as its
    /// share); in the rest it picks what serves it best, as ever. 0: always the latter.
    pub follow: f32,
    /// The known opponent's seat (`Search::attack` sets it): its turns are picked by what its own network makes of the positions they lead to, ours by what ours does.
    pub theirs: Option<usize>,
    /// ... and its shares are sharpened so much first (the power they are raised to): it plays its search's first choice, not a draw from the shares.
    pub sharp: f32,
}

/// What `lists_at` needs of the config: each fighter's blind aims and whether it has the shots
/// past a corner.
#[derive(Clone, Copy)]
struct Aims {
    tiles: [Aim; 2],
    corner: [u8; 2],
    dodge: bool,
    into: bool,
    /// the power a known opponent's shares are raised to (`PvConfig::sharp`), 0: not an attack
    sharp: f32,
}

/// Tiles an attack at a fighter out of sight may be aimed at.
pub type Aim = [Option<P>; 3];

impl Default for PvConfig {
    fn default() -> PvConfig {
        PvConfig { c: 1.5, even: 0.05, even_root: 0.05, wide_only: None, shake: 0.0, shake_from: 2, settle: false, fpu: 0.2, depth: 80, max_nodes: 400_000, share: 0, lead_at: 0, lead_turns: 3, lanes: [false; 2], odds: [0; 2], dodge: false, dodge_into: false, sum_aims: 0, rays: 0, frosts: 0, blind: [false; 2], blind_tiles: [[None; 3]; 2], corner: [0; 2], known: false, reach: false, whole: false, follow: 0.0, theirs: None, sharp: 1.0 }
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
}

struct Node {
    acts: [Vec<Act>; 2],
    n: u32,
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
    /// `Search::attack`: the position's value as the known opponent's network has it, for both sides
    theirs: f32,
    key: u64,
    ways: u32,
    /// the number of the reading (`Reads`) its turn lists are made from, when `rest` is there but empty
    read: u32,
}

impl Node {
    /// A new position whose reading is number `id` in `Reads`.
    fn read(g: [f32; 3], id: u32) -> Node {
        Node { acts: [Vec::new(), Vec::new()], n: 0, theirs: (g[2] * 0.5).tanh(), v: ((g[0] - g[1]) * 0.5).tanh(), kids: Vec::new(), state: None, rest: Some(Box::default()), known: None, w: 0.0, key: 0, ways: 1, read: id }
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
fn same_position(s: &State) -> u64 {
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
    /// the view's score and its number for each kind of turn
    fn out(&self, slot: usize, view: usize, to: &mut [f32; 1 + crate::pvnet::CLASSES]);
}

/// A position waiting in a batch.
struct Held { line: u32, key: u64, s: State, between: Option<std::sync::Arc<State>> }

/// The batch being filled, the slots free, and the answers back but not yet taken.
struct Fill { cur: Option<usize>, n: usize, free: Vec<usize>, back: Vec<(usize, usize, usize)> }

struct Batches<'r> {
    r: &'r dyn Reader,
    /// send a batch once it has this many positions and the reader has fewer than `deep` under way
    least: usize,
    deep: usize,
    /// one thread does everything: turn lists are left until a line is played on from the position
    lazy: bool,
    fill: std::sync::Mutex<Fill>,
    items: Vec<Vec<std::cell::UnsafeCell<Option<Held>>>>,
    written: Vec<std::sync::atomic::AtomicUsize>,
    closed: Vec<std::sync::atomic::AtomicUsize>,
    left: Vec<std::sync::atomic::AtomicUsize>,
    /// 0 filling or free, 1 sent, 2 answers taken up
    phase: Vec<std::sync::atomic::AtomicUsize>,
    flying: std::sync::atomic::AtomicUsize,
    sent: std::sync::atomic::AtomicUsize,
    /// groups of answers back, so that a thread with nothing to do need not take the lock to see there are none
    ready: std::sync::atomic::AtomicUsize,
}
unsafe impl Sync for Batches<'_> {}

impl<'r> Batches<'r> {
    fn new(r: &'r dyn Reader, least: usize, deep: usize, lazy: bool) -> Batches<'r> {
        use std::sync::atomic::AtomicUsize;
        let k = r.slots();
        let zeros = || (0..k).map(|_| AtomicUsize::new(0)).collect::<Vec<_>>();
        Batches {
            r, least: least.min(r.room()), deep, lazy,
            fill: std::sync::Mutex::new(Fill { cur: None, n: 0, free: (0..k).collect(), back: Vec::new() }),
            items: (0..k).map(|_| (0..r.room()).map(|_| std::cell::UnsafeCell::new(None)).collect()).collect(),
            written: zeros(), closed: zeros(), left: zeros(), phase: zeros(), flying: AtomicUsize::new(0), sent: AtomicUsize::new(0), ready: AtomicUsize::new(0),
        }
    }
    /// Sends slot `k` when it is closed and all its positions are written (once).
    fn send(&self, k: usize) {
        use std::sync::atomic::Ordering::SeqCst;
        let n = self.closed[k].load(SeqCst);
        if n > 0 && self.written[k].load(SeqCst) == n && self.closed[k].compare_exchange(n, 0, SeqCst, SeqCst).is_ok() {
            self.left[k].store(n, SeqCst);
            self.sent.fetch_add(1, SeqCst);
            self.r.go(k, 2 * n);
            self.phase[k].store(1, SeqCst);
        }
    }
    /// Closes the batch being filled if it is worth sending now.
    fn close(&self, least: usize) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        if self.flying.load(SeqCst) >= self.deep { return false; }
        // (a look without the lock would do as well; this one is rare)
        let mut f = grab(&self.fill);
        let Some(k) = f.cur else { return false };
        if f.n < least { return false; }
        self.flying.fetch_add(1, SeqCst);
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
                self.flying.fetch_sub(1, SeqCst);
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
            let child = if self.lazy {
                Node { acts: [Vec::new(), Vec::new()], n: 0, v, kids: Vec::new(), state: None, rest: Some(Box::new(rest)), known: None, theirs: 0.0, w: 0.0, key: 0, ways: 1, read: 0 }
            } else {
                Node { acts: lists_at(e, net, None, &h.s, even, aim, &rest, pass, buf), n: 0, v, kids: Vec::new(), state: None, rest: None, known: None, theirs: 0.0, w: 0.0, key: 0, ways: 1, read: 0 }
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
    /// Plays a job out and puts the position it leads to in the batch being filled.
    fn play(&self, e: &Engine, net: &PvNet, root: &State, even: f32, aim: Aims, job: Job, outs: &std::sync::Mutex<Vec<Seen>>, answered: &std::sync::atomic::AtomicUsize, x: &mut Inputs, pass: &mut Pass, buf: &mut Vec<RawTurn>) {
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
            if f.cur.is_none() { f.cur = f.free.pop(); f.n = 0; }
            if let Some(k) = f.cur {
                let i = f.n;
                f.n += 1;
                if f.n == self.r.room() {
                    self.flying.fetch_add(1, SeqCst);
                    self.closed[k].store(f.n, SeqCst);
                    f.cur = None;
                    f.n = 0;
                }
                break (k, i);
            }
            drop(f);
            if !self.take(e, net, even, aim, outs, answered, pass, buf) { std::hint::spin_loop(); }
        };
        for f in 0..2 {
            encode(e, &s, f, x);
            self.r.put(k, 2 * i + f, x);
        }
        unsafe { *self.items[k][i].get() = Some(Held { line: job.line, key: job.key, s, between }) };
        self.written[k].fetch_add(1, SeqCst);
        self.send(k);
    }
}

/// How a search in batches runs (`Search::iterate_batched`).
#[derive(Clone, Copy, Debug)]
pub struct Batching {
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
}

impl Default for Batching {
    fn default() -> Batching {
        Batching { flight: 512, least: 128, deep: 2, patience: std::time::Duration::from_millis(60), grace: std::time::Duration::from_millis(10), loss: ON_ITS_WAY }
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
    /// `PvConfig::settle`: the solved tables by position, and how many lines had run through it then
    mixes: std::collections::HashMap<usize, (u32, ([Vec<(u16, f32)>; 2], f32))>,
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
    /// the tree, when it is not here (`Ground`), and the lines its root is to have: `nodes` has the root alone then
    far: Option<Box<dyn Planted>>,
    /// where its attacks at a fighter out of sight aim
    far_aim: Aims,
    goal: u32,
    /// `Planted::cells` of the tree as it is, once somebody asked
    far_cells: std::cell::RefCell<std::collections::HashMap<u32, (f32, u32)>>,
    /// lines that may be asked for on top of a move's own (`fill_pairs`): there is room for them from the start
    pub extra: u32,
    /// the lines the next `iterate` will ask for, as far as is known: a tree that moves together on the `Ground` is given room for them
    pub ahead: u32,
    /// `PvConfig::odds`: 32 ways each fighter may go on from the root, if it was asked for
    onward: [Vec<Vec<RawTurn>>; 2],
    /// ... and the odds to hit of each fighter's shots there, worked out once for a root
    hits: [Vec<(RawTurn, f32)>; 2],
    /// `model_opponent`: the seat whose turn shares come from a second network
    model: Model<'a>,
    /// `attack`: each fighter's own network, which reads its view and gives its turn shares
    pair: Option<[&'a PvNet; 2]>,
    /// `expect`: what the known opponent plays at the root is told, not guessed
    told: bool,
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
    far: Option<Box<dyn Planted>>,
    /// where its attacks at a fighter out of sight aim
    far_aim: Aims,
}

/// Where the trees of many searches lie together and their lines are played, a few at a time in each: the graphics chip (crate
/// `forest`). A thread that sets one (`on_ground`) has its searches there from then on. Such a search has only its root here.
pub trait Ground {
    /// A tree that has only a root yet: the position, where blind attacks aim and `corner` (as `pvnet::turns_full` takes them), the
    /// network's value and both fighters' turns; with room for `lines` lines. None: it can not hold this position.
    fn plant(&self, net: &PvNet, root: &State, tiles: &[Aim; 2], corner: [u8; 2], v: f32, acts: [&[Act]; 2], lines: u32) -> Option<Box<dyn Planted>>;
    /// What the network says of the kinds of turn at each of these positions for this fighter there. None: it is not read there.
    fn read(&self, _at: &[(State, usize)]) -> Option<Vec<[f32; crate::pvnet::CLASSES]>> { None }
}
pub trait Planted {
    /// Lines are played until this many went through the root. The thread that asks is unparked when they are done.
    fn send(&mut self, stop: u32);
    /// Whether they are. (All below is for a tree that is here.)
    fn here(&mut self) -> bool;
    /// The counts of the root's turns, in their order; returns the lines through the root.
    fn root(&self, acts: &mut [Vec<Act>; 2]) -> u32;
    /// The root's turns with new shares, and maybe more of them after those that were there.
    fn relist(&mut self, acts: [&[Act]; 2]);
    /// Each pair of turns that has a position after it (fighter 0's << 16 | fighter 1's), and the lines that went on from there.
    fn kids(&self) -> Vec<(u32, u32)>;
    /// `send`, with every line beginning with one of these pairs of the root's turns (none that ends the game), the one with the fewest lines so far.
    fn send_pairs(&mut self, pairs: &[u32], stop: u32);
    /// Each pair of turns that has a position after it and does not end the game, the mean result of its lines for fighter 0, and how many they are.
    fn cells(&self) -> Vec<(u32, f32, u32)>;
    /// The position after such a pair becomes the root, all that is not under it goes, and there is room for `lines` more. Its value
    /// for fighter 0, the lines through it and its turns; None (and the tree is no more): no line went on from there yet.
    /// (Lists that come without their last turns have to be made whole with `relist` before the next `send`.)
    fn step(&mut self, pair: u32, lines: u32) -> Option<Stepped>;
}
pub struct Stepped {
    pub v: f32,
    pub n: u32,
    pub acts: [Vec<Act>; 2],
    /// Of a list that has only its first turns, those with the largest shares: what the network says of the kinds of turn there.
    pub said: [Option<[f32; crate::pvnet::CLASSES]>; 2],
}

thread_local! {
    static GROUND: std::cell::RefCell<Option<std::rc::Rc<dyn Ground>>> = const { std::cell::RefCell::new(None) };
}
/// From now on this thread's searches are planted there (None: nowhere, they run here).
pub fn on_ground(g: Option<std::rc::Rc<dyn Ground>>) {
    GROUND.with(|a| *a.borrow_mut() = g);
}
pub fn grounded() -> bool {
    GROUND.with(|a| a.borrow().is_some())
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
    /// each view's score; the last: with `Search::attack`, the difference of the two as the known opponent's network has it
    g: [f32; 3],
    id: u32,
}

thread_local!(static ALL: std::cell::RefCell<Vec<(usize, std::rc::Rc<std::cell::RefCell<Reads>>)>> = const { std::cell::RefCell::new(Vec::new()) });

/// Drops this thread's readings of every network but the one a search used last. They are about 135 MB a network of 256 units in
/// the second hidden layer, and a program that goes over to new networks as it runs keeps them all without this. Call it only when
/// no tree of the other networks is kept (`policy::pv_forget`): a tree's positions go by the numbers of their readings.
pub fn forget_reads() {
    ALL.with(|all| {
        let mut all = all.borrow_mut();
        let old = all.len().saturating_sub(1);
        all.drain(..old);
    });
}

/// (Few places where the trees are elsewhere, `Ground`: hundreds of threads search at once then, and each reads roots only.)
/// This thread's readings by `net`: every search on the thread shares them, so a kept tree's numbers (`Node::read`) hold in the next search.
fn reads_of(nodes: usize, net: &PvNet) -> std::rc::Rc<std::cell::RefCell<Reads>> {
    reads_at(nodes, net, net.w.as_ptr() as usize)
}

/// `reads_of` under a name of its own (`Search::attack`: two networks and a seat).
fn reads_at(nodes: usize, net: &PvNet, at: usize) -> std::rc::Rc<std::cell::RefCell<Reads>> {
    ALL.with(|all| {
        let mut all = all.borrow_mut();
        if let Some(i) = all.iter().position(|(a, _)| *a == at) {
            // the one used last stands at the end (`forget_reads`)
            all[i..].rotate_left(1);
            return all.last().unwrap().1.clone();
        }
        let r = std::rc::Rc::new(std::cell::RefCell::new(Reads::new(if grounded() { 1 << 8 } else { nodes.max(1 << 17) }, net.h2)));
        all.push((at, r.clone()));
        r
    })
}

/// Lines run by `Search::iterate` since the program began, for timing.
pub static LINES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Reads {
    /// A table for a search of up to `nodes` positions, of a network whose second hidden layer has `h2` units.
    fn new(nodes: usize, h2: usize) -> Reads {
        let n = nodes.next_power_of_two().clamp(1 << 8, std::env::var("PLACES").ok().and_then(|v| v.parse().ok()).unwrap_or(1 << 16));
        Reads { seats: vec![Default::default(); 2 * n], rest: vec![0.0; n * 2 * h2], made: vec![false; n], room: n as u32, next: 1, n: [0; 2] }
    }

    /// Both scores and the number of the reading of these inputs, when it was made lately.
    fn known(&mut self, key: [u64; 2]) -> Option<([f32; 3], u32)> {
        let at = key[0] as usize & (self.seats.len() - 1);
        let t = self.seats[at].iter().find(|t| t.id > 0 && t.key == key)?;
        self.n[1] += 1;
        Some((t.g, t.id))
    }

    /// Keeps the reading of these inputs that the network left in `pass`; its scores and its number.
    fn keep(&mut self, key: [u64; 2], pass: &[Pass; 2], h2: usize, theirs: f32) -> ([f32; 3], u32) {
        let (g, id) = ([pass[0].g, pass[1].g, theirs], self.next);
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
    Node { acts: [Vec::new(), Vec::new()], n: 0, v: ((g[0] - g[1]) * 0.5).tanh(), kids: Vec::new(), state: None, rest: Some(rest), known: known.map(Box::new), theirs: 0.0, w: 0.0, key: 0, ways: 1, read: 0 }
}

/// `sight_at` for a search on one thread: a position whose inputs were read lately is not read again, and `rest` stays empty
/// (`Node::read` says where the hidden layers are).
fn sight_kept(e: &Engine, nets: [&PvNet; 2], seat: Option<usize>, s: &State, x: &mut [Inputs; 2], pass: &mut [Pass; 2], r: &mut Reads) -> Node {
    let net = nets[0];
    for f in 0..2 {
        encode(e, s, f, &mut x[f]);
    }
    let key = Reads::key(x);
    let (g, id) = r.known(key).unwrap_or_else(|| {
        let mut theirs = 0.0;
        match seat {
            None => net.hidden_two(x, pass),
            // both views by the known opponent's network, for what it thinks, then ours by our own
            Some(seat) => {
                nets[seat].hidden_two(x, pass);
                theirs = pass[0].g - pass[1].g;
                nets[1 - seat].hidden_one(&x[1 - seat], &mut pass[1 - seat]);
            }
        }
        r.keep(key, pass, net.h2, theirs)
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
    Aims { tiles, corner: cfg.corner.map(|c| c + if cfg.reach { crate::pvnet::REACH } else { 0 } + if cfg.whole { crate::pvnet::WHOLE } else { 0 }), dodge: cfg.dodge, into: cfg.dodge_into, sharp: cfg.sharp }
}

/// The turn lists of the position `s` whose second hidden layers `sight_at` left in `rest`:
/// each fighter's turns with the network's shares (`even` of them spread evenly).
/// One fighter's turns at a position with their shares, from what the network says of each kind. `theirs`: it is a known opponent (`Search::attack`).
fn list_of(e: &Engine, s: &State, f: usize, even: f32, aim: &Aims, theirs: bool, logits: &[f32; crate::pvnet::CLASSES], buf: &mut Vec<RawTurn>) -> Vec<Act> {
    turns_full(e, s, f, &aim.tiles[f], aim.corner[f], buf);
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
        let number = if theirs { aim.sharp * logits[c] } else { logits[c] } - (same[c & 255].max(1) as f32).ln();
        let Some(act) = Act::new(t, number) else { continue };
        top = top.max(number);
        list.push(act);
    }
    let out = if aim.dodge && list.len() > 1 { ways_past(e, s, f, aim.into) } else { None };
    let mut total = 0.0f32;
    for a in list.iter_mut() {
        a.prior = (a.prior - top).exp();
        total += a.prior;
    }
    if let Some(out) = out {
        let saved: f32 = list.iter().filter(|a| out[feet(&a.turn())]).map(|a| a.prior).sum();
        if saved > 1e-6 * total {
            list.iter_mut().filter(|a| !out[feet(&a.turn())]).for_each(|a| a.prior = 0.0);
            total = saved;
        }
    }
    let flat = 1.0 / list.len() as f32;
    // (what it is known to do is not widened)
    let even = if theirs && std::env::var_os("NOEVEN").is_none() { even.min(0.02) } else { even };
    for a in list.iter_mut() {
        a.prior = (1.0 - even) * a.prior / total.max(1e-9) + even * flat;
    }
    list
}
fn lists_at(e: &Engine, net: &PvNet, model: Model, s: &State, even: f32, aim: Aims, rest: &[f32], pass: &mut Pass, buf: &mut Vec<RawTurn>) -> [Vec<Act>; 2] {
    let h2 = net.h2;
    let mut acts: [Vec<Act>; 2] = [Vec::new(), Vec::new()];
    for f in 0..2 {
        // (an attack: both fighters' numbers were read already, each by its own network)
        let ready = rest.len() == 2 * crate::pvnet::CLASSES && h2 != crate::pvnet::CLASSES;
        let theirs = model.is_some_and(|(_, seat)| seat == f) && ready;
        match model.filter(|(_, seat)| *seat == f && !ready) {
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
        acts[f] = list_of(e, s, f, even, &aim, theirs, &pass.logits, buf);
    }
    acts
}

/// A root's lists made as wide as a root's are: from `even` of the shares spread evenly to `wide`.
fn widen(acts: &mut [Vec<Act>; 2], even: f32, wide: f32) {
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
    let v = if cfg.theirs == Some(x) { nd.theirs } else { nd.v };
    let unseen = if x == 0 { v } else { -v } - cfg.fpu;
    #[cfg(all(target_arch = "x86_64", target_feature = "avx512f"))]
    return best_of(list, unseen, cfg.c, root_n);
    #[allow(unreachable_code)]
    let mut best = (f32::MIN, 0);
    for (i, a) in list.iter().enumerate() {
        let q = if a.n > 0 { a.w / a.n as f32 } else { unseen };
        let u = q + cfg.c * a.prior * root_n / (1.0 + a.n as f32);
        if u > best.0 {
            best = (u, i);
        }
    }
    best.1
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
            let mut child = sight_at(e, net, model, &s, job.known.map(|k| k.next(e, &s)), x, pass);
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
        Search { e, net, cfg, aim: Aims { tiles: [[None; 3]; 2], corner: [0; 2], dodge: cfg.dodge, into: cfg.dodge_into, sharp: cfg.sharp }, nodes: Vec::new(), index: Index::default(), path: Vec::new(), mixes: Default::default(), asked: 0, reads: reads_of(cfg.max_nodes, net), left: 0, asks: (0, [0; 2]), shared: Shared::default(), joined: [0; 5], pass: Default::default(), x: Default::default(), buf: Vec::new(), depth_hist: [0; 64], led: 0, far: None, far_aim: Aims { tiles: [[None; 3]; 2], corner: [0; 2], dodge: false, into: false, sharp: 0.0 }, goal: 0, ahead: 0, extra: 0, far_cells: Default::default(), onward: Default::default(), hits: Default::default(), model: None, pair: None, told: false, root_known: None }
    }

    /// Searches with fighter `seat`'s turn shares taken from `net` (a fixed opponent whose
    /// network is known, as the live one is to an exploiter); the values stay this search's
    /// own. Call before the first search: a kept tree holds shares from the old setting.
    pub fn model_opponent(&mut self, net: &'a PvNet, seat: usize) {
        self.model = Some((net, seat));
        self.clear();
    }

    /// Searches against a known opponent: fighter `seat` plays with `net`. Its view is read by `net` and ours by this search's own network, so the value is
    /// how much better our network likes our side than its network likes its own: the two may think differently of the same position. `follow` and `sharp`:
    /// `PvConfig`. Call before the first search.
    pub fn attack(&mut self, net: &'a PvNet, seat: usize, follow: f32, sharp: f32) {
        assert!(net.h2 == self.net.h2 && !self.cfg.known && self.cfg.share == 0);
        self.model = Some((net, seat));
        let mut pair = [self.net; 2];
        pair[seat] = net;
        self.pair = Some(pair);
        (self.cfg.follow, self.cfg.sharp, self.cfg.theirs) = (follow, sharp, Some(seat));
        self.reads = reads_at(self.cfg.max_nodes, self.net, (self.net.w.as_ptr() as usize).rotate_left(17) ^ net.w.as_ptr() as usize ^ (seat + 1) << 60);
        self.clear();
    }

    /// With `attack`: what the known opponent's own search made of the root (its turns with the lines each got). Its turn there is taken from these, raised to
    /// `power` and made shares of, in every line; its turns further on as before. A reader of the other's mind: no bot can do it whose opponent is not known.
    pub fn expect(&mut self, root: &State, turns: &[(RawTurn, u32, f32)], power: f32) {
        let Some((_, seat)) = self.model.filter(|_| self.pair.is_some()) else { return };
        let total: f32 = turns.iter().map(|t| (t.1 as f32).powf(power)).sum();
        if total <= 0.0 || root.result.is_some() {
            return;
        }
        self.aim = aims(&self.cfg, root);
        self.ready(root);
        let acts = &mut self.nodes[0].acts[seat];
        acts.iter_mut().for_each(|a| a.prior = 0.0);
        for t in turns.iter().filter(|t| t.1 > 0) {
            let share = (t.1 as f32).powf(power) / total;
            match acts.iter_mut().find(|a| a.turn() == t.0) {
                Some(a) => a.prior = share,
                None => if let Some(a) = Act::new(&t.0, share) { acts.push(a) },
            }
        }
        self.told = true;
    }

    /// Takes the tree out, to keep while the search itself (which borrows the engine and the
    /// network) is dropped.
    pub fn into_tree(self) -> Tree {
        Tree { nodes: self.nodes, index: self.index, far: self.far, far_aim: self.far_aim }
    }

    /// Continues from a kept tree. Follow with `advance` or `advance_to` to move its root to
    /// the position now on the board.
    pub fn start_from(&mut self, tree: Tree) {
        self.nodes = tree.nodes;
        self.index = tree.index;
        self.far = tree.far;
        self.far_aim = tree.far_aim;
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
        self.far = None;
        self.nodes.clear();
        self.index.clear();
        self.shared = Shared { inputs: Default::default(), ..Default::default() };
        self.led = 0;
    }

    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }

    fn sight(&mut self, s: &State, known: Option<Known>) -> Node {
        if (self.model.is_none() || self.pair.is_some()) && known.is_none() && 2 * crate::pvnet::CLASSES <= 2 * self.net.h2 {
            return sight_kept(self.e, self.pair.unwrap_or([self.net; 2]), self.pair.and(self.model).map(|m| m.1), s, &mut self.x, &mut self.pass, &mut self.reads.borrow_mut());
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
                    PvNet::numbers_pair(self.pair.unwrap_or([self.net; 2]), [&held[..h2], &held[h2..]], &mut numbers);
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
                let nets = self.pair.unwrap_or([self.net; 2]);
                PvNet::hidden_pair(nets, &self.x, &mut self.pass);
                PvNet::numbers_pair(nets, [&self.pass[0].a2[..h2], &self.pass[1].a2[..h2]], &mut numbers);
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
            if self.cfg.wide_only.is_some() {
                self.lists(0, root, self.cfg.even);
                self.widen_root();
            } else {
                self.lists(0, root, self.cfg.even_root);
            }
        } else if self.nodes[0].rest.is_some() {
            self.lists(0, root, self.cfg.even);
            self.widen_root();
        }
    }

    /// The root's lists as wide as a root's are; what a known opponent does is not widened.
    fn widen_root(&mut self) {
        let (even, wide) = (self.cfg.even, self.cfg.even_root);
        let kept = self.cfg.wide_only.map(|x| 1 - x).or(match (self.pair, self.model) { (Some(_), Some((_, seat))) => Some(seat), _ => None });
        match kept {
            Some(seat) => {
                let theirs = std::mem::take(&mut self.nodes[0].acts[seat]);
                widen(&mut self.nodes[0].acts, even, wide);
                self.nodes[0].acts[seat] = theirs;
            }
            _ => widen(&mut self.nodes[0].acts, even, wide),
        }
    }

    fn select(&self, node: usize, x: usize) -> usize {
        if (self.cfg.follow > 0.0 || self.told && node == 0) && self.model.is_some_and(|(_, seat)| seat == x) {
            let nd = &self.nodes[node];
            if self.cfg.follow >= 1.0 || self.told && node == 0 || (nd.n as f32 * 0.618_034).fract() < self.cfg.follow {
                // the turn furthest behind its share of the lines
                let all = (nd.n + 1) as f32;
                let mut best = (f32::MIN, 0);
                for (i, a) in nd.acts[x].iter().enumerate() {
                    let behind = a.prior * all - a.n as f32;
                    if behind > best.0 {
                        best = (behind, i);
                    }
                }
                return best.1;
            }
        }
        let nd = &self.nodes[node];
        if self.cfg.shake > 0.0 && !self.cfg.settle && nd.n >= self.cfg.shake_from.max(2) {
            // (by the place in the tree and the lines so far: the same search twice is the same)
            let mut h = ((node as u64) << 33 | (nd.n as u64) << 1 | x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            h = (h ^ h >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            h = (h ^ h >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            h ^= h >> 31;
            if ((h >> 40) as f32) < self.cfg.shake * (1u32 << 24) as f32 {
                let all: u32 = nd.acts[x].iter().map(|a| a.n).sum();
                if all > 0 {
                    let mut left = ((h & 0xffff_ffff) * all as u64 >> 32) as u32;
                    for (i, a) in nd.acts[x].iter().enumerate() {
                        if left < a.n {
                            return i;
                        }
                        left -= a.n;
                    }
                }
            }
        }
        select_in(nd, x, &self.cfg)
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
            self.hits = Default::default();
        }
        self.led = self.nodes[0].n.max(1);
        let e = self.e;
        let Some(shot) = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })) else { return };
        let speed = match e.rules.attacks[shot].kind { AttackKind::Projectile { speed, bounces, .. } if bounces > 0 => speed, _ => 0 };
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
            // (`expect`: all it may play is there)
            if self.told && self.model.is_some_and(|(_, seat)| seat == x) {
                continue;
            }
            let o = 1 - x;
            let at = root.fighters[o].pos;
            let dark = self.cfg.lanes[x] && root.fighters[x].state == FState::Idle && root.fighters[x].cd_attack[shot] == 0 && !crate::observe::can_see(&e.rules, &e.map, root.fighters[x].pos, at);
            // the shots at the other fighter's tile, most searched first (out of sight: every step, shot or not)
            let mut shots: Vec<usize> = (0..self.nodes[0].acts[x].len())
                .filter(|&i| {
                    let a = &self.nodes[0].acts[x][i];
                    a.n > 0 && dark || a.n > 0 && matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == shot && t == at)
                })
                .collect();
            if shots.is_empty() {
                if self.frost_beside(root, x) {
                    self.even_priors(x);
                }
                continue;
            }
            shots.sort_by_key(|&i| { let a = &self.nodes[0].acts[x][i]; (std::cmp::Reverse(a.n), feet(&a.turn())) });
            if dark {
                let mut steps: Vec<RawTurn> = Vec::new();
                shots.retain(|&i| {
                    let t = RawTurn { attack: AttackIn::None, ..self.nodes[0].acts[x][i].turn() };
                    let new = !steps.contains(&t);
                    if new {
                        steps.push(t);
                    }
                    new
                });
            }
            shots.truncate(self.cfg.lead_turns);
            // the tiles the other fighter can be on after its move, each with the share of its lines that went there
            let mut aims: Vec<([i32; 2], f32)> = vec![(at, 0.0)];
            let theirs = &self.nodes[0].acts[o];
            let lines: u32 = theirs.iter().map(|a| a.n).sum();
            let mut done: Vec<(RawTurn, [i32; 2])> = Vec::new();
            // (step by step in the order of `turns_full`, whatever order the list has: of the tiles that one aim covers the first gives its share)
            let mut order: Vec<&Act> = theirs.iter().collect();
            order.sort_by_key(|a| feet(&a.turn()));
            for a in order {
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
            let expected = if self.cfg.rays > 0 { aims.clone() } else { Vec::new() };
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
                let (wide, flat) = (self.cfg.even_root, 1.0 / aims.len() as f32);
                for t in aims.iter_mut() {
                    t.1 = (1.0 - wide) * t.1 + wide * flat;
                }
            }
            if aims.len() == 1 && !dark {
                if self.frost_beside(root, x) {
                    self.even_priors(x);
                }
                continue;
            }
            let before = self.nodes[0].acts[x].len();
            if dark && self.cfg.sum_aims > 0 {
                aims.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            }
            let mut added = false;
            let steps: Vec<RawTurn> = if dark && self.cfg.odds[x] > 0 { shots.iter().map(|&i| RawTurn { attack: AttackIn::None, ..self.nodes[0].acts[x][i].turn() }).collect() } else { Vec::new() };
            for i in shots {
                let a = self.nodes[0].acts[x][i];
                let from = if moves(&a.turn()) { after(x, &a.turn()) } else { root.fighters[x].pos };
                for &(to, share) in &aims[if dark { 0 } else { 1 }..] {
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
                    if let Some(i) = self.nodes[0].acts[x].iter().position(|b| b.turn() == turn) {
                        // (one that was there before this call keeps its own)
                        if self.cfg.sum_aims > 1 && i >= before {
                            self.nodes[0].acts[x][i].prior += a.prior * share;
                        }
                        continue;
                    }
                    let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                    self.nodes[0].acts[x].push(act);
                    added = true;
                }
                if self.cfg.rays > 0 && !dark {
                    let stands: Vec<P> = aims.iter().map(|t| t.0).collect();
                    for (to, share) in self.lines_of_fire(root, o, from, &expected, &stands) {
                        let turn = RawTurn { attack: AttackIn::Named { attack: shot as u8, target: TargetIn::Tile(to) }, ..a.turn() };
                        if self.nodes[0].acts[x].iter().any(|b| b.turn() == turn) {
                            continue;
                        }
                        let Some(act) = Act::new(&turn, a.prior * share) else { continue };
                        self.nodes[0].acts[x].push(act);
                        added = true;
                    }
                }
            }
            added |= self.frost_beside(root, x);
            if !steps.is_empty() {
                self.by_odds(root, x, shot, &steps);
                added = true;
            }
            if added {
                self.even_priors(x);
            }
        }
    }

    /// `PvConfig::odds`: for each of the steps, what all its shots together have as their share is split among them by the odds that each hits (`even_root`
    /// of it evenly). The odds: 32 ways the other may go on from the root by the network's shares, knowing nothing of the shot, and the shot flown
    /// against each of them until it ends (at most 8 ticks).
    fn by_odds(&mut self, root: &State, x: usize, shot: usize, steps: &[RawTurn]) {
        const WAYS: usize = 32;
        const DEEP: usize = 8;
        let (e, o) = (self.e, 1 - x);
        if self.onward[o].is_empty() {
            // where the other can be, tick by tick, each place read by the network once
            let mut rng = Rng::new(root.tick as u64 * 977 + x as u64 + 1);
            let mut at: Vec<State> = vec![*root; WAYS];
            let mut ways: Vec<Vec<RawTurn>> = vec![Vec::new(); WAYS];
            for k in 0..DEEP {
                let mut read: Vec<(crate::state::Fighter, Vec<(RawTurn, f32)>, f32)> = Vec::new();
                // (where the trees are elsewhere all of them are read there, together)
                let ground = GROUND.with(|a| a.borrow().clone()).filter(|_| self.far.is_some());
                let there = ground.and_then(|g| {
                    let mut new: Vec<(State, usize)> = Vec::new();
                    for s in at.iter().filter(|s| s.result.is_none()) {
                        if !new.iter().any(|a| a.0.fighters[o] == s.fighters[o]) {
                            new.push((*s, o));
                        }
                    }
                    let said = g.read(&new)?;
                    Some((new, said))
                });
                for (n, s) in at.iter_mut().enumerate() {
                    if s.result.is_some() {
                        continue;
                    }
                    let i = read.iter().position(|r| r.0 == s.fighters[o]).unwrap_or_else(|| {
                        let shares = match &there {
                            Some((at, said)) => {
                                let n = at.iter().position(|a| a.0.fighters[o] == s.fighters[o]).unwrap();
                                let d = PvConfig::default();
                                list_of(e, s, o, d.even_root, &aims(&d, s), false, &said[n], &mut self.buf).iter().map(|a| (a.turn(), a.prior)).collect()
                            }
                            None => {
                                let mut se = Search::new(e, self.net, PvConfig::default());
                                se.iterate(s, 0);
                                std::mem::take(&mut se.root_shares()[o])
                            }
                        };
                        let mut l: Vec<(RawTurn, f32)> = Vec::new();
                        for (t, p) in shares.iter() {
                            let t = RawTurn { attack: AttackIn::None, ..*t };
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
            self.onward[o] = ways;
        }
        let ways = std::mem::take(&mut self.onward[o]);
        let mut found = std::mem::take(&mut self.hits[x]);
        let sees = self.cfg.odds[x] > 1;
        let mut events = Vec::new();
        for step in steps {
            let list: Vec<usize> = (0..self.nodes[0].acts[x].len())
                .filter(|&i| {
                    let t = self.nodes[0].acts[x][i].turn();
                    t.mv == step.mv && t.dash == step.dash && matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == shot)
                })
                .collect();
            if list.len() < 2 {
                continue;
            }
            let odds: Vec<f32> = list.iter().map(|&i| {
                let turn = self.nodes[0].acts[x][i].turn();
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
            let all: f32 = list.iter().map(|&i| self.nodes[0].acts[x][i].prior).sum();
            let (wide, flat) = (self.cfg.even_root, 1.0 / list.len() as f32);
            for (&i, o) in list.iter().zip(&odds) {
                self.nodes[0].acts[x][i].prior = all * ((1.0 - wide) * o / sum + wide * flat);
            }
        }
        self.onward[o] = ways;
        self.hits[x] = found;
    }

    /// The shares of fighter `x`'s turns at the root brought back to a sum of 1.
    fn even_priors(&mut self, x: usize) {
        let total: f32 = self.nodes[0].acts[x].iter().map(|a| a.prior).sum();
        for a in self.nodes[0].acts[x].iter_mut() {
            a.prior /= total.max(1e-9);
        }
    }

    /// `PvConfig::frosts`: copies of fighter `x`'s most searched frost throws at the other's tile, thrown at the eight tiles around it, so that the
    /// blast still covers the tile but shuts another way out. True when one was added.
    fn frost_beside(&mut self, root: &State, x: usize) -> bool {
        if self.cfg.frosts == 0 {
            return false;
        }
        let e = self.e;
        let Some((frost, reach)) = e.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind { AttackKind::Area { range, .. } => Some((i, range)), _ => None }) else { return false };
        let at = root.fighters[1 - x].pos;
        let mut throws: Vec<usize> = (0..self.nodes[0].acts[x].len())
            .filter(|&i| {
                let a = &self.nodes[0].acts[x][i];
                a.n > 0 && matches!(a.turn().attack, AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == frost && t == at)
            })
            .collect();
        throws.sort_by_key(|&i| std::cmp::Reverse(self.nodes[0].acts[x][i].n));
        throws.truncate(self.cfg.frosts);
        let mut added = false;
        for i in throws {
            let (turn, prior) = (self.nodes[0].acts[x][i].turn(), self.nodes[0].acts[x][i].prior);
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
                if self.nodes[0].acts[x].iter().any(|b| b.turn() == turn) {
                    continue;
                }
                let Some(act) = Act::new(&turn, prior / 9.0) else { continue };
                self.nodes[0].acts[x].push(act);
                added = true;
            }
        }
        added
    }

    /// `PvConfig::rays`: the lines a shot from `from` can fly along that no aim at one of `stands` gives and that hit fighter `o` for at least as
    /// much of what it is expected to do (`expected`: the tiles it goes to this turn, with their shares) as the best of those. A line hits it on a
    /// tile it sweeps in the turn it is fired, when the other does not know of it yet, or when it sweeps in the next turn every tile the other can
    /// then be on. The aim that stands for a line is the nearest tile of the map on it. Each comes with the share of the moves it hits.
    fn lines_of_fire(&self, root: &State, o: usize, from: P, expected: &[(P, f32)], stands: &[P]) -> Vec<(P, f32)> {
        let e = self.e;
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
        found.truncate(self.cfg.rays);
        found
    }

    /// Runs `count` lines from `root`.
    pub fn iterate(&mut self, root: &State, count: u32) {
        self.aim = aims(&self.cfg, root);
        if root.result.is_some() {
            return;
        }
        if self.go_far(root, count) {
            while !self.far_done(root) {
                std::thread::park();
            }
            return;
        }
        self.ready(root);
        LINES.fetch_add(count as u64, std::sync::atomic::Ordering::Relaxed);
        for _ in 0..count {
            self.room(self.cfg.max_nodes);
            self.lead_when_due(root);
            if self.cfg.share > 0 { self.line_shared(root); } else { self.line(root, None); }
        }
    }

    /// `iterate` for several searches at the same time where their trees are on the `Ground`, else one after the other.
    pub fn iterate_all(list: &mut [(Search<'_>, State, u32)]) {
        let mut out: Vec<usize> = Vec::new();
        for (i, (s, root, count)) in list.iter_mut().enumerate() {
            s.aim = aims(&s.cfg, root);
            if root.result.is_none() && s.go_far(root, *count) {
                out.push(i);
            } else {
                s.iterate(root, *count);
            }
        }
        loop {
            out.retain(|i| { let (s, root, _) = &mut list[*i]; !s.far_done(root) });
            if out.is_empty() {
                return;
            }
            std::thread::park();
        }
    }

    /// `count` lines begin on the `Ground`, if the thread has one and it can hold the tree (`far_done` says when they are done).
    fn go_far(&mut self, root: &State, count: u32) -> bool {
        if self.far.is_none() {
            let Some(g) = GROUND.with(|a| a.borrow().clone()) else { return false };
            if count == 0 || self.visits() > 0 || self.model.is_some() || self.cfg.known || self.cfg.share > 0 || self.cfg.shake > 0.0 {
                return false;
            }
            self.ready(root);
            let nd = &self.nodes[0];
            self.far = g.plant(self.net, root, &self.aim.tiles, self.aim.corner.map(|c| c + if self.cfg.dodge { DODGE } else { 0 } + if self.cfg.dodge && self.cfg.dodge_into { INTO } else { 0 }), nd.v, [&nd.acts[0], &nd.acts[1]], count + self.extra);
            if self.far.is_none() {
                return false;
            }
            self.far_aim = self.aim;
        }
        LINES.fetch_add(count as u64, std::sync::atomic::Ordering::Relaxed);
        self.goal = self.visits() + count;
        self.far_on(root);
        true
    }

    /// Lead shots if they are due, and the tree goes off again: until they are due next, or to its goal.
    fn far_on(&mut self, root: &State) {
        let (n, led, at) = (self.visits(), self.led, self.cfg.lead_at);
        if n >= self.goal {
            return;
        }
        self.lead_when_due(root);
        let far = self.far.as_mut().unwrap();
        if self.led != led {
            far.relist([&self.nodes[0].acts[0], &self.nodes[0].acts[1]]);
        }
        let due = if at == 0 { u32::MAX } else if self.led == 0 { at } else { 2 * self.led };
        far.send(due.min(self.goal));
    }

    /// Whether the lines that `go_far` began are done. To be asked again whenever the thread is unparked.
    fn far_done(&mut self, root: &State) -> bool {
        let far = self.far.as_mut().unwrap();
        if !far.here() {
            return false;
        }
        self.nodes[0].n = far.root(&mut self.nodes[0].acts);
        self.far_cells.borrow_mut().clear();
        self.far_on(root);
        self.nodes[0].n >= self.goal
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
        let late = |n: u32| n % 32 == 0 && until.map(|u| std::time::Instant::now() >= u).unwrap_or(false);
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
            let mut fl = Flight { paths: Vec::new(), marks: Vec::new(), loss: ON_ITS_WAY, free: Vec::new(), waiting: HashMap::default(), active: 0, out: Vec::new() };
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
                            let seen = work(e, net, model, root, even, blind, job, &mut self.x[0], &mut self.pass[0], &mut self.buf);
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
        let Batching { flight, least, deep, patience, grace, loss } = how;
        self.room(self.cfg.max_nodes / 4 * 3);
        let late = |n: u32| n % 32 == 0 && until.map(|u| std::time::Instant::now() >= u).unwrap_or(false);
        let (e, net, even, aim) = (self.e, self.net, self.cfg.even, self.aim);
        let jobs: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
        let outs: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
        let (asked, answered, stop) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
        let b = Batches::new(reader, least, deep, threads <= 1);
        let mut done = 0u32;
        let (mut gave_up, mut cut) = (false, false);
        std::thread::scope(|sc| {
            for _ in 1..threads {
                sc.spawn(|| {
                    let (mut x, mut pass, mut buf) = (Inputs::default(), Pass::default(), Vec::new());
                    let mut idle = 0u32;
                    while !stop.load(Ordering::Relaxed) {
                        if b.take(e, net, even, aim, &outs, &answered, &mut pass, &mut buf) { idle = 0; continue; }
                        let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                        if let Some(job) = job {
                            asked.fetch_sub(1, Ordering::Relaxed);
                            b.play(e, net, root, even, aim, job, &outs, &answered, &mut x, &mut pass, &mut buf);
                            b.close(b.least);
                            idle = 0;
                            continue;
                        }
                        // nothing to play: what there is goes off, if the reader has nothing else
                        idle += 1;
                        if idle > 64 && b.flying.load(Ordering::Relaxed) == 0 { b.close(1); }
                        if idle % 4096 == 0 { std::thread::yield_now(); } else { std::hint::spin_loop(); }
                    }
                });
            }
            let mut fl = Flight { paths: Vec::new(), marks: Vec::new(), loss, free: Vec::new(), waiting: HashMap::default(), active: 0, out: Vec::new() };
            let mut taken: Vec<Seen> = Vec::new();
            let (mut started, mut closing) = (0u32, false);
            let mut idle = 0u32;
            // the tree is full: no new line until those out are back, then room is made
            let mut full = false;
            // when something last came back, or the first batch went out
            let mut heard = std::time::Instant::now();
            let mut strikes = 0u32;
            loop {
                if answered.load(Ordering::Relaxed) > 0 {
                    std::mem::swap(&mut *grab(&outs), &mut taken);
                    answered.fetch_sub(taken.len(), Ordering::Relaxed);
                    for seen in taken.drain(..) { done += self.land(root, seen, &mut fl); }
                }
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
                if threads > 1 && (some > 0 || answered.load(Ordering::Relaxed) > 0) { continue; }
                // nothing to choose and nothing back (or no other thread): this one does the others' work too
                if b.take(e, net, even, aim, &outs, &answered, &mut self.pass[0], &mut self.buf) { idle = 0; strikes = 0; heard = std::time::Instant::now(); continue; }
                let mut played = 0;
                while played < if threads > 1 { 1 } else { 16 } {
                    let job = if asked.load(Ordering::Relaxed) > 0 { grab(&jobs).pop_front() } else { None };
                    let Some(job) = job else { break };
                    asked.fetch_sub(1, Ordering::Relaxed);
                    b.play(e, net, root, even, aim, job, &outs, &answered, &mut self.x[0], &mut self.pass[0], &mut self.buf);
                    b.close(b.least);
                    played += 1;
                }
                if played > 0 || some > 0 { idle = 0; continue; }
                idle += 1;
                if idle > 4 && b.flying.load(Ordering::Relaxed) == 0 && b.close(1) { heard = std::time::Instant::now(); }
                if idle % 64 == 0 {
                    let now = std::time::Instant::now();
                    let out = b.flying.load(Ordering::Relaxed) > 0;
                    // (with all lines out nobody looks at the time above, so not only when closing)
                    let last = until.map(|u| now > u + grace).unwrap_or(false);
                    let over = (out && now > heard + patience) || last;
                    // (seen twice: this thread itself may just have been kept waiting for its core)
                    strikes = if over { strikes + 1 } else { 0 };
                    if reader.failed() || strikes >= 2 {
                        cut = last && !reader.failed() && now <= heard + patience;
                        gave_up = !cut;
                        break;
                    }
                }
                std::hint::spin_loop();
            }
            stop.store(true, Ordering::Relaxed);
            if gave_up || cut {
                // the lines still out never started
                for (path, marks) in fl.paths.iter().zip(fl.marks.iter()) {
                    for (&(n, i0, i1), m) in path.iter().zip(marks.iter()) {
                        let nd = &mut self.nodes[n as usize];
                        nd.n -= 1;
                        for (x, i) in [(0, i0), (1, i1)] {
                            let a = &mut nd.acts[x][i as usize];
                            a.n -= 1;
                            a.w = if a.n == 0 { 0.0 } else { a.w - m[x] };
                        }
                    }
                }
            }
        });
        Batched { lines: done, batches: b.sent.load(Ordering::Relaxed), gave_up, cut }
    }

    /// The position the turns of `path` lead to from `root`, from the kept position nearest its end.
    fn state_at(&self, root: &State, path: &[(u32, u16, u16)]) -> State {
        let (mut s, mut from) = (*root, 0);
        for k in (1..path.len()).rev() {
            if let Some(state) = &self.nodes[path[k].0 as usize].state {
                s = **state;
                from = k;
                break;
            }
        }
        for &(n, i0, i1) in &path[from..] {
            let nd = &self.nodes[n as usize];
            self.e.step(&mut s, &[nd.acts[0][i0 as usize].turn(), nd.acts[1][i1 as usize].turn()]);
        }
        s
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
                    self.nodes[node].state = Some(std::sync::Arc::new(s));
                }
            }
            let (i0, i1) = match first {
                Some(pair) if node == 0 => pair,
                _ if self.cfg.settle && self.nodes[node].n >= self.cfg.shake_from.max(2) => self.both(root, node),
                _ => (self.select(node, 0), self.select(node, 1)),
            };
            path.push((node as u32, i0 as u16, i1 as u16));
            let nd = &mut self.nodes[node];
            nd.n += 1;
            let (v, loss, fpu) = (nd.v, fl.loss, self.cfg.fpu);
            let mark = |a: &mut Act, unseen: f32| {
                let so_far = if a.n > 0 { a.w / a.n as f32 } else { unseen };
                let m = if loss >= 1.0 { -1.0 } else { (1.0 - loss) * so_far - loss };
                a.n += 1;
                a.w += m;
                m
            };
            let m = [mark(&mut nd.acts[0][i0], v - fpu), mark(&mut nd.acts[1][i1], -v - fpu)];
            fl.marks[line as usize].push(m);
            let key = (node as u64) << 32 | (i0 as u64) << 16 | i1 as u64;
            match self.index.get(&key) {
                Some(&child) => {
                    node = child as usize;
                    if path.len() as u32 >= self.cfg.depth {
                        break Some(self.nodes[node].v);
                    }
                }
                None => {
                    if let Some(others) = fl.waiting.get_mut(&key) {
                        others.push(line);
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
                                let s = self.state_at(root, &path[..path.len() - 1]);
                                let state = std::sync::Arc::new(s);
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
        // `attack`: the end of the line as the known opponent's network has it
        let mut other: Option<f32> = None;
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
                _ if self.cfg.settle && self.nodes[node].n >= self.cfg.shake_from.max(2) => self.both(root, node),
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
                        other = Some(self.nodes[node].theirs);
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
                            other = Some(child.theirs);
                            self.child(key, child)
                        }
                    }
                }
            }
        };
        self.back(value, if self.cfg.theirs.is_some() { other.unwrap_or(value) } else { value });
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

    /// The next line's turns at a position whose table is solved (`PvConfig::settle`).
    fn both(&mut self, root: &State, node: usize) -> (usize, usize) {
        let n = self.nodes[node].n;
        if self.mixes.get(&node).is_none_or(|m| n >= 2 * m.0) {
            let m = self.settled(root, node);
            self.mixes.insert(node, (n, m));
        }
        let mut h = ((node as u64) << 32 | n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut dice = || {
            h = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = (h ^ h >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ z >> 31) >> 40) as f32 / (1u32 << 24) as f32
        };
        if dice() < self.cfg.shake {
            let mix = &self.mixes[&node].1 .0;
            let mut draw = |x: usize| {
                let mut left = dice();
                for t in &mix[x] {
                    left -= t.1;
                    if left < 0.0 {
                        return Some(t.0 as usize);
                    }
                }
                mix[x].first().map(|t| t.0 as usize)
            };
            if let (Some(a), Some(b)) = (draw(0), draw(1)) {
                return (a, b);
            }
        }
        (self.select(node, 0), self.select(node, 1))
    }

    /// A position as a table of its most searched turns, from what the lines through each pair came to, solved: how often each side sends which, and what that is worth to fighter 0. A pair met by few
    /// lines leans on what its two turns came to by themselves.
    fn settled(&self, root: &State, node: usize) -> ([Vec<(u16, f32)>; 2], f32) {
        const MOST: usize = 10;
        const LEAN: f32 = 4.0;
        let nd = &self.nodes[node];
        let top = [0, 1].map(|x| {
            let mut o: Vec<usize> = (0..nd.acts[x].len()).filter(|i| nd.acts[x][*i].n > 0).collect();
            o.sort_by_key(|i| std::cmp::Reverse(nd.acts[x][*i].n));
            o.truncate(MOST);
            o
        });
        let (m, k) = (top[0].len(), top[1].len());
        let mean = nd.acts[0].iter().map(|a| a.w).sum::<f32>() / nd.n.max(1) as f32;
        let q = |x: usize, i: usize| nd.acts[x][i].w / nd.acts[x][i].n as f32;
        let mut t: Vec<f32> = top[0].iter().flat_map(|i| top[1].iter().map(move |j| (q(0, *i) - q(1, *j) - mean).clamp(-1.0, 1.0))).collect();
        let mut met = vec![false; m * k];
        let mut lean = |pair: u32, sum: f32, n: u32| {
            let (Some(i), Some(j)) = (top[0].iter().position(|i| *i == (pair >> 16) as usize), top[1].iter().position(|j| *j == (pair & 0xffff) as usize)) else { return };
            let v = &mut t[i * k + j];
            *v = (sum + LEAN * *v) / (n as f32 + LEAN);
            met[i * k + j] = true;
        };
        match &self.far {
            Some(far) => far.cells().iter().for_each(|c| lean(c.0, c.1 * c.2 as f32, c.2)),
            None => for &(pair, child) in &nd.kids {
                let c = &self.nodes[child as usize];
                lean(pair, c.v + c.acts[0].iter().map(|a| a.w).sum::<f32>(), 1 + c.n);
            },
        }
        let s = if node == 0 { root } else { nd.state.as_deref().unwrap_or(root) };
        if node == 0 || nd.state.is_some() {
            for (c, _) in met.iter().enumerate().filter(|c| !c.1) {
                let mut o = *s;
                self.e.step(&mut o, &[nd.acts[0][top[0][c / k]].turn(), nd.acts[1][top[1][c % k]].turn()]);
                if let Some(v) = outcome(&o) {
                    t[c] = v;
                }
            }
        }
        let x = crate::mixturn::solve(&t, m, k);
        let turned: Vec<f32> = (0..m * k).map(|c| -t[c % m * k + c / m]).collect();
        let y = crate::mixturn::solve(&turned, k, m);
        let worth = (0..m * k).map(|c| x[c / k] * y[c % k] * t[c]).sum();
        let list = |o: &[usize], p: &[f32]| o.iter().zip(p).map(|(i, p)| (*i as u16, *p)).collect();
        ([list(&top[0], &x), list(&top[1], &y)], worth)
    }

    /// The root solved as a table (`settled`): each side's turns with how often to send them, and its worth to fighter 0.
    pub fn root_settled(&self, root: &State) -> ([Vec<(RawTurn, f32)>; 2], f32) {
        let (l, worth) = self.settled(root, 0);
        ([0, 1].map(|x| l[x].iter().map(|t| (self.nodes[0].acts[x][t.0 as usize].turn(), t.1)).collect()), worth)
    }

    /// Counts the line in `path` and its result.
    /// `theirs`: what the known opponent counts for it (`Search::attack`), else the same.
    fn back(&mut self, value: f32, theirs: f32) {
        let by = [0, 1].map(|x| if self.cfg.theirs == Some(x) { theirs } else { value });
        self.depth_hist[self.path.len().min(63)] += 1;
        for k in 0..self.path.len() {
            let (n, i0, i1) = self.path[k];
            let nd = &mut self.nodes[n as usize];
            nd.n += 1;
            let a = &mut nd.acts[0][i0 as usize];
            a.n += 1;
            a.w += by[0];
            let b = &mut nd.acts[1][i1 as usize];
            b.n += 1;
            b.w -= by[1];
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
        let (g, id) = self.reads.borrow_mut().keep(inputs, pass, self.net.h2, 0.0);
        let value = self.child(key, Node::read(g, id));
        self.back(value, value);
    }

    /// Each fighter's turns at the root with their visits and mean result (from its own side).
    pub fn root(&self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        let list = |x: usize| match self.nodes.first() {
            Some(nd) => nd.acts[x].iter().map(|a| (a.turn(), a.n, if a.n > 0 { a.w / a.n as f32 } else { 0.0 })).collect(),
            None => vec![(RawTurn::IDLE, 0, 0.0)],
        };
        [list(0), list(1)]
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
        let list = |x: usize| -> Vec<(RawTurn, f32)> {
            let Some(nd) = self.nodes.first() else {
                return vec![(RawTurn::IDLE, 0.0)];
            };
            let acts = &nd.acts[x];
            let (even, wide) = (self.cfg.even, if self.cfg.wide_only.is_some_and(|w| w != x) { self.cfg.even } else { self.cfg.even_root });
            let flat = 1.0 / acts.len().max(1) as f32;
            // the share this turn would have anywhere but at the root
            let share = |a: &Act| (1.0 - even) * ((a.prior - wide * flat) / (1.0 - wide).max(1e-6)).max(0.0) + even * flat;
            let root_n = (nd.n.max(1) as f32).sqrt();
            let top = (0..acts.len()).max_by_key(|i| acts[*i].n).unwrap_or(0);
            if acts.is_empty() || acts[top].n == 0 {
                return acts.iter().map(|a| (a.turn(), 0.0)).collect();
            }
            let bound = acts[top].w / acts[top].n as f32 + self.cfg.c * share(&acts[top]) * root_n / (1.0 + acts[top].n as f32);
            acts.iter()
                .enumerate()
                .map(|(i, a)| {
                    if i == top || a.n == 0 {
                        return (a.turn(), a.n as f32);
                    }
                    let gap = bound - a.w / a.n as f32;
                    let earned = if gap > 1e-6 { (self.cfg.c * share(a) * root_n / gap - 1.0).clamp(0.0, a.n as f32) } else { a.n as f32 };
                    (a.turn(), earned)
                })
                .collect()
        };
        [list(0), list(1)]
    }

    /// The search's value of the root for fighter 0: the mean result of every line.
    pub fn value(&self) -> f32 {
        match self.nodes.first() {
            Some(nd) if nd.n > 0 && self.cfg.theirs == Some(0) => -nd.acts[1].iter().map(|a| a.w).sum::<f32>() / nd.n as f32,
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
        if self.far.is_some() {
            // (each line is one more for the pair that has the fewest, so this many bring all of them to `floor`)
            let need = pairs.iter().map(|p| floor.saturating_sub(self.pair(p.0, p.1).1)).sum::<u32>().min(lines);
            if need > 0 {
                let few: Vec<u32> = pairs.iter().map(|p| (p.0 as u32) << 16 | p.1 as u32).collect();
                let far = self.far.as_mut().unwrap();
                far.send_pairs(&few, self.nodes[0].n + need);
                while !far.here() {
                    std::thread::park();
                }
                self.nodes[0].n = far.root(&mut self.nodes[0].acts);
                self.far_cells.borrow_mut().clear();
                LINES.fetch_add(need as u64, std::sync::atomic::Ordering::Relaxed);
            }
            return need;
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
        if let Some(far) = &self.far {
            let mut all = self.far_cells.borrow_mut();
            if all.is_empty() {
                all.extend(far.cells().iter().map(|c| (c.0, (c.1, c.2))));
            }
            return all.get(&((i0 as u32) << 16 | i1 as u32)).map_or((0.0, 0), |c| (if x == 0 { c.0 } else { -c.0 }, c.1));
        }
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
        if let Some(far) = self.far.as_mut() {
            let mut kids = far.kids();
            kids.sort_by_key(|k| std::cmp::Reverse(k.1));
            let nd = &self.nodes[0];
            let found = kids.iter().find(|(pair, _)| {
                let mut s = *old_root;
                self.e.step(&mut s, &[nd.acts[0][(pair >> 16) as usize].turn(), nd.acts[1][(pair & 0xffff) as usize].turn()]);
                s == *now
            });
            let Some(Stepped { v, n, mut acts, said }) = found.and_then(|k| far.step(k.0, self.ahead + self.extra)) else {
                self.clear();
                return found.is_some();
            };
            for f in 0..2 {
                let Some(said) = &said[f] else { continue };
                let mut all = list_of(self.e, now, f, self.cfg.even, &self.far_aim, false, said, &mut self.buf);
                all.retain(|a| !acts[f].iter().any(|b| b.code == a.code));
                all.sort_by(|a, b| b.prior.total_cmp(&a.prior));
                acts[f].append(&mut all);
            }
            self.led = 0;
            self.nodes = vec![Node { acts, n, v, kids: Vec::new(), state: None, rest: None, known: None, theirs: 0.0, w: 0.0, key: 0, ways: 1, read: 0 }];
            widen(&mut self.nodes[0].acts, self.cfg.even, self.cfg.even_root);
            far.relist([&self.nodes[0].acts[0], &self.nodes[0].acts[1]]);
            return true;
        }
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
            self.widen_root();
        }
        true
    }

    /// The tree cut down to the position `start` and what is under it, leaving out every
    /// position fewer than `least` lines ran through (and so everything under those). The
    /// turns that led to a position left out keep their counts and results: a line that takes
    /// them again finds no position there and makes it anew.
    fn keep_under(&mut self, start: u32, least: u32) {
        self.mixes.clear();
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

/// The odds that each of `turns` hits (gun shots of fighter `x` with one and the same step), as `Search::by_odds` works them out: 32 ways of the
/// other from `root` by the network's shares, and once the shot comes into its sight it gets out of the way if one step or one dash can.
pub fn shot_odds(e: &Engine, net: &PvNet, root: &State, x: usize, shot: usize, turns: &[RawTurn]) -> Vec<f32> {
    let Some(first) = turns.first() else { return Vec::new() };
    let step = RawTurn { attack: AttackIn::None, ..*first };
    let mut search = Search::new(e, net, PvConfig { odds: [2; 2], ..PvConfig::default() });
    search.iterate(root, 0);
    // (one shot alone isn't shared out, so it goes in with itself)
    search.nodes[0].acts[x] = turns.iter().chain(turns.iter().take(1)).filter_map(|t| Act::new(t, 1.0)).collect();
    search.by_odds(root, x, shot, &[step]);
    turns.iter().map(|t| search.hits[x].iter().find(|a| a.0 == *t).map_or(0.0, |a| a.1)).collect()
}

