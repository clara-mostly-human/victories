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
use crate::worked::Saver;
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
    /// our turns that stand only as the answer to a turn of the other, by the last word: the search has to know of them, or that turn
    /// looks better than it is, but they give up more than the margin themselves and are not to be played
    pub only: Vec<RawTurn>,
    /// with the opponent out of sight: what each of our turns gives up more than the best one over the guesses, at least, by the last word
    pub gives: Vec<(RawTurn, f64)>,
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
    /// with the opponent out of sight: how closely is found out what a turn gives up (0: by margins). By margins one that gives up
    /// one and a half may stand, as the best turn is known only to give up less than one.
    pub fine: f64,
    /// the same, with `twice`: over this many ticks the costs count by themselves, not only when a tick less says so too (0: never).
    /// Over three they are often gone a tick later, over four seldom, and the fifth is not always reached in time.
    pub alone: u32,
    /// and so do they over every number of ticks from there on: what comes up only in the fifth tick counts too
    pub alone_on: bool,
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
    /// past four ticks only the root's turns that lines go through are asked about, those with most lines first,
    /// so that the solver gets deeper
    pub busy: bool,
    /// a turn is refused only when it costs more than the margin over the last two numbers of ticks solved, each asked anew. (What a
    /// turn costs over 3 or 4 ticks is often gone a tick later: a pad is reached or a shot lands only then.)
    pub twice: bool,
    /// only our own turns are refused, never the opponent's: hp over a few ticks says nothing of a pad it walks to
    pub own: bool,
    /// how much what a position is worth beyond the solved ticks counts beside their hp (`endworth`; 0: not at all): a turn that leaves
    /// more may give up as much more
    pub ends: f64,
    /// the turns the store leaves us at the root, all equally good
    pub among: Option<Vec<RawTurn>>,
    /// what earlier searches found, to start from (`searched`)
    pub shelf: Option<&'static crate::searched::Searched>,
    /// where all that is settled goes
    pub saver: Option<Saver>,
    pub started: Instant,
    pub end: Instant,
}

impl How {
    fn step(&self) -> f64 {
        if self.fine > 0.0 { self.fine.min(self.margin) } else { self.margin }
    }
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

/// The position without the note of what a fighter last saw when (`State::since`): the solver has no use for it, and the engine
/// keeps it up to date in every step it plays.
fn plain(s: &State) -> State {
    State { since: victris_engine::state::Since::NOBODY, ..*s }
}

/// The same for the positions the board may be in while the opponent is out of sight, likeliest first, each with its likelihood and
/// a search of its own that may begin later. A thread goes round them: all are solved for a tick more before any goes on. With more
/// (`How::threads`) the first has the likeliest to itself and the others share the rest.
/// A turn of ours is refused on all of them alike: when what it gives up on each, by the likelihoods, comes to `How::margin` more
/// than for the best turn. (It may be sure to lose on one position and right on the others.) Until each is solved for `LEAST`
/// ticks nothing is said.
pub fn start_round(e: &Engine, at: &[(State, f32)], me: usize, how: How) -> Vec<Beside> {
    let e = solver::lasting(e);
    let at: Vec<(State, f32)> = at.iter().map(|(s, w)| (plain(s), *w)).collect();
    let shared: Vec<Arc<Shared>> = at.iter().map(|_| Arc::new(Shared { guide: Arc::new(Guide::new(u32::MAX, 0, None)), view: None, waiting: Default::default(), said: Default::default() })).collect();
    let all = Arc::new(Mutex::new(Round { ours: Vec::new(), found: at.iter().map(|_| None).collect() }));
    let threads = how.threads.clamp(1, at.len().max(1));
    for n in 0..threads {
        let of = move |i: &usize| threads == 1 || (*i == 0) == (n == 0) && (n == 0 || (i - 1) % (threads - 1) == n - 1);
        let (sh, at, how, all) = (shared.clone(), at.clone(), how.clone(), all.clone());
        std::thread::spawn(move || round(e, &at, me, &how, &sh, &(0..at.len()).filter(of).collect::<Vec<_>>(), &all));
    }
    shared.into_iter().map(|shared| Beside { guide: shared.guide.clone(), shared }).collect()
}

/// What the threads of `start_round` know together.
struct Round {
    /// our turns in all the searches, in the order they came up
    ours: Vec<RawTurn>,
    /// by position: what each of these turns gives up there, once it was asked about
    found: Vec<Option<Costs>>,
}

/// The last word on one of the positions.
#[derive(Clone, Default)]
struct Costs {
    /// its likelihood, all together 1
    odds: f64,
    depth: u32,
    worth: f64,
    /// the lists of its search that were asked about, ours first; whether it has begun
    lists: [Vec<RawTurn>; 2],
    begun: bool,
    judged: [Judged; 2],
    cost: Vec<[f64; 2]>,
    less: Vec<[f64; 2]>,
}

/// One of the positions of `start_round`.
struct Place {
    live: Live,
    /// which of them
    i: usize,
    odds: f64,
    depth: u32,
    worths: Vec<f64>,
    over: bool,
    /// the number of its search's lists last seen, and those lists, ours first
    seen: u32,
    lists: [Vec<RawTurn>; 2],
    /// what was asked last: how many of our turns (`Round::ours`) and of theirs, for how many ticks, and the answer
    asked: (usize, usize, u32),
    judged: Option<[Judged; 2]>,
    /// what each of our turns gives up at least and at most
    cost: Vec<[f64; 2]>,
    /// `How::twice`: the ticks that was found for, the same over a tick less, theirs that cost more than the margin over both, and
    /// the answers found the first time
    of: u32,
    less: Vec<[f64; 2]>,
    out: [Vec<bool>; 2],
    kept: [Vec<RawTurn>; 2],
}

/// The steps by which it is found out how much a refused turn gives up, in margins.
const STEPS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

fn round(e: &'static Engine, at: &[(State, f32)], me: usize, how: &How, sh: &[Arc<Shared>], mine: &[usize], all: &Mutex<Round>) {
    let sum: f64 = at.iter().map(|a| a.1 as f64).sum::<f64>().max(1e-9);
    let new = |i: &usize| Place { live: Live::new(e, &at[*i].0, me, left(how), None, false).save_to(&how.saver), i: *i, odds: at[*i].1 as f64 / sum, depth: 0, worths: Vec::new(), over: false, seen: 0, lists: Default::default(), asked: (0, 0, 0), judged: None, cost: Vec::new(), of: 0, less: Vec::new(), out: Default::default(), kept: Default::default() };
    let mut places: Vec<Place> = mine.iter().map(new).collect();
    while left(how) > 0.001 {
        // our turns in all the searches so far
        let ours = {
            let mut all = held(all);
            for p in places.iter_mut() {
                if let Some((n, l)) = sh[p.i].guide.root(p.seen) {
                    (p.seen, p.lists) = (n, ours_first(l, me));
                    p.lists[0].iter().for_each(|t| if !all.ours.contains(t) { all.ours.push(*t) });
                }
            }
            all.ours.clone()
        };
        // first what is solved but was not asked about every turn, the likeliest before the others
        let due = |p: &Place| !ours.is_empty() && p.depth >= LEAST && p.asked != (ours.len(), p.lists[1].len(), p.depth);
        if let Some(p) = places.iter_mut().find(|p| due(p)) {
            let asked = (ours.len(), p.lists[1].len(), p.depth);
            if p.judge(&ours, how).is_none() {
                break;
            }
            p.asked = asked;
            let mut all = held(all);
            if let Some(j) = &p.judged {
                // (turns only the solver knows are looked at on every position)
                j[0].more.iter().for_each(|t| if !all.ours.contains(t) { all.ours.push(*t) });
            }
            all.found[p.i] = p.found();
            say_round(&all, how, me, sh);
            continue;
        }
        let Some(p) = places.iter_mut().filter(|p| !p.over).min_by_key(|p| p.depth) else {
            std::thread::sleep(Duration::from_micros(50));
            continue;
        };
        p.live.go_on(left(how));
        let Some(v) = p.live.worth(p.depth + 1) else { break };
        p.depth += 1;
        p.worths.push(v);
        p.over = p.depth >= how.ticks.max(how.further);
    }
}

impl Place {
    /// What each turn gives up here over the ticks solved. None: not finished in time.
    fn judge(&mut self, ours: &[RawTurn], how: &How) -> Option<()> {
        self.live.go_on(left(how));
        let (d, v) = (self.depth, self.worths[self.depth as usize - 1]);
        // (what was found over fewer ticks helps for turns asked about then; the lists only grow)
        let anew = (how.twice && self.judged.is_some()).then(|| again(&self.kept));
        let mut j = self.live.judge(d, v, [ours, &self.lists[1]], how.step(), [&[]; 2], how.ahead, anew.as_ref().or(self.judged.as_ref()))?;
        let cost = costs(&mut self.live, d, v, &j[0], ours, how)?;
        if how.twice {
            if self.judged.is_none() {
                self.kept = [j[0].answers.clone(), j[1].answers.clone()];
            }
            if self.of != d {
                let next = self.of + 1 == d;
                self.less = if next { std::mem::take(&mut self.cost) } else { Vec::new() };
                self.out[1] = if next { std::mem::take(&mut self.out[0]) } else { Vec::new() };
                self.of = d;
            }
            self.out[0] = costly(&j[1], &self.lists[1]);
            spare(&mut j[1], &self.lists[1], &self.out[1]);
        }
        self.cost = cost;
        // (one that came up only now: what it costs over a tick less, as in `Top::tell`)
        let known = self.less.len();
        if how.twice && d > LEAST && known < ours.len() {
            let (l, new) = (self.worths[d as usize - 2], &ours[known..]);
            let less = self.live.judge(d - 1, l, [new, &[]], how.step(), [&[]; 2], how.ahead, Some(&again(&self.kept)));
            if let Some(less) = less.and_then(|j| costs(&mut self.live, d - 1, l, &j[0], new, how)) {
                self.less.extend(less);
            }
        }
        self.judged = Some(j);
        Some(())
    }

    fn found(&self) -> Option<Costs> {
        let judged = self.judged.clone()?;
        Some(Costs { odds: self.odds, depth: self.depth, worth: self.worths[self.depth as usize - 1], lists: self.lists.clone(), begun: self.seen > 0, judged, cost: self.cost.clone(), less: self.less.clone() })
    }
}

impl Costs {
    /// What turn `i` gives up here, at least (`k` 0) or at most. (One that came up since the last question is not known.)
    fn gives(&self, i: usize, k: usize, how: &How) -> f64 {
        let none = [0.0, 100.0];
        let now = self.cost.get(i).unwrap_or(&none)[k];
        // (over two numbers of ticks the lesser counts, and nothing where only one was asked about)
        let alone = self.depth == how.alone || how.alone_on && how.alone > 0 && self.depth > how.alone;
        if how.twice && !alone { now.min(self.less.get(i).map_or(0.0, |c| c[k])) } else { now }
    }
}

/// What each of our `turns` gives up over `d` ticks, at least and at most, by what was found out about them. None: not finished in time.
fn costs(live: &mut Live, d: u32, v: f64, j: &Judged, turns: &[RawTurn], how: &How) -> Option<Vec<[f64; 2]>> {
    // (one that stands only as an answer to a turn of theirs costs more than the margin too)
    let out: Vec<usize> = (0..turns.len()).filter(|i| !j.open[*i] || j.answers.contains(&turns[*i])).collect();
    let ruled: Vec<RawTurn> = out.iter().map(|i| turns[*i]).collect();
    let low = live.at_least(d, v, &ruled, &STEPS.map(|s| s * how.step()), how.ahead)?;
    let best = live.best(d)?;
    let mut cost: Vec<[f64; 2]> = turns.iter().map(|t| if best[0].iter().any(|m| m.0 == *t) { [0.0; 2] } else { [0.0, how.step()] }).collect();
    // (what one leaves more is taken off what it gives up, place by place)
    let less = spared(live, d, 0, &ruled, how.ends);
    for (n, (i, low)) in out.into_iter().zip(low).enumerate() {
        let less = less.get(n).copied().unwrap_or(0.0);
        let next = STEPS.iter().map(|s| s * how.step()).find(|s| *s > low).unwrap_or(100.0);
        cost[i] = [low, next].map(|c| (c - less).max(0.0));
    }
    Some(cost)
}

/// Tells each search which turns stand, once every position was asked about.
fn say_round(all: &Round, how: &How, me: usize, sh: &[Arc<Shared>]) {
    let Some(places) = all.found.iter().map(|f| f.as_ref()).collect::<Option<Vec<&Costs>>>() else { return };
    let ours = &all.ours;
    let sum = |i: usize, k: usize| places.iter().map(|p| p.odds * p.gives(i, k, how)).sum::<f64>();
    let best = (0..ours.len()).map(|i| sum(i, 1)).fold(f64::MAX, f64::min);
    let stands: Vec<bool> = (0..ours.len()).map(|i| sum(i, 0) < best + how.margin - 1e-6).collect();
    let ok = |t: &RawTurn| ours.iter().position(|q| q == t).is_none_or(|i| stands[i]);
    for (p, sh) in places.iter().zip(sh).filter(|(p, _)| p.begun) {
        let j = &p.judged;
        // (the search on this position has to know of the answers to turns of theirs, played or not)
        let look = |t: &RawTurn| ok(t) || j[0].answers.contains(t);
        let us = Keep::Open(p.lists[0].iter().map(look).collect(), j[0].more.iter().filter(|t| look(t)).copied().collect());
        let them = if how.own { Keep::All } else { Keep::Open((0..p.lists[1].len()).map(|i| j[1].open.get(i).copied().unwrap_or(true)).collect(), j[1].more.clone()) };
        let left = [p.lists[0].iter().filter(|t| ok(t)).count(), j[1].open.iter().filter(|o| **o).count() + j[1].more.len()];
        sh.guide.tell(Told { node: 0, ticks: p.depth, keep: if me == 0 { [us, them] } else { [them, us] }, further: Vec::new() });
        held(&sh.said).gives = ours.iter().enumerate().map(|(i, t)| (*t, (sum(i, 0) - best).max(0.0))).collect();
        held(&sh.said).only = j[0].answers.iter().filter(|t| !ok(t)).copied().collect();
        held(&sh.said).root.push(Stage { ticks: p.depth, worth: p.worth, at: how.started.elapsed().as_secs_f64() * 1e3, of: [p.lists[0].len(), p.lists[1].len()], left });
    }
}

/// Seconds left.
fn left(how: &How) -> f64 {
    how.end.saturating_duration_since(Instant::now()).as_secs_f64()
}

fn work(e: &'static Engine, s: State, me: usize, by: (&'static PvNet, PvConfig), how: How, sh: &Shared, root: bool) {
    let new = |s: &State| Live::new(e, s, me, left(&how), None, false).save_to(&how.saver);
    let mut top = root.then(|| Top::new(new(&s)));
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
    /// the worth by ticks, from one tick on
    worths: Vec<f64>,
    /// the number of the root's list last asked about
    seen: u32,
    /// and that list, ours first
    lists: [Vec<RawTurn>; 2],
    /// `How::busy`: the ticks each of its turns was last asked about for
    asked: [Vec<u32>; 2],
    before: Option<[Judged; 2]>,
    /// `How::twice`: the ticks last asked about, which turns cost more than the margin over them, and which over a tick less
    out: (u32, [Vec<bool>; 2], [Vec<bool>; 2]),
    /// and the turns found as answers the first time
    kept: [Vec<RawTurn>; 2],
    /// solved as deep as it goes
    over: bool,
    /// a question about the list was not answered in time
    stuck: bool,
}

/// `How::busy`: up to this many ticks all turns are asked about.
const ALL: u32 = 4;
/// `How::busy`: share of a side's lines from which a turn is asked about before the root is solved deeper.
const SHARE: f32 = 0.04;

impl Top {
    fn new(live: Live) -> Top {
        Top { live, depth: 0, worths: Vec::new(), seen: 0, lists: Default::default(), asked: Default::default(), before: None, out: Default::default(), kept: Default::default(), over: false, stuck: false }
    }

    /// The next thing to do for the root; false when there is nothing.
    fn step(&mut self, sh: &Shared, how: &How, me: usize) -> bool {
        if let Some((n, l)) = (self.depth >= LEAST).then(|| sh.guide.root(self.seen)).flatten() {
            // the list has grown since
            let l = ours_first(l, me);
            if how.busy {
                return self.join(sh, how, me, n, l);
            }
            // (solved as deep as it goes, what comes up since is asked about all the same)
            if self.stuck || self.over && self.depth < how.ticks {
                return false;
            }
            self.stuck = !self.tell(sh, how, me, n, l);
            return !self.stuck;
        }
        if how.busy && self.depth >= ALL {
            if let Some((z, i)) = self.due(sh, me, if self.over { 0.0 } else { SHARE }) {
                return self.ask(sh, how, me, z, i);
            }
        }
        if self.over {
            return false;
        }
        let d = self.depth + 1;
        let Some(v) = self.live.worth(d) else {
            self.over = true;
            return true;
        };
        self.depth = d;
        self.worths.push(v);
        if let Some(mix) = self.live.best(d) {
            held(&sh.said).settled.push((d, v, mix));
        }
        let quick = left(how) > 0.75 * (how.end - how.started).as_secs_f64();
        self.over = d >= how.ticks.max(how.further) || d >= how.ticks && !quick && !how.busy;
        if how.busy && d > ALL {
            self.best_stand(sh, how, me);
        } else if d >= LEAST {
            // (the search makes its first list within a millisecond or two)
            while left(how) > 0.0 {
                if let Some((n, l)) = sh.guide.root(0) {
                    if !self.tell(sh, how, me, n, ours_first(l, me)) {
                        self.over = true;
                    }
                    break;
                }
                std::thread::sleep(Duration::from_micros(50));
            }
        }
        true
    }

    /// Asks about every turn of the lists `l` for the ticks solved, and tells the search.
    fn tell(&mut self, sh: &Shared, how: &How, me: usize, n: u32, l: [Vec<RawTurn>; 2]) -> bool {
        self.live.go_on(left(how));
        let v = self.worths[self.depth as usize - 1];
        let anew = (how.twice && self.before.is_some()).then(|| again(&self.kept));
        let more = [0, 1].map(|z| if how.own && z == 1 { Vec::new() } else { spared(&self.live, self.depth, z, &l[z], how.ends) });
        let Some(mut j) = self.live.judge(self.depth, v, [&l[0], &l[1]], how.margin, [&more[0], &more[1]], how.ahead, anew.as_ref().or(self.before.as_ref())) else { return false };
        if how.twice {
            if self.before.is_none() {
                self.kept = [j[0].answers.clone(), j[1].answers.clone()];
            }
            let out = [0, 1].map(|z| costly(&j[z], &l[z]));
            if self.out.0 != self.depth {
                self.out = (self.depth, Default::default(), if self.out.0 + 1 == self.depth { std::mem::take(&mut self.out.1) } else { Default::default() });
            }
            self.out.1 = out;
            for z in 0..if how.own { 1 } else { 2 } {
                // a turn that came up only now is asked about for a tick less too: else it could not be refused before the next tick is
                // solved, and it comes up because the better known ones are refused
                let known = self.out.2[z].len();
                if self.depth > LEAST && known < l[z].len() {
                    if let Some(less) = self.costs_less(how, z, &l[z][known..]) {
                        self.out.2[z].extend(less);
                    }
                }
            }
            for z in 0..2 {
                spare(&mut j[z], &l[z], &self.out.2[z]);
            }
        }
        self.asked = [0, 1].map(|z| vec![self.depth; l[z].len()]);
        (self.seen, self.lists, self.before) = (n, l, Some(j));
        self.say(sh, how, me, true);
        true
    }

    /// Which of these turns of side `z` cost more than the margin over a tick less than solved. None: not finished in time.
    fn costs_less(&mut self, how: &How, z: usize, turns: &[RawTurn]) -> Option<Vec<bool>> {
        let d = self.depth - 1;
        let more = spared(&self.live, d, z, turns, how.ends);
        let (mut lists, mut mores): ([&[RawTurn]; 2], [&[f64]; 2]) = ([&[]; 2], [&[]; 2]);
        (lists[z], mores[z]) = (turns, &more);
        let j = self.live.judge(d, self.worths[d as usize - 1], lists, how.margin, mores, how.ahead, Some(&again(&self.kept)))?;
        Some(costly(&j[z], turns))
    }

    /// Tells the search what stands. `new`: a tick deeper than the last time.
    fn say(&self, sh: &Shared, how: &How, me: usize, new: bool) {
        let Some(j) = &self.before else { return };
        let mut word = told(0, self.depth, j, me);
        if how.own {
            word.keep[1 - me] = Keep::All;
        }
        if let Some(a) = &how.among {
            word.keep[me] = Keep::Among(a.clone());
        }
        sh.guide.tell(word);
        let left = [0, 1].map(|z| j[z].open.iter().filter(|o| **o).count() + j[z].more.len());
        let mut s = held(&sh.said);
        s.only = j[0].answers.clone();
        if let (false, Some(r)) = (new, s.root.last_mut()) {
            r.left = left;
            return;
        }
        s.root.push(Stage { ticks: self.depth, worth: self.worths[self.depth as usize - 1], at: how.started.elapsed().as_secs_f64() * 1e3, of: [0, 1].map(|z| self.lists[z].len()), left });
    }

    /// The turn standing that most lines go through, among those not asked about for the ticks
    /// solved and with at least `share` of their side's lines.
    fn due(&self, sh: &Shared, me: usize, share: f32) -> Option<(usize, usize)> {
        let j = self.before.as_ref()?;
        let lines = ours_first(sh.guide.lines(), me);
        let mut best = (0.0, None);
        for z in 0..2 {
            let all = lines[z].iter().sum::<u32>().max(1) as f32;
            for (i, n) in lines[z].iter().enumerate().take(self.lists[z].len()) {
                let part = *n as f32 / all;
                // (an answer to a turn of the other stays whatever it costs)
                if part >= share && part > best.0 && j[z].open[i] && self.asked[z][i] < self.depth && !j[z].answers.contains(&self.lists[z][i]) {
                    best = (part, Some((z, i)));
                }
            }
        }
        best.1
    }

    /// Whether turn `t` of side `z` stands over `d` ticks. None: not finished in time.
    fn stands(&mut self, how: &How, z: usize, t: RawTurn, d: u32) -> Option<bool> {
        self.live.go_on(left(how));
        let one = [t];
        let mut lists: [&[RawTurn]; 2] = [&[], &[]];
        lists[z] = &one;
        // (nothing known before, and no answers looked for)
        let blank: [Judged; 2] = Default::default();
        self.live.judge(d, self.worths[d as usize - 1], lists, how.margin, [&[]; 2], how.ahead, Some(&blank)).map(|j| j[z].open[0])
    }

    fn ask(&mut self, sh: &Shared, how: &How, me: usize, z: usize, i: usize) -> bool {
        let Some(ok) = self.stands(how, z, self.lists[z][i], self.depth) else { return false };
        self.asked[z][i] = self.depth;
        if !ok {
            if let Some(j) = &mut self.before {
                j[z].open[i] = false;
            }
            self.say(sh, how, me, false);
        }
        true
    }

    /// Turns that joined the search's lists since: asked about for the fewest ticks, and for more once
    /// lines go through them.
    fn join(&mut self, sh: &Shared, how: &How, me: usize, n: u32, l: [Vec<RawTurn>; 2]) -> bool {
        for z in 0..2 {
            for i in self.lists[z].len()..l[z].len() {
                let Some(ok) = self.stands(how, z, l[z][i], LEAST) else { return false };
                let Some(j) = &mut self.before else { return false };
                // (it may be one the solver brought in itself)
                let known = j[z].more.iter().position(|m| *m == l[z][i]).map(|k| j[z].more.remove(k)).is_some();
                if ok {
                    j[z].answers.retain(|a| *a != l[z][i]);
                }
                j[z].open.push(ok || known);
                self.asked[z].push(LEAST);
            }
        }
        (self.seen, self.lists) = (n, l);
        self.say(sh, how, me, false);
        true
    }

    /// After a tick more was solved: the best mixes of both stand, whatever was found over fewer ticks.
    fn best_stand(&mut self, sh: &Shared, how: &How, me: usize) {
        if let (Some(mix), Some(j)) = (self.live.best(self.depth), &mut self.before) {
            for z in 0..2 {
                for (t, _) in &mix[z] {
                    match self.lists[z].iter().position(|q| q == t) {
                        Some(i) => (j[z].open[i], self.asked[z][i]) = (true, self.depth),
                        None if !j[z].more.contains(t) => j[z].more.push(*t),
                        None => {}
                    }
                }
            }
        }
        self.say(sh, how, me, true);
    }
}

/// For each of `turns` of side `z` by how much it leaves more at the end of `d` ticks than the best mix does, times `by` (0: not
/// more). Empty with `by` 0.
fn spared(live: &Live, d: u32, z: usize, turns: &[RawTurn], by: f64) -> Vec<f64> {
    if by <= 0.0 || turns.is_empty() {
        return Vec::new();
    }
    let mix: Vec<RawTurn> = live.best(d).map_or(Vec::new(), |b| b[z].iter().map(|m| m.0).collect());
    let (Some(all), Some(top)) = (live.ends(d, z, turns), live.ends(d, z, &mix)) else { return Vec::new() };
    let top = top.into_iter().fold(f64::NEG_INFINITY, f64::max);
    all.iter().map(|w| (by * (w - top)).max(0.0)).collect()
}

/// What is known before turns are asked about anew: the answers alone.
fn again(kept: &[Vec<RawTurn>; 2]) -> [Judged; 2] {
    [0, 1].map(|z| Judged { answers: kept[z].clone(), ..Default::default() })
}

/// Which turns of the list cost more than the margin. (One that stands only as an answer to a turn of the other does too.)
fn costly(j: &Judged, list: &[RawTurn]) -> Vec<bool> {
    list.iter().zip(&j.open).map(|(t, open)| !open || j.answers.contains(t)).collect()
}

/// Lets those stand again that did not cost more than the margin over a tick less, or were not asked about then.
fn spare(j: &mut Judged, list: &[RawTurn], less: &[bool]) {
    for (i, t) in list.iter().enumerate().filter(|(i, _)| less.get(*i) != Some(&true)) {
        j.open[i] = true;
        j.answers.retain(|a| a != t);
    }
}

/// The search's lists are by fighter, the solver's ours first.
fn ours_first<T>(l: [T; 2], me: usize) -> [T; 2] {
    let [a, b] = l;
    if me == 0 { [a, b] } else { [b, a] }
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
    let Some(j) = live.judge(d, v, [&w.lists[me], &w.lists[1 - me]], how.margin, [&[]; 2], how.ahead, w.done.as_ref().map(|k| &k.1)) else { return true };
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
