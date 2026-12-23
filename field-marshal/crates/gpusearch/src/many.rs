//! One search with several whole trees of the same position side by side: each has a fast core of its own, its own store and its own batches, and they share the GPU (or
//! one of them has the Neural Engine). One tree keeps one core busy and leaves most of a Mac idle. The lines of the root's turns are added up when the search is over, and
//! until then no tree knows of the others, so nothing can go wrong between them. (Or, with `telling`, some twenty times in a search each adds what it knows of the
//! positions near the root to what the others know, `tops.rs`, so that all choose their turns there by the lines of all.)
//!
//! With the same numbers the trees would differ only by when their batches come back. So each pulls a little harder or softer towards the network's shares than the one
//! before it (`pulls`). Guesses at a fighter out of sight are dealt out: a tree takes some of them and has the whole time for those (`guesses`).

use std::time::{Duration, Instant};
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn, State};

use crate::clock;
use crate::flow::{Chip, Flow, Lead, Lost, Not};
use crate::rank::{self, Leaves};
use crate::tops::{self, Tops, TopsHow};

type Turns = [Vec<(RawTurn, u32, f32)>; 2];

pub struct Many<C: Chip> {
    pub trees: Vec<Flow<C>>,
    /// which of them stand at the root; the others start there when the next search begins
    has: Vec<bool>,
    map: usize,
    /// how far their threads leave the fast cores to others
    pub leaves: Leaves,
    /// batches of all so far, and those handed over while a search held back
    pub batches: u64,
    pub held: u64,
    /// for each tree where the turns that `root` said last are in its own lists
    at: Vec<[Vec<Option<usize>>; 2]>,
}

/// One guess at where a fighter out of sight is, and how likely it is.
pub struct Guess {
    pub root: State,
    pub cfg: PvConfig,
    pub weight: f32,
}
/// What the search of a guess found.
pub struct Said {
    pub root: Turns,
    pub earned: [Vec<(RawTurn, f32)>; 2],
    pub value: f32,
    pub lines: u32,
    /// when it began, when it was to end, and when it did
    pub times: [Instant; 3],
}

/// How much harder than the playbook says each tree pulls: the first as it says, then in turn softer and harder by `apart` a step.
pub fn pulls(trees: usize, apart: f32) -> Vec<f32> {
    (0..trees).map(|k| 1.0 + apart * k.div_ceil(2) as f32 * if k % 2 == 1 { -1.0 } else { 1.0 }).collect()
}

/// Which tree takes which guesses: the likeliest first, each to the tree with the least so far. With fewer guesses than trees the likeliest are searched by several.
pub fn deal(weights: &[f32], trees: usize) -> Vec<Vec<usize>> {
    let mut jobs: Vec<(usize, f32)> = weights.iter().copied().enumerate().collect();
    while !jobs.is_empty() && jobs.len() < trees {
        let part = |g: usize, more: usize| weights[g] / (jobs.iter().filter(|j| j.0 == g).count() + more) as f32;
        let most = (0..weights.len()).max_by(|a, b| part(*a, 0).total_cmp(&part(*b, 0))).unwrap_or(0);
        let part = part(most, 1);
        jobs.iter_mut().filter(|j| j.0 == most).for_each(|j| j.1 = part);
        jobs.push((most, part));
    }
    jobs.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut of = vec![(Vec::new(), 0.0f32); trees.max(1)];
    for (g, w) in jobs {
        let k = (0..of.len()).min_by(|a, b| of[*a].1.total_cmp(&of[*b].1)).unwrap_or(0);
        of[k].0.push(g);
        of[k].1 += w;
    }
    of.into_iter().map(|t| t.0).collect()
}

/// `more` goes to `all`, lines and means together.
fn join(all: &mut Turns, more: Turns) {
    for (all, more) in all.iter_mut().zip(more) {
        for t in more {
            match all.iter_mut().find(|a| a.0 == t.0) {
                Some(a) => {
                    let n = a.1 + t.1;
                    if n > 0 { a.2 = ((a.1 as f64 * a.2 as f64 + t.1 as f64 * t.2 as f64) / n as f64) as f32; }
                    a.1 = n;
                }
                None => all.push(t),
            }
        }
    }
}
fn join_earned(all: &mut [Vec<(RawTurn, f32)>; 2], more: [Vec<(RawTurn, f32)>; 2]) {
    for (all, more) in all.iter_mut().zip(more) {
        for t in more {
            match all.iter_mut().find(|a| a.0 == t.0) {
                Some(a) => a.1 += t.1,
                None => all.push(t),
            }
        }
    }
}
/// The part of `lines` that tree `k` of `n` does; no end stays none.
fn part(lines: u32, k: usize, n: usize) -> u32 {
    if lines == u32::MAX { return lines; }
    lines / n as u32 + (k < lines as usize % n) as u32
}

impl<C: Chip + Send> Many<C> {
    pub fn new(trees: Vec<Flow<C>>) -> Many<C> {
        let n = trees.len();
        Many { trees, has: vec![false; n], map: 0, leaves: 0, batches: 0, held: 0, at: Vec::new() }
    }
    /// From the next trees planted on they tell each other what they know near the root. None: they don't.
    pub fn telling(&mut self, how: Option<TopsHow>) {
        let mut tops = how.map(|h| Tops::among(h, self.trees.len()).into_iter());
        for f in &mut self.trees { f.tops = tops.as_mut().and_then(Iterator::next).map(Box::new); }
        self.has.fill(false);
    }
    /// All trees stand at this root and tell each other: they have the same numbers there.
    fn agree(&self) -> bool { self.has.iter().all(|h| *h) && self.trees.iter().all(|f| f.tops.is_some()) }
    /// All of them know the same, whoever ended first.
    fn level(&mut self) {
        if !self.agree() { return; }
        for _ in 0..2 { self.trees.iter_mut().for_each(|f| f.tell(true)); }
    }
    fn goes(&mut self, turns: Option<[RawTurn; 2]>) {
        let mut all: Vec<&mut Tops> = self.trees.iter_mut().filter_map(|f| f.tops.as_deref_mut()).collect();
        Tops::go(&mut all, turns);
    }
    /// The same for every tree at once, the first on this thread and each other one on a thread of its own.
    fn each<R: Send>(&mut self, until: Option<Instant>, what: impl Fn(usize, bool, &mut Flow<C>) -> R + Sync) -> Vec<R> {
        let (leaves, what, has) = (self.leaves, &what, &self.has);
        std::thread::scope(|t| {
            let mut trees = self.trees.iter_mut().enumerate();
            let first = trees.next();
            let others: Vec<_> = trees.map(|(k, f)| t.spawn(move || {
                let _spare = rank::spare_until(leaves, until);
                if leaves == 0 { rank::fast(); }
                what(k, has[k], f)
            })).collect();
            let first = first.map(|(k, f)| what(k, has[k], f));
            first.into_iter().chain(others.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))).collect()
        })
    }

    pub fn stay_ready(&mut self) {
        for f in &mut self.trees { f.chip.stay_ready(); }
    }
    /// No tree can be used until `recover`.
    pub fn lost(&self) -> bool { self.trees.iter().all(Flow::lost) }
    /// (`Flow::recover`: one is enough to go on with)
    pub fn recover(&mut self) -> bool {
        for (f, has) in self.trees.iter_mut().zip(&mut self.has) { *has &= !f.lost(); }
        self.trees.iter_mut().fold(false, |any, f| f.recover() | any)
    }
    /// Whether what it says of the root can be true: a tree that can't doesn't count any more.
    pub fn sound(&mut self) -> bool {
        for (f, has) in self.trees.iter_mut().zip(&mut self.has) { *has = *has && f.sound(); }
        self.has.contains(&true)
    }
    /// Forgets the trees and starts them at `s` (`Flow::plant_by`).
    pub fn plant_by(&mut self, map: usize, s: &State, cfg: &PvConfig, until: Option<Instant>) -> Result<(), Not> {
        self.map = map;
        let mut r = self.each(until, |_, _, f| { f.recover(); f.plant_by(map, s, cfg, until) });
        self.has = r.iter().map(Result::is_ok).collect();
        self.goes(None);
        if self.has.contains(&true) { Ok(()) } else { r.swap_remove(0) }
    }
    pub fn due(&mut self, by: Option<Instant>) {
        for f in &mut self.trees { f.due(by); }
    }
    /// The position the game came to becomes the root (`Flow::advance_to`). A tree that has nothing there starts anew when the next search begins. false: none has.
    pub fn advance_to(&mut self, e: &Engine, old: &State, now: &State, cfg: &PvConfig) -> bool {
        if self.trees.iter().any(|f| f.tops.is_some()) {
            // (all by the same turns: the ones that most lines went through)
            for (f, has) in self.trees.iter_mut().zip(&mut self.has) { *has = *has && f.at_rest(); }
            let way = self.trees.iter_mut().zip(&self.has).filter(|t| *t.1).find_map(|(f, _)| tops::way(f, e, old, now));
            let Some(turns) = way else { return false };
            self.has = self.each(None, |_, has, f| has && f.advance(&turns, cfg));
            self.goes(Some(turns));
            self.level();
            return self.has.contains(&true);
        }
        self.has = self.each(None, |_, has, f| has && f.advance_to(e, old, now, cfg));
        self.has.contains(&true)
    }
    pub fn aim(&mut self, s: &State, cfg: &PvConfig) {
        for (f, _) in self.trees.iter_mut().zip(&self.has).filter(|t| *t.1) { f.aim(s, cfg); }
    }

    /// `lines` more from the root `lead.root`, an equal part by each tree, or until `until`; `ahead` batches out for each. Returns how many it was. It is lost only when
    /// all are.
    pub fn run(&mut self, lines: u32, until: Option<Instant>, ahead: usize, lead: &Lead) -> Result<u32, Lost> {
        if let Some(t) = self.trees.first_mut().and_then(|f| f.tops.as_mut()) { t.line_up(); }
        let (map, n) = (self.map, self.trees.len());
        let r = self.each(until, |k, has, f| {
            if !has {
                if !(f.recover() && f.plant_by(map, lead.root, lead.cfg, until).is_ok()) {
                    if let Some(t) = &mut f.tops { t.leave(); }
                    return (Err(Lost), 0, 0);
                }
                if let Some(t) = &mut f.tops { t.anew(); }
            }
            let (was, from) = ((f.batches, f.held), f.told().0.lines);
            if let Some(t) = &mut f.tops { t.begin(from, part(lines, k, n), until, until.is_none()); }
            let r = f.run(part(lines, k, n), until, ahead, Some(lead));
            if r.is_ok() { f.tell(true) } else if let Some(t) = &mut f.tops { t.leave(); }
            (r, f.batches - was.0, f.held - was.1)
        });
        let r = self.after(r.into_iter().map(|r| (r.0.map(Some), r.1, r.2)).collect()).map(|n| n.unwrap_or(0));
        self.level();
        r
    }
    /// In the wait for the next move, with turn `ours` of fighter `me` for every line (`Flow::ponder`). None: that turn is not one of the root's.
    pub fn ponder(&mut self, me: usize, ours: &RawTurn, lines: u32, until: Option<Instant>, ahead: usize) -> Result<Option<u32>, Lost> {
        let n = self.trees.len();
        let r = self.each(until, |k, has, f| {
            if !has { return (Ok(None), 0, 0); }
            let was = (f.batches, f.held);
            let r = f.ponder(me, ours, part(lines, k, n), until, ahead);
            (r, f.batches - was.0, f.held - was.1)
        });
        let had = std::mem::take(&mut self.has);
        let r = self.after(r);
        for (has, had) in self.has.iter_mut().zip(had) { *has &= had; }
        r
    }
    /// What the trees did: how many lines together, None where none had anything to do.
    fn after(&mut self, r: Vec<(Result<Option<u32>, Lost>, u64, u64)>) -> Result<Option<u32>, Lost> {
        self.has = r.iter().map(|r| r.0.is_ok()).collect();
        self.batches += r.iter().map(|r| r.1).sum::<u64>();
        self.held += r.iter().map(|r| r.2).sum::<u64>();
        if !self.has.contains(&true) { return Err(Lost); }
        Ok(r.into_iter().filter_map(|r| r.0.ok().flatten()).reduce(|a, b| a + b))
    }

    /// Searches guesses at the root, in the end each with a part of the lines, or of the trees' time until `until`, as large as it is likely. The trees are of no use to
    /// the next search then. None for a guess that there was no time for, or whose tree is lost.
    pub fn guesses(&mut self, map: usize, e: &Engine, net: Option<&victris_engine::pvnet::PvNet>, of: &[Guess], lines: u32, until: Option<Instant>, ahead: usize) -> Vec<Option<Said>> {
        self.map = map;
        let deal = deal(&of.iter().map(|g| g.weight).collect::<Vec<_>>(), self.trees.len());
        let (deal, begun) = (&deal, clock::now());
        let copies = |g: usize| deal.iter().flatten().filter(|j| **j == g).count() as f32;
        let r = self.each(until, |k, _, f| {
            let sum: f32 = deal[k].iter().map(|g| of[*g].weight / copies(*g)).sum::<f32>().max(1e-9);
            let (mut spent, mut said, mut did) = (0.0, Vec::new(), (0, 0));
            for &g in &deal[k] {
                let now = clock::now();
                // (a search may end some ms after its time, as it waits for the last answers. Of the guesses left then each would take its first batch and such a wait too)
                if until.is_some_and(|u| !said.is_empty() && now + Duration::from_millis(5) > u) { break; }
                let weight = of[g].weight / copies(g);
                spent += weight / sum;
                let end = until.map(|u| (begun + u.saturating_duration_since(begun).mul_f32(spent.min(1.0))).max(now + Duration::from_millis(3)));
                let lead = Lead { e, cfg: &of[g].cfg, root: &of[g].root, net };
                if !(f.recover() && f.plant_by(map, lead.root, lead.cfg, until).is_ok()) { break; }
                let lines = if lines == u32::MAX { lines } else { ((lines as f32 * weight) as u32).max(1) };
                let r = f.run(lines, end, ahead, Some(&lead));
                did = (did.0 + f.batches, did.1 + f.held);
                let Ok(lines) = r else { break };
                said.push((g, Said { root: f.root(), earned: f.earned(lead.cfg), value: f.value(), lines, times: [now, end.unwrap_or(now), clock::now()] }));
            }
            (said, did)
        });
        self.has.fill(false);
        let mut all: Vec<Option<Said>> = of.iter().map(|_| None).collect();
        for (said, did) in r {
            self.batches += did.0;
            self.held += did.1;
            for (g, s) in said {
                match &mut all[g] {
                    none @ None => *none = Some(s),
                    Some(a) => {
                        let n = (a.lines as f64, s.lines as f64);
                        a.value = ((n.0 * a.value as f64 + n.1 * s.value as f64) / (n.0 + n.1).max(1.0)) as f32;
                        join(&mut a.root, s.root);
                        join_earned(&mut a.earned, s.earned);
                        a.lines += s.lines;
                        a.times = [a.times[0].min(s.times[0]), a.times[1].max(s.times[1]), a.times[2].max(s.times[2])];
                    }
                }
            }
        }
        all
    }

    fn standing(&mut self) -> impl Iterator<Item = &mut Flow<C>> { self.trees.iter_mut().zip(&self.has).filter(|t| *t.1).map(|t| t.0) }
    /// Lines that went through the roots.
    pub fn visits(&mut self) -> u32 { if self.agree() { return self.trees[0].visits(); } self.standing().map(|f| f.visits()).sum() }
    /// Each fighter's turns at the root with the lines of all trees and their mean result.
    pub fn root(&mut self) -> Turns {
        let of: Vec<Turns> = self.trees.iter_mut().zip(&self.has).map(|(f, has)| if *has { f.root() } else { Default::default() }).collect();
        let mut all = Turns::default();
        for l in &of[..if self.agree() { 1 } else { of.len() }] { join(&mut all, l.clone()); }
        self.at = of.iter().map(|l| [0, 1].map(|x| all[x].iter().map(|a| l[x].iter().position(|b| b.0 == a.0)).collect())).collect();
        all
    }
    /// The lines each turn at the root earned.
    pub fn earned(&mut self, cfg: &PvConfig) -> [Vec<(RawTurn, f32)>; 2] {
        if self.agree() { return self.trees[0].earned(cfg); }
        let mut all = Default::default();
        for f in self.standing() { join_earned(&mut all, f.earned(cfg)); }
        all
    }
    /// The root's value for fighter 0.
    pub fn value(&mut self) -> f32 {
        let (n, w) = self.standing().map(|f| (f.visits() as f64 + 1.0, f.value() as f64)).fold((0.0, 0.0), |a, t| (a.0 + t.0, a.1 + t.0 * t.1));
        if n > 0.0 { (w / n) as f32 } else { 0.0 }
    }
    /// `Flow::pair`, by the places of the turns in what `root` said last.
    pub fn pair(&mut self, i: usize, j: usize) -> (f32, u32) {
        if self.agree() { return self.told_pair(i, j); }
        let (mut n, mut w) = (0u32, 0.0f64);
        for ((f, at), _) in self.trees.iter_mut().zip(&self.at).zip(&self.has).filter(|t| *t.1) {
            let (Some(Some(i)), Some(Some(j))) = (at[0].get(i), at[1].get(j)) else { continue };
            let (mean, lines) = f.pair(*i, *j);
            n += lines;
            w += lines as f64 * mean as f64;
        }
        (if n > 0 { (w / n as f64) as f32 } else { 0.0 }, n)
    }
    /// The same for trees that tell each other: what the board has of the position after them, and what each tree did there since it last came by.
    fn told_pair(&mut self, i: usize, j: usize) -> (f32, u32) {
        let (mut n, mut w, mut first, mut said) = (0i64, 0.0f64, 0.0, false);
        for (f, at) in self.trees.iter_mut().zip(&self.at) {
            let (Some(Some(i)), Some(Some(j))) = (at[0].get(i), at[1].get(j)) else { continue };
            let Some(d) = f.after(*i, *j) else { continue };
            let codes = f.codes(*i, *j);
            let board = f.tops.as_ref().and_then(|t| t.after(codes));
            if let Some(b) = board.filter(|_| !said) { (n, w, said) = (n + b.0, w + b.1, true); }
            let had = board.map_or((0, 0.0), |b| (b.2, b.3));
            // (the line that found the position has the network's word for a result: it counts once for each tree that is not told of the others')
            let own = (d.0 as i64 - had.0 as i64, d.1 as f64 - had.1 as f64);
            if board.is_none() { (n, w) = (n + 1, w + d.2 as f64); }
            (n, w, first) = (n + own.0, w + own.1, d.2 as f64);
        }
        if said { (n, w) = (n + 1, w + first); }
        (if n > 0 { (w / n as f64) as f32 } else { 0.0 }, n.max(0) as u32)
    }
    /// `Flow::fill_pairs`, an equal part by each tree. The places are those in what `root` said last.
    pub fn fill_pairs(&mut self, pairs: &[(usize, usize)], floor: u32, lines: u32, until: Option<Instant>, ahead: usize) -> Result<u32, Lost> {
        // (of trees that tell each other each goes on until the pair has all of them, or the time is up: which of the lines are its own is not told apart there)
        let told = self.agree();
        let at = std::mem::take(&mut self.at);
        let n = self.has.iter().filter(|h| **h).count().max(1);
        let which: Vec<usize> = self.has.iter().scan(0, |k, h| { *k += *h as usize; Some(*k - *h as usize) }).collect();
        let r = self.each(until, |k, has, f| {
            if !has || at.len() <= k { return (Ok(None), 0, 0, has); }
            let own: Vec<_> = pairs.iter().filter_map(|p| Some(((*at[k][0].get(p.0)?)?, (*at[k][1].get(p.1)?)?))).collect();
            let was = (f.batches, f.held);
            let r = f.fill_pairs(&own, if told { floor } else { floor.div_ceil(n as u32) }, part(lines, which[k], n), until, ahead);
            (r.map(Some), f.batches - was.0, f.held - was.1, has)
        });
        self.at = at;
        let had: Vec<bool> = r.iter().map(|r| r.3).collect();
        let r = self.after(r.into_iter().map(|r| (r.0, r.1, r.2)).collect()).map(|n| n.unwrap_or(0));
        for (has, had) in self.has.iter_mut().zip(had) { *has &= had; }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_pull_apart_on_both_sides() {
        assert_eq!(pulls(1, 0.25), [1.0]);
        assert_eq!(pulls(4, 0.25), [1.0, 0.75, 1.25, 0.5]);
    }
    #[test]
    fn every_guess_has_a_tree_and_every_tree_a_guess() {
        assert_eq!(deal(&[0.5, 0.2, 0.2, 0.1], 2), [vec![0], vec![1, 2, 3]]);
        assert_eq!(deal(&[1.0], 3), [vec![0], vec![0], vec![0]]);
        let of = deal(&[0.7, 0.3], 4);
        assert_eq!(of.iter().flatten().filter(|g| **g == 0).count(), 3);
        assert_eq!(of.iter().flatten().filter(|g| **g == 1).count(), 1);
        assert!(deal(&[], 2).iter().all(Vec::is_empty));
    }
}
