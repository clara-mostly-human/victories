//! The search over plans (Mike, Dec 23 2026: movement searched deep and fast, crossed with the setups, "not 3 ticks dude... like 20+ ticks"). A branch is a turn and where it goes on
//! to: to a pad, out of sight, at the other, away from it, or a setup that is on. It is played out by the rules until it is done or something happens that matters (a weapon, a dash, a
//! hit, first sight), then who is done chooses again. A line goes on like that for `ticks` ticks, and only there the patterns of played games say what the position is worth.

use crate::crossing::Crossing;
use crate::geom::{chebyshev, P};
use crate::habits::may;
use crate::movemap::facts::Facts;
use crate::movemap::turn_of;
use crate::observe::can_see;
use crate::map::PadKind;
use crate::setuppack::On;
use crate::state::{FState, State};
use crate::stayout::go_of;
use crate::turn::AttackIn;
use crate::{Engine, RawTurn};

/// How long a plan is followed before its fighter may choose again.
const LONG: i32 = 4;
/// How many turns a fighter chooses among past the root, the likeliest.
const KEPT: usize = 8;
/// The share of a choice that goes to a setup that is on.
const SETUP: f32 = 0.5;
/// As in `pvsearch`: how much the shares count, what a turn no line tried is taken to be worse, and the share spread evenly at the root.
const EXPLORE: f32 = 1.5;
const UNTRIED: f32 = 0.2;
const EVEN: f32 = 0.05;

/// What played games say: what a position is worth, and what the two do in it.
pub trait Mind: Sync {
    /// From fighter 0's side, -1 lost to 1 won; asked only where a line ends.
    fn worth(&self, s: &State) -> f32;
    /// The turns of those of the two that choose, with their odds: all there are at the root, the likely ones later.
    fn turns(&self, s: &State, who: [bool; 2], root: bool) -> [Vec<(RawTurn, f32)>; 2];
}

/// Where a fighter goes on to after its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Then {
    Stay,
    To(P),
    /// as near to the other as it gets
    Near,
    /// as far from it
    Off,
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    then: Then,
    /// the last tick it is followed
    until: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Act {
    pub turn: RawTurn,
    pub then: Then,
    share: f32,
    pub n: u32,
    /// summed results from this fighter's side, -1 lost to 1 won
    sum: f32,
}

impl Act {
    pub fn mean(&self) -> f32 {
        if self.n > 0 { self.sum / self.n as f32 } else { 0.0 }
    }
}

struct Node {
    s: State,
    /// the plans still followed
    going: [Option<Plan>; 2],
    acts: [Vec<Act>; 2],
    kids: Vec<([u16; 2], u32)>,
    n: u32,
    /// from fighter 0's side
    sum: f32,
    /// what the line brings that ends here
    end: Option<f32>,
}

/// Why lines ended, and how far they went.
#[derive(Clone, Copy, Debug, Default)]
pub struct Went {
    pub lines: u32,
    /// ticks played out, choices made on the way
    pub ticks: u64,
    pub choices: u64,
    /// by the end of the game, by a setup, out of sight at the last tick
    pub over: u32,
    pub setups: u32,
    pub dark: u32,
}

pub struct Courses<'a> {
    pub e: &'a Engine,
    pub c: &'a Crossing<'a>,
    pub mind: &'a dyn Mind,
    /// the ticks a line goes on for
    pub ticks: i32,
    /// a setup that is on ends the line: its hp are taken as won, and the patterns say what the rest is worth. Otherwise it is one more thing to do
    pub ends: bool,
}

pub struct Tree {
    nodes: Vec<Node>,
    pub went: Went,
}

impl Tree {
    /// The turns of each fighter now, with the lines that went through each.
    pub fn root(&self) -> &[Vec<Act>; 2] {
        &self.nodes[0].acts
    }

    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }

    /// From fighter 0's side, -1 to 1.
    pub fn value(&self) -> f32 {
        self.nodes[0].sum / self.nodes[0].n.max(1) as f32
    }
}

impl Courses<'_> {
    pub fn search(&self, s: &State, lines: u32) -> Tree {
        let mut t = Tree { nodes: vec![self.node(*s, [None; 2], None)], went: Went::default() };
        let mut way: Vec<(usize, [usize; 2])> = Vec::new();
        for _ in 0..lines {
            way.clear();
            let mut at = 0;
            let worth = loop {
                if let Some(v) = t.nodes[at].end {
                    break v;
                }
                if t.nodes[at].acts[0].is_empty() {
                    let n = &t.nodes[at];
                    t.nodes[at].acts = self.choices(&n.s, &n.going, at == 0);
                }
                let n = &t.nodes[at];
                let pair = [0, 1].map(|x| pick(&n.acts[x], n.n, if x == 0 { n.sum } else { -n.sum }));
                way.push((at, pair));
                let key = pair.map(|k| k as u16);
                at = match n.kids.iter().find(|k| k.0 == key) {
                    Some(k) => k.1 as usize,
                    None => {
                        let new = self.play(&n.s, &n.going, [0, 1].map(|x| &n.acts[x][pair[x]]), s.tick + self.ticks);
                        t.nodes.push(new);
                        let k = t.nodes.len() - 1;
                        t.nodes[at].kids.push((key, k as u32));
                        k
                    }
                };
            };
            let last = &t.nodes[at].s;
            t.went.lines += 1;
            t.went.ticks += (last.tick - s.tick) as u64;
            t.went.choices += way.len() as u64;
            t.went.over += last.result.is_some() as u32;
            t.went.setups += (last.result.is_none() && last.tick < s.tick + self.ticks) as u32;
            t.went.dark += (last.result.is_none() && !self.sees(last)) as u32;
            for (at, pair) in &way {
                let n = &mut t.nodes[*at];
                (n.n, n.sum) = (n.n + 1, n.sum + worth);
                for x in 0..2 {
                    let a = &mut n.acts[x][pair[x]];
                    (a.n, a.sum) = (a.n + 1, a.sum + if x == 0 { worth } else { -worth });
                }
            }
        }
        t
    }

    fn sees(&self, s: &State) -> bool {
        can_see(&self.e.rules, &self.e.map, s.fighters[0].pos, s.fighters[1].pos)
    }

    fn node(&self, s: State, going: [Option<Plan>; 2], end: Option<f32>) -> Node {
        Node { s, going, acts: Default::default(), kids: Vec::new(), n: 0, sum: 0.0, end }
    }

    /// From fighter 0's side.
    fn worth(&self, s: &State) -> f32 {
        s.result.map_or_else(|| self.mind.worth(s), |r| r.winner.map_or(0.0, |w| if w == 1 { 1.0 } else { -1.0 }))
    }

    /// Both play their turns and go on as they mean to until one is done or something happens that matters.
    fn play(&self, s: &State, going: &[Option<Plan>; 2], acts: [&Act; 2], last: i32) -> Node {
        let (e, mut n, saw) = (self.e, *s, self.sees(s));
        let plans = [0, 1].map(|i| going[i].unwrap_or_else(|| {
            // (one that waits for its step chooses again when it has it)
            let wait = s.fighters[i].cd_move;
            Plan { then: acts[i].then, until: s.tick + if acts[i].then == Then::Stay && wait > 0 { wait.min(LONG) } else { LONG } }
        }));
        let mut turns = [acts[0].turn, acts[1].turn];
        loop {
            let was = n;
            e.step(&mut n, &turns);
            if n.result.is_some() || n.tick >= last {
                let v = self.worth(&n);
                return self.node(n, [None; 2], Some(v));
            }
            let sees = self.sees(&n);
            let loud = |t: &RawTurn| t.attack != AttackIn::None || go_of(t) > 8;
            let broke = sees != saw || sees && turns.iter().any(loud) || (0..2).any(|i| was.fighters[i].hp != n.fighters[i].hp || was.fighters[i].power_until != n.fighters[i].power_until);
            let on = [0, 1].map(|x| if sees && n.fighters[x].state == FState::Idle { self.c.pack.on(&n, x) } else { None });
            if self.ends && on.iter().any(Option::is_some) {
                (0..2).for_each(|x| on[x].iter().for_each(|on| self.take(&mut n, x, *on)));
                let v = self.worth(&n);
                return self.node(n, [None; 2], Some(v));
            }
            let mut done = [0, 1].map(|i| broke || on[i].is_some() || n.tick >= plans[i].until || self.came(&n, i, plans[i], sees && loaded(&was, &n, i)));
            if done != [false; 2] {
                // (what the other does is not known to one that has a weapon ready: who may still move under it chooses too)
                for i in 0..2 {
                    let (f, by) = (&n.fighters[i], &n.fighters[1 - i]);
                    done[i] |= done[1 - i] && sees && by.cd_attack.iter().take(e.rules.attacks.len()).any(|c| *c == 0) && (f.cd_move == 0 || f.cd_dash == 0);
                }
                return self.node(n, [0, 1].map(|i| (!done[i]).then_some(plans[i])), None);
            }
            turns = [0, 1].map(|i| turn_of(self.next(&n, i, plans[i].then)));
        }
    }

    /// Is a plan done because its fighter is where it wanted to be, or because it has just loaded a weapon?
    fn came(&self, s: &State, i: usize, plan: Plan, loaded: bool) -> bool {
        loaded || matches!(plan.then, Then::To(p) if p == s.fighters[i].pos)
    }

    /// The next move of a fighter that goes on as it means to.
    fn next(&self, s: &State, i: usize, then: Then) -> usize {
        let (f, other) = (&s.fighters[i], s.fighters[1 - i].pos);
        if then == Then::Stay || f.cd_move > 0 || f.state != FState::Idle {
            return 0;
        }
        let facts = self.c.facts;
        let far = |p: P| match then {
            Then::To(to) => facts.steps(p, to) as i32 * 8 + chebyshev(p, to),
            Then::Near => facts.steps(p, other) as i32 * 8 + (p[0] - other[0]).abs() + (p[1] - other[1]).abs(),
            _ => -(facts.steps(p, other) as i32 * 8 + (p[0] - other[0]).abs() + (p[1] - other[1]).abs()),
        };
        let mut best = (far(f.pos), 0);
        for go in (1..=8).filter(|g| may(self.e, s, i, *g)) {
            let to = self.c.landing(go, f.pos);
            if to != other && far(to) < best.0 {
                best = (far(to), go);
            }
        }
        best.1
    }

    /// Where a turn is taken to go on to: the pad, the cover, the other one or the open that its step leads to.
    fn then(&self, s: &State, i: usize, turn: &RawTurn) -> Then {
        let go = go_of(turn);
        if go == 0 || go > 8 {
            return Then::Stay;
        }
        let (e, facts, f, other) = (self.e, self.c.facts, &s.fighters[i], s.fighters[1 - i].pos);
        let to = self.c.landing(go, f.pos);
        let wanted = |k: &usize| {
            let clock = Facts::pad_clock(s, *k) as i32;
            clock <= 2 * facts.steps(f.pos, e.map.pads[*k].pos) as i32 + 6 && (e.map.pads[*k].kind != PadKind::Health || f.hp + 10 <= e.rules.max_hp)
        };
        let nearer = (0..e.map.pads.len()).filter(wanted).map(|k| e.map.pads[k].pos).filter(|p| facts.steps(to, *p) < facts.steps(f.pos, *p)).min_by_key(|p| facts.steps(to, *p));
        if let Some(p) = nearer {
            return Then::To(p);
        }
        let hidden = |p: P| !can_see(&e.rules, &e.map, p, other);
        if !hidden(f.pos) {
            if hidden(to) {
                return Then::To(to);
            }
            if let Some(p) = (1..=8).filter(|g| !e.map.step_blocked(to, *g as u8 - 1)).map(|g| self.c.landing(g, to)).find(|p| hidden(*p)) {
                return Then::To(p);
            }
        }
        let steps = |p: P| facts.steps(p, other);
        match steps(to).cmp(&steps(f.pos)) {
            std::cmp::Ordering::Less => Then::Near,
            std::cmp::Ordering::Greater => Then::Off,
            _ => Then::To(self.c.landing(go, to)),
        }
    }

    /// What each may do: all it does in played games at the root, the likeliest of it later, and a setup that is on. Who still follows a plan goes on with it.
    fn choices(&self, s: &State, going: &[Option<Plan>; 2], root: bool) -> [Vec<Act>; 2] {
        let act = |turn: RawTurn, then: Then, share: f32| Act { turn, then, share, n: 0, sum: 0.0 };
        let mut said = self.mind.turns(s, going.map(|p| p.is_none()), root);
        let sees = self.sees(s);
        [0, 1].map(|x| {
            if let Some(p) = going[x] {
                return vec![act(turn_of(self.next(s, x, p.then)), p.then, 1.0)];
            }
            let l = &mut said[x];
            if !root {
                l.sort_by(|a, b| b.1.total_cmp(&a.1));
                l.truncate(KEPT);
            }
            let all: f32 = l.iter().map(|t| t.1).sum();
            let flat = if root { EVEN / l.len() as f32 } else { 0.0 };
            let mut out: Vec<Act> = l.iter().map(|(t, p)| act(*t, self.then(s, x, t), p / all * (1.0 - flat * l.len() as f32) + flat)).collect();
            if let Some(on) = (s.fighters[x].state == FState::Idle && sees).then(|| self.c.pack.on(s, x)).flatten() {
                out.iter_mut().for_each(|a| a.share *= 1.0 - SETUP);
                for (p, t) in self.c.pack.turns(on) {
                    match out.iter_mut().find(|a| a.turn == t) {
                        Some(a) => a.share += SETUP * p,
                        None => out.push(act(t, self.then(s, x, &t), SETUP * p)),
                    }
                }
            }
            out
        })
    }

    /// The position after a setup of `x` that is on: the hp it makes sure of are gone, and so are the weapon and the dash of its turn.
    fn take(&self, s: &mut State, x: usize, on: On) {
        let gain = self.c.pack.win(on).gain.round() as i32;
        let turn = self.c.pack.turns(on).first().map_or(RawTurn::IDLE, |t| t.1);
        let f = &mut s.fighters[x];
        if let AttackIn::Named { attack, .. } = turn.attack {
            f.cd_attack[attack as usize] = self.e.rules.attacks[attack as usize].cooldown;
        }
        if go_of(&turn) > 8 {
            f.cd_dash = self.e.rules.dash_cooldown;
        }
        s.fighters[1 - x].hp = (s.fighters[1 - x].hp - gain).max(1);
    }
}

fn loaded(was: &State, now: &State, i: usize) -> bool {
    was.fighters[i].cd_attack.iter().zip(&now.fighters[i].cd_attack).any(|(a, b)| *a > 0 && *b == 0)
}

fn pick(acts: &[Act], n: u32, sum: f32) -> usize {
    if acts.len() == 1 {
        return 0;
    }
    let untried = if n > 0 { sum / n as f32 } else { 0.0 } - UNTRIED;
    let all = (n.max(1) as f32).sqrt();
    let mut best = (f32::MIN, 0);
    for (k, a) in acts.iter().enumerate() {
        let u = if a.n > 0 { a.mean() } else { untried } + EXPLORE * a.share * all / (1.0 + a.n as f32);
        if u > best.0 {
            best = (u, k);
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habits;
    use crate::movemap::GOS;
    use crate::setuppack::Pack;
    use crate::state::NO_BUFF;

    /// Fighter 0 may do anything its feet can, fighter 1 stands; the worth is what `f` says.
    struct Says<F>(Engine, F);
    impl<F: Fn(&State) -> f32 + Sync> Mind for Says<F> {
        fn worth(&self, s: &State) -> f32 {
            (self.1)(s)
        }
        fn turns(&self, s: &State, who: [bool; 2], root: bool) -> [Vec<(RawTurn, f32)>; 2] {
            assert!(!root || who == [true; 2]);
            let feet = |x: usize| (0..GOS).filter(|g| may(&self.0, s, x, *g) && (x == 0 || *g == 0)).map(|g| (turn_of(g), 0.1)).collect();
            [0, 1].map(|x| if who[x] { feet(x) } else { Vec::new() })
        }
    }

    fn try_out(e: &Engine, s: &State, setups: &str, lines: u32, worth: impl Fn(&State) -> f32 + Sync) -> Tree {
        let (pack, refused) = Pack::new(e, setups);
        assert!(refused.is_empty(), "{refused:?}");
        let c = Crossing::new(e, Facts::of(e), &pack, vec![0.0; habits::WEIGHTS]);
        Courses { e, c: &c, mind: &Says(e.clone(), worth), ticks: 24, ends: false }.search(s, lines)
    }

    fn best(t: &Tree, x: usize) -> RawTurn {
        t.root()[x].iter().max_by_key(|a| a.n).unwrap().turn
    }

    #[test]
    fn lines_go_on_to_the_last_tick_and_the_pad_is_worth_the_way() {
        // the power pad lies five steps off, ten ticks, and nothing on the way says so
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(1);
        while s.tick < 30 {
            e.step(&mut s, &[RawTurn::IDLE; 2]);
        }
        (s.fighters[0].pos, s.fighters[1].pos, s.fighters[0].cd_dash) = ([5, 8], [17, 17], 12);
        let t = try_out(&e, &s, "", 400, |s| if s.fighters[0].power_until != NO_BUFF { 1.0 } else { 0.0 });
        assert_eq!((t.went.lines, t.went.ticks, t.went.over), (400, 400 * 24, 0));
        let mut n = s;
        e.step(&mut n, &[best(&t, 0), RawTurn::IDLE]);
        let facts = Facts::of(&e);
        assert!(facts.steps(n.fighters[0].pos, [10, 8]) < facts.steps(s.fighters[0].pos, [10, 8]), "{:?}", t.root()[0]);
    }

    #[test]
    fn a_setup_that_is_on_is_played() {
        // a push when they stand side by side, which the mind does not know of
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(1);
        (s.fighters[0].pos, s.fighters[1].pos, s.fighters[1].cd_move, s.fighters[1].cd_dash) = ([10, 5], [10, 6], 2, 9);
        let push = r#"{"me":[10,5],"them":[10,6],"me_step":[0,2],"me_dash":[0,12],"them_step":[1,9],"them_dash":[3,12],"needs":{"gun":null,"push":0,"frost":null,"power":false},"theirs":{"gun":null,"push":null,"frost":null},"gain":5.0,"net":5.0,"ticks":1,"moves":[[1.0,{"attack":{"name":"repulsor"}}]]}"#;
        let t = try_out(&e, &s, push, 200, |s| (s.fighters[0].hp - s.fighters[1].hp) as f32 / 130.0);
        assert!(matches!(best(&t, 0).attack, AttackIn::Named { .. }), "{:?}", best(&t, 0));
        assert!(t.value() > 0.0);
    }
}
