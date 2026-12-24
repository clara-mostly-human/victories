//! The search's rule, one line at a time and as plainly as it can be written. The bots' search (`victris_gpusearch::lines`) is held against it line for line, and
//! tests get their positions from its games. Nobody plays with it: it is some twenty times slower.
//!
//! Both fighters move at once. Each has its own list of turns at a position, with the lines that took each turn and their results, and picks by that alone: the
//! best result so far, plus a pull towards turns that the network likes and that few lines took. A line ends where nobody has been yet, with the network's value
//! of that position, or at the end of the game, with its result.

use crate::dice::{pick, Rng};
use crate::offers::{lead_turns, read_by, widen, Act, Offers, Onward, LEAD_AT, PULL, UNSEEN};
use crate::pvnet::PvNet;
use crate::state::Since;
use crate::{Engine, RawTurn, State};
use std::collections::HashMap;

/// A line never runs longer than so many turns.
const DEPTH: usize = 80;

/// A position of the tree: its lists of turns, the lines that went on from it, their results for fighter 0 added up, its value.
#[derive(Clone, Debug)]
pub struct Node {
    pub turns: [Vec<Act>; 2],
    pub n: u32,
    pub w: f32,
    pub v: f32,
    over: bool,
}

pub struct Plain<'a> {
    e: &'a Engine,
    net: &'a PvNet,
    offers: Offers,
    /// the position at the root, and its place in the tree
    pub at: State,
    root: usize,
    pub nodes: Vec<Node>,
    kids: HashMap<(usize, usize, usize), usize>,
    /// lines at the root when shots ahead were last looked for, and what was found out for them
    led: u32,
    onward: Onward,
}

/// `x` with the 11 digits that a half float has: so the search has the shares beside a position's lines.
pub fn half(x: f32) -> f32 {
    let far = x * 8193.0;
    far - (far - x)
}

impl<'a> Plain<'a> {
    pub fn new(e: &'a Engine, net: &'a PvNet, at: &State, offers: Offers) -> Plain<'a> {
        let mut p = Plain { e, net, offers, at: *at, root: 0, nodes: Vec::new(), kids: HashMap::new(), led: 0, onward: Onward::default() };
        let first = p.read(at);
        p.nodes.push(first);
        p.ready();
        p
    }
    fn read(&self, s: &State) -> Node {
        if let Some(v) = s.outcome() { return Node { turns: [Vec::new(), Vec::new()], n: 0, w: 0.0, v, over: true }; }
        let [(a, ours), (b, theirs)] = [0, 1].map(|f| read_by(self.e, self.net, s, f, self.offers.bits()));
        // (the likeliest turn first, those with the same share as the engine lists them)
        let turns = [ours, theirs].map(|mut l| {
            l.sort_by(|a, b| b.prior.total_cmp(&a.prior));
            l
        });
        Node { turns, n: 0, w: 0.0, v: ((a - b) * 0.5).tanh(), over: false }
    }
    fn ready(&mut self) {
        widen(&mut self.nodes[self.root].turns, self.offers.even_root);
    }
    pub fn root(&self) -> &Node { &self.nodes[self.root] }
    /// The turn with the most lines, of fighter `x`.
    pub fn best(&self, x: usize) -> RawTurn { self.root().turns[x].iter().rev().max_by_key(|a| a.n).map_or(RawTurn::IDLE, Act::turn) }

    /// The turn of fighter `x` that the next line takes from position `d`.
    fn pick(&self, d: usize, x: usize) -> usize {
        let (node, side) = (&self.nodes[d], [1.0, -1.0][x]);
        let pull = PULL * (node.n.max(1) as f32).sqrt();
        let mut best = (f32::MIN, 0);
        for (i, a) in node.turns[x].iter().enumerate() {
            let so_far = if a.n > 0 { a.w / a.n as f32 } else { side * node.v - UNSEEN };
            let price = if d == self.root { self.offers.price(x, &a.turn()) } else { 0.0 };
            let worth = so_far - price + half(a.prior) * pull / (1.0 + a.n as f32);
            if worth > best.0 { best = (worth, i); }
        }
        best.1
    }
    /// `lines` more lines. `lead`: with shots ahead of a moving target.
    pub fn run(&mut self, lines: u32, lead: bool) {
        for _ in 0..lines {
            let n = self.root().n;
            if lead && n >= LEAD_AT && (self.led == 0 || n >= 2 * self.led) {
                self.led = n;
                lead_turns(self.e, self.net, &self.offers, &self.at, &mut self.nodes[self.root].turns, &mut self.onward);
            }
            self.line();
        }
    }
    fn line(&mut self) {
        let (mut s, mut d, mut way) = (self.at, self.root, Vec::new());
        let v = loop {
            if self.nodes[d].over || way.len() == DEPTH { break self.nodes[d].v; }
            let [i, j] = [0, 1].map(|x| self.pick(d, x));
            way.push((d, i, j));
            self.e.step(&mut s, &[self.nodes[d].turns[0][i].turn(), self.nodes[d].turns[1][j].turn()]);
            if let Some(k) = self.kids.get(&(d, i, j)) {
                d = *k;
                continue;
            }
            let new = self.read(&s);
            self.kids.insert((d, i, j), self.nodes.len());
            self.nodes.push(new);
            break self.nodes[self.nodes.len() - 1].v;
        };
        for (d, i, j) in way {
            let node = &mut self.nodes[d];
            node.n += 1;
            node.w += v;
            for (x, k, v) in [(0, i, v), (1, j, -v)] {
                node.turns[x][k].n += 1;
                node.turns[x][k].w += v;
            }
        }
    }
    /// The position that these turns of the root lead to is the root from now on. false, and nothing changed: no line went there, or the game is over there.
    pub fn advance(&mut self, turns: &[RawTurn; 2]) -> bool {
        let [Some(i), Some(j)] = [0, 1].map(|x| self.root().turns[x].iter().position(|a| a.turn() == turns[x])) else { return false };
        let Some(&to) = self.kids.get(&(self.root, i, j)).filter(|k| !self.nodes[**k].over) else { return false };
        self.e.step(&mut self.at, turns);
        (self.root, self.led, self.onward) = (to, 0, Onward::default());
        self.ready();
        true
    }
}

/// The positions of `ticks` ticks of the network against itself at `lines` lines a move, from the 20th on (nobody shoots before), and the turns played there. One
/// move in eight is drawn from the lines, so that a match is not like the next. A match that ends is followed by another. For a network that has learned from it the
/// positions are fighter 0's knowledge (`State::since`).
pub fn game(e: &Engine, net: &PvNet, lines: u32, ticks: usize) -> Vec<(State, [RawTurn; 2])> {
    const EARLIER: usize = 20;
    let (mut rng, mut played) = (Rng::new(9), Vec::new());
    let begin = |seed: i64| State { since: if net.reads_since() { Since::new(0) } else { Since::NOBODY }, ..e.new_match(seed) };
    let mut p = Plain::new(e, net, &begin(3), Offers::default());
    for t in 0..EARLIER + ticks {
        p.run(lines.saturating_sub(p.root().n), false);
        let pair = [0, 1].map(|x| {
            let list: Vec<_> = p.root().turns[x].iter().map(|a| (a.turn(), a.n)).collect();
            pick(&list, if t % 8 == 7 { 1.0 } else { 0.0 }, &mut rng)
        });
        if t >= EARLIER { played.push((p.at, pair)); }
        if !p.advance(&pair) {
            let mut s = p.at;
            e.step(&mut s, &pair);
            p = Plain::new(e, net, &if s.result.is_some() { begin(t as i64) } else { s }, Offers::default());
        }
    }
    played
}
