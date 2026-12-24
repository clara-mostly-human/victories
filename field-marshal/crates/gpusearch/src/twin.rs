//! One search with the whole chip, where nobody waits for anybody: the GPU has a tree of its own from the root down, in waves (`wave.rs`), and the core has another one
//! (`flow.rs`), whose batches the Neural Engine and the slow cores do (`cores.rs`) or the GPU in between. Some twenty times in a search each adds what it knows of the positions near the
//! root to what the other one knows (`tops.rs`), so both choose their turns there by the lines of both.
//!
//! (`joint.rs` has one tree for both, and pieces of it change hands as it grows. On late positions of Dec 23, at equal lines and with trees that were kept, the turn that
//! each played was worse by its own count than another one by .0001 a move for the waves alone and .0004 for the core's kind of search, but by .002 to .05 for the two
//! halves of one tree: a turn is worth the average of its lines, and those of one answer come and go with the piece that it leads to. It lost 9 to 20 with 2.5 times the lines.)

use std::time::Instant;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};

use crate::flow::{Chip, Flow, Lead, Lost, Not};
use crate::rank::{self, Leaves};
use crate::tops::{self, Tops, TopsHow};
use crate::wave::{Sea, Waves};

/// The waves' part of a search that ends after so many lines.
const WAVES: f64 = 0.75;

pub struct Twin<C: Chip, S: Sea> {
    pub waves: Waves<S>,
    pub flow: Flow<C>,
    /// the core's batches out at once
    pub out: usize,
    /// how far the thread that hands the waves over leaves the fast cores to others: it mostly waits
    pub leaves: Leaves,
    /// the map, and whether each tree stands at the root
    map: usize,
    has: [bool; 2],
    /// the lines each did in the last search
    pub did: [u32; 2],
}

impl<C: Chip, S: Sea + Send> Twin<C, S> {
    /// `how`: when they tell each other what they know. None: their lines are only added up at the root when the search is over.
    pub fn new(mut flow: Flow<C>, mut waves: Waves<S>, out: usize, how: Option<TopsHow>) -> Twin<C, S> {
        if let Some([a, b]) = how.map(Tops::both) { (waves.tops, flow.tops) = (Some(Box::new(a)), Some(Box::new(b))); }
        Twin { waves, flow, out, leaves: 0, map: 0, has: [false; 2], did: [0; 2] }
    }
    /// The waves on a thread of their own, the core's half on this one.
    fn both<R: Send, Q>(&mut self, waves: impl FnOnce(&mut Waves<S>) -> R + Send, flow: impl FnOnce(&mut Flow<C>) -> Q) -> (R, Q) {
        let (w, f, leaves) = (&mut self.waves, &mut self.flow, self.leaves);
        std::thread::scope(|t| {
            let r = t.spawn(move || {
                let _spare = rank::spare(leaves);
                waves(w)
            });
            let q = flow(f);
            (r.join().unwrap_or_else(|e| std::panic::resume_unwind(e)), q)
        })
    }

    /// Forgets the trees and starts them at `s` (`Waves::plant_by`). One is enough to go on with.
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        self.map = map;
        let r = self.both(|w| { w.recover(); w.plant_by(map, s, cfg, until) }, |f| { f.recover(); f.plant_by(map, s, cfg, until) });
        self.has = [r.0.is_ok(), r.1.is_ok()];
        self.goes(None);
        if self.has[0] { Ok(()) } else { r.1 }
    }
    /// The position the game came to becomes the root of both (`Waves::advance_to`). One that has nothing there starts anew when the next search begins. false: neither has.
    pub fn advance_to(&mut self, e: &Engine, old: &State, now: &State, cfg: &PvConfig) -> bool {
        self.has = [self.has[0] && self.waves.at_rest(), self.has[1] && self.flow.at_rest()];
        let way = if self.has[0] { tops::way(&mut self.waves, e, old, now) } else { None };
        let way = way.or_else(|| if self.has[1] { tops::way(&mut self.flow, e, old, now) } else { None });
        way.is_some_and(|turns| self.advance(&turns, cfg))
    }
    /// Both know the same at the end, whoever ended first.
    fn level(&mut self) {
        if self.has == [true; 2] {
            self.flow.tell(true);
            self.waves.tell(true);
            self.flow.tell(true);
        }
    }
    /// Both trees go on from this root and tell each other: they have the same numbers there.
    pub fn agree(&self) -> bool { self.has == [true; 2] && self.waves.tops.is_some() }
    fn goes(&mut self, turns: Option<[RawTurn; 2]>) {
        if let (Some(a), Some(b)) = (&mut self.waves.tops, &mut self.flow.tops) { Tops::go(&mut [a, b], turns); }
    }
    /// The same when the turns are known that led there.
    pub fn advance(&mut self, turns: &[RawTurn; 2], cfg: &PvConfig) -> bool {
        self.has = [self.has[0] && self.waves.advance(turns, cfg), self.has[1] && self.flow.advance(turns, cfg)];
        self.goes(Some(*turns));
        self.level();
        self.has != [false; 2]
    }
    /// Where attacks at a fighter out of sight are aimed from now on.
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) {
        self.waves.aim(s, cfg);
        self.flow.aim(s, cfg);
    }

    /// Lines from the root `lead.root` until both did `lines` more or `until` is past; `ahead` waves out at once. Returns how many it was. It is lost only when both are.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: &Lead) -> Result<u32, Lost> {
        let waves = if lines == u32::MAX { lines } else { (lines as f64 * WAVES) as u32 };
        self.run_each([waves, if lines == u32::MAX { lines } else { lines - waves }], until, ahead, lead)
    }
    /// ... until the waves did `lines[0]` more and the core `lines[1]`.
    pub fn run_each(&mut self, lines: [u32; 2], until: Option<Instant>, ahead: usize, lead: &Lead) -> Result<u32, Lost> {
        let (map, has, out, in_step) = (self.map, self.has, self.out, until.is_none());
        if let Some(t) = &mut self.waves.tops { t.line_up(); }
        let r = self.both(
            |w| {
                if !has[0] {
                    if !(w.recover() && w.plant_by(map, lead.root, lead.cfg, until).is_ok()) {
                        if let Some(t) = &mut w.tops { t.leave(); }
                        return Err(Lost);
                    }
                    if let Some(t) = &mut w.tops { t.anew(); }
                }
                let from = w.told().lines;
                if let Some(t) = &mut w.tops { t.begin(from, lines[0], until, in_step); }
                let r = w.run(lines[0], until, ahead, Some(lead));
                if r.is_ok() { w.tell(true); } else if let Some(t) = &mut w.tops { t.leave(); }
                r
            },
            |f| {
                if !has[1] {
                    if !(f.recover() && f.plant_by(map, lead.root, lead.cfg, until).is_ok()) {
                        if let Some(t) = &mut f.tops { t.leave(); }
                        return Err(Lost);
                    }
                    if let Some(t) = &mut f.tops { t.anew(); }
                }
                let from = f.told().0.lines;
                if let Some(t) = &mut f.tops { t.begin(from, lines[1], until, in_step); }
                let r = f.run(lines[1], until, out, Some(lead));
                if r.is_ok() { f.tell(true); } else if let Some(t) = &mut f.tops { t.leave(); }
                r
            },
        );
        self.has = [r.0.is_ok(), r.1.is_ok()];
        self.did = [r.0.unwrap_or(0), r.1.unwrap_or(0)];
        self.level();
        if self.has == [false; 2] { Err(Lost) } else { Ok(self.did[0] + self.did[1]) }
    }
    /// In the wait for the next move, with turn `ours` of fighter `me` for every line (`Waves::ponder`). None: that turn is not one of the root's.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        let (has, out) = (self.has, self.out);
        let in_step = until.is_none();
        if let Some(t) = &mut self.waves.tops { t.line_up(); }
        let r = self.both(
            |w| {
                if !has[0] { return Ok(None); }
                let from = w.told().lines;
                if let Some(t) = &mut w.tops { t.begin(from, lines, until, in_step && has[1]); }
                let r = w.ponder(me, ours, lines, until, ahead);
                if let Some(t) = &mut w.tops { t.leave(); }
                r
            },
            |f| {
                if !has[1] { return Ok(None); }
                let from = f.told().0.lines;
                if let Some(t) = &mut f.tops { t.begin(from, lines, until, in_step && has[0]); }
                let r = f.ponder(me, ours, lines, until, out);
                if let Some(t) = &mut f.tops { t.leave(); }
                r
            },
        );
        self.has = [has[0] && r.0.is_ok(), has[1] && r.1.is_ok()];
        self.level();
        match (r.0, r.1) {
            (Err(Lost), Err(Lost)) => Err(Lost),
            (a, b) => Ok(match (a.unwrap_or(None), b.unwrap_or(None)) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)),
            }),
        }
    }

    /// Lines that went through the roots.
    pub fn visits(&mut self) -> u32 { if self.agree() { return self.waves.visits(); } (if self.has[0] { self.waves.visits() } else { 0 }) + if self.has[1] { self.flow.visits() } else { 0 } }
    /// Each fighter's turns at the root with the lines of both and their mean result.
    pub fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] {
        if self.agree() { return self.waves.root(); }
        let mut all: [Vec<(RawTurn, u32, f32)>; 2] = Default::default();
        let of = [if self.has[0] { self.waves.root() } else { Default::default() }, if self.has[1] { self.flow.root() } else { Default::default() }];
        for (x, l) in of.into_iter().flat_map(|l| l.into_iter().enumerate()) {
            for t in l {
                match all[x].iter_mut().find(|a| a.0 == t.0) {
                    Some(a) => {
                        let n = a.1 + t.1;
                        if n > 0 { a.2 = ((a.1 as f64 * a.2 as f64 + t.1 as f64 * t.2 as f64) / n as f64) as f32; }
                        a.1 = n;
                    }
                    None => all[x].push(t),
                }
            }
        }
        all
    }
    /// The lines each turn at the root earned.
    pub fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] {
        if self.agree() { return self.waves.earned(cfg); }
        let mut all: [Vec<(RawTurn, f32)>; 2] = Default::default();
        let of = [if self.has[0] { self.waves.earned(cfg) } else { Default::default() }, if self.has[1] { self.flow.earned(cfg) } else { Default::default() }];
        for (x, l) in of.into_iter().flat_map(|l| l.into_iter().enumerate()) {
            for t in l {
                match all[x].iter_mut().find(|a| a.0 == t.0) {
                    Some(a) => a.1 += t.1,
                    None => all[x].push(t),
                }
            }
        }
        all
    }
    /// The root's value for fighter 0.
    pub fn value(&mut self) -> f32 {
        let of = [if self.has[0] { (self.waves.visits() as f64 + 1.0, self.waves.value() as f64) } else { (0.0, 0.0) }, if self.has[1] { (self.flow.visits() as f64 + 1.0, self.flow.value() as f64) } else { (0.0, 0.0) }];
        ((of[0].0 * of[0].1 + of[1].0 * of[1].1) / (of[0].0 + of[1].0).max(1.0)) as f32
    }
    /// No tree can be used until `recover`.
    pub fn lost(&self) -> bool { self.waves.lost() && self.flow.lost() }
    /// Whether what it says of the root can be true: a tree that can't doesn't count any more.
    pub fn sound(&mut self) -> bool {
        self.has = [self.has[0] && self.waves.sound(), self.has[1] && self.flow.sound()];
        self.has != [false; 2]
    }
    /// (`Waves::recover`, and `Flow::recover`)
    pub fn recover(&mut self) -> bool { self.waves.recover() | self.flow.recover() }
}
