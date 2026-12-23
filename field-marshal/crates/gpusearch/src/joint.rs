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

use crate::notes;
use crate::flow::{Chip, Flow, Lead, Lost, Not, ROOT_ROOM};
use crate::share::Part;
use crate::tree::{GAct, NONE};
use crate::wave::{Sea, WNode, Waves, ACT_STEP};
use crate::LISTS;
use std::time::{Duration, Instant};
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
    /// Where one answer is clearly best a wave of 16,384 lines finds room for a few dozen, and takes the GPU nearly as long as ever, while the core's
    /// batches wait. So where fewer than `few` of its lines are new ones, and they are fewer than `thin` for a second of the GPU's time, which is
    /// what the core's batches bring, one goes at a time, and then none for so long that the waves have no more of the GPU's time than their
    /// lines are worth against the core's (times `pause`; never less than a thirtieth). `thin` 0: never
    pub few: f64,
    pub thin: f64,
    pub pause: f64,
    /// the core's half goes on with its tree at the next move too, as the waves do (else it starts anew, and what most lines went to is forgotten)
    pub keeps: bool,
    /// what the core found after a pair that is given back goes with it
    pub hands: bool,
    /// the core's batches out at once: more of them where the Neural Engine runs their network (`flow::open_beside`), which takes them longer
    pub out: usize,
}
impl Default for JointHow {
    fn default() -> JointHow { JointHow { core: 0.9, less: 0.14, slices: 0, step: 0.1, think: 0.45, grain: 0.02, trust: [0.0; 2], calm: 0.3, shared: 24, given: 512, little: 0.01, few: 0.03, thin: 0.0, pause: 1.0, keeps: true, hands: true, out: 2 } }
}

/// A turn's lines and results at a shared position, by both halves, when they last told each other.
type Sum = (i64, f64);
struct Shared {
    /// its place in either tree
    w: u32,
    f: u32,
    /// where each turn of the waves' lists stands in the core's
    at: [Vec<u16>; 2],
    turns: [Vec<Sum>; 2],
    all: Sum,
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
    /// lines it had when the halves last told each other
    n: u32,
}
/// What a search did: the core's own lines, its picks that were for the waves, the exchanges, pairs given, taken back, positions shared.
#[derive(Clone, Copy, Debug, Default)]
pub struct Did { pub core: u32, pub abroad: u32, pub times: u32, pub gave: u32, pub back: u32, pub shared: u32,
    pub moved: u32,
    /// lines of the core's that the waves went on from
    pub handed: u32,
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
    leaving: Vec<(usize, (u16, u16), u32)>,
    /// the core's lines when the halves last told each other, and those of the root
    was: u32,
    told: u32,
    /// the waves' new lines then; what each half did lately; the core's part of all lines
    seen: u32,
    can: [f64; 2],
    /// the core's picks lately: its own, and those for the waves
    goes: [f64; 2],
    /// waves so far, and their lines that were for the core
    sent: [u32; 2],
    /// how much longer it is to the next time that the halves tell each other than it was since the last; lines that each did since then
    next: f64,
    lately: [f64; 2],
    part: f64,
    /// new lines of the waves for one that did not end at a pair of the core's
    yields: f64,
    /// the new lines of a wave between the last two times that the halves told each other something
    brings: f64,
    map: usize,
    /// the waves still had some out at the end of the last search: their tree is not whole, and the core's root is what counts
    late: bool,
    /// batches of the core's half, of all searches
    pub batches: u64,
    /// where the core's tree stands, as long as it goes on from there; whether the game went there since the last search
    here: Option<State>,
    went: bool,
    /// the core's lines of all searches before this one, since its tree was planted
    base: u32,
    /// others share the chip, or did (`share`): from then on the core's half pays for its batches out of the same part as the waves
    pays: bool,
}
const LENT: u32 = 5;
/// Lines that the core's picks for the waves may count for before there were any.
const FEW: u32 = 1024;
/// New lines that one of the waves brings before there were any.
const HALF: f64 = 0.5;
/// Seconds from one time that the halves tell each other to the next, and how often they do in a short search.
const SLICE: f64 = 0.01;
const LEAST: f64 = 12.0;
const PLACE: u32 = 0xff_ffff;
const D_OWN: u32 = 2;
const D_LATER: u32 = 3;
const D_LEAVES: u32 = 7;
const N_AWAY: u32 = 0;
const N_SEEN: u32 = 2;

/// What a lent pair is worth, in steps of 1/256. The waves add it line by line and it is taken back in one go, thousands of times what a small
/// position has of its own: with more digits than such a sum has room for a little would be lost each time, and always the same way.
fn plain(v: f32) -> f32 { (v * 256.0).round() / 256.0 }
fn long(len: u32, x: usize) -> usize { (len >> (16 * x) & 0xffff) as usize }

impl<C: Chip, S: Sea> Joint<C, S> {
    pub fn new(mut flow: Flow<C>, waves: Waves<S>, how: JointHow) -> Joint<C, S> {
        // (nothing is worked out ahead of the core's lines: that would take the waves' time)
        flow.ahead_of(0);
        Joint { flow, waves, how, did: Did::default(), shared: Vec::new(), given: Vec::new(), leaving: Vec::new(), was: 0, told: 0, seen: 0, can: [0.0; 2], goes: [0.0; 2], sent: [0; 2], next: 1.0, lately: [0.0; 2], part: how.core, yields: HALF, brings: f64::INFINITY, map: 0, late: false, batches: 0, here: None, went: false, base: 0, pays: false }
    }
    /// The core's half starts at the waves' root, `s`: a position of map `map`. It goes on with its tree if that stands there, else it starts
    /// anew. Nothing of the waves may be out if it goes on (`goes_on`).
    pub fn join(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        let goes_on = self.goes_on(s);
        (self.here, self.went) = (Some(*s), false);
        if goes_on && self.rejoin(s, cfg) { return Ok(()); }
        self.shared.clear();
        self.given.clear();
        self.leaving.clear();
        (self.did, self.was, self.base, self.waves.held) = (Did::default(), 0, 0, true);
        if let Err(e) = self.flow.plant_by(map, s, cfg, until) {
            self.here = None;
            return Err(e);
        }
        (self.can, self.goes, self.part, self.yields) = ([0.0; 2], [0.0; 2], self.how.core, HALF);
        let told = self.waves.told();
        (self.seen, self.sent) = (self.waves.own_lines(), [told.waves, told.lent.wrapping_add(told.unpaid)]);
        self.flow.apart(self.part, self.how.grain, FEW);
        self.waves.sea.store().count.credit = i32::MAX as u32;
        self.told = self.waves.visits();
        let (w, f) = (self.waves.at_root(), self.flow.root_at() as u32);
        self.shared.push(Shared { w, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), on: false, up: None });
        // (before the core's first line: it is to pick from the waves' list, and what it counts there stays. A wave that is out changes no list)
        self.begin(0, true);
        Ok(())
    }
    /// Whether the core's tree stands at `s` and is shared there.
    fn goes_on(&self, s: &State) -> bool { self.here.as_ref() == Some(s) && self.shared.first().is_some_and(|p| p.on) }
    /// The core's half goes on where it stands. false: there is no room for more.
    fn rejoin(&mut self, s: &State, cfg: &PvConfig) -> bool {
        self.flow.aim(s, cfg);
        self.flow.again();
        // (the waves may have moved their store)
        for k in 0..self.shared.len() { self.find_anew(k); }
        if self.flow.tight(self.did.core) && !self.flow_gather() { return false; }
        self.base = self.flow.told().0.lines;
        (self.did, self.was, self.waves.held) = (Did { shared: self.shared.len() as u32 - 1, gave: self.given.len() as u32, ..Did::default() }, self.base, true);
        let told = self.waves.told();
        (self.seen, self.sent) = (self.waves.own_lines(), [told.waves, told.lent.wrapping_add(told.unpaid)]);
        self.flow.apart(self.part, self.how.grain, FEW);
        self.waves.sea.store().count.credit = i32::MAX as u32;
        self.told = self.waves.visits();
        self.tell();
        self.lend();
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
            if stay.is_empty() { stay.push(Shared { w: NONE, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), on: false, up: None }); }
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

    /// The store of the waves is moved together: their places have to be found anew. Nothing of them may be out. false: there is no room.
    fn gather(&mut self) -> bool {
        self.take_back();
        self.open_all();
        if !self.waves.gather_now() { return false; }
        for k in 0..self.shared.len() { self.find_anew(k); }
        self.lend();
        true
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

    /// The pairs that are the core's are lent: a line of the waves that picks one ends there, worth what the core has found there so far.
    fn lend(&mut self) {
        for i in 0..self.given.len() {
            let g = &self.given[i];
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
                self.given[i].w = Some((id, at, *d));
                (d.v, d.state, d.spare) = (plain((d.w + d.v) / (d.n + 1) as f32), LENT, 0);
                (d.n, d.w, d.len) = (0, 0.0, 0);
                for x in 0..2 { s.kids[at].at[x] |= PLACE; }
            }
            if let (Some(v), Some((id, _, _))) = (worth, &self.given[i].w) { self.waves.sea.store().nodes[*id as usize].v = v; }
        }
    }
    /// The lines of the waves that ended at a pair of the core's are not counted any more: the core brings its own.
    fn take_back(&mut self) {
        for g in &self.given {
            let Some((id, _, _)) = g.w else { continue };
            let s = self.waves.sea.store();
            let d = &mut s.nodes[id as usize];
            let (n, w) = (std::mem::take(&mut d.spare), d.v);
            if n == 0 { continue; }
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
    fn open(&mut self, i: usize) {
        let Some((id, at, was)) = self.given[i].w.take() else { return };
        let s = self.waves.sea.store();
        // (what the Neural Engine mended after it meanwhile counts there too)
        let more = s.nodes[id as usize].w;
        s.nodes[id as usize] = WNode { w: was.w + more, ..was };
        for x in 0..2 { s.kids[at].at[x] = s.kids[at].at[x] & !PLACE | was.at[x] * (was.len != 0) as u32; }
    }
    /// The waves may go everywhere again (and the tree is whole).
    fn open_all(&mut self) {
        for i in 0..self.given.len() { self.open(i); }
    }

    /// The core is given a pair after the shared position `of`; `f`: its place in the core's tree.
    fn give(&mut self, of: usize, pair: (u16, u16), f: u32) {
        let g = &mut self.flow.chip.tree().0[f as usize];
        g.same = D_OWN;
        let n = g.n;
        self.given.push(Given { of, pair, f, w: None, n });
        self.did.gave += 1;
    }
    /// ... or it is shared itself. false: neither has lists there yet.
    fn share(&mut self, of: usize, pair: (u16, u16), w: u32, f: u32) -> bool {
        if self.shared.len() >= self.how.shared || !self.lists_too(w, f) { return false; }
        self.shared.push(Shared { w, f, at: Default::default(), turns: Default::default(), all: (0, 0.0), on: false, up: Some((of, pair)) });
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
    fn hand_over(&mut self, f: u32, w: u32) {
        let (first, mut next) = (f, vec![(f, w)]);
        let mut tried: [Vec<u32>; 2] = Default::default();
        while let Some((f, w)) = next.pop() {
            let g = self.flow.chip.tree().0[f as usize];
            if g.n == 0 || g.q == N_AWAY || g.result != 0 || !self.lists_too(w, f) { continue; }
            let (t, s) = (self.flow.chip.tree(), self.waves.sea.store());
            let d = &mut s.nodes[w as usize];
            // (the same position has the same turns in both, unless it was a root)
            let same = |x: usize| s.acts[d.at[x] as usize * ACT_STEP..].iter().zip(&t.2[g.acts[x] as usize..][..g.hi[x] as usize]).all(|(a, b)| a.code == b.code);
            if d.len != g.len || !same(0) || !same(1) { continue; }
            (d.n, d.w) = (d.n + g.n, d.w + g.w);
            for x in 0..2 {
                tried[x].clear();
                let l = &t.2[g.acts[x] as usize..][..g.hi[x] as usize];
                for (i, (a, b)) in s.acts[d.at[x] as usize * ACT_STEP..].iter_mut().zip(l).enumerate().filter(|p| p.1.1.n > 0) {
                    (a.n, a.w) = (a.n + b.n, a.w + b.w);
                    tried[x].push(i as u32);
                }
            }
            if f == first { self.did.handed += g.n; }
            for &i in &tried[0] {
                for &j in &tried[1] {
                    let Some(c) = self.flow.kid(f, i << 16 | j, false) else { continue };
                    let kid = self.flow.chip.tree().0[c as usize];
                    if kid.q == N_AWAY || kid.same != 0 { continue; }
                    let Some(at) = self.waves.kid_too(w, i as usize, j as usize, kid.v, kid.result) else {
                        next.clear();
                        continue;
                    };
                    if kid.n > 0 { next.push((c, self.waves.sea.store().kids[at].id - 1)); }
                }
            }
        }
        self.flow.cut(first);
    }
    /// The pairs that are to go back to the waves go, but for those that the core still has lines under way after: these count as if lost until they
    /// have their result.
    fn leave(&mut self) {
        if self.leaving.is_empty() { return; }
        let busy = self.flow.busy();
        for (of, pair, f) in std::mem::take(&mut self.leaving) {
            if busy.binary_search(&f).is_ok() {
                self.leaving.push((of, pair, f));
                continue;
            }
            let v = self.flow.chip.tree().0[f as usize].v;
            let at = if self.shared[of].on { self.waves.kid_too(self.shared[of].w, pair.0 as usize, pair.1 as usize, v, 0) } else { None };
            if let Some(at) = at {
                let w = self.waves.sea.store().kids[at].id - 1;
                self.hand_over(f, w);
            } else {
                self.flow.chip.tree().0[f as usize].same = 0;
            }
        }
    }
    fn leaves(&mut self, of: usize, pair: (u16, u16), f: u32) {
        let hands = self.how.hands;
        self.flow.chip.tree().0[f as usize].same = if hands { D_LEAVES } else { 0 };
        if hands { self.leaving.push((of, pair, f)); }
    }
    /// The waves' numbers of a pair the core's position `node` has.
    fn pair_of(&self, k: usize, pair: u32) -> (u16, u16) {
        let find = |x: usize, i: u32| self.shared[k].at[x].iter().position(|j| *j as u32 == i).unwrap() as u16;
        (find(0, pair >> 16), find(1, pair & 0xffff))
    }

    /// Who does what from now on, by where the core's lines went since the last time.
    fn give_out(&mut self) {
        // (what it took by itself)
        let little = self.how.little * self.waves.visits() as f64;
        for [f, n] in self.flow.took(self.part, little) {
            let d = self.flow.chip.tree().0[f as usize];
            let Some(k) = self.shared.iter().position(|s| s.on && s.f == d.parent) else { continue };
            let two = self.pair_of(k, d.pair);
            self.given.push(Given { of: k, pair: two, f, w: None, n });
            self.did.gave += 1;
        }
        let mut want = self.flow.abroad();
        let lines = self.flow.told().0.lines;
        let (own, abroad) = (lines.wrapping_sub(self.was) as f64, want.iter().map(|w| w.2 as f64).sum::<f64>());
        self.was = lines;
        self.did.abroad += abroad as u32;
        // Each half gets of the lines what it can do of them: the core all that it had the time for, the waves the new lines they brought.
        let told = self.waves.told();
        let now = self.waves.own_lines();
        // (the waves' lines that ended at pairs of the core's would have brought as much elsewhere. Where next to all of them did, nobody knows
        // how much that is but from before: to say that the waves can do nothing would leave the core with all of it for good)
        let (begun, lent) = (((told.waves - self.sent[0]) * self.waves.wide()) as f64, told.lent.wrapping_add(told.unpaid).wrapping_sub(self.sent[1]) as f64);
        let (new, waves) = (now.wrapping_sub(self.seen) as f64, (told.waves - self.sent[0]) as f64);
        self.sent = [told.waves, told.lent.wrapping_add(told.unpaid)];
        if waves > 0.0 { self.brings = new / waves; }
        self.lately = [own, new];
        let free = begun - lent;
        self.yields = if free > 0.1 * begun { new / free } else { self.yields + 0.3 * (HALF - self.yields) };
        let b = self.yields * begun;
        let a = own + self.how.less * self.flow.far() as f64;
        self.seen = now;
        // (what was before the tree had `calm` of its lines counts for little)
        let calm = (-(own + new) / (self.how.calm * self.waves.visits() as f64).max(1.0)).exp();
        self.can = [self.can[0] * calm + a, self.can[1] * calm + b];
        self.goes = [self.goes[0] * calm + own, self.goes[1] * calm + abroad];
        self.part = (self.can[0] / (self.can[0] + self.can[1]).max(1.0)).clamp(0.05, self.how.core);
        let all = own + abroad;
        if all < 32.0 { return; }
        let sum = self.goes[0] + self.goes[1];
        let short = (self.part - self.goes[0] / sum.max(1.0)) * all;
        let mut need = short;
        if need > 0.05 * all {
            want.sort_unstable();
            want.dedup_by(|a, b| { let same = (a.0, a.1) == (b.0, b.1); if same { b.2 += a.2 } same });
            // (first those where most lines go for what the waves have there already, which the core has to find anew)
            let total = self.waves.visits() as f64;
            let mut by: Vec<(f64, u32, u32, f64)> = Vec::new();
            for (node, pair, many) in want {
                let many = many as f64;
                if many < 0.004 * all { continue; }
                let Some(k) = self.shared.iter().position(|s| s.on && s.f == node) else { continue };
                let two = self.pair_of(k, pair);
                let had = self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).map_or(0, |at| { let s = self.waves.sea.store(); s.nodes[s.kids[at].id as usize - 1].n });
                by.push((many / all / (had as f64 / total.max(1.0) + 0.01), node, pair, many));
            }
            by.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, node, pair, many) in by {
                if need < 0.03 * all { break; }
                let Some(k) = self.shared.iter().position(|s| s.on && s.f == node) else { continue };
                // (it took it meanwhile, or it will be shared as soon as both have its lists)
                if self.flow.kid(node, pair, false).is_some_and(|f| self.flow.chip.tree().0[f as usize].same != 0) { continue; }
                let two = self.pair_of(k, pair);
                let there = self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).map(|at| self.waves.sea.store().kids[at]);
                // (the game is over there, or its answer is out)
                if there.is_some_and(|e| self.waves.sea.store().nodes[e.id as usize - 1].state != 0) { continue; }
                if many > 1.3 * need && many > 0.08 * all {
                    if let Some(e) = there {
                        if self.shared.iter().any(|s| s.w == e.id - 1) { continue; }
                        let Some(f) = self.flow.kid(node, pair, true) else { break };
                        if self.share(k, two, e.id - 1, f) { need -= many; }
                    }
                    continue;
                }
                if self.given.len() >= self.how.given { break; }
                let Some(f) = self.flow.kid(node, pair, true) else { break };
                self.give(k, two, f);
                need -= many;
            }
        } else if need < -0.1 * all {
            // it has more than it can do: the smallest go back, and of one that is too much alone what comes after it is given out anew
            let t = self.flow.chip.tree();
            // (first those where it has found least for the lines that go there now: all of it has to be handed over)
            let mut by: Vec<(u32, usize)> = self.given.iter().enumerate().map(|(i, g)| (t.0[g.f as usize].n.saturating_sub(g.n), i)).filter(|b| b.0 as f64 > 0.002 * all).collect();
            by.sort_by(|a, b| { let cost = |b: &(u32, usize)| t.0[self.given[b.1].f as usize].n as f64 / b.0 as f64; cost(a).total_cmp(&cost(b)) });
            let mut gone: Vec<usize> = Vec::new();
            for &(n, i) in &by {
                if n as f64 > -need { continue; }
                need += n as f64;
                gone.push(i);
            }
            by.sort_unstable();
            if let (Some(&(n, i)), true) = (by.last(), -need > 0.1 * all) {
                let (f, w) = (self.given[i].f, self.given[i].w);
                if !gone.contains(&i) && self.flow.chip.tree().0[f as usize].q == N_SEEN {
                    if let Some((w, _, _)) = w {
                        self.open(i);
                        let (of, pair) = (self.given[i].of, self.given[i].pair);
                        if self.share(of, pair, w, f) {
                            let k = self.shared.len() - 1;
                            self.begin(k, false);
                            if self.shared[k].on { self.keep_best(k, (n as f64 + need) / (n as f64)); }
                            need = 0.0;
                            gone.push(i);
                        }
                    }
                }
            }
            gone.sort_unstable();
            for i in gone.into_iter().rev() {
                self.open(i);
                let g = self.given.swap_remove(i);
                self.did.back += 1;
                if self.flow.chip.tree().0[g.f as usize].same != D_OWN { continue; }
                self.leaves(g.of, g.pair, g.f);
            }
        }
        // (as if it had been so all the time, or the same would be done again the next time)
        let moved = (short - need) / all * sum;
        self.goes = [(self.goes[0] + moved).max(0.0), (self.goes[1] - moved).max(0.0)];
        let t = self.flow.chip.tree();
        for g in &mut self.given { g.n = t.0[g.f as usize].n; }
    }
    /// Of a position that was the core's and is shared now the pairs with most lines stay the core's, up to this part of its lines.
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
        let mut left = part * d.n as f64;
        for (n, pair, id) in kids {
            let (many, d) = (self.given.len() >= self.how.given || (n as f64) < 0.01 * d.n as f64, self.flow.chip.tree().0[id as usize]);
            if d.result != 0 || d.same != 0 || d.q == N_AWAY { continue; }
            let two = self.pair_of(k, pair);
            if many || n as f64 > 1.2 * left {
                self.leaves(k, two, id);
                continue;
            }
            left -= n as f64;
            // (the waves know more about it)
            if self.waves.kid(self.shared[k].w, two.0 as usize, two.1 as usize).is_some_and(|at| { let s = self.waves.sea.store(); s.nodes[s.kids[at].id as usize - 1].n > n }) { continue; }
            self.give(k, two, id);
        }
    }

    /// Whether the tree has grown so much since the halves told each other that neither knows any more where its lines belong.
    fn grew(&mut self) -> bool {
        let new = self.waves.visits().wrapping_sub(self.told) as f64 + self.flow.told().0.lines.wrapping_sub(self.was) as f64;
        self.how.step > 0.0 && new > self.waves.bold as f64 * self.how.step * self.told as f64
    }
    /// The two halves put their counts together, and who does what is given out anew. Nothing of the waves may be out.
    pub fn exchange(&mut self) {
        self.did.times += 1;
        self.take_back();
        self.leave();
        self.give_out();
        // (as many as there were before: with fewer it often finds none of its own)
        let most = self.waves.visits() + FEW;
        let trust = |x: usize, l: f64| if self.how.trust[x] > 0.0 && l > 0.0 { (self.how.trust[x] * l * self.next) as u32 + FEW } else { u32::MAX };
        let [ours, theirs] = [trust(0, self.lately[0]).min(i32::MAX as u32), trust(1, self.lately[1]).min(most)];
        self.flow.recall(theirs);
        self.tell();
        self.lend();
        self.waves.sea.store().count.credit = ours;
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
        for (_, _, f) in std::mem::take(&mut self.leaving) { self.flow.chip.tree().0[f as usize].same = 0; }
        self.tell();
        self.open_all();
        self.waves.held = false;
        self.did.core = self.flow.told().0.lines - self.base;
        self.did.whole = done;
        Ok(done)
    }

    /// Forgets the tree and starts one at `s` (`Waves::plant_by`).
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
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
        if !self.how.keeps || self.late || self.here.as_ref() != Some(old) || !matches!(self.flow.closed(None), Ok(true)) { self.here = None; }
        !self.late && !self.waves.lost() && matches!(self.waves.wait(None), Ok(true))
    }
    /// Lines at pairs of turns after the shared positions that both halves went on from, each in its own tree: those of the half that has fewer there.
    /// They count above the pair, but no line of the other half goes on from what they found.
    pub fn twice(&mut self) -> u32 {
        let mut sum = 0;
        for k in (0..self.shared.len()).filter(|k| self.shared[*k].on) {
            let (w, f) = (self.shared[k].w, self.shared[k].f);
            let at = self.shared[k].at.clone();
            for (i, a) in at[0].iter().enumerate() {
                for (j, b) in at[1].iter().enumerate() {
                    let Some(e) = self.waves.kid(w, i, j) else { continue };
                    let Some(g) = self.flow.kid(f, (*a as u32) << 16 | *b as u32, false) else { continue };
                    if self.shared.iter().any(|p| p.on && p.f == g) { continue; }
                    let s = self.waves.sea.store();
                    sum += s.nodes[s.kids[e].id as usize - 1].n.min(self.flow.chip.tree().0[g as usize].n);
                }
            }
        }
        sum
    }
    /// (`Waves::ponder`: the waves do that alone)
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        if self.late { return Ok(None); }
        self.waves.ponder(me, ours, lines, until, ahead)
    }
    /// Lines from the root `lead.root` until `lines` more have their result or `until` is past; `ahead` waves out at once. One core drives both
    /// halves: it goes down its own tree, looks after every few lines whether a wave is back, and sends the next one. When the halves are to
    /// tell each other no more waves go, and the last ones come back while it goes on. Returns how many lines it was.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: &Lead) -> Result<u32, Lost> {
        if self.waves.lost() || self.flow.lost() { return Err(Lost); }
        if !self.waves.wait(until)? { return Ok(0); }
        let (t0, from) = (Instant::now(), self.waves.visits());
        let told = self.waves.told();
        let whole = until.map_or(self.how.think, |u| u.saturating_duration_since(t0).as_secs_f64());
        let slices = if self.how.slices > 0 { self.how.slices as f64 } else { (whole / SLICE).max(LEAST) };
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
        let (mut k, mut next, mut went, mut paid) = (1u32, 0.0, Instant::now(), self.flow.batches);
        self.brings = f64::INFINITY;
        // (when the last wave went, and how many had by then)
        let (mut last, mut gone) = (t0, self.waves.waves);
        let (noted, mut idle) = (notes::now(), 0.0);
        // (the lines of a half are those that it brought itself: a pick for the other one counts at the root until they have told each other)
        let (own, mut told_at) = ([self.waves.own_lines(), self.flow.told().0.lines], 0.0);
        loop {
            let now = Instant::now();
            if until.is_some_and(|u| now >= u) || self.waves.own_lines().wrapping_sub(own[0]) + self.flow.told().0.lines.wrapping_sub(own[1]) >= lines { break; }
            let t = now.duration_since(t0).as_secs_f64();
            let done = self.waves.own_lines().wrapping_sub(own[0]) + self.flow.told().0.lines.wrapping_sub(own[1]);
            self.waves.dare((t / whole).max(done as f64 / lines as f64));
            let hold = t >= next || self.waves.full() || self.grew();
            let cost = self.waves.costs();
            let worse = self.how.thin * cost / self.brings.max(1.0);
            let thin = worse > 1.0 && self.brings < self.how.few * self.waves.wide() as f64;
            let rests = thin && now < last + Duration::from_secs_f64(cost * (1.0 + self.how.pause * (worse - 1.0).min(30.0)));
            let out = self.waves.turn(until, if rests { 0 } else if thin { 1 } else { ahead }, hold)?;
            if self.waves.waves != gone { (last, gone) = (now, self.waves.waves); }
            if hold && out == 0 {
                if self.waves.full() {
                    self.did.moved += 1;
                    if !self.gather() { break; }
                }
                self.waves.lead(Some(lead));
                // (the first ones come sooner after one another: who does what is found then)
                while next <= t && (k as f64) < 1e6 {
                    next = whole * (k as f64 / slices).powf(1.5);
                    k += 1;
                }
                self.next = ((next - t) / (t - told_at).max(1e-6)).clamp(0.1, 10.0);
                told_at = t;
                let (a, told) = (Instant::now(), notes::now());
                self.exchange();
                notes::note(notes::TOLD, [0; 4], told);
                self.did.took += a.elapsed().as_secs_f64();
                went = Instant::now();
                continue;
            }
            // (beside others its batches wait as the waves do while the two have had their part of the GPU's time)
            let (part, may) = self.waves.may();
            self.pays |= part != Part::WHOLE;
            if self.pays && self.flow.batches != paid {
                paid = self.flow.batches;
                self.waves.pays(self.flow.chip.spent());
            }
            let some = self.flow.turn(if may { self.how.out } else { 0 })?.is_some();
            if noted > 0.0 && some == (idle > 0.0) {
                if some { notes::note(notes::IDLE, [0; 4], idle); }
                idle = if some { 0.0 } else { notes::now() };
            }
            if some {
                went = now;
            } else if now.duration_since(went).as_secs_f64() > 0.1 {
                // (nothing came for a long time: whether the GPU is silent is found by who waits for it)
                if !self.waves.wait(until)? { break; }
                self.flow.pause(until)?;
                went = Instant::now();
            } else {
                std::hint::spin_loop();
            }
        }
        self.end(until)?;
        notes::note(notes::SEARCH, [ahead as u32, self.how.out as u32, 0, 0], noted);
        Ok((self.visits()).saturating_sub(from))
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
    /// (`Waves::recover`, and `Flow::recover`)
    pub fn recover(&mut self) -> bool {
        if self.lost() { self.here = None; }
        let (a, b) = (!self.waves.lost() || self.waves.recover(), !self.flow.lost() || self.flow.recover());
        a && b
    }

    /// For tests, with nothing out: whether each half has the same counts at the positions they share, and those fit the others in both trees.
    /// How many lines the core had after the root that the waves know nothing of.
    pub fn agree(&mut self) -> Result<u32, String> {
        self.waves.adds_up()?;
        if self.here.is_none() || !self.shared[0].on { return Ok(0); }
        for k in 0..self.shared.len() { self.find_anew(k); }
        let (at, n) = (self.flow.root_at(), self.flow.told().1);
        let t = self.flow.chip.tree();
        crate::tree::adds_up(&t.0[..n], t.2, at)?;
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
    /// many picks as it does in that, `rate` a millisecond. One that is not its own costs it `JointHow::less` as much.
    pub fn as_if(&mut self, slices: u32, rate: f64, ahead: usize, lead: Option<&Lead>) -> Result<(), Lost> {
        let whole = self.waves.toll.expect("what a wave costs")[2];
        let time = |s: &Joint<C, S>| s.waves.toll.unwrap()[3];
        // (the first exchanges are sooner after one another: who does what is found then)
        let (mut k, mut told_at, mut left) = (1, 0.0, 0.0);
        let when = |k: u32| whole * (k as f64 / slices as f64).powf(1.5);
        while time(self) < whole {
            // a wave, and what the core does in its time
            let from = time(self);
            self.waves.dare(from / whole);
            self.waves.toll.as_mut().unwrap()[2] = from + 1e-9;
            self.waves.run(u32::MAX, None, 1, lead)?;
            if self.waves.full() {
                self.did.moved += 1;
                if !self.gather() { break; }
            }
            let now = time(self);
            left += rate * (now - from);
            let (mut lines, mut far) = (self.flow.told().0.lines, 0);
            while left > 0.0 {
                let went = self.flow.turn(ahead)?;
                let (n, a) = (self.flow.told().0.lines, self.flow.far());
                left -= (n - lines) as f64 + self.how.less * (a - far) as f64;
                (lines, far) = (n, a);
                if went.is_none() && self.flow.told().2 == 0 { break; }
            }
            if now >= when(k) || self.grew() {
                while when(k) <= now { k += 1; }
                self.next = ((when(k) - now) / (now - told_at).max(1e-6)).clamp(0.1, 10.0);
                told_at = now;
                self.exchange();
            }
        }
        self.waves.toll.as_mut().unwrap()[2] = whole;
        self.end(None).map(|_| ())
    }
}
