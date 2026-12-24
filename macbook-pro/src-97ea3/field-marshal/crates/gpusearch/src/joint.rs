//! One search, two halves, each at what it does best. The core goes down the tree one line at a time (`flow`), which is what a position
//! with one clearly best answer needs: there a line only helps when it knows what the one before it found. The GPU sends thousands of
//! lines at once (`wave`), which is what all the rest needs.
//!
//! Each half has its own tree. The positions near the root are shared: both trees have them, and every few milliseconds each half
//! hears of the lines that the other one brought through them (`Joint::exchange`), so that both pick there by all lines. What
//! comes after a shared position is one half's alone, pair of turns by pair of turns. The core has the pairs that it was given, the waves
//! all others. A line that picks a pair of the other half's ends there: that half picks the same way, and does it.
//!
//! Who gets what goes by where the core's lines want to go: it is given pairs until about as many of its picks are its own as it can do of
//! all lines. A pair with more than that is shared, and what comes after it is given out one by one.

use crate::{clock, notes};
use crate::flow::{soon, Chip, Flow, Lead, Lost, Not, ROOT_ROOM};
use crate::share::Part;
use crate::tree::{GAct, NONE};
use crate::wave::{kid_of, Sea, WNode, Waves, ACT_STEP};
use crate::LISTS;
use std::time::Instant;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::State;
use victris_engine::{Engine, RawTurn};

#[derive(Clone, Copy, Debug)]
pub struct JointHow {
    /// the core's part of all lines at most, and before anybody knows what each half can do
    pub core: f64,
    /// what a position on the way of a pick that is for the waves costs the core of a line of its own
    pub less: f64,
    /// one such pick counts as this part of all lines that went the same way
    pub grain: f64,
    /// Between two times that the halves tell each other, a pick for the other half counts as a line that it does. So many of them count as this
    /// times what it did since the last time (for the waves' picks, and for the core's); 0: all
    pub trust: [f64; 2],
    /// how often the halves tell each other in a search; 0: once for every `SLICE` of it. (No wave may be out then, which costs the GPU
    /// about half of one each time, however short the search is)
    pub slices: u32,
    /// and also when the root has this part more lines than the last time; 0: only then
    pub step: f64,
    /// the seconds of a search that has no end
    pub think: f64,
    /// what the halves can do goes by what they did while the tree grew by this part of it
    pub calm: f64,
    /// positions shared, and pairs given to the core, at most
    pub shared: usize,
    pub given: usize,
    /// it takes a pair by itself where the waves have had no more than this part of all lines
    pub little: f64,
    /// 0: the waves always go. Else the core begins by itself, with all pairs of turns for its own and nobody to tell anything, and how many lines it does in a
    /// second then is what the two have to beat. The waves are called, and when after `tries` of them both halves do less than `pays` times that they rest: until
    /// the tree is half as large again, or `rests` times as long as that took, and twice as long after every further time (a tree that was kept from the move
    /// before doesn't grow by half). Infinite: they are never called. (Dec 23, a real M1 Max: at two of three positions both halves had three quarters of the
    /// lines that the core has alone, and this was made for them. Nine of ten lines of the waves had been thrown away there, which `WaveHow::sink` mends.)
    pub pays: f64,
    pub tries: u32,
    pub rests: f64,
    /// What a wave brings grows with the tree, so it goes by the tree in the middle of the search, one that ends with so many lines more for a second of it (0: by
    /// the tree as it is). Whether they pay goes by one `ahead` times as large as it is at most: where they don't, they don't later either
    pub ends: f64,
    pub ahead: f64,
    /// the core's half goes on with its tree at the next move too, as the waves do (else it starts anew, and what most lines went to is forgotten)
    pub keeps: bool,
    /// what the core found after a pair that is given back goes with it
    pub hands: bool,
    /// what the waves found after a pair that the core is given stays with them until a line of the core's comes there (else all of it goes over at once, and both
    /// halves wait for that)
    pub follows: bool,
    /// the core's batches out at once: more of them where the Neural Engine runs their network (`flow::open_beside`), which takes them longer
    pub out: usize,
    /// at most so many waves go before the halves tell each other because they bring little, where telling each other didn't help the last time
    pub patient: u32,
    /// So many pairs of turns are worked out ahead of the core's lines after each position that is new to it (`FlowHow::kids`). Its lines stop where an answer is out, and
    /// down a row of forced turns there is only one place to go on from; but this takes the GPU's time, which the waves could use.
    pub guess: u32,
    /// The core gets large pieces of the tree for its own and its lines begin right there, a number for each piece until the halves tell each other again: it needs nothing
    /// from the root, and whatever a line of its picks is its own. Else each of its lines begins at the root, and one that picks a pair of the waves' is for them to do.
    /// Only where the waves always go (`pays` 0).
    pub direct: bool,
    /// At the shared positions a turn is worth what is known after each of the other fighter's answers, as often as those are given (`Joint::weigh`), and not what its own
    /// lines brought. They are those that found room: an answer of the other half, or one that more lines want than it has room for, is missing there.
    /// (Off: an answer with few lines counts for as much as one with thousands, and in kept trees of Dec 23 the turn that it chose was .05 worse by its own count than another.)
    pub weighs: bool,
}
impl Default for JointHow {
    fn default() -> JointHow { JointHow { core: 0.97, less: 0.14, slices: 0, step: 0.2, think: 0.45, grain: 0.02, trust: [0.0; 2], calm: 0.3, shared: 256, given: 2048, little: 0.01, pays: 0.0, tries: 6, rests: 8.0, ends: 1.5e6, ahead: 2.0, keeps: true, hands: true, follows: true, out: 2, patient: 64, guess: 0, direct: true, weighs: false } }
}

/// How far a search with both halves apart has come: when it began and for how long it is meant, how often the halves are to tell each other something by the clock,
/// the next time and the last one, and the longest that it took them.
struct Trip {
    from: Instant,
    whole: f64,
    slices: f64,
    k: u32,
    next: f64,
    told_at: f64,
    longest: f64,
    /// when something last went or came, since when the core has nothing to do, its batches that the waves' purse has paid for
    went: Instant,
    stands: Option<Instant>,
    paid: u64,
    /// the lines of each half when it began: those that it brought itself, for a pick for the other one counts at the root until they have told each other
    own: [u32; 2],
    noted: f64,
    idle: f64,
}

/// A turn's lines and results at a shared position, by both halves, when they last told each other.
type Sum = (i64, f64);
/// Something for each of some pairs of turns after shared positions, by a quick hash: they are looked up by the thousand whenever the halves tell each other.
type Places = HashMap<(usize, (u16, u16)), usize, std::hash::BuildHasherDefault<Quick>>;
#[derive(Default)]
struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.write_u64(*b as u64); } }
    fn write_u16(&mut self, n: u16) { self.write_u64(n as u64) }
    fn write_usize(&mut self, n: usize) { self.write_u64(n as u64) }
    fn write_u64(&mut self, n: u64) { self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
}
struct Shared {
    /// its place in either tree
    w: u32,
    f: u32,
    /// where each turn of the waves' lists stands in the core's
    at: [Vec<u16>; 2],
    turns: [Vec<Sum>; 2],
    all: Sum,
    /// lines it had when its turns were last worth what is known after them (`weigh`)
    weighed: i64,
    /// both trees have it with its lists (the core's may still be out)
    on: bool,
    /// the shared position before it, and the pair of turns that leads here from there, in the waves' lists
    up: Option<(usize, (u16, u16))>,
}
/// A pair of turns after a shared position that is the core's.
struct Given {
    of: usize,
    /// (in the waves' lists)
    pair: (u16, u16),
    f: u32,
    /// its place in the waves' tree and in their table of children, once it is lent, and what stood there before
    w: Option<(u32, usize, WNode)>,
    /// lines it had when the halves last told each other, and those of the waves that ended there since
    n: u32,
    lent: u32,
    /// the lines that are to come there until the next time (`deal`)
    want: f64,
}
/// What a search did: the core's own lines, its picks that were for the waves, the exchanges, pairs given, taken back, positions shared.
#[derive(Clone, Copy, Debug, Default)]
pub struct Did { pub core: u32, pub abroad: u32, pub times: u32, pub gave: u32, pub back: u32, pub shared: u32,
    /// times that the waves' store was moved together, and the seconds that the halves stood still for it; whether that was not begun any more (`TIDY`)
    pub moved: u32,
    pub moving: f64,
    pub rested: bool,
    /// seconds that the halves told each other things in, on this machine's clock
    pub talked: f64,
    /// lines of the core's that the waves went on from, and of the waves' that the core did
    pub handed: u32,
    pub brought: u32,
    /// seconds the core had nothing to do because all its lines waited for answers, and how many of them stopped
    pub idle: f64,
    pub stops: u32,
    /// ... and those of the core's that the waves have no such turns for: they count, but nobody goes on from there
    pub lost: u32,
    /// why they told each other: it was time, the tree had grown, the waves starved, the core ran ahead
    pub why: [u32; 4],
    /// times that the waves were called (`JointHow::pays`)
    pub called: u32,
    /// seconds the halves took to tell each other
    pub took: f64,
    /// every line had its result at the end. Else some were still under way `GRACE` after the time was up, and count with what was expected of them
    pub whole: bool }

pub struct Joint<C: Chip, S: Sea> {
    pub flow: Flow<C>,
    pub waves: Waves<S>,
    pub how: JointHow,
    pub did: Did,
    shared: Vec<Shared>,
    given: Vec<Given>,
    /// pairs that go back to the waves, with all that the core found there, when its lines under way there have ended: as in `Given`
    leaving: Vec<Given>,
    /// the core's lines when the halves last told each other, and those of the root
    was: u32,
    stops: u32,
    told: u32,
    /// for how long the core has had nothing to do since then
    stood: f64,
    /// the waves' new lines then; what each half did lately; the core's part of all lines
    seen: u32,
    can: [f64; 2],
    /// waves so far, and their lines that were for the core
    sent: [u32; 2],
    /// how much longer it is to the next time that the halves tell each other than it was since the last; lines that each did since then
    next: f64,
    lately: [f64; 2],
    part: f64,
    /// pairs that the core wanted the waves to do more of when the halves last told each other, by the core's position, and their lines then
    wanted: HashMap<(u32, u32), u32>,
    /// lines that may still go over from one tree to the other this time
    may_move: u32,
    /// waves from one time that the halves tell each other to the next, lately
    goes: f64,
    /// new lines of the waves for one that did not end at a pair of the core's, lately
    yields: f64,
    /// the part of the waves' lines that ended at the core's pairs, lately
    away: f64,
    /// what a wave brought between the last two times that the halves told each other something, or would have if none of its lines had ended at a pair of the core's
    brings: f64,
    /// Whether the waves go (`JointHow::pays`), how many had gone when they were called, when they may be again (at which time or with how many
    /// lines in the tree), how often in a row they didn't pay, and how often
    /// the core had no use for its own pairs while they rested (`weighs`)
    going: bool,
    since: u32,
    not_before: [f64; 2],
    failed: i32,
    vain: u32,
    /// lines a second of the core alone, and when that was last seen; those of both halves since the waves were called
    alone: f64,
    seen_at: f64,
    both: [f64; 2],
    /// Seconds of this search, and when the halves last told each other something or the core alone was looked at last, with its lines then
    clock: f64,
    mark: (f64, u32),
    /// the wait for the next move, once it has begun (`ponder`): whose first turn is known, and which
    wait: Option<(usize, RawTurn, Trip)>,
    /// new lines that a wave brought lately, for a tree as large as in the middle of the search; the waves before this search
    real: f64,
    first: u32,
    /// lines that the tree will have at the end of the search, about
    ends: f64,
    map: usize,
    /// the waves still had some out at the end of the last search: their tree is not whole, and the core's root is what counts
    late: bool,
    /// batches of the core's half, of all searches
    pub batches: u64,
    /// where the core's tree stands, as long as it goes on from there; whether the game went there since the last search
    here: Option<State>,
    went: bool,
    /// the room in the waves' store that the last search took (`Waves::needed`)
    needs: [u32; 3],
    /// what the next exchange is for (`Did::why`)
    why: Option<usize>,
    /// so many waves go before it is asked whether they starve
    patience: u32,
    /// how often the waves' store had been moved when the core last looked for its places there
    moved: u32,
    /// `JointHow::direct`, where the waves always go, and whether the core's lines begin at the root for now all the same; how many lines a second the core does while it
    /// has something to do, and the waves, and when the halves last told each other something
    direct: bool,
    rooted: bool,
    rate: f64,
    pace: f64,
    spoke: f64,
    /// the core's lines of all searches before this one, since its tree was planted
    base: u32,
    /// others share the chip, or did (`share`): from then on the core's half pays for its batches out of the same part as the waves
    pays: bool,
}
const LENT: u32 = 5;
use crate::wave::MOVED;
/// Lines that the core's picks for the waves may count for before there were any.
const FEW: u32 = 1024;
/// Waves of a search after which only what they brought says what they are good for.
const SURE: f64 = 40.0;
/// Searches that ended late, of which the first are told.
static LATE: AtomicU32 = AtomicU32::new(0);
/// They don't tell each other anything any more when less time is left than this many times the longest that it took in the search.
const LAST: f64 = 4.0;
/// The waves' store is not moved together any more when less time is left than this, or this part of a short search: then the waves rest, and the core goes on
/// alone. On the mini moves came up to 55 ms late where it began in their last moment.
const TIDY: f64 = 0.06;
const TIDY_PART: f64 = 0.25;
/// In the wait for the next move it is, when that one and the wait may otherwise not have the room: they take as much as the last move and this part more.
const WAITS: f64 = 0.25;
/// Milliseconds that the halves take to tell each other, for `as_if`.
const TELLS: f64 = 0.2;
/// What comes of one of the waves' lines when nobody knows.
const HALF: f64 = 0.5;
/// Waves are not made larger for the lines that end at the core's pairs when these are a larger part.
const MOST_AWAY: f64 = 0.6;
/// `WNode::state` up to here: the network's value, or how the game ended.
const ENDED_MOST: u32 = 3;
/// Positions with fewer lines are not shared to divide what comes after them.
const SPLITS: u32 = 2000;
/// Lines that go over from one tree to the other at most each time that the halves tell each other something: both wait for as long as that takes.
const MOVED_AT_ONCE: u32 = 2000;
/// ... where the core's lines begin right at its pairs (`JointHow::direct`): it gets few large ones, and each keeps it busy for long.
const MOVED_DIRECTLY: u32 = 200_000;
/// A pair is for the core then where it is to grow by no more than this part of its lines in a millisecond, about as long as an answer takes: its lines would run into each
/// other. One that is to grow this many times faster than that goes back to the waves. None with fewer lines than `GROWN` is given.
const HEAT: f64 = 0.1;
const TOO_HOT: f64 = 3.0;
const GROWN: u32 = 100;
/// A shared position is weighed anew when one in so many of its lines is new (`Joint::weigh`).
const SAME: i64 = 50;
/// ... and where such pieces are too few for this part of the lines it can do, all its lines begin at the root.
const ENOUGH: f64 = 0.6;
/// Waves that have to be back before the halves tell each other because they brought little; its place in `Did::why`.
const FEWEST: u32 = 2;
const STARVED: usize = 2;
/// What a line that stops costs the core, against a new one (the mini, Dec 22: 0.08 and 0.43 microseconds).
const STOP: f64 = 0.2;
/// A pair where the waves did less than one line for so many that were wanted goes to the core.
const UNMET: f64 = 2.0;
/// Pairs that are wanted for a smaller part of the lines than this stay where they are.
const LEAST_PART: f64 = 0.001;
/// How many lines the core does alone in a second is looked at after so many.
const LOOKED: u32 = 2048;
/// Where both halves do so many times what the core does alone nobody looks at that anew.
const CLEAR: f64 = 2.5;
/// ... nor so soon after the search began, in seconds.
const SOON: f64 = 0.02;
/// While the waves rest the halves tell each other something when the core's picks for them are this part of all lines.
const WANTED: f64 = 0.02;
/// Nothing is given out by fewer lines than these.
const LITTLE: f64 = 32.0;
/// ... and where that was in vain so many times in a row they are called.
const VAIN: u32 = 8;
/// Seconds from one time that the halves tell each other to the next, and how often they do in a short search.
const SLICE: f64 = 0.01;
const LEAST: f64 = 12.0;
const PLACE: u32 = 0xff_ffff;
const D_OWN: u32 = 2;
const D_LATER: u32 = 3;
const D_LEAVES: u32 = 7;
/// `FlowHow::own` for the core's half: room for some 200,000 positions that the waves found first.
pub const OWN: u32 = 8 << 20;
const N_AWAY: u32 = 0;
const N_READY: u32 = 1;
const N_SEEN: u32 = 2;

/// What a lent pair is worth, in steps of 1/256. The waves add it line by line and it is taken back in one go, thousands of times what a small
/// position has of its own: with more digits than such a sum has room for a little would be lost each time, and always the same way.
fn plain(v: f32) -> f32 { (v * 256.0).round() / 256.0 }
fn long(len: u32, x: usize) -> usize { (len >> (16 * x) & 0xffff) as usize }

impl<C: Chip, S: Sea> Joint<C, S> {
    pub fn new(mut flow: Flow<C>, waves: Waves<S>, how: JointHow) -> Joint<C, S> {
        flow.ahead_of(how.guess);
        Joint { rate: 1.2e6, pace: 3e6, spoke: 0.0, direct: how.direct && how.pays == 0.0, rooted: true, flow, waves, how, did: Did::default(), shared: Vec::new(), given: Vec::new(), leaving: Vec::new(), was: 0, stops: 0, told: 0, stood: 0.0, seen: 0, can: [0.0; 2], sent: [0; 2], next: 1.0, lately: [0.0; 2], needs: [0; 3], part: how.core, wanted: HashMap::new(), may_move: 0, goes: 1.0, yields: HALF, away: 0.0, brings: f64::INFINITY, going: false, since: 0, not_before: [0.0; 2], failed: 0, vain: 0, alone: 0.0, seen_at: 0.0, both: [0.0; 2], clock: 0.0, mark: (0.0, 0), wait: None, real: 0.0, first: 0, ends: 0.0, map: 0, late: false, batches: 0, here: None, went: false, why: None, patience: FEWEST, moved: 0, base: 0, pays: false }
    }
    /// The core's half starts at the waves' root, `s`: a position of map `map`. It goes on with its tree if that stands there, else it starts
    /// anew. Nothing of the waves may be out if it goes on (`goes_on`).
    pub fn join(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        let goes_on = self.goes_on(s);
        (self.here, self.went) = (Some(*s), false);
        if !goes_on { (self.away, self.yields, self.goes, self.going) = (0.0, HALF, 1.0, self.how.pays <= 0.0); }
        self.waves.more = 1.0 / (1.0 - self.away.min(MOST_AWAY)) as f32;
        if goes_on && self.rejoin(s, cfg) { return Ok(()); }
        self.shared.clear();
        self.given.clear();
        self.leaving.clear();
        self.moved = self.waves.moved.0;
        (self.did, self.was, self.stops, self.base, self.waves.held, self.patience) = (Did::default(), 0, 0, 0, true, FEWEST);
        if let Err(e) = self.flow.plant_by(map, s, cfg, until) {
            self.here = None;
            return Err(e);
        }
        (self.can, self.part) = ([0.0; 2], if self.going { self.how.core } else { 1.0 });
        let told = self.waves.told();
        (self.seen, self.sent) = (self.waves.own_lines(), [told.waves, told.lent.wrapping_add(told.unpaid)]);
        self.flow.apart(self.part, self.how.grain, FEW);
        self.waves.sea.store().count.credit = i32::MAX as u32;
        self.told = self.waves.visits();
        let (w, f) = (self.waves.at_root(), self.flow.root_at() as u32);
        self.shared.push(Shared { w, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), weighed: 0, on: false, up: None });
        // (before the core's first line: it is to pick from the waves' list, and what it counts there stays. A wave that is out changes no list)
        self.begin(0, true);
        self.spoke = 0.0;
        self.direct = self.how.direct && self.how.pays == 0.0;
        self.rooted = true;
        self.flow.starts(None);
        Ok(())
    }
    /// Whether the core's tree stands at `s` and is shared there.
    fn goes_on(&self, s: &State) -> bool { self.here.as_ref() == Some(s) && self.shared.first().is_some_and(|p| p.on) }
    /// The core's half goes on where it stands. false: there is no room for more.
    fn rejoin(&mut self, s: &State, cfg: &PvConfig) -> bool {
        self.flow.aim(s, cfg);
        self.goes_apart()
    }
    /// Both halves have the root, nothing is out, and they part again. false: the core's store has no room.
    fn goes_apart(&mut self) -> bool {
        self.flow.again();
        // (the waves may have moved their store)
        for k in 0..self.shared.len() { self.find_anew(k); }
        self.relink_all();
        if self.flow.tight(self.did.core) && !self.flow_gather() { return false; }
        self.base = self.flow.told().0.lines;
        (self.did, self.was, self.waves.held, self.patience) = (Did { shared: self.shared.len() as u32 - 1, gave: self.given.len() as u32, ..Did::default() }, self.base, true, FEWEST);
        let told = self.waves.told();
        (self.seen, self.sent) = (self.waves.own_lines(), [told.waves, told.lent.wrapping_add(told.unpaid)]);
        self.flow.apart(self.part, self.how.grain, FEW);
        self.waves.sea.store().count.credit = i32::MAX as u32;
        self.told = self.waves.visits();
        self.tell();
        self.weigh();
        self.lend();
        self.spoke = 0.0;
        self.direct = self.how.direct && self.how.pays == 0.0;
        self.rooted = true;
        self.flow.starts(None);
        // (the first pieces until anybody knows what each half can do)
        if self.direct { self.deal((self.told as f64).min(20_000.0), 0.4, 5e-3); }
        true
    }
    /// The core's store is moved together, and its places are found anew by the ways that lead there. false: there is no room.
    fn flow_gather(&mut self) -> bool {
        if !self.flow.gather() { return false; }
        let (mut shared, mut given) = (std::mem::take(&mut self.shared), std::mem::take(&mut self.given));
        let core = |p: &Shared, (a, b): (u16, u16)| (p.at[0][a as usize] as u32) << 16 | p.at[1][b as usize] as u32;
        shared[0].f = self.flow.root_at() as u32;
        let mut whole = true;
        for k in 1..shared.len() {
            let (of, pair) = shared[k].up.unwrap();
            let f = self.flow.kid(shared[of].f, core(&shared[of], pair), false);
            whole &= f.is_some();
            shared[k].f = f.unwrap_or(shared[0].f);
        }
        if whole {
            given.retain_mut(|g| {
                let f = self.flow.kid(shared[g.of].f, core(&shared[g.of], g.pair), false);
                g.f = f.unwrap_or(NONE);
                f.is_some()
            });
        } else {
            // (one that is shared had so few lines that it went)
            shared.truncate(1);
            given.clear();
            for d in self.flow.chip.tree().0 { d.same = 0; }
        }
        (self.shared, self.given) = (shared, given);
        if !whole { self.keep_best(0, 1.0); }
        self.leave();
        true
    }

    /// The game goes to what the pair of turns (i, j) of the waves' root leads to. What the halves share and what is the core's after that position stays
    /// so. false: the waves have to be planted there.
    fn step(&mut self, i: usize, j: usize, now: &State, cfg: &PvConfig) -> bool {
        let (w, f) = (self.waves.child(i, j), self.core_child(i, j));
        (self.here, self.went) = (None, true);
        if let Some(f) = f {
            let pair = (i as u16, j as u16);
            let root = self.shared.iter().position(|p| p.on && p.up == Some((0, pair))).filter(|_| w.is_some());
            let two = [self.shared[0].at[0][i], self.shared[0].at[1][j]];
            // (one comes after the one that it was found from)
            let mut to = vec![usize::MAX; self.shared.len()];
            let mut stay = Vec::new();
            for (k, mut p) in std::mem::take(&mut self.shared).into_iter().enumerate() {
                p.up = match p.up {
                    _ if Some(k) == root => None,
                    Some((of, pair)) if to[of] != usize::MAX => Some((to[of], pair)),
                    _ => {
                        self.flow.chip.tree().0[p.f as usize].same = 0;
                        continue;
                    }
                };
                to[k] = stay.len();
                stay.push(p);
            }
            self.given.retain_mut(|g| {
                let of = to[g.of];
                if of == usize::MAX { self.flow.chip.tree().0[g.f as usize].same = 0; } else { g.of = of; }
                of != usize::MAX
            });
            if stay.is_empty() { stay.push(Shared { w: NONE, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), weighed: 0, on: false, up: None }); }
            self.shared = stay;
            if self.flow.move_to(two[0] as usize, two[1] as usize, cfg) { self.here = Some(*now); }
        }
        let on = w.is_some() && self.waves.move_to(i, j, cfg);
        if on { self.settle_in(); }
        on
    }
    /// Both trees have the root now: it is shared, and what the core did there is still its own.
    fn settle_in(&mut self) {
        if self.here.is_none() { return; }
        self.shared[0].w = self.waves.at_root();
        if self.shared[0].on { return; }
        // (all that the core has comes after it)
        if self.waves.moved.0 != self.moved {
            self.moved = self.waves.moved.0;
            self.relink(self.shared[0].f, Some(self.shared[0].w));
        }
        self.begin(0, false);
        if self.shared[0].on {
            self.keep_best(0, 1.0);
            self.leave();
            self.tell();
        } else {
            self.here = None;
        }
    }
    /// What the pair of turns (i, j) of the waves' root leads to in the core's tree, if that goes on from there.
    fn core_child(&mut self, i: usize, j: usize) -> Option<u32> {
        if self.here.is_none() || !self.shared[0].on { return None; }
        let at = &self.shared[0].at;
        let f = self.flow.child(at[0][i] as usize, at[1][j] as usize)?;
        (self.flow.chip.tree().0[f as usize].len != 0).then_some(f)
    }

    /// The store of the waves is moved together: their places have to be found anew. With `first` only that stays which comes after this turn of a fighter at
    /// the root. Nothing of them may be out, and the halves are together then (`lend` parts them again). false: there is no room.
    fn gather(&mut self, first: Option<(usize, usize)>) -> bool {
        let t = clock::now();
        self.take_back();
        self.open_all();
        let room = self.waves.gather_under(first);
        if room {
            for k in 0..self.shared.len() { self.find_anew(k); }
            self.relink_all();
        }
        self.did.moved += 1;
        self.did.moving += clock::since(t);
        room
    }
    /// The place of the shared position `k` in the waves' tree, which was moved.
    fn find_anew(&mut self, k: usize) {
        self.shared[k].w = if k == 0 { self.waves.at_root() } else { NONE };
        if k == 0 { return; }
        self.find(k);
        // (one with few lines is gone: the waves will come there again, and until then the core stays away)
        let p = &mut self.shared[k];
        if p.w == NONE && p.on {
            p.on = false;
            self.flow.chip.tree().0[p.f as usize].same = D_LATER;
        }
    }
    /// The waves' place of the shared position `k`, by the way that leads there.
    fn find(&mut self, k: usize) {
        let (of, (a, b)) = self.shared[k].up.unwrap();
        let from = self.shared[of].w;
        if from == NONE { return; }
        let Some(at) = self.waves.kid(from, a as usize, b as usize) else { return };
        let s = self.waves.sea.store();
        let id = s.kids[at].id - 1;
        if s.nodes[id as usize].len != 0 { self.shared[k].w = id; }
    }
    /// A position that both trees have now is shared from now on: what either half found there counts in both. (`anew`: it is the root, and the core
    /// has nothing there yet but room for a list)
    fn begin(&mut self, k: usize, anew: bool) {
        if self.shared[k].w == NONE { self.find(k); }
        if self.shared[k].w == NONE { return; }
        let (w, f) = (self.shared[k].w as usize, self.shared[k].f as usize);
        let t = self.flow.chip.tree();
        let s = self.waves.sea.store();
        let (d, g) = (s.nodes[w], t.0[f]);
        if g.q == N_AWAY || d.len == 0 || g.len == 0 { return; }
        let mut at: [Vec<u16>; 2] = Default::default();
        for x in 0..2 {
            let (l, n) = (&s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)], long(g.len, x));
            let m = &mut t.2[g.acts[x] as usize..][..if k == 0 { ROOT_ROOM } else { n }];
            if anew || (g.n == 0 && n == l.len()) {
                // (nothing is counted there yet: the core's list stands as the waves' does. The root's has room for more turns)
                for (b, a) in m.iter_mut().zip(l) { *b = GAct { n: 0, w: 0.0, ..*a }; }
                at[x] = (0..l.len() as u16).collect();
            } else {
                // (a turn of the core's that the waves don't have could not be told them)
                if n > l.len() { return; }
                let mut n = n;
                for a in l {
                    let i = match m[..n].iter().position(|b| b.code == a.code) {
                        Some(i) => i,
                        // (the root's shots ahead of a moving target)
                        None if k == 0 && n < ROOT_ROOM => {
                            m[n] = GAct { n: 0, w: 0.0, ..*a };
                            n += 1;
                            n - 1
                        }
                        None => return,
                    };
                    at[x].push(i as u16);
                }
                if k == 0 { t.0[f].len = t.0[f].len & !(0xffff << (16 * x)) | (n as u32) << (16 * x); }
            }
        }
        if anew { t.0[f].len = d.len; }
        // (it came over from there, and has their lines in its own: they count once)
        if self.flow.link(f as u32) == Some(w as u32) {
            let s = self.waves.sea.store();
            for x in 0..2 { for a in &mut s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)] { (a.n, a.w) = (0, 0.0); } }
            (s.nodes[w].n, s.nodes[w].w) = (0, 0.0);
        }
        self.flow.relink(f as u32, None);
        let t = self.flow.chip.tree();
        let p = &mut self.shared[k];
        // (nobody has told anything yet)
        (p.turns, p.all, p.on) = ([vec![(0, 0.0); at[0].len()], vec![(0, 0.0); at[1].len()]], (0, 0.0), true);
        p.at = at;
        t.0[f].q = N_SEEN;
        self.flow.share(k, f as u32);
    }
    /// Each half hears of the other's lines at the shared positions. Nothing of the waves may be out.
    fn tell(&mut self) {
        for k in 0..self.shared.len() {
            if !self.shared[k].on { self.begin(k, false); }
            let p = &mut self.shared[k];
            if !p.on { continue; }
            let t = self.flow.chip.tree();
            let s = self.waves.sea.store();
            let (d, g) = (&mut s.nodes[p.w as usize], &mut t.0[p.f as usize]);
            let sum = |had: &mut Sum, a: (&mut u32, &mut f32), b: (&mut u32, &mut f32)| {
                *had = (*a.0 as i64 + *b.0 as i64 - had.0, *a.1 as f64 + *b.1 as f64 - had.1);
                (*a.0, *b.0) = (had.0 as u32, had.0 as u32);
                (*a.1, *b.1) = (had.1 as f32, had.1 as f32);
            };
            for x in 0..2 {
                let l = &mut s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)];
                let m = &mut t.2[g.acts[x] as usize..];
                // (the root gets shots ahead of a moving target as its lines grow, and all its turns are looked at)
                for i in p.at[x].len()..l.len() {
                    let n = long(g.len, x);
                    m[n] = GAct { n: 0, w: 0.0, ..l[i] };
                    p.at[x].push(n as u16);
                    p.turns[x].push((0, 0.0));
                    g.len += 1 << (16 * x);
                }
                if k == 0 { g.hi[x] = long(g.len, x) as u32; }
                let mut last = 0;
                for (i, a) in l.iter_mut().enumerate() {
                    let j = p.at[x][i] as usize;
                    let b = &mut m[j];
                    if k == 0 { b.prior = a.prior; }
                    sum(&mut p.turns[x][i], (&mut a.n, &mut a.w), (&mut b.n, &mut b.w));
                    if b.n > 0 { last = last.max(j as u32 + 1); }
                }
                g.hi[x] = g.hi[x].max(last);
            }
            sum(&mut p.all, (&mut d.n, &mut d.w), (&mut g.n, &mut g.w));
            self.flow.share(k, p.f);
        }
    }

    /// What a turn is worth at a shared position is worked out anew from what is known after each of the other fighter's turns, as often as that one gives them now.
    /// Its lines alone say something else: they are those that found room, and where a reply is the other half's, or wanted by more lines than it has room for,
    /// next to none of the turn's lines had it for an answer. A turn whose good answers are missing looks far better than it is.
    fn weigh(&mut self) {
        if !self.how.weighs { return; }
        // (what is known after each pair of turns of a position, side by side: NOT_ASKED and UNKNOWN are no values)
        const NOT_ASKED: f64 = f64::INFINITY;
        const UNKNOWN: f64 = f64::NEG_INFINITY;
        let mut after: Vec<Vec<((u16, u16), f64)>> = vec![Vec::new(); self.shared.len()];
        let t = self.flow.chip.tree();
        for g in self.given.iter().chain(&self.leaving) {
            let d = t.0[g.f as usize];
            after[g.of].push((g.pair, if d.q != N_AWAY { (d.w + d.v) as f64 / (d.n + 1) as f64 } else { UNKNOWN }));
        }
        let mut known: Vec<f64> = Vec::new();
        // (what comes after a position stands behind it)
        for k in (0..self.shared.len()).rev() {
            let p = &self.shared[k];
            if !p.on || p.all.0 == 0 { continue; }
            let up = p.up;
            if p.all.0 >= 64 && p.all.0 - p.weighed > p.all.0 / SAME {
                let wide = p.turns[1].len();
                known.clear();
                known.resize(p.turns[0].len() * wide, NOT_ASKED);
                for ((a, b), v) in &after[k] { known[*a as usize * wide + *b as usize] = *v; }
                let turns = [0, 1].map(|x| p.turns[x].iter().map(|t| (t.0 as f64, if t.0 > 0 { t.1 / t.0 as f64 } else { 0.0 })).collect::<Vec<_>>());
                let sums = [0, 1].map(|x| turns[x].iter().map(|t| t.0).sum::<f64>().max(1.0));
                // (the answers that are given at all)
                let often = [0, 1].map(|x| turns[x].iter().enumerate().filter(|t| t.1.0 >= 0.002 * sums[x]).map(|t| (t.0, t.1.0 / sums[x])).collect::<Vec<_>>());
                let mean = p.all.1 / p.all.0 as f64;
                let mut anew: [Vec<f64>; 2] = [vec![0.0; turns[0].len()], vec![0.0; turns[1].len()]];
                let s = self.waves.sea.store();
                for x in 0..2 {
                    let side = [1.0, -1.0][x];
                    for (i, t) in turns[x].iter().enumerate().filter(|t| t.1.0 > 0.0) {
                        let (mut sum, mut all) = (0.0, 0.0);
                        for &(j, m) in &often[1 - x] {
                            let (a, b) = if x == 0 { (i, j) } else { (j, i) };
                            let v = &mut known[a * wide + b];
                            if *v == NOT_ASKED {
                                *v = kid_of(&s, p.w, a, b).map_or(UNKNOWN, |at| {
                                    let d = s.nodes[s.kids[at].id as usize - 1];
                                    if d.state == 0 || d.n > 0 { (d.w + d.v) as f64 / (d.n + 1) as f64 } else { UNKNOWN }
                                });
                            }
                            // (not known: as good as the turn is, less what the answer is better than that fighter's others)
                            sum += m * if *v == UNKNOWN { t.1 - (turns[1 - x][j].1 + side * mean) } else { side * *v }.clamp(-1.0, 1.0);
                            all += m;
                        }
                        anew[x][i] = if all > 0.0 { sum / all } else { t.1 };
                    }
                }
                // (both fighters' turns come to the same worth of the position, but for what is not known: the middle of the two)
                let come = [0, 1].map(|x| turns[x].iter().zip(&anew[x]).map(|(t, q)| t.0 * q).sum::<f64>() / sums[x]);
                let (value, off) = (0.5 * (come[0] - come[1]), 0.5 * (come[0] + come[1]));
                // (a line of the core's under way counts as its turns' averages until it ends, which are not the same for both fighters: what that comes to stays, the line
                // takes it back)
                let open = (p.all.1 + p.turns[1].iter().map(|t| t.1).sum::<f64>()) / p.all.0 as f64;
                for q in &mut anew[0] { *q -= off; }
                for q in &mut anew[1] { *q += open - off; }
                let p = &mut self.shared[k];
                let t = self.flow.chip.tree();
                let (d, g) = (&mut s.nodes[p.w as usize], &mut t.0[p.f as usize]);
                for x in 0..2 {
                    for (i, q) in anew[x].iter().enumerate() {
                        let had = &mut p.turns[x][i];
                        let w = (had.0 as f64 * q) as f32;
                        had.1 = w as f64;
                        s.acts[d.at[x] as usize * ACT_STEP + i].w = w;
                        t.2[g.acts[x] as usize + p.at[x][i] as usize].w = w;
                    }
                }
                let w = (p.all.0 as f64 * value) as f32;
                (p.all.1, d.w, g.w) = (w as f64, w, w);
                p.weighed = p.all.0;
                self.flow.share(k, self.shared[k].f);
            }
            if let Some((of, pair)) = up {
                let all = self.shared[k].all;
                after[of].push((pair, all.1 / all.0 as f64));
            }
        }
    }
    /// The pairs that are the core's are lent: a line of the waves that picks one ends there, worth what the core has found there so far.
    fn lend(&mut self) {
        if self.how.follows { self.flow.there(&self.waves.sea.store()); }
        for g in self.given.iter_mut().chain(&mut self.leaving) {
            let (of, (a, b)) = (g.of, g.pair);
            if !self.shared[of].on { continue; }
            let d = self.flow.chip.tree().0[g.f as usize];
            let worth = if d.q == N_AWAY { None } else { Some(plain((d.w + d.v) / (d.n + 1) as f32)) };
            if g.w.is_none() {
                let Some(at) = self.waves.kid(self.shared[of].w, a as usize, b as usize) else { continue };
                let s = self.waves.sea.store();
                let id = s.kids[at].id - 1;
                let d = &mut s.nodes[id as usize];
                if d.state != 0 { continue; }
                g.w = Some((id, at, *d));
                (d.v, d.state, d.spare) = (plain((d.w + d.v) / (d.n + 1) as f32), LENT, 0);
                (d.n, d.w, d.len) = (0, 0.0, 0);
                for x in 0..2 { s.kids[at].at[x] |= PLACE; }
            }
            if let (Some(v), Some((id, _, _))) = (worth, &g.w) { self.waves.sea.store().nodes[*id as usize].v = v; }
        }
    }
    /// The lines of the waves that ended at a pair of the core's are not counted any more: the core brings its own.
    fn take_back(&mut self) {
        for g in self.given.iter_mut().chain(&mut self.leaving) {
            let Some((id, _, _)) = g.w else { continue };
            let s = self.waves.sea.store();
            let d = &mut s.nodes[id as usize];
            let (n, w) = (std::mem::take(&mut d.spare), d.v);
            if n == 0 { continue; }
            g.lent += n;
            let mut to = Some((g.of, g.pair));
            while let Some((k, (i, j))) = to {
                let p = &self.shared[k];
                let d = &mut s.nodes[p.w as usize];
                d.n -= n;
                d.w -= n as f32 * w;
                let at = d.at;
                for (x, i) in [i, j].into_iter().enumerate() {
                    let a = &mut s.acts[at[x] as usize * ACT_STEP + i as usize];
                    a.n -= n;
                    a.w -= n as f32 * [w, -w][x];
                }
                to = p.up;
            }
        }
    }
    fn open(g: &mut Given, waves: &mut Waves<S>) {
        let Some((id, at, was)) = g.w.take() else { return };
        let s = waves.sea.store();
        // (what the Neural Engine mended after it meanwhile counts there too)
        let more = s.nodes[id as usize].w;
        s.nodes[id as usize] = WNode { w: was.w + more, ..was };
        for x in 0..2 { s.kids[at].at[x] = s.kids[at].at[x] & !PLACE | was.at[x] * (was.len != 0) as u32; }
    }
    /// The waves may go everywhere again (and the tree is whole).
    fn open_all(&mut self) {
        for g in self.given.iter_mut().chain(&mut self.leaving) { Self::open(g, &mut self.waves); }
    }

    /// The core is given a pair after the shared position `of`; `f`: its place in the core's tree.
    fn give(&mut self, of: usize, pair: (u16, u16), f: u32) {
        let g = &mut self.flow.chip.tree().0[f as usize];
        g.same = D_OWN;
        let n = g.n;
        self.given.push(Given { of, pair, f, w: None, n, lent: 0, want: 0.0 });
        self.did.gave += 1;
    }
    /// ... or it is shared itself. false: neither has lists there yet.
    fn share(&mut self, of: usize, pair: (u16, u16), w: u32, f: u32) -> bool {
        if self.shared.len() >= self.how.shared || !self.lists_too(w, f) { return false; }
        self.shared.push(Shared { w, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), weighed: 0, on: false, up: Some((of, pair)) });
        self.flow.chip.tree().0[f as usize].same = D_LATER;
        self.did.shared += 1;
        true
    }
    /// The waves have lists at their position `w`, which is the core's `f`: their own, or they get the core's. (As long as a pair is the core's
    /// their lines end there, so they would never make any, and a pair with more than the core can do would stay with it for good.)
    fn lists_too(&mut self, w: u32, f: u32) -> bool {
        let s = self.waves.sea.store();
        let d = s.nodes[w as usize];
        if d.len != 0 { return true; }
        let t = self.flow.chip.tree();
        let g = t.0[f as usize];
        if d.state != 0 || d.place == NONE || g.len == 0 || g.q != N_SEEN || s.count.grown >= s.cfg.max_grown || s.count.acts as usize + 2 * LISTS / ACT_STEP > s.cfg.max_acts as usize { return false; }
        s.pos[s.count.grown as usize] = t.1[f as usize];
        s.count.grown += 1;
        let mut at = [0; 2];
        for x in 0..2 {
            at[x] = s.count.acts;
            let l = &t.2[g.acts[x] as usize..][..long(g.len, x)];
            for (a, b) in s.acts[at[x] as usize * ACT_STEP..].iter_mut().zip(l) { *a = GAct { n: 0, w: 0.0, ..*b }; }
            s.count.acts += l.len().div_ceil(ACT_STEP) as u32;
            let e = &mut s.kids[d.place as usize].at[x];
            *e = *e & !PLACE | at[x];
        }
        s.nodes[w as usize] = WNode { n: 0, w: 0.0, at, len: g.len, grown: s.count.grown, ..d };
        true
    }
    /// What the core found after its position `f` goes into the waves' tree at `w`, on top of what is there, and the core forgets it. (Both trees count its lines above that already. Without this they would count there for ever, but nobody would know what they found.)
    /// All of it goes, down to the positions with a single line: what stays behind is found anew, and then the same results count twice.
    fn hand_over(&mut self, f: u32, w: u32) {
        let (first, mut next) = (f, vec![(f, w)]);
        // (`there`: where the core's turns stand in the waves' list)
        let (mut tried, mut there, mut kids): ([Vec<u32>; 2], [Vec<u32>; 2], Vec<[u32; 2]>) = Default::default();
        while let Some((f, w)) = next.pop() {
            let g = self.flow.chip.tree().0[f as usize];
            if g.n == 0 || g.q == N_AWAY || g.result != 0 || !self.lists_too(w, f) { continue; }
            // (what came over from there counts in the core's already)
            let had = self.flow.link(f) == Some(w);
            let (t, s) = (self.flow.chip.tree(), self.waves.sea.store());
            let d = &mut s.nodes[w as usize];
            if had && d.n > g.n { continue; }
            // (The same position has the same turns in both, but those with next to the same share may stand in another order: the halves' networks don't agree
            // to the last digit. So each turn that a line of the core's took is looked for there.)
            let mut lost = d.len != g.len;
            for x in 0..2 {
                (tried[x].clear(), there[x].clear());
                if lost { break; }
                let (l, m) = (&s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)], &t.2[g.acts[x] as usize..][..g.hi[x] as usize]);
                for (i, b) in m.iter().enumerate() {
                    let at = if l[i].code == b.code { Some(i) } else if b.n == 0 { None } else { l.iter().position(|a| a.code == b.code) };
                    lost |= at.is_none() && b.n > 0;
                    there[x].push(at.map_or(NONE, |i| i as u32));
                    if b.n > 0 { tried[x].push(i as u32); }
                }
            }
            if lost {
                self.did.lost += g.n;
                continue;
            }
            if had { (d.n, d.w) = (0, 0.0); }
            (d.n, d.w, d.spare) = (d.n + g.n, d.w + g.w, 0);
            for x in 0..2 {
                let l = &mut s.acts[d.at[x] as usize * ACT_STEP..];
                for &i in &tried[x] {
                    let (a, b) = (&mut l[there[x][i as usize] as usize], &t.2[(g.acts[x] + i) as usize]);
                    (a.n, a.w) = if had { (b.n, b.w) } else { (a.n + b.n, a.w + b.w) };
                }
            }
            if f == first { self.did.handed += g.n; }
            self.flow.under(f, &tried, &mut kids);
            // (the pairs as the waves have them)
            kids.retain_mut(|k| {
                let pair = [there[0].get((k[0] >> 16) as usize), there[1].get((k[0] & 0xffff) as usize)].map(|i| i.map_or(NONE, |i| *i));
                k[0] = pair[0] << 16 | pair[1];
                pair[0] != NONE && pair[1] != NONE
            });
            for &[pair, c] in &kids {
                soon(&self.flow.chip.tree().0[c as usize]);
                self.waves.soon(w, (pair >> 16) as usize, (pair & 0xffff) as usize);
            }
            for &[pair, c] in &kids {
                let kid = self.flow.chip.tree().0[c as usize];
                if kid.q == N_READY || (kid.q == N_AWAY && kid.hi[0] == 0) || kid.same != 0 { continue; }
                let Some(at) = self.waves.kid_too(w, (pair >> 16) as usize, (pair & 0xffff) as usize, kid.v, kid.result) else {
                    next.clear();
                    break;
                };
                if kid.n > 0 {
                    self.flow.soon(c);
                    next.push((c, self.waves.sea.store().kids[at].id - 1));
                }
            }
        }
        self.flow.cut(first);
    }
    /// The core goes on from what the waves found after their position `w`, which `pair` leads to from its position `from`: the counts there and at what comes after
    /// it go over into the core's tree (`whole`), or only those of that position itself. Returns its place in that tree.
    /// None: the core has to find all of it anew.
    fn bring(&mut self, from: u32, pair: u32, w: u32, whole: bool) -> Option<u32> {
        if self.waves.sea.store().nodes[w as usize].n < 1 || !self.how.hands { return None; }
        // (What the core found there by itself goes to the waves first and comes back with theirs. So it is one tree, and in their order. Not while it has lines
        // under way there, and a large one stays: then theirs are added to it, if the order is the same.)
        if let Some(f) = self.flow.kid(from, pair, false) {
            let g = self.flow.chip.tree().0[f as usize];
            if g.n > 0 && g.n <= MOVED_AT_ONCE && g.q == N_SEEN && g.same == 0 && self.flow.link(f).is_none() && !self.flow.passes(f) { self.hand_over(f, w); }
        }
        let all = self.waves.sea.store().nodes[w as usize].n;
        let follows = self.how.follows;
        let (mut first, mut next, mut kids) = (None, vec![(from, pair, w)], Vec::new());
        while let Some((from, pair, w)) = next.pop() {
            let s = self.waves.sea.store();
            let d = s.nodes[w as usize];
            if d.len == 0 || d.grown == 0 || d.state != 0 { continue; }
            let lists = [0, 1].map(|x| &s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)]);
            let tried = lists.map(|l| (0..l.len()).filter(|i| l[*i].n > 0).collect::<Vec<_>>());
            let Some(id) = self.flow.put(from, pair, &s.pos[d.grown as usize - 1], d.v, d.n, d.w, lists, follows.then_some(w)) else { continue };
            first = first.or(Some(id));
            if follows { break; }
            // (they are the core's now, and come back with it: `hand_over`)
            for x in 0..2 { for a in &mut s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)] { (a.n, a.w) = (0, 0.0); } }
            (s.nodes[w as usize].n, s.nodes[w as usize].w, s.nodes[w as usize].spare) = (0, 0.0, MOVED);
            if !whole { break; }
            for &i in &tried[0] { for &j in &tried[1] { self.waves.soon(w, i, j); } }
            kids.clear();
            for &i in &tried[0] {
                for &j in &tried[1] {
                    let Some(at) = self.waves.kid(w, i, j) else { continue };
                    let s = self.waves.sea.store();
                    let c = s.kids[at].id - 1;
                    soon(&s.nodes[c as usize]);
                    kids.push(((i as u32) << 16 | j as u32, c));
                }
            }
            for &(pair, c) in &kids {
                let s = self.waves.sea.store();
                let e = s.nodes[c as usize];
                if e.state == 0 && e.len != 0 && e.grown != 0 {
                    for x in 0..2 { soon(&s.acts[e.at[x] as usize * ACT_STEP]); }
                    soon(&s.pos[e.grown as usize - 1]);
                    next.push((id, pair, c));
                } else if e.state <= ENDED_MOST {
                    self.flow.known(id, pair, e.v, e.state);
                }
            }
        }
        if first.is_some() { self.did.brought += all; }
        first
    }
    /// The pairs that are to go back to the waves go, but for those that the core still has lines under way after: these count as if lost until they
    /// have their result.
    fn leave(&mut self) {
        if self.leaving.is_empty() { return; }
        let busy = self.flow.busy();
        for mut g in std::mem::take(&mut self.leaving) {
            // (neither half goes there until then: the waves would go on from what they knew before)
            let (of, pair, f) = (g.of, g.pair, g.f);
            if busy.binary_search(&f).is_ok() {
                self.leaving.push(g);
                continue;
            }
            Self::open(&mut g, &mut self.waves);
            let d = self.flow.chip.tree().0[f as usize];
            // (one that no line has come to is only made there by the first that does: it may not even have its value yet)
            let at = match (self.shared[of].on, d.q) {
                (true, N_SEEN) => self.waves.kid_too(self.shared[of].w, pair.0 as usize, pair.1 as usize, d.v, d.result),
                (true, _) => self.waves.kid(self.shared[of].w, pair.0 as usize, pair.1 as usize),
                _ => None,
            };
            if let Some(at) = at {
                let w = self.waves.sea.store().kids[at].id - 1;
                self.hand_over(f, w);
            } else if self.flow.link(f).is_some() || (d.q != N_SEEN && self.shared[of].on) {
                // (the waves have what it came from, and go on from that; or there is nothing)
                self.flow.cut(f);
            } else {
                self.flow.chip.tree().0[f as usize].same = 0;
            }
        }
    }
    /// What the core has of the waves' positions after its position `f`, which is their `w` now: they were moved, and have other numbers. One that is gone there is the
    /// core's alone from now on.
    fn relink(&mut self, f: u32, w: Option<u32>) {
        let (mut next, mut kids): (Vec<(u32, Option<u32>)>, Vec<[u32; 2]>) = (vec![(f, w)], Vec::new());
        while let Some((f, w)) = next.pop() {
            if self.flow.link(f).is_none() { continue; }
            let w = w.filter(|w| self.waves.sea.store().nodes[*w as usize].len != 0);
            self.flow.relink(f, w);
            let t = self.flow.chip.tree();
            let g = t.0[f as usize];
            let tried = [0, 1].map(|x| (0..g.hi[x]).filter(|i| t.2[(g.acts[x] + i) as usize].n > 0).collect::<Vec<_>>());
            self.flow.under(f, &tried, &mut kids);
            for &[pair, c] in &kids {
                if self.flow.link(c).is_none() { continue; }
                let to = w.and_then(|w| self.waves.kid(w, (pair >> 16) as usize, (pair & 0xffff) as usize)).map(|at| self.waves.sea.store().kids[at].id - 1);
                next.push((c, to));
            }
        }
    }
    /// The same for all that is the core's, if the waves' store was moved since the last time.
    fn relink_all(&mut self) {
        let moved = self.waves.moved.0;
        if moved == std::mem::replace(&mut self.moved, moved) || !self.how.follows { return; }
        let all: Vec<_> = self.given.iter().chain(&self.leaving).map(|g| (g.of, g.pair, g.f)).collect();
        for (of, pair, f) in all {
            let from = self.shared[of].w;
            let w = if from == NONE { None } else { self.waves.kid(from, pair.0 as usize, pair.1 as usize) }.map(|at| self.waves.sea.store().kids[at].id - 1);
            self.relink(f, w);
        }
    }
    fn leaves(&mut self, mut g: Given) {
        let hands = self.how.hands;
        self.flow.chip.tree().0[g.f as usize].same = if hands { D_LEAVES } else { 0 };
        if hands && self.how.follows {
            self.leaving.push(g);
        } else {
            Self::open(&mut g, &mut self.waves);
            if hands { self.leaving.push(g); }
        }
    }
    /// The waves' numbers of a pair the core's position `node` has.
    fn pair_of(&self, k: usize, pair: u32) -> (u16, u16) {
        let find = |x: usize, i: u32| self.shared[k].at[x].iter().position(|j| *j as u32 == i).unwrap() as u16;
        (find(0, pair >> 16), find(1, pair & 0xffff))
    }

    /// The pairs that the core's lines took by themselves are its own. Until the next time it may take more, up to this part of its lines, where fewer than `little` are to come.
    fn takes(&mut self, part: f64, little: f64) {
        for [f, n] in self.flow.took(part, little) {
            let d = self.flow.chip.tree().0[f as usize];
            let Some(k) = self.shared.iter().position(|s| s.on && s.f == d.parent) else { continue };
            let two = self.pair_of(k, d.pair);
            self.given.push(Given { of: k, pair: two, f, w: None, n, lent: 0, want: 0.0 });
            self.did.gave += 1;
        }
    }

    /// Who does what from now on, by where the core's lines went since the last time.
    fn give_out(&mut self) {
        // (what it took by itself)
        let little = self.how.little * self.waves.visits() as f64;
        self.takes(self.part, little);
        self.may_move = MOVED_AT_ONCE;
        let mut want = self.flow.abroad();
        let lines = self.flow.told().0.lines;
        let (own, abroad) = (lines.wrapping_sub(self.was) as f64, want.iter().map(|w| w.2 as f64).sum::<f64>());
        self.was = lines;
        self.did.abroad += abroad as u32;
        // Each half gets of the lines what it can do of them: the core all that it had the time for, the waves the new lines they brought.
        let told = self.waves.told();
        let now = self.waves.own_lines();
        let (new, waves) = (now.wrapping_sub(self.seen) as f64, (told.waves - self.sent[0]) as f64);
        let begun = (waves * self.waves.wide() as f64).max(new);
        self.sent = [told.waves, told.lent.wrapping_add(told.unpaid)];
        self.lately = [own, new];
        // (and those of their lines that ended at the core's pairs, as many as there would have been room for, and as came of the others)
        let room = waves * (self.waves.bold * self.waves.how.grow) as f64;
        let ended: f64 = self.given.iter().chain(&self.leaving).map(|g| g.lent as f64).sum();
        // (no more than was sent to come through: the others were on top)
        let free = begun - ended;
        if waves > 0.0 { self.yields += if free > 0.1 * begun { 0.5 * ((new / free).min(1.0) - self.yields) } else { 0.2 * (HALF - self.yields) }; }
        let b = (new + self.yields * self.given.iter().chain(&self.leaving).map(|g| (g.lent as f64).min(room * g.n as f64)).sum::<f64>()).min(begun / self.waves.more as f64).max(new);
        if waves > 0.0 {
            self.away = 0.5 * (self.away + (ended / begun).min(1.0));
            self.waves.more = 1.0 / (1.0 - self.away.min(MOST_AWAY)) as f32;
        }
        // (it grows with the tree, whose small start says little about the time that most lines are done in)
        let (later, likely) = (self.later(), b);
        let b = (b * later).min((begun * later).min(waves * self.waves.how.width as f64) / self.waves.more as f64).max(new);
        if waves > 0.0 {
            // (what they could do counts less and less against what they did)
            let sure = (told.waves.wrapping_sub(self.first) as f64 / SURE).min(1.0);
            self.real += (if self.first == told.waves.wrapping_sub(waves as u32) { 1.0 } else { 0.3 }) * (new * later / waves - self.real);
            self.brings = b / waves + sure * (self.real - b / waves);
        }
        self.weighs(own, abroad, waves, new, likely);
        let stops = self.flow.told().0.stopped.wrapping_sub(self.stops) as f64;
        self.stops = self.stops.wrapping_add(stops as u32);
        self.did.stops += stops as u32;
        // (More pairs for the core when it stood idle, by what it could have done, brought 4 to 8% fewer lines: today's search alone stands idle as long. Its
        // lines stop at positions with few lines, wherever these are)
        self.did.idle += std::mem::take(&mut self.stood);
        let a = own + self.how.less * self.flow.far() as f64;
        self.seen = now;
        // (what was before the tree had `calm` of its lines counts for little)
        let calm = (-(own + new) / (self.how.calm * self.waves.visits() as f64).max(1.0)).exp();
        self.can = [self.can[0] * calm + a, self.can[1] * calm + b];
        self.part = if self.going { (self.can[0] / (self.can[0] + self.can[1]).max(1.0)).clamp(0.05, self.how.core) } else { 1.0 };
        // Both halves go down the same tree by the same rule, so what either wanted since the last time says where lines belong now: at the core's pairs are its
        // own and those of the waves that ended there. (Its picks for the waves alone say too little. Each stands for several, up to seven times as
        // many as the waves then did: it had the pairs that nobody wanted, while half of the waves' lines ended at the few that both did.)
        let all = own + abroad + begun;
        if all < LITTLE { return; }
        // (lines that the waves have room for until the next time, for one that a pair has)
        self.goes += 0.5 * (waves - self.goes);
        let room = self.goes * (self.waves.bold * self.waves.how.grow) as f64;
        let mut need = self.part * all - own - ended;
        if own + abroad > LITTLE {
            // The core gets what the waves have no room for, the hot pairs, and then those that come next until it has what it can do.
            want.sort_unstable();
            want.dedup_by(|a, b| { let same = (a.0, a.1) == (b.0, b.1); if same { b.2 += a.2 } same });
            let mut by: Vec<(bool, f64, u32, u32, u32)> = Vec::new();
            let then = std::mem::take(&mut self.wanted);
            for (node, pair, many) in want {
                let part = many as f64 / (own + abroad);
                if part < LEAST_PART { continue; }
                let Some(k) = self.shared.iter().position(|s| s.on && s.f == node) else { continue };
                let two = self.pair_of(k, pair);
                let had = self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).map_or(0, |at| { let s = self.waves.sea.store(); s.nodes[s.kids[at].id as usize - 1].n });
                // (what they did there tells more than what they would have room for)
                let brings = then.get(&(node, pair)).map_or(room * had as f64, |n| UNMET * had.saturating_sub(*n) as f64);
                self.wanted.insert((node, pair), had);
                by.push((part * (own + new) > brings + 8.0, part * all, node, pair, had));
            }
            // (of the others those with most lines: small ones are wanted for a moment only)
            by.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
            for (hot, many, node, pair, had) in by {
                if !hot && need < 0.05 * all { break; }
                // (most of the hot ones are not as good as they look at first, and nobody wants them for long)
                let lasts = if hot { 0.25 } else { 1.0 };
                let Some(k) = self.shared.iter().position(|s| s.on && s.f == node) else { continue };
                // (it took it meanwhile, or it will be shared as soon as both have its lists)
                if self.flow.kid(node, pair, false).is_some_and(|f| self.flow.chip.tree().0[f as usize].same != 0) { continue; }
                let two = self.pair_of(k, pair);
                let there = self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).map(|at| self.waves.sea.store().kids[at]);
                // (the game is over there, or its answer is out)
                if there.is_some_and(|e| self.waves.sea.store().nodes[e.id as usize - 1].state != 0) { continue; }
                // (a large one stays where it is, and what comes after it is divided: that costs next to nothing)
                if had > self.may_move || (!hot && many > 1.3 * need && many > 0.08 * all) {
                    if let Some(e) = there {
                        if self.shared.len() >= self.how.shared || self.shared.iter().any(|s| s.w == e.id - 1) { continue; }
                        let Some(f) = self.bring(node, pair, e.id - 1, false).or_else(|| self.flow.kid(node, pair, true)) else { break };
                        if self.share(k, two, e.id - 1, f) {
                            self.begin(self.shared.len() - 1, false);
                            need -= many * lasts;
                        }
                    }
                    continue;
                }
                if self.given.len() >= self.how.given { break; }
                self.may_move -= had;
                let brought = there.and_then(|e| self.bring(node, pair, e.id - 1, true));
                let Some(f) = brought.or_else(|| self.flow.kid(node, pair, true)) else { break };
                self.give(k, two, f);
                need -= many * lasts;
            }
        }
        if need < -0.1 * all {
            // it has more than it can do: the smallest go back, and of one that is too much alone what comes after it is given out anew
            let t = self.flow.chip.tree();
            // (first those with the most room for the waves; the hot ones stay)
            let mut by: Vec<(u32, usize)> = self.given.iter().enumerate().map(|(i, g)| (t.0[g.f as usize].n.saturating_sub(g.n) + g.lent, i)).filter(|b| b.0 as f64 > 0.002 * all).collect();
            let heat = |b: &(u32, usize)| b.0 as f64 / (t.0[self.given[b.1].f as usize].n as f64 + 1.0);
            by.retain(|b| heat(b) < room);
            by.sort_by(|a, b| heat(a).total_cmp(&heat(b)));
            let mut gone: Vec<usize> = Vec::new();
            for &(n, i) in &by {
                let whole = t.0[self.given[i].f as usize].n;
                if n as f64 > -need || whole > self.may_move { continue; }
                self.may_move -= whole;
                need += n as f64;
                gone.push(i);
            }
            by.sort_unstable();
            for &(n, i) in by.iter().rev().take(4) {
                if -need < 0.1 * all { break; }
                let (f, w) = (self.given[i].f, self.given[i].w);
                if !gone.contains(&i) && self.flow.chip.tree().0[f as usize].q == N_SEEN {
                    if let Some((w, _, _)) = w {
                        Self::open(&mut self.given[i], &mut self.waves);
                        let (of, pair) = (self.given[i].of, self.given[i].pair);
                        if self.share(of, pair, w, f) {
                            let k = self.shared.len() - 1;
                            self.begin(k, false);
                            if self.shared[k].on { self.keep_best(k, ((n as f64 + need) / (n as f64)).max(0.0)); }
                            need += n as f64;
                            gone.push(i);
                        }
                    }
                }
            }
            gone.sort_unstable();
            for i in gone.into_iter().rev() {
                let mut g = self.given.swap_remove(i);
                self.did.back += 1;
                if self.flow.chip.tree().0[g.f as usize].same == D_OWN { self.leaves(g); } else { Self::open(&mut g, &mut self.waves); }
            }
        }
        let t = self.flow.chip.tree();
        for g in self.given.iter_mut().chain(&mut self.leaving) { (g.n, g.lent) = (t.0[g.f as usize].n, 0); }
    }
    /// Of a position that was the core's and is shared now the pairs with most lines stay the core's, up to this part of its lines. One with more, that has
    /// most of them, is shared too: down a line of forced answers it is only far below that there is something to divide.
    fn keep_best(&mut self, k: usize, part: f64) {
        let f = self.shared[k].f;
        let t = self.flow.chip.tree();
        let d = t.0[f as usize];
        let tried: Vec<Vec<u32>> = (0..2).map(|x| (0..long(d.len, x) as u32).filter(|i| t.2[(d.acts[x] + i) as usize].n > 0).collect()).collect();
        let mut kids: Vec<(u32, u32, u32)> = Vec::new();
        for &i in &tried[0] {
            for &j in &tried[1] {
                if let Some(id) = self.flow.kid(f, i << 16 | j, false) { kids.push((self.flow.chip.tree().0[id as usize].n, i << 16 | j, id)); }
            }
        }
        kids.sort_by_key(|k| std::cmp::Reverse(k.0));
        let (all, mut left) = (d.n as f64, part * d.n as f64);
        for (n, pair, id) in kids {
            let d = self.flow.chip.tree().0[id as usize];
            if d.result != 0 || d.same != 0 || d.q == N_AWAY { continue; }
            let two = self.pair_of(k, pair);
            if n as f64 > 1.2 * left && n as f64 > 0.3 * all && n > SPLITS && self.shared.len() < self.how.shared {
                let w = self.waves.kid_too(self.shared[k].w, two.0 as usize, two.1 as usize, d.v, 0).map(|at| self.waves.sea.store().kids[at].id - 1);
                if w.is_some_and(|w| self.waves.sea.store().nodes[w as usize].state == 0 && self.share(k, two, w, id)) {
                    let k = self.shared.len() - 1;
                    self.begin(k, false);
                    if self.shared[k].on { self.keep_best(k, left / n as f64); }
                    left = 0.0;
                    continue;
                }
            }
            // (what there is no time for now goes back later)
            if self.given.len() >= self.how.given || (n as f64 > 1.2 * left && n <= self.may_move) {
                self.may_move -= n.min(self.may_move);
                self.leaves(Given { of: k, pair: two, f: id, w: None, n, lent: 0, want: 0.0 });
                continue;
            }
            left -= n as f64;
            // (the waves know more about it)
            if self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).is_some_and(|at| { let s = self.waves.sea.store(); s.nodes[s.kids[at].id as usize - 1].n > n }) { continue; }
            self.give(k, two, id);
        }
    }

    /// How many times as large the tree is in the middle of the search as it is now.
    fn later(&mut self) -> f64 { (0.5 * self.ends / self.waves.visits().max(1) as f64).max(1.0) }
    /// Another search begins that has so many seconds.
    fn begins(&mut self, whole: f64) {
        self.first = self.waves.told().waves;
        self.going |= self.how.pays <= 0.0;
        (self.clock, self.mark) = (0.0, (0.0, self.flow.told().0.lines));
        (self.brings, self.ends) = (f64::INFINITY, self.waves.visits() as f64 + self.how.ends * whole);
        (self.not_before, self.failed, self.seen_at) = ([0.0; 2], 0, 0.0);
    }
    /// Whether the waves rest from now on: `waves` more of them brought `new` lines while the core did `own`, or `likely` if fewer of theirs had ended at its pairs.
    /// While they do: how often in a row the core had more use for pairs that are theirs than for its own (`abroad`).
    fn weighs(&mut self, own: f64, abroad: f64, waves: f64, new: f64, likely: f64) {
        self.vain = if !self.going && abroad > own { self.vain + 1 } else { 0 };
        if !self.going || self.how.pays <= 0.0 { return; }
        let took = self.clock - std::mem::replace(&mut self.mark, (self.clock, self.was)).0;
        if waves == 0.0 || took <= 0.0 { return; }
        // (at first most of theirs end there: all pairs were its own until they were called)
        let gone = self.waves.told().waves.wrapping_sub(self.since) as f64;
        let sure = (gone / (3.0 * self.how.tries as f64)).min(1.0);
        let more = (likely + sure * (new - likely)) * self.later().min(self.how.ahead);
        self.both = [0.7 * self.both[0] + own + more, 0.7 * self.both[1] + took];
        if gone < self.how.tries as f64 { return; }
        let both = self.both[0] / self.both[1];
        // (without room for more lines of the core's nobody would do any)
        if self.flow.full() { return; }
        if both < self.how.pays * self.alone {
            self.going = false;
            self.not_before = [self.clock + self.how.rests * self.how.tries as f64 * took / waves * 2f64.powi(self.failed), 1.5 * self.lines()];
            self.failed += 1;
            return;
        }
        if sure >= 1.0 { self.failed = 0; }
        // (what the core does alone was seen a while ago: a short look at it, where that may matter)
        if (self.alone == 0.0 || both < CLEAR * self.alone) && self.clock > 1.5 * self.seen_at + SOON { (self.going, self.not_before) = (false, [0.0; 2]); }
    }
    /// The core alone: how much it does, and whether the waves are called.
    fn looks(&mut self) -> bool {
        let (lines, (from, had)) = (self.flow.told().0.lines, self.mark);
        let (done, took) = (lines.wrapping_sub(had), self.clock - from);
        // (the time that they told each other something in is not its own)
        if done == 0 { self.mark.0 = self.clock; }
        let full = self.flow.full();
        if (done < LOOKED || took <= 0.0) && !full { return false; }
        self.mark = (self.clock, lines);
        if !full {
            let pace = done as f64 / took;
            (self.alone, self.seen_at) = (if self.alone > 0.0 { self.alone + 0.3 * (pace - self.alone) } else { pace }, self.clock);
            if self.clock < self.not_before[0] && self.lines() < self.not_before[1] { return false; }
        }
        self.calls();
        self.going
    }
    /// The tree's lines, while the waves rest.
    fn lines(&self) -> f64 { self.told as f64 + self.flow.told().0.lines.wrapping_sub(self.was) as f64 }
    fn calls(&mut self) {
        if self.how.pays.is_infinite() { return; }
        // (what they brought before says nothing about here)
        (self.going, self.since, self.both, self.brings, self.yields, self.away, self.can) = (true, self.waves.told().waves, [0.0; 2], f64::INFINITY, HALF, 0.0, [0.0; 2]);
        self.first = self.since;
        self.did.called += 1;
    }
    /// Whether the tree has grown so much since the halves told each other that neither knows any more where its lines belong.
    fn grew(&mut self) -> bool {
        let new = self.waves.visits().wrapping_sub(self.told) as f64 + self.flow.told().0.lines.wrapping_sub(self.was) as f64;
        self.how.step > 0.0 && new > self.waves.bold as f64 * self.how.step * self.told as f64
    }
    /// Whether the waves come back with next to nothing though few of their lines ended at the core's pairs: they are wanted where they have no room, and the
    /// core takes that over when the halves tell each other. Where that didn't help it is only asked again after twice as many waves: in a position with few
    /// good turns they stay thin, and two waves out of two had to be back for it.
    fn starves(&mut self) -> bool { self.told_waves() >= self.patience && self.hungry() }
    fn told_waves(&mut self) -> u32 { self.waves.told().waves.wrapping_sub(self.sent[0]) }
    fn hungry(&mut self) -> bool {
        let (told, new) = (self.waves.told(), self.waves.own_lines().wrapping_sub(self.seen) as i32);
        let begun = told.waves.wrapping_sub(self.sent[0]) as f64 * self.waves.wide() as f64;
        let free = begun - told.lent.wrapping_add(told.unpaid).wrapping_sub(self.sent[1]) as f64;
        free > 0.3 * begun && (new as f64) < 0.25 * free
    }
    /// Whether the core counts far more lines for the waves than they do. It would go on with turns that nobody wants, as if those that are had had enough.
    fn runs_ahead(&mut self) -> bool {
        let own = self.flow.told().0.lines.wrapping_sub(self.was) as f64;
        let new = (self.waves.own_lines().wrapping_sub(self.seen) as i32).max(0) as f64;
        let brings = if self.brings.is_finite() { self.brings / self.later() } else { self.waves.wide() as f64 };
        own > 256.0 && self.flow.lent() as f64 > 1.5 * (new + brings) + 0.03 * self.told as f64
    }
    /// Whether the halves are to tell each other now. `time`: it is time for it. While the waves rest that is only when they are called, and when the core wants
    /// pairs that are still theirs.
    fn speaks(&mut self, time: bool) -> bool {
        if !self.going {
            if self.looks() { return true; }
            // (fewer say too little to give anything out by)
            let wants = self.flow.lent() as f64 > (WANTED * self.told as f64).max(2.0 * LITTLE);
            // (some pairs it can't have: the game ends there, or no more may be given)
            if wants && self.vain >= VAIN { self.calls(); }
            return wants;
        }
        // (whether they pay is looked at soon after they were called)
        let first = self.how.pays > 0.0 && self.sent[0].wrapping_sub(self.since) < self.how.tries && self.waves.told().waves.wrapping_sub(self.since) >= self.how.tries;
        let done = self.direct && self.flow.told().0.lines.wrapping_sub(self.was) > 1000 && self.flow.to_come() == 0;
        let why = [time || first, self.grew(), self.starves(), done || self.runs_ahead()];
        let first = why.iter().position(|w| *w);
        self.why = first.and(self.why.or(first));
        first.is_some()
    }
    /// The two halves put their counts together, and who does what is given out anew. Nothing of the waves may be out.
    pub fn exchange(&mut self) {
        let began = std::time::Instant::now();
        if self.direct && !self.rooted { self.exchange_directly() } else { self.exchange_by_picks() }
        self.did.talked += began.elapsed().as_secs_f64();
    }
    /// ... where the core's lines begin at the root: what they picked there says who gets what.
    fn exchange_by_picks(&mut self) {
        let stood = self.stood;
        self.did.times += 1;
        let why = self.why.take();
        if let Some(why) = why { self.did.why[why] += 1; }
        if !self.hungry() { self.patience = FEWEST } else if why == Some(STARVED) { self.patience = (2 * self.patience).min(self.how.patient.max(FEWEST)) }
        self.take_back();
        self.leave();
        self.give_out();
        if self.how.follows { self.leave(); }
        // (as many as there were before: with fewer it often finds none of its own)
        let most = self.waves.visits() + FEW;
        let trust = |x: usize, l: f64| if self.how.trust[x] > 0.0 && l > 0.0 { (self.how.trust[x] * l * self.next) as u32 + FEW } else { u32::MAX };
        let [ours, theirs] = [trust(0, self.lately[0]).min(i32::MAX as u32), trust(1, self.lately[1]).min(most)];
        self.flow.recall(theirs);
        self.tell();
        self.weigh();
        self.lend();
        self.waves.sea.store().count.credit = ours;
        self.told = self.waves.visits();
        self.did.core = self.flow.told().0.lines - self.base;
        if self.direct {
            // (are there pieces enough by now for the core's lines to begin at?)
            let [own, new] = self.lately;
            let (time, all) = self.paces(own, new, stood);
            let part = self.part;
            if self.fits(all, time) >= ENOUGH * part * all { self.deal(all, part, time); }
        }
    }
    /// How `q` lines go on from the shared position `k` if they come one after another with the averages as they are, by pairs of turns in the waves' numbers.
    fn split(&mut self, k: usize, q: f64, least: f64, out: &mut Vec<((u16, u16), f64)>) {
        let how = self.waves.how;
        let s = self.waves.sea.store();
        let d = s.nodes[self.shared[k].w as usize];
        let root = how.c as f64 * (d.n.max(1) as f64 + 0.5 * q).sqrt();
        let mut got: [Vec<(u16, f64)>; 2] = Default::default();
        for x in 0..2 {
            let l = &s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)];
            let un = [d.v, -d.v][x] as f64 - how.fpu as f64;
            let sink = how.sink as f64;
            let all: Vec<(f64, f64, f64)> = l.iter().map(|a| (if a.n > 0 { a.w as f64 / a.n as f64 } else { un }, a.n as f64, root * a.prior as f64)).collect();
            // (as `UNTIL` in wave.h, by parts of a line)
            let until = |level: f64, a: &(f64, f64, f64)| if level <= a.0 - sink { q } else { ((a.2 + sink + (a.0 - level) * a.1) / (level - a.0 + sink)).clamp(0.0, q) };
            let (mut lo, mut up) = (all.iter().map(|a| a.0).fold(f64::MAX, f64::min) - 1.0, all.iter().map(|a| a.0 + a.2 / (a.1 + 1.0)).fold(f64::MIN, f64::max) + 1.0);
            for _ in 0..30 {
                let mid = 0.5 * (lo + up);
                if all.iter().map(|a| until(mid, a)).sum::<f64>() > q { lo = mid } else { up = mid }
            }
            let sum = all.iter().map(|a| until(up, a)).sum::<f64>().max(1e-9);
            got[x] = all.iter().enumerate().map(|(i, a)| (i as u16, until(up, a) * q / sum)).filter(|a| a.1 >= 0.5).collect();
        }
        for a in &got[0] { for b in &got[1] {
            let many = a.1 * b.1 / q;
            if many >= least { out.push(((a.0, b.0), many)); }
        } }
    }
    /// Who does what until the next time, and how many lines the core's half is to do after each of its pairs: `lines` more in all, this `part` of them the core's.
    fn deal(&mut self, lines: f64, part: f64, time: f64) {
        // (a piece grows only by a part of itself in each round trip of the core's: one that is to grow faster is the waves')
        let heat = (HEAT * time * 1e3).min(1.0);
        self.may_move = MOVED_DIRECTLY;
        let can = part * lines;
        let least = (LEAST_PART * lines).max(4.0);
        for g in &mut self.given { g.want = 0.0; }
        let shared: Places = self.shared.iter().enumerate().filter_map(|(k, p)| p.up.map(|u| (u, k))).collect();
        let own: Places = self.given.iter().enumerate().map(|(i, g)| ((g.of, g.pair), i)).collect();
        let away: Places = self.leaving.iter().map(|g| ((g.of, g.pair), 0)).collect();
        let (mut next, mut pairs) = (vec![(0usize, lines)], Vec::new());
        // (the waves' pairs that will be wanted: how many of the lines, the lines they have, which)
        let mut free: Vec<(f64, u32, usize, (u16, u16), u32)> = Vec::new();
        let mut sum = 0.0;
        let look = |s: &mut Self, next: &mut Vec<(usize, f64)>, free: &mut Vec<(f64, u32, usize, (u16, u16), u32)>, sum: &mut f64, pairs: &mut Vec<((u16, u16), f64)>| {
            while let Some((k, q)) = next.pop() {
                if !s.shared[k].on || s.shared[k].w == NONE { continue; }
                pairs.clear();
                s.split(k, q, least, pairs);
                for &(pair, many) in pairs.iter() {
                    if let Some(&c) = shared.get(&(k, pair)) { next.push((c, many)); continue; }
                    if let Some(&i) = own.get(&(k, pair)) {
                        s.given[i].want = many;
                        *sum += many;
                        continue;
                    }
                    if away.contains_key(&(k, pair)) { continue; }
                    let Some(at) = s.waves.kid(s.shared[k].w, pair.0 as usize, pair.1 as usize) else { continue };
                    let t = s.waves.sea.store();
                    let id = t.kids[at].id - 1;
                    let d = t.nodes[id as usize];
                    if d.state == 0 && d.len != 0 && d.grown != 0 { free.push((many, d.n, k, pair, id)); }
                }
            }
        };
        look(self, &mut next, &mut free, &mut sum, &mut pairs);
        // The core gets those that grow slowest for their size: its lines don't run into each other there, and its answers may take long.
        let mut need = 1.1 * can - sum;
        while need > 0.02 * can && !free.is_empty() {
            free.sort_by(|a, b| (a.0 / (a.1 as f64 + 1.0)).total_cmp(&(b.0 / (b.1 as f64 + 1.0))));
            let mut more = Vec::new();
            for (many, had, k, pair, id) in std::mem::take(&mut free) {
                if need <= 0.02 * can { break; }
                if had < GROWN || many > heat * had as f64 { continue; }
                if self.given.len() >= self.how.given { break; }
                let core = |s: &Self| (s.shared[k].at[0][pair.0 as usize] as u32) << 16 | s.shared[k].at[1][pair.1 as usize] as u32;
                let (from, two) = (self.shared[k].f, core(self));
                if self.flow.kid(from, two, false).is_some_and(|f| self.flow.chip.tree().0[f as usize].same != 0) { continue; }
                // (one that is too much alone is shared, and what comes after it is looked at)
                if many > 1.3 * need && many > 0.1 * can && had >= SPLITS {
                    if self.shared.len() >= self.how.shared || self.shared.iter().any(|s| s.w == id) { continue; }
                    let Some(f) = self.bring(from, two, id, false).or_else(|| self.flow.kid(from, two, true)) else { continue };
                    if self.share(k, pair, id, f) {
                        let c = self.shared.len() - 1;
                        self.begin(c, false);
                        if self.shared[c].on {
                            self.tell();
                            next.push((c, many));
                        }
                    }
                    continue;
                }
                if had > self.may_move { continue; }
                let Some(f) = self.bring(from, two, id, true) else { continue };
                self.may_move -= had.min(self.may_move);
                self.give(k, pair, f);
                self.given.last_mut().unwrap().want = many;
                need -= many;
                sum += many;
            }
            if next.is_empty() { break; }
            look(self, &mut next, &mut more, &mut sum, &mut pairs);
            free = more;
        }
        let hot = |g: &Given, n: u32| g.want > 0.0 && g.want > TOO_HOT * heat * (n as f64 + 1.0);
        let any = { let t = self.flow.chip.tree(); self.given.iter().any(|g| hot(g, t.0[g.f as usize].n)) };
        if sum > 1.4 * can || any {
            // (it has more than it can do: the fastest go back)
            let t = self.flow.chip.tree();
            let mut by: Vec<(f64, usize)> = self.given.iter().enumerate().filter(|(_, g)| g.want > 0.0).map(|(i, g)| (g.want / (t.0[g.f as usize].n as f64 + 1.0), i)).collect();
            by.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (mut gone, over) = (Vec::new(), sum > 1.4 * can);
            for (_, i) in by {
                if !(over && sum > 1.1 * can || hot(&self.given[i], t.0[self.given[i].f as usize].n)) { break; }
                let whole = t.0[self.given[i].f as usize].n;
                if whole > self.may_move { continue; }
                self.may_move -= whole;
                sum -= self.given[i].want;
                gone.push(i);
            }
            gone.sort_unstable();
            for i in gone.into_iter().rev() {
                let mut g = self.given.swap_remove(i);
                self.did.back += 1;
                if self.flow.chip.tree().0[g.f as usize].same == D_OWN { self.leaves(g); } else { Self::open(&mut g, &mut self.waves); }
            }
            self.leave();
        }
        self.tell();
        self.weigh();
        self.lend();
        let scale = (1.1 * can / sum.max(1.0)).clamp(0.3, 1.5);
        let t = self.flow.chip.tree();
        let mut ways: Vec<[u32; 2]> = Vec::new();
        let mut at: Vec<[u32; 4]> = Vec::new();
        for g in &self.given {
            let d = t.0[g.f as usize];
            if g.want <= 0.0 || d.q != N_SEEN || d.len == 0 || d.result != 0 { continue; }
            let first = ways.len();
            let mut to = Some((g.of, g.pair));
            while let Some((k, (a, b))) = to {
                let p = &self.shared[k];
                ways.push([p.f, (p.at[0][a as usize] as u32) << 16 | p.at[1][b as usize] as u32]);
                to = p.up;
            }
            ways[first..].reverse();
            at.push([g.f, (scale * g.want).ceil() as u32, first as u32, (ways.len() - first) as u32]);
        }
        for g in self.given.iter_mut().chain(&mut self.leaving) { (g.n, g.lent) = (t.0[g.f as usize].n, 0); }
        // (without enough of them the lines begin at the root, and where they go says what the core needs)
        self.rooted = scale * sum < ENOUGH * can;
        self.flow.starts(if self.rooted { None } else { Some((&at, &ways)) });
    }
    /// How fast each half is, now that the core did `own` lines since the last time and the waves `new`, and how long it is until the next time, and how many lines. The core
    /// stood idle for `stood` of it.
    fn paces(&mut self, own: f64, new: f64, stood: f64) -> (f64, f64) {
        let took = (self.clock - self.spoke).max(1e-6);
        self.spoke = self.clock;
        let busy = (took - stood).max(0.1 * took);
        if own > 500.0 { self.rate += 0.3 * (own / busy - self.rate); }
        // (the most they came to lately: how many they do now hangs on what they were given)
        self.pace = (new / took).max(self.pace * (1.0 - 0.05 * (took * 1e3).min(1.0))).max(self.rate);
        let time = 1.5 * took * self.next.min(2.0) + 1e-3;
        let all = ((self.rate + self.pace) * time).min(0.5 * self.waves.visits() as f64).max(64.0);
        (all / (self.rate + self.pace), all)
    }
    /// How many of the next `lines` lines would begin at pieces that the core has or could have (`deal`).
    fn fits(&mut self, lines: f64, time: f64) -> f64 {
        let heat = (HEAT * time * 1e3).min(1.0);
        let shared: Places = self.shared.iter().enumerate().filter_map(|(k, p)| p.up.map(|u| (u, k))).collect();
        let own: Places = self.given.iter().enumerate().map(|(i, g)| ((g.of, g.pair), i)).collect();
        let (mut next, mut pairs, mut sum) = (vec![(0usize, lines)], Vec::new(), 0.0);
        while let Some((k, q)) = next.pop() {
            if !self.shared[k].on || self.shared[k].w == NONE { continue; }
            pairs.clear();
            self.split(k, q, (LEAST_PART * lines).max(4.0), &mut pairs);
            for &(pair, many) in &pairs {
                if let Some(&c) = shared.get(&(k, pair)) { next.push((c, many)); continue; }
                let had = if let Some(&i) = own.get(&(k, pair)) { self.flow.chip.tree().0[self.given[i].f as usize].n } else {
                    let Some(at) = self.waves.kid(self.shared[k].w, pair.0 as usize, pair.1 as usize) else { continue };
                    let t = self.waves.sea.store();
                    t.nodes[t.kids[at].id as usize - 1].n
                };
                if had >= GROWN && many <= heat * had as f64 { sum += many; }
            }
        }
        sum
    }
    /// `exchange` where the core's lines begin after its own pairs.
    fn exchange_directly(&mut self) {
        self.did.times += 1;
        let why = self.why.take();
        if let Some(why) = why { self.did.why[why] += 1; }
        if !self.hungry() { self.patience = FEWEST } else if why == Some(STARVED) { self.patience = (2 * self.patience).min(self.how.patient.max(FEWEST)) }
        self.take_back();
        self.flow.drop_held();
        // (what it took by itself)
        let little = self.how.little * self.waves.visits() as f64;
        self.takes(self.part, little);
        self.leave();
        self.did.abroad += self.flow.lent();
        self.flow.recall(FEW);
        self.tell();
        self.weigh();
        // what each half did since the last time, and can do until the next one
        let (told, now, lines) = (self.waves.told(), self.waves.own_lines(), self.flow.told().0);
        let (own, new, waves) = (lines.lines.wrapping_sub(self.was) as f64, now.wrapping_sub(self.seen) as f64, (told.waves - self.sent[0]) as f64);
        let begun = (waves * self.waves.wide() as f64).max(new);
        let ended = (told.lent.wrapping_add(told.unpaid).wrapping_sub(self.sent[1]) as f64).min(begun);
        (self.was, self.seen, self.sent, self.lately) = (lines.lines, now, [told.waves, told.lent.wrapping_add(told.unpaid)], [own, new]);
        let stops = lines.stopped.wrapping_sub(self.stops);
        self.stops = self.stops.wrapping_add(stops);
        self.did.stops += stops;
        if waves > 0.0 {
            self.away = 0.5 * (self.away + ended / begun);
            self.waves.more = 1.0 / (1.0 - self.away.min(MOST_AWAY)) as f32;
            self.brings = new / waves * self.later();
        }
        let stood = std::mem::take(&mut self.stood);
        self.did.idle += stood;
        let (time, all) = self.paces(own, new, stood);
        self.part = self.rate / (self.rate + self.pace);
        let part = self.part;
        self.deal(all, part, time);
        self.waves.sea.store().count.credit = i32::MAX as u32;
        self.told = self.waves.visits();
        self.did.core = self.flow.told().0.lines - self.base;
    }
    /// The search is over: the waves' tree is whole again, and has the counts of both halves at the positions they shared. false: something
    /// is still out `GRACE` after `until`.
    pub fn end(&mut self, until: Option<Instant>) -> Result<bool, Lost> {
        self.late = !self.waves.wait(until)?;
        if self.late { self.here = None; }
        let done = self.flow.finish(until)?;
        self.batches += self.flow.batches as u64;
        if self.late {
            self.did.core = self.flow.told().0.lines - self.base;
            return Ok(false);
        }
        self.flow.recall(FEW);
        self.take_back();
        if done { self.leave(); }
        for mut g in std::mem::take(&mut self.leaving) {
            Self::open(&mut g, &mut self.waves);
            self.flow.cut(g.f);
        }
        self.tell();
        self.open_all();
        (self.waves.held, self.waves.more) = (false, 1.0);
        let stopped = self.flow.told().0.stopped;
        self.did.stops += stopped.wrapping_sub(self.stops);
        self.stops = stopped;
        self.did.core = self.flow.told().0.lines - self.base;
        self.did.whole = done;
        Ok(done)
    }

    /// Forgets the tree and starts one at `s` (`Waves::plant_by`).
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        if self.stop().is_err() { return Err(Not::Lost); }
        if self.late && !matches!(self.waves.wait(until), Ok(true)) { return Err(if self.waves.lost() { Not::Lost } else { Not::Late }); }
        // (the game may have gone to a position that only the core knew: then its tree goes on)
        if !self.went || self.here.as_ref() != Some(s) || self.map != map { self.here = None; }
        (self.map, self.late, self.waves.held) = (map, false, false);
        self.waves.plant_by(map, s, cfg, until)?;
        self.settle_in();
        Ok(())
    }
    /// The position the game came to becomes the root, with all that either half searched under it (`Waves::advance_to`). false: the waves have
    /// nothing there, and `plant_by` is next. What the core has there stays.
    pub fn advance_to(&mut self, e: &Engine, old: &State, now: &State, cfg: &PvConfig) -> bool {
        if !self.ready(old) { return false; }
        let l = self.waves.lists();
        let mut pairs: Vec<(u32, usize, usize)> = Vec::new();
        for i in (0..l[0].len()).filter(|i| l[0][*i].n > 0) {
            for j in (0..l[1].len()).filter(|j| l[1][*j].n > 0) {
                let w = self.waves.child(i, j).map(|id| self.waves.sea.store().nodes[id as usize].n);
                let f = self.core_child(i, j).map(|id| self.flow.chip.tree().0[id as usize].n);
                if let Some(n) = w.max(f) { pairs.push((n, i, j)); }
            }
        }
        pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
        for (_, i, j) in pairs {
            let mut s = *old;
            e.step(&mut s, &[l[0][i].turn(), l[1][j].turn()]);
            if s == *now { return self.step(i, j, now, cfg); }
        }
        false
    }
    /// The same when the turns are known that led from `old` to `now`.
    pub fn advance(&mut self, turns: &[RawTurn; 2], old: &State, now: &State, cfg: &PvConfig) -> bool {
        if !self.ready(old) { return false; }
        let l = self.waves.lists();
        let [Some(i), Some(j)] = [0, 1].map(|x| l[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        self.step(i, j, now, cfg)
    }
    /// Nothing is out any more, and whether the core's tree stands at `old` is known.
    fn ready(&mut self, old: &State) -> bool {
        let _ = self.stop();
        if !self.how.keeps || self.late || self.here.as_ref() != Some(old) || !matches!(self.flow.closed(None), Ok(true)) { self.here = None; }
        !self.late && !self.waves.lost() && matches!(self.waves.wait(None), Ok(true)) && self.sound()
    }
    /// Lines at pairs of turns after the shared positions that both halves went on from, each in its own tree: those of the half that has fewer there.
    /// They count above the pair, but no line of the other half goes on from what they found.
    pub fn twice(&mut self) -> u32 {
        let _ = self.stop();
        let mut sum = 0;
        for k in (0..self.shared.len()).filter(|k| self.shared[*k].on) {
            let (w, f) = (self.shared[k].w, self.shared[k].f);
            let at = self.shared[k].at.clone();
            for (i, a) in at[0].iter().enumerate() {
                for (j, b) in at[1].iter().enumerate() {
                    let Some(e) = self.waves.kid(w, i, j) else { continue };
                    let Some(g) = self.flow.kid(f, (*a as u32) << 16 | *b as u32, false) else { continue };
                    if self.shared.iter().any(|p| p.on && p.f == g) { continue; }
                    let w = self.waves.sea.store().kids[e].id - 1;
                    // (these came over from there)
                    if self.flow.link(g) == Some(w) { continue; }
                    sum += self.waves.sea.store().nodes[w as usize].n.min(self.flow.chip.tree().0[g as usize].n);
                }
            }
        }
        sum
    }
    /// In the wait for the next move: both halves go on, but every line begins with turn `ours` of fighter `me`, and the other's first turns come in the shares they
    /// have when that begins (`pvsearch::Search::ponder`). Whoever waits looks for the next frame every few ms, so nothing has to be back when the time is up: the
    /// next call goes on from there, and the first one for anything else ends it (`stop`). Returns the lines; None: that turn is not one of the root's.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        if self.late { return Ok(None); }
        if self.wait.as_ref().is_some_and(|(x, t, _)| (*x, *t) != (me, *ours)) { self.stop()?; }
        let mut trip = match self.wait.take() {
            Some((.., trip)) => trip,
            None => {
                if self.waves.lost() || self.flow.lost() { return Err(Lost); }
                if !self.waves.wait(until)? { return Ok(Some(0)); }
                // (the core has nothing here: the game went where only the waves had been, or it was late)
                let mut both = self.here.is_some() && self.shared.first().is_some_and(|p| p.on) && matches!(self.flow.closed(None), Ok(true));
                // (now nobody waits for an answer, and what comes after another of our turns is never wanted again)
                if both && self.waves.tight(self.needs, WAITS) {
                    let i = self.waves.lists()[me].iter().position(|a| a.turn() == *ours);
                    both = i.is_none_or(|i| self.gather(Some((me, i))));
                }
                both = both && self.goes_apart();
                if !both {
                    self.here = None;
                    return self.waves.ponder(me, ours, lines, until, ahead);
                }
                if !self.waves.begin_with(Some((me, ours))) || !self.flow.begin_with(Some((me, ours))) {
                    self.stops()?;
                    return Ok(None);
                }
                self.sets_out(self.how.think)
            }
        };
        let was = self.has_done(&trip);
        let r = self.goes(&mut trip, was.saturating_add(lines), until, ahead, None, true);
        // (of a wave that is out only the lines may be counted so far that ended at the core's pairs)
        let done = self.has_done(&trip).saturating_sub(was);
        self.wait = Some((me, *ours, trip));
        if !self.sound() { return Err(Lost); }
        // (with none it would seem that there is nothing to do here)
        r.map(|_| Some(done.max(1)))
    }
    /// The wait is over (`ponder`): all that is out comes back, and the halves are together. Whatever else is asked of the search does this first.
    pub fn stop(&mut self) -> Result<(), Lost> {
        if self.wait.take().is_some() { self.stops() } else { Ok(()) }
    }
    fn stops(&mut self) -> Result<(), Lost> {
        let r = self.end(None).map(|_| ());
        self.flow.begin_with(None);
        self.waves.begin_with(None);
        r
    }
    /// Lines from the root `lead.root` until `lines` more have their result or `until` is past; `ahead` waves out at once. One core drives both
    /// halves: it goes down its own tree, looks after every few lines whether a wave is back, and sends the next one. When the halves are to
    /// tell each other no more waves go, and the last ones come back while it goes on. Returns how many lines it was.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: &Lead) -> Result<u32, Lost> {
        self.stop()?;
        if self.waves.lost() || self.flow.lost() { return Err(Lost); }
        if !self.waves.wait(until)? { return Ok(0); }
        let (t0, from) = (clock::now(), self.waves.visits());
        let told = self.waves.told();
        let whole = until.map_or(self.how.think, |u| u.saturating_duration_since(t0).as_secs_f64());
        // (too short for two halves, as a tick in which nobody can do anything)
        if whole < 0.004 { return self.waves.run(lines, until, ahead, Some(lead)); }
        self.waves.held = true;
        // (the first wave goes while the core's half gets its root)
        if !self.goes_on(lead.root) { self.waves.turn(until, ahead, false)?; }
        match self.join(self.map, lead.root, lead.cfg, until) {
            Ok(()) => (self.seen, self.sent) = (self.waves.own_lines(), [told.waves, told.lent.wrapping_add(told.unpaid)]),
            Err(Not::Late) => return self.end(until).map(|_| 0),
            Err(_) => return Err(Lost),
        }
        let mut trip = self.sets_out(whole);
        self.waves.begins();
        self.goes(&mut trip, lines, until, ahead, Some(lead), false)?;
        self.needs = self.waves.needed();
        let went = until.map_or(0.0, clock::since);
        self.end(until)?;
        if !self.sound() { return Err(Lost); }
        let late = until.map_or(0.0, clock::since);
        if late > 0.008 && LATE.fetch_add(1, Relaxed) < 100 {
            eprintln!("gpu search: both halves ended {:.0} ms after their time, the last lines began {:.0} ms after it; the waves' store was moved together {} times in {:.0} ms, they told each other {} times, {:.0} ms at most; whole: {}",
                late * 1e3, went * 1e3, self.did.moved, self.did.moving * 1e3, self.did.times, trip.longest * 1e3, self.did.whole);
        }
        notes::note(notes::SEARCH, [ahead as u32, self.how.out as u32, 0, 0], trip.noted);
        Ok((self.visits()).saturating_sub(from))
    }
    /// A search of so many seconds begins with the halves apart.
    fn sets_out(&mut self, whole: f64) -> Trip {
        self.begins(whole.min(self.how.think));
        self.stood = 0.0;
        let now = clock::now();
        let slices = if self.how.slices > 0 { self.how.slices as f64 } else { (whole / SLICE).max(LEAST) };
        Trip { from: now, whole, slices, k: 1, next: 0.0, told_at: 0.0, longest: 0.0, went: now, stands: None, paid: self.flow.batches, own: [self.waves.own_lines(), self.flow.told().0.lines], noted: notes::now(), idle: 0.0 }
    }
    /// The lines that both halves did on it.
    fn has_done(&mut self, trip: &Trip) -> u32 {
        // (of a wave that is out the lines that ended at the core's pairs are taken off before its lines are counted: for a moment it may be fewer than none)
        let brought = (self.waves.own_lines().wrapping_sub(trip.own[0]) as i32).max(0) as u32;
        brought + self.flow.told().0.lines.wrapping_sub(trip.own[1])
    }
    /// ... until it has `lines` in all or `until` is past. `on`: it goes on after that, and nothing has to be back by then.
    fn goes(&mut self, trip: &mut Trip, lines: u32, until: Option<Instant>, ahead: usize, lead: Option<&Lead>, on: bool) -> Result<(), Lost> {
        (trip.went, trip.stands) = (clock::now(), None);
        loop {
            let now = clock::now();
            if let Some(s) = trip.stands.take() { self.stood += now.duration_since(s).as_secs_f64(); }
            let done = self.has_done(trip);
            if until.is_some_and(|u| now >= u) || done >= lines { break; }
            let t = now.duration_since(trip.from).as_secs_f64();
            self.clock = t;
            self.waves.dare((t / trip.whole).max(done as f64 / lines as f64));
            // (in the last moment of a search it would only make the answers late)
            let left = if on || until.is_none() { f64::INFINITY } else { trip.whole - t };
            let hold = self.waves.full() || (left > LAST * trip.longest && self.speaks(t >= trip.next));
            let out = self.waves.turn(if on { None } else { until }, if self.going { ahead } else { 0 }, hold)?;
            let full = hold && out == 0 && self.waves.full();
            let rests = full && left < TIDY.max(1.5 * self.waves.takes).min(TIDY_PART * trip.whole);
            self.did.rested |= rests;
            if hold && out == 0 && !rests {
                if full {
                    if !self.gather(None) { break; }
                    self.lend();
                }
                self.waves.lead(lead);
                // (the first ones come sooner after one another: who does what is found then)
                while trip.next <= t && (trip.k as f64) < 1e6 {
                    trip.next = trip.whole * (trip.k as f64 / trip.slices).powf(1.5);
                    trip.k += 1;
                }
                self.next = ((trip.next - t) / (t - trip.told_at).max(1e-6)).clamp(0.1, 10.0);
                trip.told_at = t;
                let (a, told) = (clock::now(), notes::now());
                self.exchange();
                notes::note(notes::TOLD, [0; 4], told);
                let took = clock::since(a);
                self.did.took += took;
                trip.longest = trip.longest.max(took);
                trip.went = clock::now();
                continue;
            }
            // (beside others its batches wait as the waves do while the two have had their part of the GPU's time)
            let (part, may) = self.waves.may();
            self.pays |= part != Part::WHOLE;
            if self.pays && self.flow.batches != trip.paid {
                trip.paid = self.flow.batches;
                self.waves.pays(self.flow.chip.spent());
            }
            let some = self.flow.turn(if may { self.how.out } else { 0 })?.is_some();
            if !some && may { trip.stands = Some(now); }
            if trip.noted > 0.0 && some == (trip.idle > 0.0) {
                if some { notes::note(notes::IDLE, [0; 4], trip.idle); }
                trip.idle = if some { 0.0 } else { notes::now() };
            }
            if some {
                trip.went = now;
            } else if now.duration_since(trip.went).as_secs_f64() > 0.1 {
                // (nothing came for a long time: whether the GPU is silent is found by who waits for it)
                if !self.waves.wait(until)? { break; }
                self.flow.pause(until)?;
                trip.went = clock::now();
            } else {
                std::hint::spin_loop();
            }
        }
        Ok(())
    }
    /// Lines that went through the root.
    pub fn visits(&mut self) -> u32 { if self.late { self.flow.visits() } else { self.waves.visits() } }
    /// Each fighter's turns at the root with their lines and mean result.
    pub fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] { if self.late { self.flow.root() } else { self.waves.root() } }
    /// The lines each turn at the root earned.
    pub fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] { if self.late { self.flow.earned(cfg) } else { self.waves.earned(cfg) } }
    /// The root's value for fighter 0.
    pub fn value(&mut self) -> f32 { if self.late { self.flow.value() } else { self.waves.value() } }
    /// Where attacks at a fighter out of sight are aimed from now on (the core's half hears of it when a search begins).
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) { self.waves.aim(s, cfg) }
    pub fn lost(&self) -> bool { self.waves.lost() || self.flow.lost() }
    /// Whether both halves' numbers can be true (`Waves::sound`, `Flow::sound`).
    pub fn sound(&mut self) -> bool {
        // (with no wave back in time all that is said comes from the core)
        let core = self.here.is_none() && !self.late || self.flow.sound();
        self.waves.sound() && core
    }
    /// (`Waves::recover`, and `Flow::recover`)
    pub fn recover(&mut self) -> bool {
        self.wait = None;
        if self.lost() { self.here = None; }
        let (a, b) = (!self.waves.lost() || self.waves.recover(), !self.flow.lost() || self.flow.recover());
        a && b
    }

    /// For tests, with nothing out: whether each half has the same counts at the positions they share, and those fit the others in both trees.
    /// How many lines the core had after the root that the waves know nothing of.
    pub fn agree(&mut self) -> Result<u32, String> {
        self.stop().map_err(|_| "the GPU gave no answer".to_string())?;
        self.waves.adds_up()?;
        if self.here.is_none() || !self.shared[0].on { return Ok(0); }
        for k in 0..self.shared.len() { self.find_anew(k); }
        let (at, n) = (self.flow.root_at(), self.flow.told().1);
        let t = self.flow.chip.tree();
        crate::tree::adds_up(&t.0[..n], t.2, at)?;
        // (what came over from the waves' positions has their lines, and leads on as they do)
        let given: Vec<u32> = self.given.iter().map(|g| g.f).collect();
        for f in 0..n as u32 {
            let Some(w) = self.flow.link(f) else { continue };
            let (g, d) = (self.flow.chip.tree().0[f as usize], self.waves.sea.store().nodes[w as usize]);
            // (one that was cut off, with what comes after it)
            let (mut top, mut off) = (f, false);
            while !given.contains(&top) && !off { (top, off) = { let up = self.flow.chip.tree().0[top as usize].parent; (up, up == NONE) }; }
            if off { continue; }
            if d.len != g.len || d.n > g.n { return Err(format!("position {f} came over from {w}: {g:?} and {d:?}")); }
            if !given.contains(&f) && (self.flow.link(g.parent) != Some(d.parent) || d.pair != g.pair) { return Err(format!("position {f} came over from {w}, the one before it, {}, from {:?} and not {}", g.parent, self.flow.link(g.parent), d.parent)); }
        }
        let t = self.flow.chip.tree();
        let s = self.waves.sea.store();
        for (k, p) in self.shared.iter().enumerate().filter(|p| p.1.on) {
            let (d, g) = (&s.nodes[p.w as usize], &t.0[p.f as usize]);
            if d.n != g.n || (d.w - g.w).abs() > 0.01 + 1e-4 * d.n as f32 { return Err(format!("shared position {k}: {} lines at {} and {} at {}", d.n, d.w, g.n, g.w)); }
            for x in 0..2 {
                for (i, a) in s.acts[d.at[x] as usize * ACT_STEP..][..long(d.len, x)].iter().enumerate() {
                    let b = &t.2[g.acts[x] as usize + p.at[x][i] as usize];
                    if a.code != b.code || a.n != b.n || (a.w - b.w).abs() > 0.01 + 1e-4 * a.n as f32 { return Err(format!("shared position {k}, turn {i} of fighter {x}: {a:?} and {b:?}")); }
                }
            }
        }
        Ok(self.given.iter().filter(|g| self.shared[g.of].on).map(|g| t.0[g.f as usize].n).sum())
    }
    /// For measuring, as if time passed (`Waves::toll`): `slices` times by turns the waves for their part of the time, and the core for as
    /// many picks as it does in that, `rate` a millisecond, and while the waves rest the second one. One that is not its own costs it `JointHow::less` as much.
    pub fn as_if(&mut self, slices: u32, rate: [f64; 2], ahead: usize, lead: Option<&Lead>) -> Result<(), Lost> {
        let whole = self.waves.toll.expect("what a wave costs")[2];
        let time = |s: &Joint<C, S>| s.waves.toll.unwrap()[3];
        // (the first exchanges are sooner after one another: who does what is found then)
        let (mut k, mut told_at, mut left) = (1, 0.0, 0.0);
        self.begins(whole / 1e3);
        self.waves.begins();
        let when = |k: u32| whole * (k as f64 / slices as f64).powf(1.5);
        while time(self) < whole {
            // a wave, and what the core does in its time
            let from = time(self);
            self.waves.dare(from / whole);
            self.waves.toll.as_mut().unwrap()[2] = from + 1e-9;
            let rests = !self.going;
            if !rests { self.waves.run(u32::MAX, None, 1, lead)?; }
            if self.waves.full() {
                if !self.gather(None) { break; }
                self.lend();
            }
            let cost = time(self) - from;
            let rest = if rests { whole - time(self) } else { 0.0 };
            // (the time of the wave, and then what comes while no other goes)
            let (mut lines, mut far, mut done) = (self.flow.told().0, self.flow.far(), 0.0);
            left += rate[0] * cost;
            loop {
                // (a line of the core's for each of `rate`)
                let pace = if done > 0.0 { rate[1] } else { rate[0] };
                while left > 0.0 {
                    let now = time(self) - left / pace;
                    let due = self.flow.chip.at(now);
                    let went = self.flow.turn(ahead)?;
                    let (n, a) = (self.flow.told().0, self.flow.far());
                    left -= (n.lines - lines.lines) as f64 + self.how.less * (a - far) as f64 + if due.is_some() { STOP * (n.stopped - lines.stopped) as f64 } else { 0.0 };
                    (lines, far) = (n, a);
                    if went.is_none() {
                        if self.flow.told().2 == 0 { break; }
                        // nothing to do until the next answers
                        if let Some(due) = self.flow.chip.at(now) {
                            let stands = ((due - now).max(0.0) + 1e-6).min((left.max(0.0) + 1e-6) / pace);
                            left -= stands * pace;
                            self.stood += stands / 1e3;
                        }
                    }
                }
                let now = time(self);
                self.clock = now / 1e3;
                if self.speaks(now >= when(k)) {
                    while when(k) <= now { k += 1; }
                    self.next = ((when(k) - now) / (now - told_at).max(1e-6)).clamp(0.1, 10.0);
                    told_at = now;
                    let a = clock::now();
                    self.exchange();
                    self.did.took += clock::since(a);
                    self.waves.toll.as_mut().unwrap()[3] += TELLS;
                    (lines, far) = (self.flow.told().0, self.flow.far());
                }
                if done >= rest || time(self) >= whole || rests && self.going { break; }
                let step = (rest - done).min(0.2);
                done += step;
                self.waves.toll.as_mut().unwrap()[3] += step;
                left += rate[1] * step;
            }
        }
        self.waves.toll.as_mut().unwrap()[2] = whole;
        self.needs = self.waves.needed();
        self.end(None).map(|_| ())
    }
}
