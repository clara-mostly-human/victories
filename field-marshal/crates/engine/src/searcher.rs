//! The searcher: from a position, a short list of moves, each with its reason.
//!
//! It stands on the movement map (`movemap`) and on winning setups (`setups`). A setup is worked
//! backwards into sets of positions, one for every number of ticks, from which it can be made
//! sure of whatever the other does with its feet. For one position the searcher then plays each
//! of our moves against each of theirs and looks the outcomes up in those sets:
//!
//! - ours: "a wall push for 15 hp within 3 ticks, 2 of their 17 moves get out of it",
//! - theirs: "with 4 of their 17 moves they are sure of one on us", and whether every move of
//!   ours does that or only this one.
//!
//! What a move is worth against the plan of the game is not decided here.

use crate::geom::{add, chebyshev, octant, DIR_VEC, P};
use crate::movemap::{turn_of, Layer, MoveMap, GOS};
use crate::pvnet::turns_full;
use crate::rules::AttackKind;
use crate::setupbook::Book;
use crate::state::{FState, State};
use crate::stayout::go_of;
use crate::turn::AttackIn;
use crate::{Engine, RawTurn};

/// Wall pushes, worked backwards for every wait of the push.
///
/// All sets have the pusher first.
pub struct Pushes {
    /// hp a push into a wall takes, the push itself with it
    pub gain: i32,
    /// where a tick has to end for the push made in it to throw the other into a wall
    pub slam: Layer,
    /// `ready[j]`: a tick that ends here, with the push ready in it, ends in a wall push or one
    /// is sure within `j` ticks more
    ready: Vec<Layer>,
    /// `waiting[q][j]`: before a turn that starts with the push `q` ticks away, one is sure
    /// within `j + 1` ticks
    waiting: Vec<Vec<Layer>>,
    none: Layer,
}

impl Pushes {
    /// For wall pushes within `ticks` ticks.
    pub fn new(e: &Engine, m: &MoveMap, ticks: usize) -> Pushes {
        let (tiles, damage) = e
            .rules
            .attacks
            .iter()
            .find_map(|a| match a.kind {
                AttackKind::Burst { push } => Some((push, a.damage)),
                _ => None,
            })
            .expect("a push");
        // One that dashed this tick cannot be pushed in it, and one that dashed the tick before could
        // do nothing in it, the push included: its dash is as far off as only then.
        let r = &e.rules;
        let stood = |dash: i32| (r.dash_cooldown - 1 - r.dash_recovery..r.dash_cooldown - 1).contains(&dash);
        let slam = m.layer(|a, b, wa, wb| wb.held == 0 && !stood(wa.dash) && into_wall(e, a, b, tiles));
        let mut ready = vec![slam.clone()];
        for j in 1..ticks {
            ready.push(m.back(Some(&slam), None, &ready[j - 1]));
        }
        let mut waiting = vec![ready.iter().map(|r| m.back(None, None, r)).collect::<Vec<_>>()];
        for q in 1..ticks {
            // one tick of the q is over after this turn, so one tick fewer is left as well
            let w = (0..ticks - q).map(|j| m.back(None, None, &waiting[q - 1][j])).collect();
            waiting.push(w);
        }
        Pushes { gain: damage + e.rules.wall_slam_damage, slam, ready, waiting, none: m.none() }
    }

    pub fn ticks(&self) -> usize {
        self.ready.len()
    }

    /// The set a turn has to end in for a wall push to be sure within `ticks` ticks, this turn
    /// counted (1 = in this turn), when the turn starts with the push `wait` ticks away.
    pub fn after(&self, wait: i32, ticks: usize) -> &Layer {
        match wait {
            _ if wait as usize >= ticks => &self.none,
            0 => &self.ready[ticks - 1],
            q => &self.waiting[q as usize - 1][ticks - q as usize - 1],
        }
    }
}

/// Both fighters on the movement map, the one whose moves are asked about first: tiles, and
/// waits by their place in `MoveMap::waits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub tiles: [u16; 2],
    pub waits: [usize; 2],
}

impl Spot {
    pub fn swapped(&self) -> Spot {
        Spot { tiles: [self.tiles[1], self.tiles[0]], waits: [self.waits[1], self.waits[0]] }
    }
}

/// How a move of ours does against all of theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    /// the moves they can make
    pub replies: u32,
    /// those after which the position is in the set
    pub into: u32,
}

/// For each of our moves (as `movemap::turn_of` numbers them; None where we may not make it), how
/// many of their replies end in `set`. `ours`: the set has us first, else them.
pub fn tally(m: &MoveMap, set: &Layer, at: Spot, ours: bool) -> [Option<Tally>; GOS] {
    let ([a, b], [wa, wb]) = (at.tiles, at.waits);
    std::array::from_fn(|ga| {
        let wa2 = m.may(a, wa, ga)?;
        let mut t = Tally { replies: 0, into: 0 };
        for gb in 0..GOS {
            let Some(wb2) = m.may(b, wb, gb) else { continue };
            let (a2, b2) = m.after(a, b, ga, gb);
            t.replies += 1;
            t.into += if ours { m.has(set, a2, b2, wa2, wb2) } else { m.has(set, b2, a2, wb2, wa2) } as u32;
        }
        Some(t)
    })
}

/// A way to a setup of ours: this move, and what is left to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    pub go: usize,
    /// ticks until it is cashed in, this one counted
    pub ticks: usize,
    /// their moves that get out of it, of those they can make
    pub escapes: u32,
    pub replies: u32,
}

impl Pushes {
    /// For every move of ours the quickest way to a wall push for each number of escapes: a longer
    /// way is only given when it leaves them fewer moves that get out.
    pub fn ways(&self, m: &MoveMap, at: Spot, wait: i32) -> Vec<Way> {
        let mut out: Vec<Way> = Vec::new();
        let mut best = [u32::MAX; GOS];
        for ticks in wait.max(0) as usize + 1..=self.ticks() {
            for (go, t) in tally(m, self.after(wait, ticks), at, true).iter().enumerate() {
                let Some(t) = t else { continue };
                let escapes = t.replies - t.into;
                if t.into > 0 && escapes < best[go] {
                    best[go] = escapes;
                    out.push(Way { go, ticks, escapes, replies: t.replies });
                }
            }
        }
        out
    }
}

/// One of our moves in the searcher's list, with its reasons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub go: usize,
    /// what the setups say the move is worth, in hp, against the moves of theirs that hold us down
    /// best: a setup of ours counts what it wins, one of theirs what it takes
    pub worth: f32,
    /// their moves
    pub replies: u32,
    /// a setup of ours is on after the move: the most it wins, and after how many of their moves
    pub ours: Option<(f32, u32)>,
    /// the same for a setup of theirs on us
    pub theirs: Option<(f32, u32)>,
    /// a setup of ours is on now and starts with this move: what it wins
    pub starts: Option<f32>,
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {:+.1} hp", go_name(self.go), self.worth)?;
        if let Some(gain) = self.starts {
            write!(f, ", starts a {gain:.0} hp setup")?;
        }
        if let Some((gain, n)) = self.ours {
            write!(f, ", reaches a {gain:.0} hp setup, {} of their {} moves escape", self.replies - n, self.replies)?;
        }
        if let Some((gain, n)) = self.theirs {
            write!(f, ", lets them have a {gain:.0} hp setup with {n} of their {} moves", self.replies)?;
        }
        Ok(())
    }
}

/// Every move fighter `x` has, with what the setups of `book` say about it: which it starts, which
/// are on one tick later for us and for them, over all of their moves, and what that is worth when
/// both play for it. The best first. Attacks of this tick are not looked at, only feet.
pub fn list(e: &Engine, book: &Book, s: &State, x: usize) -> Vec<Line> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return Vec::new();
    }
    let goes = |i: usize| -> Vec<usize> {
        let f = &s.fighters[i];
        let may = |g: usize| match g {
            0 => true,
            _ if f.state != FState::Idle => false,
            1..=8 => f.cd_move == 0 && !e.map.step_blocked(f.pos, g as u8 - 1),
            _ => f.cd_dash == 0,
        };
        (0..GOS).filter(|g| may(*g)).collect()
    };
    let (mine, theirs) = (goes(x), goes(1 - x));
    let mut table = vec![0.0f32; mine.len() * theirs.len()];
    let mut out: Vec<Line> = Vec::with_capacity(mine.len());
    let now = book.on(s, x);
    for (i, a) in mine.iter().enumerate() {
        let mut line = Line { go: *a, worth: 0.0, replies: theirs.len() as u32, ours: None, theirs: None, starts: None };
        for (j, b) in theirs.iter().enumerate() {
            let mut n = *s;
            let mut both = [turn_of(*b); 2];
            both[x] = turn_of(*a);
            e.step(&mut n, &both);
            if n.result.is_some() {
                continue;
            }
            let more = |at: &mut Option<(f32, u32)>, gain: f32| *at = Some(at.map_or((gain, 1), |v| (v.0.max(gain), v.1 + 1)));
            if let Some(t) = book.on(&n, x) {
                table[i * theirs.len() + j] += t.entry.net;
                more(&mut line.ours, t.entry.net);
            }
            if let Some(t) = book.on(&n, 1 - x) {
                table[i * theirs.len() + j] -= t.entry.net;
                more(&mut line.theirs, t.entry.net);
            }
        }
        line.starts = now.filter(|t| book.turns(t).iter().any(|t| go_of(&t.1) == *a)).map(|t| t.entry.net);
        out.push(line);
    }
    if table.iter().any(|v| *v != 0.0) {
        let against = held_down(&table, theirs.len());
        for (i, l) in out.iter_mut().enumerate() {
            l.worth = table[i * theirs.len()..][..theirs.len()].iter().zip(&against).map(|(v, p)| v * p).sum();
        }
    }
    for l in out.iter_mut() {
        l.worth = l.starts.map_or(l.worth, |g| l.worth.max(g));
    }
    out.sort_by(|a, b| b.worth.total_cmp(&a.worth).then(a.go.cmp(&b.go)));
    out
}

/// How often the column player of this table (what the row player wins) plays each of its moves when
/// neither can do better: regret matching, the average of 400 rounds.
fn held_down(table: &[f32], columns: usize) -> Vec<f32> {
    let rows = table.len() / columns;
    let (mut a, mut b) = (vec![0.0f32; rows], vec![0.0f32; columns]);
    let mut sum = vec![0.0f32; columns];
    let share = |r: &[f32]| -> Vec<f32> {
        let all: f32 = r.iter().sum();
        r.iter().map(|v| if all > 0.0 { v / all } else { 1.0 / r.len() as f32 }).collect()
    };
    for round in 1..=400 {
        let (p, q) = (share(&a), share(&b));
        let mine: Vec<f32> = (0..rows).map(|i| (0..columns).map(|j| table[i * columns + j] * q[j]).sum()).collect();
        let cost: Vec<f32> = (0..columns).map(|j| (0..rows).map(|i| table[i * columns + j] * p[i]).sum()).collect();
        let value: f32 = mine.iter().zip(&p).map(|(v, p)| v * p).sum();
        // (regrets below zero are forgotten, later rounds count more)
        a.iter_mut().zip(&mine).for_each(|(r, v)| *r = (*r + v - value).max(0.0));
        b.iter_mut().zip(&cost).for_each(|(r, v)| *r = (*r + value - v).max(0.0));
        sum.iter_mut().zip(&q).for_each(|(s, q)| *s += q * round as f32);
    }
    share(&sum)
}

/// What each move of fighter `x` gives up in setups, in hp: how far its worth in `list` is behind the
/// best one's.
pub fn setup_costs(e: &Engine, book: &Book, s: &State, x: usize) -> [f32; GOS] {
    let mut out = [0.0; GOS];
    let list = list(e, book, s, x);
    if let Some(best) = list.first().map(|l| l.worth) {
        list.iter().for_each(|l| out[l.go] = best - l.worth);
    }
    out
}

/// A wall push that is there in this very turn, whatever the other does with its feet and its
/// weapons, and that wins clearly more than the turn we would play instead.
///
/// Every turn of ours with the push is played against every turn the other has, through the engine,
/// so what surely lands lands: a slowed or stunned other, shots in the air and pads are all in it.
/// Hp won over `instead` is what we lose counted against what they lose, a death as a whole life.
/// The other can answer in the same turn only by having seen it coming (its own push, at the tile we
/// dash to): against such an answer the push has to win no less than `instead`, and against a turn
/// without an attack at least `least`. Returns the one that wins most of those there are.
///
/// Without `dash` only a push from a step or from where we stand: played on for 20 ticks, a dash and
/// push that are both spent cost 21 hp, more than the push into a wall wins, a push alone 3.
pub fn sure_push(e: &Engine, s: &State, x: usize, instead: &RawTurn, least: i32, dash: bool) -> Option<RawTurn> {
    let burst = e.rules.attacks.iter().position(|a| a.is_burst())?;
    let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
    // a dash and a step of theirs towards us still end beside us only from this near
    let reach = 1 + 2 * e.rules.dash_distance;
    if f.cd_attack[burst] > 0 || f.state != FState::Idle || !o.alive || s.result.is_some() || chebyshev(f.pos, o.pos) > reach {
        return None;
    }
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    turns_full(e, s, x, &[None; 3], 0, &mut ours);
    turns_full(e, s, 1 - x, &[None; 3], 2, &mut theirs);
    let play = |mine: &RawTurn, reply: &RawTurn| {
        let mut n = *s;
        let mut both = [*reply; 2];
        both[x] = *mine;
        let slammed = e.step(&mut n, &both).slammed[1 - x];
        let worth = |i: usize| if n.fighters[i].alive { n.fighters[i].hp } else { -e.rules.max_hp };
        (worth(x) - worth(1 - x), slammed)
    };
    let without: Vec<i32> = theirs.iter().map(|t| play(instead, t).0).collect();
    let mut best: Option<(i32, i32, RawTurn)> = None;
    for t in ours.iter().filter(|t| matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == burst) && (dash || go_of(t) <= 8)) {
        let (mut quiet, mut all) = (i32::MAX, 0);
        let lands = theirs.iter().zip(&without).all(|(reply, without)| {
            let (lead, slammed) = play(t, reply);
            if reply.attack == AttackIn::None {
                quiet = quiet.min(lead - without);
            }
            all += lead - without;
            slammed && lead >= *without
        });
        if lands && quiet >= least && best.is_none_or(|b| (quiet, all) > (b.0, b.1)) {
            best = Some((quiet, all, *t));
        }
    }
    best.map(|b| b.2)
}

/// A move in words, for the reasons.
pub fn go_name(go: usize) -> &'static str {
    const N: [&str; GOS] = [
        "stand", "step N", "step NE", "step E", "step SE", "step S", "step SW", "step W", "step NW", "dash N", "dash NE", "dash E", "dash SE", "dash S",
        "dash SW", "dash W", "dash NW",
    ];
    N[go]
}

/// Does a push from `a` with the other on `b` throw it into a wall?
pub fn into_wall(e: &Engine, a: P, b: P, tiles: i32) -> bool {
    let Some(d) = octant(a, b).filter(|_| chebyshev(a, b) == 1) else { return false };
    let mut p = b;
    (0..tiles).any(|_| {
        let hit = e.map.step_blocked(p, d);
        p = add(p, DIR_VEC[d as usize]);
        hit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_held_down_to_its_value() {
        // matching pennies with one side worth double: the column player evens the rows out
        let t = [2.0, -1.0, -1.0, 1.0];
        let q = held_down(&t, 2);
        assert!((q[0] - 0.4).abs() < 0.02, "{q:?}");
        let rows = [2.0 * q[0] - q[1], q[1] - q[0]];
        assert!((rows[0] - rows[1]).abs() < 0.1);
    }

    /// The sets of `Pushes` against the engine: with one sure this turn, the push made with that move
    /// throws the other into a wall whatever it does with its feet.
    #[test]
    fn a_way_without_escapes_lands() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |_| true);
        let p = Pushes::new(&e, &m, 2);
        let burst = e.rules.attacks.iter().position(|a| a.is_burst()).unwrap() as u8;
        let (mut sure, mut open) = (0, 0);
        for a in m.tiles.iter().step_by(5) {
            for b in m.tiles.iter().step_by(3).filter(|b| *b != a) {
                for (wa, wb) in [(0, 0), (0, m.wait(1, 0).unwrap_or(0)), (0, 3 % m.n_waits()), (2 % m.n_waits(), 5 % m.n_waits())] {
                    let at = Spot { tiles: [*a, *b], waits: [wa, wb] };
                    for w in p.ways(&m, at, 0).iter().filter(|w| w.ticks == 1) {
                        let start = crate::movemap::position(&e, [m.tile(*a), m.tile(*b)], [m.waits[wa], m.waits[wb]]);
                        let lands = (0..GOS).filter(|g| m.may(*b, wb, *g).is_some()).filter(|g| {
                            let mut n = start;
                            e.step(&mut n, &[turn_of(w.go).with_burst(burst), turn_of(*g)]).slammed[1]
                        });
                        assert_eq!(lands.count() as u32, w.replies - w.escapes);
                        *if w.escapes == 0 { &mut sure } else { &mut open } += 1;
                    }
                }
            }
        }
        assert!(sure > 0 && open > 100, "{sure} {open}");
    }
}
