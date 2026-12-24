//! What the bot plays, from what it sees. One search for every turn, and nothing about it to set.
//!
//! In sight the position is known and the search goes on with the tree of the last turn. Out of sight the few likeliest places of the opponent (`places`) are
//! searched one after the other, each for its part of the time, and our turns are pooled. Either way what was searched is where the next turn begins.

mod chips;
pub mod file;
mod places;

pub use chips::{open, On, Opened};

use crate::dark;
use crate::tracker::Tracker;
use std::time::{Duration, Instant};
use victris_engine::mixturn::{self, How, Mixed};
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::FState;
use victris_engine::{RawTurn, State};
use victris_gpusearch::flow::{Chip, Lead, Lost, Not};
use victris_gpusearch::lines::Lines;
use victris_gpusearch::rank;

/// The last part of a turn's lines, or of its time, goes to the pairs of both fighters' best turns: from them comes how often to send which (`mixturn`), so that
/// an opponent that reads us wins little by it.
const LAST: f64 = 0.07;
const MIX: How = How { most: 6, answers: 3, least: 0.02, floor: 1000, handicap: 0.02, gain: 0.05, read: 0.7 };
/// Shots ahead of a moving target are looked for from so many lines on.
const LEAD_AT: u32 = 256;
/// A turn that the rules take from us gets this part of the time when the opponent is out of sight: only for where it can be next.
const BLOCKED: u32 = 8;
/// With less time than this left the places that are still to be searched, which are the least likely ones, are not.
const TOO_SHORT: Duration = Duration::from_millis(5);
/// A chip that gave no answer is left alone for so long.
const REST: Duration = Duration::from_secs(2);
/// While we wait for the next frame a little work at a time is done: one that takes so much longer is held up by another program.
const SOON: Duration = Duration::from_millis(15);

/// How long to think.
#[derive(Clone, Copy, Debug)]
pub enum Till {
    /// so many lines, however long they take: for games that are to come out the same on every machine
    Lines(u32),
    Time(Instant),
}

/// What was decided and why.
#[derive(Clone, Debug)]
pub struct Thought {
    pub turn: RawTurn,
    /// the position it was thought from (out of sight: with the opponent at its likeliest place), its value for fighter 0
    pub root: State,
    pub value: f32,
    /// both fighters' turns there, with their lines and results; ours over all places
    pub lists: [Vec<(RawTurn, f32, f32)>; 2],
    pub mixed: Option<Mixed>,
    /// lines of this turn, and those that the tree had already
    pub lines: u32,
    pub kept: u32,
}

/// A position held possible, how likely it is, and what the search from there expects of the opponent (its turns with their lines).
#[derive(Clone, Debug)]
struct Guess {
    at: State,
    weight: f32,
    theirs: Vec<(RawTurn, u32)>,
}

/// The last turn of the match being played.
struct Last {
    seed: i64,
    me: usize,
    tick: i32,
    ours: RawTurn,
    guesses: Vec<Guess>,
    /// the tree is that of the one position there was
    kept: bool,
}

type Tree = Lines<Box<dyn Chip + Send>>;

pub struct Mind {
    maps: Vec<String>,
    tree: Tree,
    /// batches it has out at once
    out: usize,
    /// for when its chip gives no answer: another on the processor alone. And until when the first one is left alone.
    aside: Option<Tree>,
    rest: Option<Instant>,
    /// how far its thread leaves the fast cores to others
    leaves: rank::Leaves,
    secret: u64,
    last: Option<Last>,
}

/// One search's result.
struct Found {
    root: [Vec<(RawTurn, u32, f32)>; 2],
    value: f32,
    mixed: Option<Mixed>,
    lines: u32,
    kept: u32,
}

/// What is on offer in the tree, on top of the network's own turns. The open map's network was taught without two of these.
fn offers(map: &str) -> PvConfig {
    let open = map == "arena-21";
    PvConfig { lead_at: LEAD_AT, lanes: true, corner: if open { [0; 2] } else { [3; 2] }, dodge: !open, reach: true, whole: true, ..PvConfig::default() }
}

/// A number from 0 to 1, always the same one for a turn of a match and a secret.
fn dice(secret: u64, seed: i64, tick: i32, me: usize) -> f32 {
    // splitmix64
    let roll = |z: u64| {
        let z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let z = roll(roll(roll(secret ^ seed as u64) ^ tick as u64) ^ me as u64);
    ((z >> 11) as f64 / (1u64 << 53) as f64) as f32
}

impl Mind {
    /// `aside`: what it thinks with while the chip of `opened` gives no answer. `secret`: what its dice begin with. (Both players are told a match's seed, so one
    /// that could be worked out from it alone would tell our turns.)
    pub fn new(opened: Opened, aside: Option<Opened>, secret: u64) -> Mind {
        Mind { maps: opened.maps, tree: opened.tree, out: opened.out, leaves: opened.leaves, aside: aside.map(|a| a.tree), rest: None, secret, last: None }
    }
    /// A match on the map of `t` begins: what the tracker keeps for this mind.
    pub fn begin(&self, t: &mut Tracker) {
        (t.shot_origin, t.heard_shot, t.unseen_deeds, t.healing) = (true, true, true, true);
        t.dark = dark::begin(&t.engine);
    }
    /// Nothing of the last turn is of use any more: its match is over, or something went wrong in it.
    pub fn forget(&mut self) { self.last = None; }

    /// The turn to send from what the tracker holds of the match. None: there is none (nothing seen yet, or no network for this map).
    /// `first`: is told a turn to send if no better one comes in time, as soon as there is one.
    pub fn think(&mut self, t: &Tracker, till: Till, first: Option<&mut dyn FnMut(RawTurn)>) -> Option<Thought> {
        let _spare = rank::spare_until(self.leaves, match till { Till::Lines(_) => None, Till::Time(end) => Some(end) });
        let s = t.belief?;
        let map = self.maps.iter().position(|m| *m == t.engine.map.name)?;
        let (me, blocked) = (t.me, s.fighters[t.me].state != FState::Idle);
        let last = self.last.take().filter(|l| (l.seed, l.me, l.tick + 1) == (t.seed, me, s.tick));
        let cfg = offers(&t.engine.map.name);
        let (thought, guesses) = if t.enemy_visible {
            let from = last.as_ref().filter(|l| l.kept).map(|l| l.guesses[0].at);
            let f = self.search(t, map, &s, &cfg, from.as_ref(), till, true, first)?;
            let turn = chosen(t, &f, dice(self.secret, t.seed, s.tick, me));
            let theirs = f.root[1 - me].iter().map(|a| (a.0, a.1)).collect();
            let lists = f.root.map(|l| l.into_iter().map(|a| (a.0, a.1 as f32, a.2)).collect());
            (Thought { turn, root: s, value: f.value, lists, mixed: f.mixed, lines: f.lines, kept: f.kept }, vec![Guess { at: s, weight: 1.0, theirs }])
        } else {
            let places = places::places(t, &s, last.as_ref().map_or(&[], |l| &l.guesses), &last.as_ref().map_or(RawTurn::IDLE, |l| l.ours));
            let now = Instant::now();
            let till = match till {
                _ if !blocked => till,
                Till::Lines(n) => Till::Lines((n / BLOCKED).max(1)),
                Till::Time(end) => Till::Time(now + end.saturating_duration_since(now) / BLOCKED),
            };
            self.pooled(t, map, &s, &cfg, places, till, first)?
        };
        self.last = Some(Last { seed: t.seed, me, tick: s.tick, ours: thought.turn, guesses, kept: t.enemy_visible });
        Some(thought)
    }

    /// Our turn with the opponent out of sight: every place gets its part of the lines or of the time, and a turn counts by its part of the lines at each of them.
    /// What the other's shots from out of sight cost a move, and what it gives up of going after the other or exploring, makes it dearer in the search, and
    /// decides between moves that are searched about as much (`dark`).
    #[allow(clippy::too_many_arguments)]
    fn pooled(&mut self, t: &Tracker, map: usize, s: &State, cfg: &PvConfig, places: Vec<(State, f32)>, till: Till, mut first: Option<&mut dyn FnMut(RawTurn)>) -> Option<(Thought, Vec<Guess>)> {
        let me = t.me;
        let risks = dark::risks(t);
        let mut cfg = *cfg;
        if let Some(risks) = &risks { cfg.root_price[me].iter_mut().zip(risks).for_each(|(p, hp)| *p += hp * dark::HP); }
        let begun = Instant::now();
        let mut ours: Vec<(RawTurn, f32, f32)> = Vec::new();
        let mut guesses: Vec<Guess> = Vec::new();
        let (mut theirs, mut value, mut lines, mut spent) = (Vec::new(), 0.0, 0, 0.0);
        for (at, weight) in places {
            spent += weight;
            let part = match till {
                Till::Lines(n) => Till::Lines(((n as f32 * weight) as u32).max(1)),
                Till::Time(end) if lines > 0 && Instant::now() + TOO_SHORT > end => break,
                Till::Time(end) => Till::Time(begun + end.saturating_duration_since(begun).mul_f32(spent.min(1.0))),
            };
            let Some(f) = self.search(t, map, &at, &cfg, None, part, false, first.take()) else { break };
            let all = f.root[me].iter().map(|a| a.1 as f32).sum::<f32>().max(1.0);
            for a in &f.root[me] {
                let part = weight * a.1 as f32 / all;
                match ours.iter_mut().find(|b| b.0 == a.0) {
                    Some(b) => (b.1, b.2) = (b.1 + part, (b.2 * b.1 + a.2 * part) / (b.1 + part).max(1e-9)),
                    None => ours.push((a.0, part, a.2)),
                }
            }
            value += weight * f.value;
            lines += f.lines;
            if guesses.is_empty() { theirs = f.root[1 - me].iter().map(|a| (a.0, a.1 as f32, a.2)).collect(); }
            guesses.push(Guess { at, weight, theirs: f.root[1 - me].iter().map(|a| (a.0, a.1)).collect() });
        }
        let mut turn = ours.iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
        if let Some(i) = risks.and_then(|r| dark::safer(&ours, &r, &dark::in_the_air(t, s))) { turn = ours[i].0; }
        ours.iter_mut().for_each(|a| a.1 *= lines as f32);
        let lists = if me == 0 { [ours, theirs] } else { [theirs, ours] };
        Some((Thought { turn, root: guesses[0].at, value, lists, mixed: None, lines, kept: 0 }, guesses))
    }

    /// Lines from one position. `from`: the position whose tree is kept, which goes on where the game went into it. `mix`: the last part of them goes to the pairs.
    #[allow(clippy::too_many_arguments)]
    fn search(&mut self, t: &Tracker, map: usize, root: &State, cfg: &PvConfig, from: Option<&State>, till: Till, mix: bool, mut first: Option<&mut dyn FnMut(RawTurn)>) -> Option<Found> {
        if self.rest.is_none_or(|r| Instant::now() >= r) && self.tree.recover() {
            // (what the other one needs of the time if this one's chip gives no answer)
            let part = if self.aside.is_some() { 0.5 } else { 1.0 };
            match grown(&mut self.tree, self.out, t, map, root, cfg, from.filter(|_| self.rest.is_none()), till, part, mix, &mut first) {
                Ok(found) => {
                    self.rest = None;
                    return Some(found);
                }
                Err(Not::Lost) => {
                    rank::say(format!("search: tick {}: no answer from the chip", root.tick));
                    self.rest = self.aside.is_some().then(|| Instant::now() + REST);
                }
                Err(Not::Covered(why)) => rank::say(format!("search: tick {}: {why}", root.tick)),
                Err(Not::Late) => {}
            }
        }
        // (its tree is the wrong one for the next turn: what is kept then begins anew)
        let aside = self.aside.as_mut()?;
        aside.recover();
        grown(aside, 1, t, map, root, cfg, None, till, 1.0, mix, &mut first).ok()
    }

    /// The turn that was sent, where it is another than the one that was thought of.
    pub fn sent(&mut self, turn: &RawTurn) {
        if let Some(l) = &mut self.last { l.ours = *turn; }
    }

    /// Whether `ponder` has anything to go on with.
    pub fn ponders(&self) -> bool { self.last.as_ref().is_some_and(|l| l.kept) && self.rest.is_none() }
    /// More lines while the opponent's turn is waited for, all of them beginning with the turn we sent. Returns how many.
    pub fn ponder(&mut self, lines: u32, until: Option<Instant>) -> u32 {
        let _spare = rank::spare_until(self.leaves, until.map(|u| u + SOON));
        let Some(l) = self.last.as_mut().filter(|l| l.kept && self.rest.is_none()) else { return 0 };
        let Ok(Some(n)) = self.tree.ponder(l.me, &l.ours, lines, until, self.out) else { return 0 };
        l.guesses[0].theirs = self.tree.root()[1 - l.me].iter().map(|a| (a.0, a.1)).collect();
        n
    }
}

/// The turn that most lines took in sight, or the one that is drawn where the search's own could be read.
fn chosen(t: &Tracker, f: &Found, dice: f32) -> RawTurn {
    let list = &f.root[t.me];
    let drawn = f.mixed.as_ref().filter(|m| m.shares.len() > 1).and_then(|m| m.draw(dice));
    drawn.map(|i| list[i].0).or_else(|| list.iter().max_by_key(|a| a.1).map(|a| a.0)).unwrap_or(RawTurn::IDLE)
}

/// The tree as `mixturn` asks it, with so many batches out at once.
struct Under<'a> {
    tree: &'a mut Tree,
    out: usize,
}
impl mixturn::Pairs for Under<'_> {
    type Lost = Lost;
    fn fill(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>) -> Result<u32, Lost> { self.tree.fill_pairs(pairs, floor, lines, until, self.out) }
    fn pair(&mut self, i: usize, j: usize) -> (f32, u32) { self.tree.pair(i, j) }
}

/// The search itself. `part`: the chip has that much of the time to give its first answer.
#[allow(clippy::too_many_arguments)]
fn grown(tree: &mut Tree, out: usize, t: &Tracker, map: usize, root: &State, cfg: &PvConfig, from: Option<&State>, till: Till, part: f64, mix: bool, first: &mut Option<&mut dyn FnMut(RawTurn)>) -> Result<Found, Not> {
    let e = &t.engine;
    let now = Instant::now();
    tree.due(match till { Till::Lines(_) => None, Till::Time(end) => Some(now + end.saturating_duration_since(now).mul_f64(part)) });
    let kept = if from.is_some_and(|old| tree.advance_to(e, old, root, cfg)) {
        tree.aim(root, cfg);
        tree.visits()
    } else {
        tree.plant(map, root, cfg)?;
        0
    };
    // (the most searched turn so far, or without a line the network's own first)
    if let Some(tell) = first.take() {
        if let Some(a) = tree.root_lists()[t.me].iter().max_by(|a, b| (a.n, a.prior).partial_cmp(&(b.n, b.prior)).unwrap()) { tell(a.turn()); }
    }
    // (the last part, for the pairs)
    let last = if mix { LAST } else { 0.0 };
    let (lines, stop, pairs, end) = match till {
        Till::Lines(n) => {
            let pairs = (n as f64 * last).round() as u32;
            (n.saturating_sub(pairs).max(1), None, pairs, None)
        }
        Till::Time(end) => (u32::MAX, Some(end - end.saturating_duration_since(Instant::now()).mul_f64(last)), u32::MAX, Some(end)),
    };
    let lost = |_: Lost| Not::Lost;
    let before = tree.visits();
    tree.run(lines, stop, out, Some(&Lead { e, cfg, root, net: None })).map_err(lost)?;
    // (what is said of the root is from before the lines for the pairs, which go where they are sent)
    let (lists, value) = (tree.root(), tree.value());
    let mut mixed = None;
    if mix {
        mixed = mixturn::choose(e, root, &lists, t.me, &MIX, &mut Under { tree, out }, pairs, end).map_err(lost)?;
    }
    Ok(Found { root: lists, value, mixed, lines: tree.visits().saturating_sub(before), kept })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use victris_engine::observe::View;
    use victris_engine::Engine;

    /// The first ticks of a game against one that stands still, 200 ms a turn. `silent`: in which the chip gives no answer. What was thought in each.
    fn game(aside: bool, ticks: i32, silent: std::ops::Range<i32>, flag: &'static AtomicBool) -> Vec<Option<Thought>> {
        let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
        let other = aside.then(|| open(&nets, On::Processor(1), 40_000).unwrap());
        let mut mind = Mind::new(chips::opened(&nets, On::Processor(1), 40_000, flag).unwrap(), other, 1);
        let e = Engine::shipped("columns-21");
        let mut t = Tracker::for_engine(e.clone(), 0, 3);
        mind.begin(&mut t);
        let (mut s, mut sent) = (e.new_match(3), None);
        (0..ticks).map(|tick| {
            flag.store(silent.contains(&tick), Relaxed);
            t.observe(&View::from_state(&e, &s, 0), &[], sent);
            let begun = Instant::now();
            let thought = mind.think(&t, Till::Time(begun + Duration::from_millis(200)), None);
            assert!(begun.elapsed() < Duration::from_millis(200 + 60), "tick {tick} took {:?}", begun.elapsed());
            let turn = thought.as_ref().map_or(RawTurn::IDLE, |h| h.turn);
            sent = Some(turn);
            e.step(&mut s, &[turn, RawTurn::IDLE]);
            thought
        }).collect()
    }

    /// The processor thinks for a chip that falls silent, and gives its own work back once the chip has had its rest.
    #[test]
    fn a_silent_chip_costs_no_turn() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let thoughts = game(true, 22, 5..9, &FLAG);
        for (tick, h) in thoughts.iter().enumerate() {
            assert!(h.as_ref().is_some_and(|h| h.lines > 20), "tick {tick}: {:?}", h.as_ref().map(|h| h.lines));
        }
    }

    /// Without another to think for it, a turn is lost only while nothing comes.
    #[test]
    fn it_thinks_again_as_soon_as_answers_come() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let thoughts = game(false, 8, 3..5, &FLAG);
        assert_eq!(thoughts.iter().map(|h| h.is_some()).collect::<Vec<_>>(), [true, true, true, false, false, true, true, true]);
    }

    /// A search by lines has no time to end by, so on a busy machine it waits.
    #[test]
    fn lines_without_a_clock_are_waited_for() {
        static FLAG: AtomicBool = AtomicBool::new(true);
        let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
        let mut mind = Mind::new(chips::opened(&nets, On::Processor(1), 40_000, &FLAG).unwrap(), None, 1);
        let e = Engine::shipped("columns-21");
        let (s, mut t) = (e.new_match(3), Tracker::for_engine(e.clone(), 0, 3));
        mind.begin(&mut t);
        t.observe(&View::from_state(&e, &s, 0), &[], None);
        std::thread::scope(|sc| {
            sc.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                FLAG.store(false, Relaxed);
            });
            let h = mind.think(&t, Till::Lines(300), None);
            assert!(h.is_some_and(|h| h.lines >= 280));
        });
    }
}
