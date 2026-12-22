//! The exact solver beside the learned search (`store_guide`), Mike's design of Dec 22: the solver
//! settles the near ticks for both fighters, and the search spends its lines only on the turns
//! that are as good as the best or nearly so, so that they get further ahead. The network judges
//! beyond the solved ticks, and between turns the solver finds equal.
//!
//! The search runs from the start of the move and is told more as the solver gets on
//! (`pvsearch::Guide`):
//! - the position itself, solved over 3, 4, 5 ticks: after each depth both lists are cut down to
//!   the turns that give up no more than `store_guide_hp`. When the time does not do for the
//!   deepest, the depth reached holds;
//! - every new position inside the tree is looked up in the store, and held to the solved turns
//!   where the store has it;
//! - the positions that many lines pass through, up to four ticks ahead, are solved here, over the
//!   ticks that are left of those the root is solved for: with `How::line` what both play there is
//!   then settled, else the turns are cut down as at the root, over three ticks at least.

use crate::solved::{Book, Choice, Found, View};
use crate::storeplay::solver::{self, Judged, Live};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{same_position, shares, Guide, Keep, Look, PvConfig, Recall, Told};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// Positions further ahead than this are only looked up.
const SOLVED_AHEAD: u32 = 4;
/// Fewest ticks a position is solved for.
const LEAST: u32 = 3;
/// Most time one position inside the tree may take, in seconds.
const EACH: f64 = 0.1;

/// The root cut down after one more tick was solved.
#[derive(Clone, Debug)]
pub struct Stage {
    pub ticks: u32,
    pub worth: f64,
    /// ms since the start of the move at which the search was told
    pub at: f64,
    /// ours and theirs: turns asked about, turns left (with those that were not in the list)
    pub of: [usize; 2],
    pub left: [usize; 2],
}

/// What the solver did beside one search.
#[derive(Clone, Default, Debug)]
pub struct Said {
    pub root: Vec<Stage>,
    /// positions inside the tree solved here, by ticks ahead (the last: that many and more)
    pub solved: [u32; 16],
    /// turns asked about and left at the positions solved here, both sides together
    pub inside: [u32; 2],
    /// the position on the board as it was solved, tick by tick
    pub settled: Vec<crate::gather::Settled>,
}

/// A position waiting to be solved.
struct Waiting {
    ticks: u32,
    lines: u32,
    at: Arc<State>,
    lists: [Vec<RawTurn>; 2],
    /// the deepest it has been solved for, and the word on it then
    done: Option<(u32, [Judged; 2])>,
}

struct Shared {
    guide: Arc<Guide>,
    view: Option<View<'static>>,
    waiting: Mutex<HashMap<u32, Waiting>>,
    said: Mutex<Said>,
}

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Beside {
    pub guide: Arc<Guide>,
    shared: Arc<Shared>,
}

impl Beside {
    /// What it did so far.
    pub fn said(&self) -> Said {
        held(&self.shared.said).clone()
    }
}

/// How a solver beside the search works.
#[derive(Clone)]
pub struct How {
    /// threads it takes
    pub threads: usize,
    /// ticks the root is solved for, and up to which both play as solved with `line`
    pub ticks: u32,
    /// the root alone goes on beyond them, up to this many, when it gets to `ticks` within a
    /// quarter of the time
    pub further: u32,
    /// hp a turn may give up and still be searched
    pub margin: f64,
    /// lines a position inside the tree needs to be asked about
    pub least: u32,
    /// after each pair of turns the root is left with, the ticks up to `ticks` are played as they
    /// are solved, by both: the mix, or where one turn is enough the network's favourites among
    /// those that make sure of the worth, up to this many, by the network's shares. With 1 the search branches
    /// at the root and then only past the solved ticks; 0: the turns are only cut down.
    pub line: u32,
    /// the solver's hp leaves out the bursts that land after the ticks it solves: a turn may give up as much
    /// more as they can do, and a position with one in the air is not played as solved
    pub ahead: bool,
    /// the turns the store leaves us at the root, all equally good
    pub among: Option<Vec<RawTurn>>,
    /// what earlier searches found, to start from (`searched`)
    pub shelf: Option<&'static crate::searched::Searched>,
    pub started: Instant,
    pub end: Instant,
}

/// Starts the solver on `s`, seen by fighter `me`, on threads of its own. They end by themselves
/// when the time is up; nobody waits for them.
pub fn start(e: &Engine, s: &State, me: usize, book: Option<&'static Book>, net: &'static PvNet, cfg: PvConfig, how: How) -> Beside {
    let e = solver::lasting(e);
    let view = book.map(|b| b.view(e));
    let look = view.clone().map(|view| {
        Box::new(move |s: &State| {
            let found = view.find_both(s);
            let ticks = found.iter().flatten().map(|f| f.depth).max()?;
            Some((ticks, found.map(stored)))
        }) as Look
    });
    let mut guide = Guide::new(how.least, SOLVED_AHEAD.min(how.ticks.saturating_sub(1)), look);
    guide.recall = how.shelf.map(|l| Box::new(|s: &State| l.find(s)) as Recall);
    let guide = Arc::new(guide);
    let shared = Arc::new(Shared { guide: guide.clone(), view, waiting: Default::default(), said: Default::default() });
    for n in 0..how.threads.max(1) {
        let (sh, s, how) = (shared.clone(), *s, how.clone());
        std::thread::spawn(move || work(e, s, me, (net, cfg), how, &sh, n == 0));
    }
    Beside { guide, shared }
}

/// Seconds left.
fn left(how: &How) -> f64 {
    how.end.saturating_duration_since(Instant::now()).as_secs_f64()
}

fn work(e: &'static Engine, s: State, me: usize, by: (&'static PvNet, PvConfig), how: How, sh: &Shared, root: bool) {
    let new = |s: &State| Live::new(e, s, me, left(&how), None, false);
    let mut top = root.then(|| Top { live: new(&s), depth: 0, worth: 0.0, seen: 0, before: None, over: false });
    let mut live = new(&s);
    while left(&how) > 0.001 {
        let mut moved = false;
        if let Some(t) = &mut top {
            moved |= t.step(sh, &how, me);
        }
        if top.as_ref().is_none_or(|t| t.over) {
            moved |= inside(e, me, &by, sh, &how, &mut live);
            if live.stopped() && left(&how) > 0.001 {
                // (its time for one position was up, or its tables are full)
                live.go_on(left(&how));
                if live.full() {
                    live = new(&s);
                }
            }
        }
        if !moved {
            std::thread::sleep(Duration::from_micros(50));
        }
    }
}

/// The root's part.
struct Top {
    live: Live,
    depth: u32,
    worth: f64,
    /// the number of the root's list last asked about
    seen: u32,
    before: Option<[Judged; 2]>,
    /// solved as deep as it goes
    over: bool,
}

impl Top {
    /// The next thing to do for the root; false when there is nothing.
    fn step(&mut self, sh: &Shared, how: &How, me: usize) -> bool {
        let grown = sh.guide.root(self.seen);
        if self.over || self.depth >= LEAST && grown.is_some() {
            // the list has grown since: the same depth again (what is known of its turns stays)
            let Some((n, l)) = grown.filter(|_| self.depth >= LEAST) else { return false };
            let ok = self.tell(sh, how, me, n, l);
            return ok;
        }
        let d = self.depth + 1;
        let Some(v) = self.live.worth(d) else {
            self.over = true;
            return true;
        };
        (self.depth, self.worth) = (d, v);
        if let Some(mix) = self.live.best(d) {
            held(&sh.said).settled.push((d, v, mix));
        }
        let quick = left(how) > 0.75 * (how.end - how.started).as_secs_f64();
        self.over = d >= how.ticks.max(how.further) || d >= how.ticks && !quick;
        if d >= LEAST {
            // (the search makes its first list within a millisecond or two)
            while left(how) > 0.0 {
                if let Some((n, l)) = sh.guide.root(0) {
                    if !self.tell(sh, how, me, n, l) {
                        self.over = true;
                    }
                    break;
                }
                std::thread::sleep(Duration::from_micros(50));
            }
        }
        true
    }

    fn tell(&mut self, sh: &Shared, how: &How, me: usize, n: u32, l: [Vec<RawTurn>; 2]) -> bool {
        self.live.go_on(left(how));
        // (the search's lists are by fighter, the solver's ours first)
        let lists = [&l[me][..], &l[1 - me][..]];
        let Some(j) = self.live.judge(self.depth, self.worth, lists, how.margin, how.ahead, self.before.as_ref()) else { return false };
        self.seen = n;
        let mut word = told(0, self.depth, &j, me);
        if let Some(a) = &how.among {
            word.keep[me] = Keep::Among(a.clone());
        }
        sh.guide.tell(word);
        held(&sh.said).root.push(Stage {
            ticks: self.depth,
            worth: self.worth,
            at: how.started.elapsed().as_secs_f64() * 1e3,
            of: [0, 1].map(|z| lists[z].len()),
            left: [0, 1].map(|z| j[z].open.iter().filter(|o| **o).count() + j[z].more.len()),
        });
        self.before = Some(j);
        true
    }
}

fn told(node: u32, ticks: u32, j: &[Judged; 2], me: usize) -> Told {
    let of = |f: usize| &j[(f != me) as usize];
    Told { node, ticks, keep: [0, 1].map(|f| Keep::Open(of(f).open.clone(), of(f).more.clone())), further: Vec::new() }
}

/// The position inside the tree that most lines pass through is solved a step deeper. False when there was nothing to do.
fn inside(e: &Engine, me: usize, by: &(&PvNet, PvConfig), sh: &Shared, how: &How, live: &mut Live) -> bool {
    let mut moved = false;
    for a in sh.guide.asks() {
        moved = true;
        let Some((at, lists)) = a.at else {
            if let Some(w) = held(&sh.waiting).get_mut(&a.node) {
                w.lines = a.lines;
            }
            continue;
        };
        // (with the answers `find_both` cannot tell of)
        let found = sh.view.as_ref().map_or([None, None], |v| v.find_both_all(&at));
        if let Some(ticks) = found.iter().flatten().map(|f| f.depth).max() {
            sh.guide.tell(Told { node: a.node, ticks, keep: found.map(stored), further: Vec::new() });
            continue;
        }
        held(&sh.waiting).insert(a.node, Waiting { ticks: a.ticks, lines: a.lines, at, lists, done: None });
    }
    let to = |w: &Waiting| how.ticks.saturating_sub(w.ticks).max(LEAST);
    // (one that has been solved a step already comes after those that have not, unless many more lines pass there)
    let next = {
        let mut l = held(&sh.waiting);
        let best = l.iter().max_by_key(|(_, w)| if w.done.is_some() { w.lines / 8 } else { w.lines }).map(|(n, _)| *n);
        best.and_then(|n| l.remove(&n).map(|w| (n, w)))
    };
    let Some((node, mut w)) = next else { return moved };
    if how.line > 0 && !(how.ahead && solver::landing(&w.at, solved_for(how, w.ticks)) > 0) {
        live.go_on(left(how).min(EACH));
        if let Some((keep, further)) = line(e, me, by, how, live, &w.at, w.ticks) {
            let mut s = held(&sh.said);
            s.solved[(w.ticks as usize).min(15)] += 1;
            (1..=further.len()).for_each(|k| s.solved[(w.ticks as usize + k).min(15)] += 1);
            drop(s);
            sh.guide.tell(Told { node, ticks: 1, keep, further });
        }
        return true;
    }
    let d = w.done.as_ref().map_or(LEAST, |k| k.0 + 1).min(to(&w));
    live.turn_to(&w.at);
    live.go_on(left(how).min(EACH));
    let Some(v) = live.worth(d) else { return true };
    let Some(j) = live.judge(d, v, [&w.lists[me], &w.lists[1 - me]], how.margin, how.ahead, w.done.as_ref().map(|k| &k.1)) else { return true };
    sh.guide.tell(told(node, d, &j, me));
    {
        let mut s = held(&sh.said);
        if w.done.is_none() {
            s.solved[(w.ticks as usize).min(15)] += 1;
            for z in 0..2 {
                s.inside[0] += j[z].open.len() as u32;
                s.inside[1] += (j[z].open.iter().filter(|o| **o).count() + j[z].more.len()) as u32;
            }
        }
    }
    if d < to(&w) {
        w.done = Some((d, j));
        held(&sh.waiting).insert(node, w);
    }
    true
}

/// Ticks a position `ticks` below the root is solved for on a line.
fn solved_for(how: &How, ticks: u32) -> u32 {
    how.ticks.saturating_sub(ticks).clamp(1, LEAST)
}

/// How many of the network's favourites are tried at a position of a line.
const TRIED: usize = 4;

/// The solved way on from `s`, `ticks` below the root, to the end of the ticks solved: what both play
/// there, and at each position after it.
#[allow(clippy::type_complexity)]
fn line(e: &Engine, me: usize, by: &(&PvNet, PvConfig), how: &How, live: &mut Live, s: &State, ticks: u32) -> Option<([Keep; 2], Vec<(u64, [Keep; 2])>)> {
    let mut first = None;
    let mut further = Vec::new();
    let mut s = *s;
    for k in ticks..how.ticks {
        if s.result.is_some() {
            break;
        }
        let d = solved_for(how, k);
        if how.ahead && solver::landing(&s, d) > 0 {
            break;
        }
        live.turn_to(&s);
        let Some(v) = live.worth(d) else { break };
        let Some(best) = live.best(d) else { break };
        let l = shares(e, by.0, &by.1, &s);
        let play: [Vec<(RawTurn, f32)>; 2] = [0, 1].map(|f| {
            let mix = &best[(f != me) as usize];
            if mix.len() > 1 {
                return mix.clone();
            }
            let mut l = l[f].clone();
            l.sort_by(|a, b| b.1.total_cmp(&a.1));
            let good: Vec<(RawTurn, f32)> = l.iter().take(TRIED).filter(|t| t.0 == mix[0].0 || live.makes_sure(f, t.0, d, v) == Some(true)).take(how.line as usize).copied().collect();
            if good.is_empty() { vec![(mix[0].0, 1.0)] } else { good }
        });
        // on down the likeliest pair
        let top = [0, 1].map(|f| play[f].iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0);
        let keep = play.map(Keep::Only);
        if live.stopped() {
            break;
        }
        match first {
            None => first = Some(keep),
            Some(_) => further.push((same_position(&s), keep)),
        }
        e.step(&mut s, &top);
    }
    first.map(|f| (f, further))
}

/// A stored answer as a word on a fighter's turns: the solved ones, and those known to be equal.
fn stored(f: Option<Found>) -> Keep {
    let Some(f) = f else { return Keep::All };
    let mut good: Vec<RawTurn> = match f.choice() {
        Choice::Free { .. } => return Keep::All,
        Choice::Among(l) => l,
        Choice::Drawn => return Keep::Only(f.mix),
    };
    for m in &f.mix {
        if !good.contains(&m.0) {
            good.push(m.0);
        }
    }
    Keep::Among(good)
}
