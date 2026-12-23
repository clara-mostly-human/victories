//! The next few ticks as a game in which neither fighter sees the other's turn, every turn of both on every tick, with the
//! network judging the positions they end in (`store_miss` "net-all").
//!
//! The solver of `grow3` counts hp, and most of its cuts rest on how much hp a tick can cost. None of that holds for what a
//! network says of a position, so this one leaves out only what is certain whatever the ends are worth (from -1 lost to 1 won):
//!   - a game is solved over the few turns its solution hangs on; then every other turn of either is held against the
//!     other's mix, and the first that does better by more than `NEAR` is put in, until none does;
//!   - to hold a turn against a mix only a limit is asked for ("is it worth at least so much to us?", `at_least`), which one
//!     good way to play shows, without the worth itself;
//!   - a position is first solved a tick shallower: what was played there is where the search for the answer starts.
//! A position met again, on whatever way, is not solved again. A kill within the ticks is a game won.

use crate::netsolve::{play, AsItIs, Asked, Desk, Kit, NEAR};
use crate::storeplay::solver::lp_game;
use std::collections::HashMap;
use std::rc::Rc;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::same_position;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

type Mix = Vec<(usize, f64)>;

/// What is known of a position with some ticks to go.
#[derive(Clone)]
struct Known {
    low: f64,
    high: f64,
    /// (once solved) how both play, by their places in the lists
    mix: Option<Rc<[Mix; 2]>>,
}

pub struct All<'a> {
    k: Kit<'a>,
    d: Desk,
    known: HashMap<(u64, u32), Known, std::hash::BuildHasherDefault<AsItIs>>,
    /// games of one tick, and of more, solved for their worth; limits asked for and not known yet
    pub solved: [u64; 2],
    pub asked: u64,
}

pub struct Answer {
    /// for the fighter asked about, from -1 (loses) to 1 (wins)
    pub worth: f64,
    pub mix: Vec<(RawTurn, f32)>,
    pub theirs: Vec<(RawTurn, f32)>,
    /// how many turns each had to choose from
    pub turns: [usize; 2],
    pub reads: u64,
}

const SURE: f64 = 1e-9;

impl<'a> All<'a> {
    pub fn new(e: &'a Engine, net: &'a PvNet, x: usize, ask: &Asked) -> All<'a> {
        All { k: Kit::new(e, net, x, ask.until), d: Desk::new(), known: HashMap::default(), solved: [0; 2], asked: 0 }
    }

    /// `s` over `ticks` ticks. None: time is up.
    pub fn solve(&mut self, s: &State, ticks: u32) -> Option<Answer> {
        let worth = self.worth(s, ticks)?;
        let l = self.lists(s);
        let mix = self.known.get(&(same_position(s), ticks))?.mix.clone()?;
        let of = |z: usize| {
            let mut m: Vec<(RawTurn, f32)> = mix[z].iter().map(|(i, p)| (l[z][*i], *p as f32)).collect();
            m.sort_by(|a, b| b.1.total_cmp(&a.1));
            m
        };
        Some(Answer { worth, mix: of(0), theirs: of(1), turns: [l[0].len(), l[1].len()], reads: self.k.reads() })
    }

    /// The same with every pair of turns on every tick, for a check.
    pub fn plain(&mut self, s: &State, ticks: u32) -> Option<f64> {
        if let Some(v) = self.end(s, ticks) {
            return Some(v);
        }
        let l = self.lists(s);
        let mut m = Vec::with_capacity(l[0].len() * l[1].len());
        for a in &l[0] {
            for b in &l[1] {
                m.push(self.plain(&self.k.after(s, *a, *b), ticks - 1)?);
            }
        }
        Some(lp_game(&m, l[0].len(), l[1].len()).0)
    }

    /// Every turn of ours and of theirs, those the network likes best first.
    fn lists(&mut self, s: &State) -> [Vec<RawTurn>; 2] {
        self.k.lists(&mut self.d, s, true).map(|l| l.into_iter().map(|t| t.0).collect())
    }

    /// The worth of a position that is played no further.
    fn end(&mut self, s: &State, left: u32) -> Option<f64> {
        self.k.over(s).or_else(|| (left == 0).then(|| self.read(std::slice::from_ref(s))[0]))
    }

    fn read(&mut self, l: &[State]) -> Vec<f64> {
        let mut out = Vec::with_capacity(l.len());
        self.k.judge(&mut self.d, l, &mut out);
        out
    }

    fn note(&mut self, at: (u64, u32), low: f64, high: f64, mix: Option<Rc<[Mix; 2]>>) {
        // (a move's own: the next starts with none of it)
        let n = self.known.entry(at).or_insert(Known { low: -1.0, high: 1.0, mix: None });
        (n.low, n.high) = (n.low.max(low), n.high.min(high));
        if mix.is_some() {
            n.mix = mix;
        }
    }

    /// The worth of `s` with `left` ticks to go.
    fn worth(&mut self, s: &State, left: u32) -> Option<f64> {
        if let Some(v) = self.end(s, left) {
            return Some(v);
        }
        let at = (same_position(s), left);
        if let Some(n) = self.known.get(&at).filter(|n| n.mix.is_some()) {
            return Some(n.low);
        }
        if self.k.late() {
            return None;
        }
        let l = self.lists(s);
        let (nr, nc) = (l[0].len(), l[1].len());
        if left == 1 {
            self.solved[0] += 1;
            let mut m = vec![f64::NAN; nr * nc];
            let (v, xs, ys) = play(nr, nc, (vec![0], vec![0]), NEAR, &mut m, |want, m| {
                let ends: Vec<State> = want.iter().map(|(i, j)| self.k.after(s, l[0][*i], l[1][*j])).collect();
                self.read(&ends).into_iter().zip(want).for_each(|(v, (i, j))| m[i * nc + j] = v);
                true
            })?;
            self.exactly(at, v, [xs, ys]);
            return Some(v);
        }
        self.solved[1] += 1;
        self.worth(s, left - 1)?;
        let first = self.known[&(at.0, left - 1)].mix.clone()?;
        let mut by = [0, 1].map(|z| first[z].iter().map(|m| m.0).collect::<Vec<usize>>());
        let mut m: HashMap<(usize, usize), f64> = HashMap::new();
        loop {
            for i in &by[0] {
                for j in &by[1] {
                    if !m.contains_key(&(*i, *j)) {
                        let v = self.worth(&self.k.after(s, l[0][*i], l[1][*j]), left - 1)?;
                        m.insert((*i, *j), v);
                    }
                }
            }
            let small: Vec<f64> = by[0].iter().flat_map(|i| by[1].iter().map(|j| m[&(*i, *j)]).collect::<Vec<_>>()).collect();
            let (v, gx, gy) = lp_game(&small, by[0].len(), by[1].len());
            let mix = [(0, gx), (1, gy)].map(|(z, g): (usize, Vec<f64>)| by[z].iter().copied().zip(g).filter(|k| k.1 > SURE).collect::<Mix>());
            let mut better = false;
            for z in 0..2 {
                if let Some(t) = self.answer_to(s, left, &l, z, &mix[z], if z == 0 { v - NEAR } else { v + NEAR }, &by[1 - z])? {
                    by[1 - z].push(t);
                    better = true;
                }
            }
            if !better {
                self.exactly(at, v, mix);
                return Some(v);
            }
        }
    }

    fn exactly(&mut self, at: (u64, u32), v: f64, mix: [Mix; 2]) {
        self.note(at, v, v, Some(Rc::new(mix)));
        let n = self.known.get_mut(&at).unwrap();
        (n.low, n.high) = (v, v);
    }

    /// Is `s` with `left` ticks to go worth at least `t` to us?
    fn at_least(&mut self, s: &State, left: u32, t: f64) -> Option<bool> {
        if t <= -1.0 {
            return Some(true);
        }
        if let Some(v) = self.end(s, left) {
            return Some(v >= t);
        }
        let at = (same_position(s), left);
        if let Some(n) = self.known.get(&at) {
            if n.low >= t || n.high < t {
                return Some(n.low >= t);
            }
        }
        if self.k.late() {
            return None;
        }
        self.asked += 1;
        let l = self.lists(s);
        if left == 1 {
            return self.at_least_one(s, at, &l, t);
        }
        let v = self.worth(s, left - 1)?;
        let first = self.known[&(at.0, left - 1)].mix.clone()?;
        // what each did a tick shallower may already show it, for the one it speaks for first
        for z in if v >= t { [0, 1] } else { [1, 0] } {
            if self.answer_to(s, left, &l, z, &first[z], if z == 0 { t } else { t - SURE }, &[])?.is_none() {
                if z == 0 { self.note(at, t, 1.0, None) } else { self.note(at, -1.0, t - SURE, None) }
                return Some(z == 0);
            }
        }
        Some(self.worth(s, left)? >= t)
    }

    /// `at_least` with one tick to go: the game is solved only until it is clear.
    fn at_least_one(&mut self, s: &State, at: (u64, u32), l: &[Vec<RawTurn>; 2], t: f64) -> Option<bool> {
        let (nr, nc) = (l[0].len(), l[1].len());
        let mut m = vec![f64::NAN; nr * nc];
        let mut by = [vec![0usize], vec![0usize]];
        let mut mix: [Mix; 2] = [vec![(0, 1.0)], vec![(0, 1.0)]];
        // (0: what our mix is sure of, 1: what theirs holds us to), begun with the one that is likelier to show it
        let mut z = (self.end(s, 0)? < t) as usize;
        loop {
            // every turn of the one against the mix of the other
            let n = [nc, nr][z];
            let cell = |i: usize, k: usize| if z == 0 { i * nc + k } else { k * nc + i };
            let want: Vec<(usize, usize)> = (0..n).flat_map(|k| mix[z].iter().map(move |(i, _)| (*i, k))).filter(|(i, k)| m[cell(*i, *k)].is_nan()).collect();
            let ends: Vec<State> = want.iter().map(|(i, k)| { let (a, b) = if z == 0 { (*i, *k) } else { (*k, *i) }; self.k.after(s, l[0][a], l[1][b]) }).collect();
            self.read(&ends).into_iter().zip(&want).for_each(|(v, (i, k))| m[cell(*i, *k)] = v);
            let of = |k: usize| mix[z].iter().map(|(i, w)| w * m[cell(*i, k)]).sum::<f64>();
            let sign = if z == 0 { 1.0 } else { -1.0 };
            let (best, v) = (0..n).map(|k| (k, of(k))).min_by(|a, b| (sign * a.1).total_cmp(&(sign * b.1)))?;
            if z == 0 && v >= t {
                self.note(at, v, 1.0, None);
                return Some(true);
            }
            if z == 1 && v < t {
                self.note(at, -1.0, v, None);
                return Some(false);
            }
            if by[1 - z].contains(&best) {
                // neither can do better: solved
                return Some(self.worth(s, 1)? >= t);
            }
            by[1 - z].push(best);
            let need: Vec<(usize, usize)> = by[0].iter().flat_map(|i| by[1].iter().map(|j| (*i, *j)).collect::<Vec<_>>()).filter(|(i, j)| m[i * nc + j].is_nan()).collect();
            let ends: Vec<State> = need.iter().map(|(i, j)| self.k.after(s, l[0][*i], l[1][*j])).collect();
            self.read(&ends).into_iter().zip(&need).for_each(|(v, (i, j))| m[i * nc + j] = v);
            let small: Vec<f64> = by[0].iter().flat_map(|i| by[1].iter().map(|j| m[i * nc + j]).collect::<Vec<_>>()).collect();
            let (v, gx, gy) = lp_game(&small, by[0].len(), by[1].len());
            mix = [(0, gx), (1, gy)].map(|(z, g): (usize, Vec<f64>)| by[z].iter().copied().zip(g).filter(|k| k.1 > SURE).collect::<Mix>());
            z = (v < t) as usize;
        }
    }

    /// The first turn of the other found that brings `mix` of side `z` below `t` (ours), or above it (theirs); None: there is none.
    /// `but`: turns that are known not to.
    fn answer_to(&mut self, s: &State, left: u32, l: &[Vec<RawTurn>; 2], z: usize, mix: &Mix, t: f64, but: &[usize]) -> Option<Option<usize>> {
        let after = |me: &Self, i: usize, k: usize| if z == 0 { me.k.after(s, l[0][i], l[1][k]) } else { me.k.after(s, l[0][k], l[1][i]) };
        let sign = if z == 0 { 1.0 } else { -1.0 };
        // what each comes to by a tick less, the most promising first
        let mut all: Vec<(f64, usize, Vec<(State, f64, f64)>)> = Vec::new();
        if left == 2 {
            // (read together, which is quicker)
            let ends: Vec<State> = (0..l[1 - z].len()).filter(|k| !but.contains(k)).flat_map(|k| mix.iter().map(move |m| (m.0, k))).map(|(i, k)| after(self, i, k)).collect();
            self.read(&ends);
        }
        for k in (0..l[1 - z].len()).filter(|k| !but.contains(k)) {
            let mut cells = Vec::with_capacity(mix.len());
            for (i, w) in mix {
                let st = after(self, *i, k);
                let v = self.worth(&st, if self.k.over(&st).is_some() { 0 } else { left - 2 })?;
                cells.push((st, *w, v));
            }
            all.push((sign * cells.iter().map(|c| c.1 * c.2).sum::<f64>(), k, cells));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, k, mut cells) in all {
            let mut exact: Vec<bool> = cells.iter().map(|c| self.k.over(&c.0).is_some()).collect();
            loop {
                let sum: f64 = cells.iter().map(|c| c.1 * c.2).sum();
                let open: f64 = cells.iter().zip(&exact).filter(|c| !c.1).map(|c| c.0 .1).sum();
                // how much what is not settled yet may be off
                let room = sign * (sum - t);
                if open == 0.0 {
                    if room < 0.0 {
                        return Some(Some(k));
                    }
                    break;
                }
                let next = if room < 0.0 {
                    (0..cells.len()).filter(|n| !exact[*n]).max_by(|a, b| cells[*a].1.total_cmp(&cells[*b].1))
                } else {
                    let mut off = None;
                    for n in (0..cells.len()).filter(|n| !exact[*n]) {
                        let bar = cells[n].2 - sign * room / open;
                        let ok = if z == 0 { self.at_least(&cells[n].0, left - 1, bar)? } else { bar >= 1.0 || !self.at_least(&cells[n].0, left - 1, bar + SURE)? };
                        if !ok {
                            off = Some(n);
                            break;
                        }
                    }
                    off
                };
                let Some(n) = next else { break };
                cells[n].2 = self.worth(&cells[n].0, left - 1)?;
                exact[n] = true;
            }
        }
        Some(None)
    }
}
