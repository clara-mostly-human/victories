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
//!
//! After our answer it goes on with what may come next (`between`), until the next turn is there.

use crate::solved::{Book, Choice, Found, View};
use crate::storeplay::solver::{self, Judged, Live};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use crate::worked::Saver;
use victris_engine::pvsearch::{same_position, shares, Guide, Keep, Look, PvConfig, Rank, Recall, Told};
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
    /// each time our turn with most lines was ruled out: over how many ticks, when (ms), and the turn
    pub turned: Vec<(u32, f64, RawTurn)>,
    /// our turns that are not to be played: ruled out, or there only as the answer to a turn of the other. A turn nobody asked
    /// about is not among them. (None: the store names the only turns left)
    pub out: Option<Vec<RawTurn>>,
    /// the turn most lines went through, when it was such an answer
    pub answer: Option<RawTurn>,
    /// whether the turn played joined the search's list too late to be asked about
    pub unasked: bool,
    /// `How::price`: turns priced, ours and theirs, and what ours that are not free cost by the last word
    pub priced: [u32; 2],
    pub cost: Vec<(RawTurn, f32)>,
}

impl Said {
    /// In a few words, for the log line of a tick: ticks solved, its worth, turns left of those
    /// asked about for us and for the other, and the turns in front that were ruled out (over
    /// so many ticks, so many ms into the move).
    pub fn short(&self) -> serde_json::Value {
        let Some(r) = self.root.last() else { return serde_json::json!({ "ticks": 0 }) };
        serde_json::json!({
            "ticks": r.ticks, "ms": r.at.round(), "worth": (r.worth * 100.0).round() / 100.0,
            "ours": [r.left[0], r.of[0]], "theirs": [r.left[1], r.of[1]],
            "turned": self.turned.iter().map(|t| serde_json::json!([t.0, t.1.round()])).collect::<Vec<_>>(), "answer": self.answer.is_some(), "unasked": self.unasked,
        })
    }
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
    /// past four ticks only the root's turns that lines go through are asked about, those with most lines first,
    /// so that the solver gets deeper
    pub busy: bool,
    /// what an hp counts at an even position, in the search's results (`Guide::per_hp`; 0: off). Then `margin` is only where a
    /// turn is ruled out, and the turns of the root that lines go through are priced: what one gives up is taken off its results
    pub price: f32,
    /// a turn is ruled out only when it gives up more than the margin over both of the last two depths it was asked about for
    /// (what a tick more brings, a pad reached or a shot landed, is often the whole of what it gave up), and asked anew at each depth
    pub twice: bool,
    /// how much what a position is worth beyond the solved ticks counts beside their hp (`endworth`; 0: not at all): a turn of the
    /// root that leaves more may give up as much more, and with `price` it is taken into what a turn is charged
    pub ends: f64,
    /// only our turns are ruled out and charged, never the other's
    pub own: bool,
    /// the turns the store leaves us at the root, all equally good
    pub among: Option<Vec<RawTurn>>,
    /// what earlier searches found, to start from (`searched`)
    pub shelf: Option<&'static crate::searched::Searched>,
    /// where all that is settled goes
    pub saver: Option<Saver>,
    pub started: Instant,
    pub end: Instant,
}

/// Makes what the solver needs once for a map and once for the process (its tables), ahead of the
/// first move that needs it.
pub fn warm(e: &Engine) {
    solver::warm(e);
}

/// The solver between our answer and the next turn: from the moment our turn is sent it goes on with
/// the positions the next turn may stand on, the likeliest first, so that then it gets deeper in the
/// same time (what it settles stays in the tables all solvers of the process share). Dropping
/// this ends it.
pub struct Between {
    over: Arc<AtomicBool>,
}

impl Drop for Between {
    fn drop(&mut self) {
        self.over.store(true, Relaxed);
    }
}

/// How much longer a tick more takes, for what to solve next.
const TICK_COSTS: f32 = 6.0;
/// Turns of the other less likely than this are left out.
const RARE: f32 = 0.01;
/// The solver looks this often whether the next turn has come, in seconds.
const SLICE: f64 = 0.015;

/// Starts `threads` solvers on what follows from `s` when `me` plays `ours` and the other one of
/// `replies` (with how likely each is), up to `ticks` ticks, until the time `end` at the latest.
#[allow(clippy::too_many_arguments)]
pub fn between(e: &Engine, s: &State, me: usize, ours: RawTurn, replies: &[(RawTurn, f32)], ticks: u32, threads: usize, end: Instant, saver: Option<Saver>) -> Between {
    let e = solver::lasting(e);
    let over = Arc::new(AtomicBool::new(false));
    let all: f32 = replies.iter().map(|r| r.1).sum::<f32>().max(1e-9);
    // (many turns of the other lead to the same position)
    let mut next: HashMap<u64, Following> = HashMap::new();
    for (t, share) in replies {
        let mut n = *s;
        e.step(&mut n, &if me == 0 { [ours, *t] } else { [*t, ours] });
        if n.result.is_none() {
            next.entry(same_position(&n)).or_insert(Following { at: n, share: 0.0, done: 0, busy: false }).share += share / all;
        }
    }
    let mut list: Vec<Following> = next.into_values().filter(|n| n.share >= RARE).collect();
    list.sort_by(|a, b| b.share.total_cmp(&a.share));
    let list = Arc::new(Mutex::new(list));
    let rank = Rank::mine();
    for _ in 0..threads {
        let (list, over, saver) = (list.clone(), over.clone(), saver.clone());
        std::thread::spawn(move || {
            rank.take();
            let late = || over.load(Relaxed) || Instant::now() >= end;
            let mut live: Option<Live> = None;
            while !late() {
                let gain = |n: &Following| n.share / TICK_COSTS.powi(n.done as i32);
                let Some((i, at, d)) = ({
                    let mut l = held(&list);
                    let best = (0..l.len()).filter(|i| !l[*i].busy && l[*i].done < ticks).max_by(|a, b| gain(&l[*a]).total_cmp(&gain(&l[*b])));
                    best.map(|i| {
                        l[i].busy = true;
                        (i, l[i].at, l[i].done + 1)
                    })
                }) else { return };
                let live = match &mut live {
                    Some(l) if !l.full() => l,
                    l => l.insert(Live::new(e, &at, me, SLICE, None, false).save_to(&saver)),
                };
                live.turn_to(&at);
                let done = loop {
                    if late() {
                        return;
                    }
                    live.go_on(SLICE);
                    if live.worth(d).is_some() {
                        break true;
                    }
                    if live.full() {
                        break false;
                    }
                };
                let n = &mut held(&list)[i];
                (n.busy, n.done) = (false, if done { d } else { ticks });
            }
        });
    }
    Between { over }
}

/// A position the next turn may stand on.
struct Following {
    at: State,
    share: f32,
    /// ticks it is solved for
    done: u32,
    busy: bool,
}

/// A tick with the opponent out of sight: at each guess at where it stands, which of our ways to move the solver refuses
/// (`store_guide_hidden`). It works on threads of its own until the time is up; nobody waits for them.
pub struct Refused {
    ways: Vec<RawTurn>,
    said: Arc<Mutex<Vec<Word>>>,
}

/// The solver's word at one guess: over how many ticks (0: none yet), and for each way to move whether it stands.
#[derive(Clone, Default, Debug)]
pub struct Word {
    pub ticks: u32,
    pub open: Vec<bool>,
    /// `Asked::sum`: hp each way to move costs there, up to what rules it out whatever the other guesses say
    pub cost: Vec<f32>,
    /// ms after the start: when the worth over that many ticks was there, and when the word was
    pub at: [f32; 2],
}

/// What is asked of the solver at the guesses.
#[derive(Clone)]
pub struct Asked {
    pub ticks: u32,
    pub margin: f64,
    pub ahead: bool,
    /// as `How::ends`: a way to move that leaves more may give up as much more
    pub ends: f64,
    /// what a way to move costs is added up over the guesses by how likely each is (`likely`), and that sum has the margin; not: one guess
    /// where it costs more is enough
    pub sum: bool,
    /// where all that is settled goes
    pub saver: Option<Saver>,
    /// when our turn is chosen; it goes on for `after` longer, with what the next tick's guesses come from
    pub end: Instant,
    pub after: Duration,
}

/// One tick's guesses for a solver that stays with a game.
struct Round {
    guesses: Vec<State>,
    /// how likely each is
    likely: Vec<f32>,
    ways: Vec<RawTurn>,
    me: usize,
    asked: Asked,
    said: Arc<Mutex<Vec<Word>>>,
}

/// The solvers of the games under way, by game and fighter. What one found stays for the next tick: its guesses are where
/// the turns of these lead.
static HIDDEN: Mutex<Vec<((i64, usize), std::sync::mpsc::Sender<Round>)>> = Mutex::new(Vec::new());
/// What one more solved tick takes against the one before, about (`at_guesses`).
const LAST_TICK_WORK: f32 = 5.0;
/// A solver nobody asked for this long is let go.
const IDLE: Duration = Duration::from_secs(8);

/// Our ways to move, a step and a dash each way if they are ready and standing still, that give up more than `margin` hp over
/// `ticks` ticks against best play at each of `guesses` (whole positions, the likeliest first), and over a tick less: often what a
/// tick more brings is the whole of what a turn gave up. All of them are solved a tick less deep first. `game`: its number, any that tells
/// it from the others of this process. `likely`: how likely each guess is.
pub fn refuse(e: &Engine, game: i64, guesses: Vec<State>, likely: Vec<f32>, me: usize, asked: Asked) -> Refused {
    let e = solver::lasting(e);
    let mut ways = vec![RawTurn::IDLE];
    if let Some(f) = guesses.first().map(|s| s.fighters[me]) {
        ways.extend((0..8).filter(|_| f.cd_move <= 0).map(RawTurn::step));
        ways.extend((0..8).filter(|_| f.cd_dash <= 0).map(RawTurn::dash));
    }
    let said = Arc::new(Mutex::new(vec![Word::default(); guesses.len()]));
    let mut round = Round { guesses, likely, ways: ways.clone(), me, asked, said: said.clone() };
    let mut all = held(&HIDDEN);
    if let Some(i) = all.iter().position(|k| k.0 == (game, me)) {
        match all[i].1.send(round) {
            Ok(()) => return Refused { ways, said },
            Err(back) => {
                round = back.0;
                all.remove(i);
            }
        }
    }
    let (to, from) = std::sync::mpsc::channel();
    let _ = to.send(round);
    all.push(((game, me), to));
    let rank = Rank::mine();
    std::thread::spawn(move || {
        rank.take();
        let mut live: Option<Live> = None;
        while let Ok(mut r) = from.recv_timeout(IDLE) {
            // (only the last one counts)
            while let Ok(newer) = from.try_recv() {
                r = newer;
            }
            if live.as_ref().is_some_and(|l| l.full()) {
                live = None;
            }
            if let Some(s) = r.guesses.first() {
                let live = live.get_or_insert_with(|| Live::new(e, s, r.me, 1.0, None, false).save_to(&r.asked.saver));
                at_guesses(live, &r);
            }
        }
    });
    Refused { ways, said }
}

/// One tick of `refuse`.
fn at_guesses(live: &mut Live, r: &Round) {
    let Asked { ticks, margin, ahead, ends, sum, end, after, .. } = r.asked;
    let left = || (end + after).saturating_duration_since(Instant::now()).as_secs_f64();
    let from = Instant::now();
    let mut worths: Vec<Vec<f64>> = vec![Vec::new(); r.guesses.len()];
    let none: [Judged; 2] = Default::default();
    let mut last: Vec<Vec<bool>> = vec![Vec::new(); r.guesses.len()];
    let mut cost: Vec<Vec<f32>> = vec![Vec::new(); r.guesses.len()];
    // Each guess a tick less deep, then in full, in the order of what an answer is worth for its time: how likely the guess is, the
    // last tick at several times the work of the one before. A guess that is nearly sure is solved in full before the others are begun.
    let least = ticks.saturating_sub(1).max(LEAST);
    let mut order: Vec<(usize, u32)> = (0..r.guesses.len()).flat_map(|i| (least..=ticks).map(move |d| (i, d))).collect();
    let worth = |(i, d): (usize, u32)| r.likely.get(i).copied().unwrap_or(0.0) / LAST_TICK_WORK.powi((d - least) as i32);
    order.sort_by(|a, b| worth(*b).total_cmp(&worth(*a)).then(a.1.cmp(&b.1)));
    for (i, d) in order {
        let (s, worths, last) = (&r.guesses[i], &mut worths[i], &mut last[i]);
        live.turn_to(s);
        live.go_on(left());
        let have = worths.len().min(d as usize - 1);
        worths.truncate(have);
        while worths.len() < d as usize {
            let Some(w) = live.worth(worths.len() as u32 + 1) else { return };
            worths.push(w);
        }
        let solved = from.elapsed().as_secs_f32() * 1e3;
        if sum {
            let bar = margin / r.likely.get(i).map_or(1.0, |w| *w as f64).max(0.05);
            let last = &mut cost[i];
            if last.is_empty() && d > LEAST {
                let Some(c) = costs(live, d - 1, worths[d as usize - 2], r, bar) else { return };
                *last = c;
            }
            let Some(now) = costs(live, d, worths[d as usize - 1], r, bar) else { return };
            let both = now.iter().enumerate().map(|(k, c)| last.get(k).map_or(*c, |l| l.min(*c))).collect();
            *last = now;
            held(&r.said)[i] = Word { ticks: d, open: Vec::new(), cost: both, at: [solved, from.elapsed().as_secs_f32() * 1e3] };
            continue;
        }
        let mut stand = |d: u32, w: f64| {
            let more = if ends > 0.0 { spared(live, d, 0, &r.ways, ends).0 } else { Vec::new() };
            live.judge(d, w, [&r.ways, &[]], margin, [&more, &[]], ahead, Some(&none)).map(|j| j[0].open.clone())
        };
        if last.is_empty() && d > LEAST {
            let Some(open) = stand(d - 1, worths[d as usize - 2]) else { return };
            *last = open;
        }
        let Some(now) = stand(d, worths[d as usize - 1]) else { return };
        let open = now.iter().enumerate().map(|(k, o)| *o || last.get(k) == Some(&true)).collect();
        *last = now;
        held(&r.said)[i] = Word { ticks: d, open, cost: Vec::new(), at: [solved, from.elapsed().as_secs_f32() * 1e3] };
    }
}

/// What each of the ways to move of `r` gives up over `d` ticks at the position `live` is on (its worth `w`), to within the steps of
/// `PRICES`, up to `bar` hp; with `Asked::ends` what it leaves taken in. None: not finished in time.
fn costs(live: &mut Live, d: u32, w: f64, r: &Round, bar: f64) -> Option<Vec<f32>> {
    let none: [Judged; 2] = Default::default();
    let left = if r.asked.ends > 0.0 { spared(live, d, 0, &r.ways, r.asked.ends).1 } else { Vec::new() };
    let left = |k: usize| left.get(k).copied().unwrap_or(0.0);
    let steps: Vec<f64> = PRICES.iter().copied().filter(|p| *p < bar).chain([bar]).collect();
    // (what a way leaves more it may cost more before that rules it out)
    let more = |k: usize, at: usize| if at + 1 == steps.len() { steps[at] + left(k).max(0.0) } else { steps[at] };
    // for each way the first step it could hold for, the first it holds for, and the one asked about: most give up nothing, then by halves
    let mut on: Vec<(usize, usize, usize)> = vec![(0, steps.len(), 0); r.ways.len()];
    loop {
        let ask: Vec<usize> = (0..on.len()).filter(|k| on[*k].0 < on[*k].1).collect();
        if ask.is_empty() {
            break;
        }
        let list: Vec<RawTurn> = ask.iter().map(|k| r.ways[*k]).collect();
        let may: Vec<f64> = ask.iter().map(|k| more(*k, on[*k].2)).collect();
        let j = live.judge(d, w, [&list, &[]], 0.0, [&may, &[]], r.asked.ahead, Some(&none))?;
        for (k, ok) in ask.iter().zip(&j[0].open) {
            let o = &mut on[*k];
            if *ok { o.1 = o.2 } else { o.0 = o.2 + 1 }
            o.2 = (o.0 + o.1) / 2;
        }
    }
    let gives = |k: usize| match on[k].0 {
        0 => 0.0,
        n if n == steps.len() => more(k, n - 1),
        n => 0.5 * (steps[n - 1] + steps[n]),
    };
    // (the best mix gives up nothing, and the best of its turns leaves 0)
    let top = (0..on.len()).map(|k| left(k) - gives(k)).fold(0.0, f64::max);
    Some((0..on.len()).map(|k| (top - left(k) + gives(k)).max(0.0) as f32).collect())
}

/// For each of `turns` of side `z` by how much it leaves more at the end of `d` ticks than the best mix does, times `by` (0: not
/// more); and what each leaves against that mix, below as above it.
fn spared(live: &Live, d: u32, z: usize, turns: &[RawTurn], by: f64) -> (Vec<f64>, Vec<f64>) {
    let of = |l: &[RawTurn]| live.ends(d, z, l);
    let mix: Vec<RawTurn> = live.best(d).map_or(Vec::new(), |b| b[z].iter().map(|m| m.0).collect());
    let (Some(all), Some(top)) = (of(turns), of(&mix)) else { return Default::default() };
    let top = top.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let left: Vec<f64> = all.iter().map(|w| by * (w - top)).collect();
    (left.iter().map(|w| w.max(0.0)).collect(), left)
}

impl Refused {
    /// The solver's word at every guess so far.
    pub fn words(&self) -> Vec<Word> {
        held(&self.said).clone()
    }

    pub fn ways(&self) -> &[RawTurn] {
        &self.ways
    }

    /// How much of the guesses' weight (`weights`, as the guesses) refuses the way `t` moves; with `Asked::sum` the hp it costs
    /// over all of them above `margin`. 0: it may be sent.
    pub fn weight(&self, words: &[Word], weights: &[f32], margin: f32, t: &RawTurn) -> f32 {
        let Some(k) = self.ways.iter().position(|w| w.mv == t.mv && w.dash == t.dash) else { return 0.0 };
        if words.iter().any(|w| !w.cost.is_empty()) {
            return (words.iter().zip(weights).filter_map(|(w, p)| w.cost.get(k).map(|c| c * p)).sum::<f32>() - margin).max(0.0);
        }
        words.iter().zip(weights).filter(|(w, _)| w.open.get(k) == Some(&false)).map(|(_, w)| *w).sum()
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
    guide.per_hp = how.price;
    guide.recall = how.shelf.map(|l| Box::new(|s: &State| l.find(s)) as Recall);
    let guide = Arc::new(guide);
    let shared = Arc::new(Shared { guide: guide.clone(), view, waiting: Default::default(), said: Default::default() });
    let rank = Rank::mine();
    for n in 0..how.threads.max(1) {
        let (sh, s, how) = (shared.clone(), *s, how.clone());
        std::thread::spawn(move || {
            rank.take();
            work(e, s, me, (net, cfg), how, &sh, n == 0)
        });
    }
    Beside { guide, shared }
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

/// What was found at the last depth asked about, and at the one before.
#[derive(Clone, Copy, Default)]
struct Last<T> {
    at: u32,
    now: Option<T>,
    before: Option<T>,
}

impl<T: Copy> Last<T> {
    fn put(&mut self, at: u32, v: T) {
        if self.at != at {
            (self.at, self.before) = (at, self.now);
        }
        self.now = Some(v);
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
    /// `How::price`: hp each of them gives up, as far as it is known
    given: [Vec<f32>; 2],
    /// `How::ends`: what each leaves at the end of the ticks solved, against what the best mix leaves
    ends: [Vec<f64>; 2],
    /// `How::price`: what each is charged, both together
    cost: [Vec<f32>; 2],
    /// `How::twice`: whether each stood the last time it was asked about, and what it gave up by itself then
    last: [Vec<(Last<bool>, Last<f32>)>; 2],
    /// `How::twice`: those that did not stand by themselves over both of the last two depths
    refused: [Vec<bool>; 2],
    before: Option<[Judged; 2]>,
    /// solved as deep as it goes
    over: bool,
    /// a question about the list was not answered in time
    stuck: bool,
}

/// `How::busy`: up to this many ticks all turns are asked about.
const ALL: u32 = 4;
/// `How::price`: hp the turns are priced to: at most the first a turn that holds for it, half way between the two about it for the others.
const PRICES: [f64; 9] = [0.25, 1.0, 2.0, 3.0, 4.5, 6.0, 9.0, 13.0, 18.0];
/// `How::busy`: share of a side's lines from which a turn is asked about before the root is solved deeper.
const SHARE: f32 = 0.04;

impl Top {
    fn new(live: Live) -> Top {
        Top { live, depth: 0, worths: Vec::new(), seen: 0, lists: Default::default(), asked: Default::default(), given: Default::default(), ends: Default::default(), cost: Default::default(), last: Default::default(), refused: Default::default(), before: None, over: false, stuck: false }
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
            if let Some((z, i)) = self.due(sh, me, if self.over { 0.0 } else { SHARE }, how) {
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
        let known = match &self.before {
            Some(b) if how.twice => Some([0, 1].map(|z| Judged { answers: b[z].answers.clone(), ..Default::default() })),
            b => b.clone(),
        };
        let more = [0, 1].map(|z| if how.ends > 0.0 { spared(&self.live, self.depth, z, &l[z], how.ends).0 } else { Vec::new() });
        // (with `own` nothing is asked about the other's)
        let theirs: &[RawTurn] = if how.own { &[] } else { &l[1] };
        let Some(mut j) = self.live.judge(self.depth, v, [&l[0], theirs], how.margin, [&more[0], &more[1]], how.ahead, known.as_ref()) else { return false };
        if how.own {
            (j[1].open, j[1].alone) = (vec![true; l[1].len()], vec![true; l[1].len()]);
        }
        for z in 0..2 {
            self.last[z].resize(l[z].len(), Default::default());
            self.refused[z].resize(l[z].len(), false);
        }
        if how.twice {
            for z in 0..if how.own { 1 } else { 2 } {
                // a turn that came up only now is asked about for a tick less too: else it could not be refused before the next tick
                // is solved, and it comes up because the better known ones are refused
                let new = self.lists[z].len()..l[z].len();
                if self.depth > LEAST && !new.is_empty() {
                    let d = self.depth - 1;
                    let mut only: [&[RawTurn]; 2] = [&[]; 2];
                    only[z] = &l[z][new.clone()];
                    let Some(less) = self.live.judge(d, self.worths[d as usize - 1], only, how.margin, [&[]; 2], how.ahead, known.as_ref()) else { return false };
                    new.zip(&less[z].alone).for_each(|(i, ok)| self.last[z][i].0.put(d, *ok));
                }
            }
            for z in 0..2 {
                for i in 0..l[z].len() {
                    let last = &mut self.last[z][i].0;
                    last.put(self.depth, j[z].alone[i]);
                    self.refused[z][i] = !j[z].alone[i] && last.before == Some(false);
                    j[z].open[i] = !self.refused[z][i] || j[z].answers.contains(&l[z][i]);
                }
            }
        }
        self.asked = [0, 1].map(|z| vec![if how.price > 0.0 { self.depth - 1 } else { self.depth }; l[z].len()]);
        (0..2).for_each(|z| self.given[z].resize(l[z].len(), 0.0));
        (self.seen, self.lists, self.before) = (n, l, Some(j));
        self.weigh(how);
        self.say(sh, how, me, true);
        true
    }

    /// Tells the search what stands. `new`: a tick deeper than the last time.
    fn say(&self, sh: &Shared, how: &How, me: usize, new: bool) {
        let Some(j) = &self.before else { return };
        let mut word = told(0, self.depth, j, me, how.own);
        word.cost = [0, 1].map(|f| if how.own && f != me { vec![0.0; self.cost[1].len()] } else { self.cost[(f != me) as usize].clone() });
        if let Some(a) = &how.among {
            word.keep[me] = Keep::Among(a.clone());
        }
        sh.guide.tell(word);
        let left = [0, 1].map(|z| j[z].open.iter().filter(|o| **o).count() + j[z].more.len());
        // the turn in front (the search says so every few hundred lines), when it is out now
        let lines = ours_first(sh.guide.lines(), me);
        let front = lines[0].iter().enumerate().filter(|l| *l.1 > 0).max_by_key(|l| *l.1).map(|l| l.0).filter(|i| j[0].open.get(*i) == Some(&false));
        let mut s = held(&sh.said);
        s.out = how.among.is_none().then(|| if how.twice { self.out(j) } else { j[0].out(&self.lists[0]) });
        s.cost = self.lists[0].iter().zip(&self.cost[0]).filter(|c| *c.1 > 0.0).map(|c| (*c.0, *c.1)).collect();
        if let Some(t) = front.and_then(|i| self.lists[0].get(i)).filter(|t| s.turned.last().is_none_or(|l| l.2 != **t)) {
            s.turned.push((self.depth, how.started.elapsed().as_secs_f64() * 1e3, *t));
        }
        if let (false, Some(r)) = (new, s.root.last_mut()) {
            r.left = left;
            return;
        }
        s.root.push(Stage { ticks: self.depth, worth: self.worths[self.depth as usize - 1], at: how.started.elapsed().as_secs_f64() * 1e3, of: [0, 1].map(|z| self.lists[z].len()), left });
    }

    /// `How::twice`: our turns that are not to be played.
    fn out(&self, j: &[Judged; 2]) -> Vec<RawTurn> {
        let list = &self.lists[0];
        let refused = list.iter().zip(&self.refused[0]).filter(|r| *r.1).map(|r| r.0);
        refused.chain(j[0].answers.iter().filter(|a| !list.contains(a))).copied().collect()
    }

    /// The turn standing that most lines go through, among those not asked about for the ticks
    /// solved and with at least `share` of their side's lines.
    fn due(&self, sh: &Shared, me: usize, share: f32, how: &How) -> Option<(usize, usize)> {
        let j = self.before.as_ref()?;
        let lines = ours_first(sh.guide.lines(), me);
        let (twice, mut best) = (how.twice, (0.0, None));
        for z in 0..if how.own { 1 } else { 2 } {
            let all = lines[z].iter().sum::<u32>().max(1) as f32;
            for (i, n) in lines[z].iter().enumerate().take(self.lists[z].len()) {
                let part = *n as f32 / all;
                // (one that is out has no lines any more: asked again once those with lines are done)
                if twice && !j[z].open[i] && self.asked[z][i] < self.depth && best.1.is_none() {
                    best = (0.0, Some((z, i)));
                }
                // (an answer to a turn of the other stays whatever it costs)
                if part >= share && part > best.0 && j[z].open[i] && self.asked[z][i] < self.depth && (twice || !j[z].answers.contains(&self.lists[z][i])) {
                    best = (part, Some((z, i)));
                }
            }
        }
        best.1
    }

    /// Whether it gives up no more than `margin` hp over `d` ticks. None: not finished in time.
    fn holds(&mut self, how: &How, z: usize, t: RawTurn, d: u32, margin: f64) -> Option<bool> {
        self.live.go_on(left(how));
        let one = [t];
        let mut lists: [&[RawTurn]; 2] = [&[], &[]];
        lists[z] = &one;
        // (nothing known before, and no answers looked for)
        let blank: [Judged; 2] = Default::default();
        self.live.judge(d, self.worths[d as usize - 1], lists, margin, [&[]; 2], how.ahead, Some(&blank)).map(|j| j[z].open[0])
    }

    /// `How::ends`: what each turn of the lists leaves at the end of the ticks solved, and with `How::price` what it is charged.
    fn weigh(&mut self, how: &How) {
        if how.ends > 0.0 {
            self.ends = [0, 1].map(|z| spared(&self.live, self.depth, z, &self.lists[z], how.ends).1);
        }
        if how.price > 0.0 {
            for z in 0..2 {
                self.charge(how, z);
            }
        }
    }

    /// The charge for each turn of side `z`: by how much it does worse than the best of them, the hp it gives up and what it leaves
    /// taken together. True when one changed.
    fn charge(&mut self, how: &How, z: usize) -> bool {
        let left = |i: usize| self.ends[z].get(i).map_or(0.0, |w| *w as f32);
        // (the turns of the best mix give up nothing, and the best of them leaves 0)
        let top = (0..self.given[z].len()).map(|i| left(i) - self.given[z][i]).fold(0.0, f32::max);
        let most = how.margin as f32 * if how.ends > 0.0 { 2.0 } else { 1.0 };
        let cost: Vec<f32> = (0..self.given[z].len()).map(|i| (top - left(i) + self.given[z][i]).clamp(0.0, most)).collect();
        let new = cost.len() != self.cost[z].len() || cost.iter().zip(&self.cost[z]).any(|c| (c.0 - c.1).abs() > 0.01);
        self.cost[z] = cost;
        new
    }

    /// The hp turn `i` of side `z` may give up: `How::margin`, and as much more as it leaves more.
    fn bar(&self, how: &How, z: usize, i: usize) -> f64 {
        how.margin + self.ends[z].get(i).map_or(0.0, |w| w.max(0.0))
    }

    fn ask(&mut self, sh: &Shared, how: &How, me: usize, z: usize, i: usize) -> bool {
        if how.price > 0.0 {
            return self.price(sh, how, me, z, i);
        }
        let Some(ok) = self.holds(how, z, self.lists[z][i], self.depth, self.bar(how, z, i)) else { return false };
        self.asked[z][i] = self.depth;
        if self.rule(how, z, i, ok) {
            self.say(sh, how, me, false);
        }
        true
    }

    /// Turn `i` of side `z` was asked about again: whether that changes what stands.
    fn rule(&mut self, how: &How, z: usize, i: usize, ok: bool) -> bool {
        let last = &mut self.last[z][i].0;
        last.put(self.depth, ok);
        let refused = !ok && (!how.twice || last.before == Some(false));
        let was = std::mem::replace(&mut self.refused[z][i], refused);
        let Some(j) = &mut self.before else { return false };
        let open = !refused || how.twice && j[z].answers.contains(&self.lists[z][i]);
        // (without `twice` what is out stays out: it is not asked about)
        let new = j[z].open[i] != open || was != refused;
        j[z].open[i] = open;
        new
    }

    /// What turn `i` of side `z` gives up over the ticks solved, to within the steps of `PRICES`; above `How::margin` it is ruled out.
    fn price(&mut self, sh: &Shared, how: &How, me: usize, z: usize, i: usize) -> bool {
        let t = self.lists[z][i];
        let bar = self.bar(how, z, i);
        let steps: Vec<f64> = PRICES.iter().copied().filter(|p| *p < bar).chain([bar]).collect();
        // (most give up nothing; then by halves)
        let (mut low, mut high, mut at) = (0, steps.len(), 0);
        while low < high {
            let Some(ok) = self.holds(how, z, t, self.depth, steps[at]) else { return false };
            if ok { high = at } else { low = at + 1 }
            at = (low + high) / 2;
        }
        self.asked[z][i] = self.depth;
        held(&sh.said).priced[z] += 1;
        let cost = match low {
            0 => 0.0,
            k if k == steps.len() => bar,
            k => 0.5 * (steps[k - 1] + steps[k]),
        } as f32;
        // (with `twice`: the less of the last two)
        let last = &mut self.last[z][i].1;
        last.put(self.depth, cost);
        let cost = last.before.filter(|_| how.twice).map_or(cost, |b| b.min(cost));
        self.given[z][i] = cost;
        let changed = self.rule(how, z, i, low < steps.len());
        if self.charge(how, z) || changed {
            self.say(sh, how, me, false);
        }
        true
    }

    /// Turns that joined the search's lists since: asked about for the fewest ticks, and for more once
    /// lines go through them.
    fn join(&mut self, sh: &Shared, how: &How, me: usize, n: u32, l: [Vec<RawTurn>; 2]) -> bool {
        for z in 0..2 {
            for i in self.lists[z].len()..l[z].len() {
                let Some(ok) = (if how.own && z == 1 { Some(true) } else { self.holds(how, z, l[z][i], LEAST, how.margin) }) else { return false };
                let Some(j) = &mut self.before else { return false };
                // (it may be one the solver brought in itself)
                let known = j[z].more.iter().position(|m| *m == l[z][i]).map(|k| j[z].more.remove(k)).is_some();
                j[z].open.push(ok || known || how.twice);
                self.asked[z].push(if how.price > 0.0 { LEAST - 1 } else { LEAST });
                self.given[z].push(0.0);
                self.last[z].push(Default::default());
                self.last[z][i].0.put(LEAST, ok);
                self.refused[z].push(false);
            }
        }
        (self.seen, self.lists) = (n, l);
        self.weigh(how);
        self.say(sh, how, me, false);
        true
    }

    /// After a tick more was solved: the best mixes of both stand, whatever was found over fewer ticks.
    fn best_stand(&mut self, sh: &Shared, how: &How, me: usize) {
        if let (Some(mix), Some(j)) = (self.live.best(self.depth), &mut self.before) {
            for z in 0..2 {
                for (t, _) in &mix[z] {
                    j[z].answers.retain(|a| a != t);
                    match self.lists[z].iter().position(|q| q == t) {
                        Some(i) => {
                            (j[z].open[i], self.asked[z][i]) = (true, self.depth);
                            self.last[z][i].0.put(self.depth, true);
                            (self.refused[z][i], self.given[z][i]) = (false, 0.0);
                        }
                        None if !j[z].more.contains(t) => j[z].more.push(*t),
                        None => {}
                    }
                }
            }
        }
        self.weigh(how);
        self.say(sh, how, me, true);
    }
}

/// The search's lists are by fighter, the solver's ours first.
fn ours_first<T>(l: [T; 2], me: usize) -> [T; 2] {
    let [a, b] = l;
    if me == 0 { [a, b] } else { [b, a] }
}

/// `own`: all of the other's turns stay.
fn told(node: u32, ticks: u32, j: &[Judged; 2], me: usize, own: bool) -> Told {
    let of = |f: usize| &j[(f != me) as usize];
    Told { node, ticks, keep: [0, 1].map(|f| Keep::Open(of(f).open.iter().map(|o| *o || own && f != me).collect(), of(f).more.clone())), further: Vec::new(), cost: Default::default() }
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
            sh.guide.tell(Told { node: a.node, ticks, keep: found.map(stored), further: Vec::new(), cost: Default::default() });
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
            sh.guide.tell(Told { node, ticks: 1, keep, further, cost: Default::default() });
        }
        return true;
    }
    let d = w.done.as_ref().map_or(LEAST, |k| k.0 + 1).min(to(&w));
    live.turn_to(&w.at);
    live.go_on(left(how).min(EACH));
    let Some(v) = live.worth(d) else { return true };
    let Some(j) = live.judge(d, v, [&w.lists[me], &w.lists[1 - me]], how.margin, [&[]; 2], how.ahead, w.done.as_ref().map(|k| &k.1)) else { return true };
    sh.guide.tell(told(node, d, &j, me, how.own));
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
