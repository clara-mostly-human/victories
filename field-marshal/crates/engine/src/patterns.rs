//! What positions like this one brought in real games: trees over what a position looks like (`look`), learned from every turn in sight of the ladder's games on a
//! map (`bin/patterns` writes them down, `searcher/patterns/train.py` learns them), and what a way to play the turn brings by them (`Patterns::ways`).

use crate::crossing::onepass::{oneturn::near_waits, OnePass};
use crate::geom::{chebyshev, P};
use crate::habits::may;
use crate::movemap::{turn_of, Wait, GOS};
use crate::observe::can_see;
use crate::setupbook::weapons;
use crate::state::{FState, State, NO_BUFF};
use crate::step::zone_radius_at;
use crate::tactics::{played, Weighed};
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// How many numbers a position is.
pub const WIDE: usize = 81;
pub type Row = [f32; WIDE];
/// For how long the shots and frosts on the board are followed.
const FOLLOWED: usize = 6;
/// "None there".
const NOWHERE: i32 = 99;
/// How much of the other's moves is gone through, the likeliest first.
pub const LIKELY: f32 = 0.93;

/// A question to one number of a position; the next node is `next`, or the one after it where the number is over `under`. A leaf asks what is never so and leads to itself.
#[derive(Clone, Copy)]
struct Node {
    under: f32,
    what: u16,
    next: u16,
}

/// How many trees are gone through side by side.
const ABREAST: usize = 8;

/// Trees whose leaves add up.
pub struct Forest {
    /// of all trees, one after another; `next` counts from the first of its tree
    nodes: Vec<Node>,
    /// what each node adds: 0 where it isn't a leaf
    leaves: Vec<f32>,
    /// for every `ABREAST` trees where they begin (the last ones filled up with a tree that adds nothing) and how many questions the longest way through one of them has
    begins: Vec<([u32; ABREAST], usize)>,
    len: usize,
}

pub struct Patterns(Forest);

/// What each of the two loses to the shots and frosts on the board within some ticks: standing still, with the best first move, and how many first moves lose no more.
fn danger(e: &Engine, s: &State) -> [[f32; 3]; 2] {
    if s.projectiles().is_empty() && s.areas().is_empty() {
        return [[0.0, 0.0, GOS as f32]; 2];
    }
    // (a move neither can make is standing still)
    let can = |go: usize| s.fighters.iter().any(|f| f.state == FState::Idle && if go < 9 { f.cd_move } else { f.cd_dash } == 0);
    let run = |go: usize| {
        let mut n = *s;
        let was = n.fighters.map(|f| f.hp);
        for t in 0..FOLLOWED {
            if n.result.is_some() {
                break;
            }
            e.step(&mut n, &[turn_of(if t == 0 { go } else { 0 }); 2]);
        }
        [0, 1].map(|i| (was[i] - n.fighters[i].hp).max(0) as f32)
    };
    let still = run(0);
    let all: [[f32; 2]; GOS] = std::array::from_fn(|go| if go > 0 && can(go) { run(go) } else { still });
    [0, 1].map(|i| {
        let least = all.iter().map(|x| x[i]).fold(f32::MAX, f32::min);
        [all[0][i], least, all.iter().filter(|x| x[i] <= least).count() as f32]
    })
}

/// What a position looks like to fighter `x`. The map is folded over so that `x` is always in the same quarter of it. `near`: `near_waits`.
pub fn look(o: &OnePass, e: &Engine, s: &State, x: usize, near: &[u8]) -> Row {
    let mut v = [0.0; WIDE];
    let mut n = 0;
    let mut put = |x: f32| {
        v[n] = x;
        n += 1;
    };
    let (a, b) = (s.fighters[x].pos, s.fighters[1 - x].pos);
    let [w, h] = [e.map.w as i32 - 1, e.map.h as i32 - 1];
    let over = [2 * a[0] > w, 2 * a[1] > h];
    let fold = |p: P| [if over[0] { w - p[0] } else { p[0] }, if over[1] { h - p[1] } else { p[1] }];
    let wall = |p: P| p[0] < 0 || p[1] < 0 || p[0] > w || p[1] > h || e.map.is_wall(p);
    put(s.tick as f32);
    put(s.zone_radius as f32);
    put(zone_radius_at(&e.rules, &e.map, s.tick + 20) as f32);
    let (p, q) = (fold(a), fold(b));
    let d = [q[0] - p[0], q[1] - p[1]];
    [p[0], p[1], q[0], q[1], d[0], d[1], d[0].abs(), d[1].abs(), chebyshev(a, b), p[0] % 3, p[1] % 3, q[0] % 3, q[1] % 3].iter().for_each(|w| put(*w as f32));
    put(can_see(&e.rules, &e.map, a, b) as i32 as f32);
    for (me, other) in [(a, b), (b, a)] {
        let away = [(me[0] - other[0]).signum(), (me[1] - other[1]).signum()];
        // (how far it flies when it is pushed from there)
        put((1..=3).find(|k| wall([me[0] + k * away[0], me[1] + k * away[1]])).unwrap_or(4) as f32);
        put((0..9).filter(|k| *k != 4 && wall([me[0] + k % 3 - 1, me[1] + k / 3 - 1])).count() as f32);
        let mid = chebyshev(me, e.map.center);
        put(mid as f32);
        put((mid - s.zone_radius) as f32);
    }
    for i in [x, 1 - x] {
        let f = &s.fighters[i];
        let power = if f.power_until == NO_BUFF { 0.0 } else { (f.power_until - s.tick + 1).max(0) as f32 };
        [f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2]].iter().for_each(|w| put(*w as f32));
        put(power);
        [f.hp, f.state as i32, (f.state_end - s.tick).max(0), f.ticks_outside].iter().for_each(|w| put(*w as f32));
    }
    // the health pads, then the power pads, the one on our side first
    for (k, pad) in ORDER.iter().map(|at| e.map.pads.iter().position(|p| p.pos == fold(*at))).enumerate() {
        put(pad.map_or(999, |k| if s.pads[k].available { 0 } else { s.pads[k].respawn_tick - s.tick }) as f32);
        put(chebyshev(a, fold(ORDER[k])) as f32);
        put(chebyshev(b, fold(ORDER[k])) as f32);
    }
    let d = danger(e, s);
    [x, 1 - x].iter().for_each(|i| d[*i].iter().for_each(|w| put(*w)));
    // the shots and frosts of each: how near the nearest is to who it is meant for, and when the first goes off
    for i in [x, 1 - x] {
        let to = s.fighters[1 - i].pos;
        put(s.projectiles().iter().filter(|p| p.owner as usize == i).map(|p| chebyshev(p.pos, to)).min().unwrap_or(NOWHERE) as f32);
        let blast = s.areas().iter().filter(|p| p.owner as usize == i).map(|p| (p.explodes_tick - s.tick, chebyshev(p.pos, to))).min().unwrap_or((NOWHERE, NOWHERE));
        put(blast.0 as f32);
        put(blast.1 as f32);
    }
    // cover: of the steps and of the dashes of each how many end out of the other's sight
    for (me, other) in [(a, b), (b, a)] {
        let hides = |goes: std::ops::Range<usize>| goes.filter(|g| { let to = o.c.landing(*g, me); to != me && !can_see(&e.rules, &e.map, to, other) }).count() as f32;
        put(hides(1..9));
        put(hides(9..GOS));
    }
    o.parts_by(e, s, x, near).iter().flatten().for_each(|w| put(*w));
    debug_assert_eq!(n, WIDE);
    v
}

/// The likeliest moves up to that share of all, `most` of them at most, their odds as if there were no others.
fn likely(replies: &[(usize, f32)], share: f32, most: usize) -> Vec<(usize, f32)> {
    let mut l = replies.to_vec();
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut sum = 0.0;
    let n = l.iter().take_while(|h| { let go = sum <= share; sum += h.1; go }).count().min(most);
    l.truncate(n);
    let all: f32 = l.iter().map(|h| h.1).sum();
    l.iter_mut().for_each(|h| h.1 /= all);
    l
}

/// What a win is worth beside the hp, where the patterns count in points of a hundred games won and an even position is worth none.
const WIN: f32 = 50.0;

/// The hp a turn of `x` and one of the other's bring at once, and the position after it; where that ends the game, whether `x` has won it (1), lost it (-1) or neither.
pub fn after(e: &Engine, s: &State, x: usize, ours: RawTurn, theirs: RawTurn) -> (f32, Result<State, f32>) {
    let mut turns = [theirs; 2];
    turns[x] = ours;
    let mut n = *s;
    e.step(&mut n, &turns);
    let lost = [x, 1 - x].map(|i| (s.fighters[i].hp - n.fighters[i].hp) as f32);
    let won = |winner: u8| if winner as usize == x + 1 { 1.0 } else { -1.0 };
    (lost[1] - lost[0], n.result.map_or(Ok(n), |r| Err(r.winner.map_or(0.0, won))))
}

/// The turns `x` has: every move it can make, alone and with each weapon that is ready, the gun and the frost where the other stands, the gun also where its likeliest move `h` takes it.
pub fn turns(o: &OnePass, e: &Engine, s: &State, x: usize, h: usize) -> Vec<RawTurn> {
    let (f, them) = (&s.fighters[x], s.fighters[1 - x].pos);
    let [gun, push, frost] = weapons(e);
    let to = o.c.landing(h, them);
    let mut out = Vec::new();
    for go in (0..GOS).filter(|g| may(e, s, x, *g)) {
        let t = turn_of(go);
        let from = o.c.landing(go, f.pos);
        out.push(t);
        let mut with = |attack: usize, target: TargetIn| out.push(RawTurn { attack: AttackIn::Named { attack: attack as u8, target }, ..t });
        if f.cd_attack[gun] == 0 {
            with(gun, TargetIn::Tile(them));
            if to != them {
                with(gun, TargetIn::Tile(to));
            }
        }
        if f.cd_attack[push] == 0 && chebyshev(from, to).min(chebyshev(from, them)) <= 1 {
            with(push, TargetIn::Missing);
        }
        if f.cd_attack[frost] == 0 {
            with(frost, TargetIn::Tile(them));
        }
    }
    out
}

/// The pads of columns: health, health, power, power.
const ORDER: [P; 4] = [[10, 2], [10, 18], [10, 8], [10, 12]];

impl Forest {
    /// `b`: for each tree the number of leaves (u16), its nodes (what: u16, to: 2 x i16, under: f32) and its leaves (f32), one after another. `wide`: how many numbers they are asked of.
    pub fn read(b: &[u8], wide: usize) -> Result<Forest, String> {
        let mut at = 0;
        let mut take = |n: usize| {
            at += n;
            b.get(at - n..at).ok_or("the patterns end in the middle of a tree")
        };
        let (mut nodes, mut worth, mut begins, mut ways) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut left = b.len();
        while left > 0 {
            let n = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
            let two = |b: &[u8]| i16::from_le_bytes(b.try_into().unwrap());
            let asks: Vec<(usize, [i16; 2], f32)> = take((n - 1) * 10)?.chunks_exact(10).map(|c| (two(&c[..2]) as u16 as usize, [two(&c[2..4]), two(&c[4..6])], f32::from_le_bytes(c[6..].try_into().unwrap()))).collect();
            let leaves: Vec<f32> = take(n * 4)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let fine = |k: &i16| if *k < 0 { ((-1 - k) as usize) < n } else { (*k as usize) < n - 1 };
            if !asks.iter().all(|x| x.1.iter().all(fine) && x.0 < wide) {
                return Err("the patterns lead nowhere".into());
            }
            left -= 2 + (n - 1) * 10 + n * 4;
            // (the two a question leads to side by side, a level at a time)
            begins.push(nodes.len() as u32);
            let mut level: Vec<i16> = vec![if asks.is_empty() { -1 } else { 0 }];
            let (mut placed, mut deep) = (1, 0);
            while !level.is_empty() {
                let mut then = Vec::new();
                for k in &level {
                    let me = nodes.len() - *begins.last().unwrap() as usize;
                    let (node, adds) = match *k {
                        k if k < 0 => (Node { under: f32::INFINITY, what: 0, next: me as u16 }, leaves[(-1 - k) as usize]),
                        k => {
                            let (what, to, under) = asks[k as usize];
                            then.extend(to);
                            placed += 2;
                            (Node { under, what: what as u16, next: placed as u16 - 2 }, 0.0)
                        }
                    };
                    if placed > 2 * n {
                        return Err("the patterns go round in circles".into());
                    }
                    nodes.push(node);
                    worth.push(adds);
                }
                deep += (!then.is_empty()) as usize;
                level = then;
            }
            ways.push(deep);
        }
        let len = begins.len();
        // (the tree that adds nothing)
        nodes.push(Node { under: f32::INFINITY, what: 0, next: 0 });
        worth.push(0.0);
        let nothing = nodes.len() as u32 - 1;
        let begins = begins.chunks(ABREAST).zip(ways.chunks(ABREAST)).map(|(b, w)| (std::array::from_fn(|k| *b.get(k).unwrap_or(&nothing)), *w.iter().max().unwrap())).collect();
        Ok(Forest { nodes, leaves: worth, begins, len })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// What every tree adds, in turn.
    #[inline(always)]
    fn each(&self, row: &[f32], mut f: impl FnMut(usize, f32)) {
        for (k, (begins, deep)) in self.begins.iter().enumerate() {
            let mut at = [0u32; ABREAST];
            for _ in 0..*deep {
                for (at, begin) in at.iter_mut().zip(begins) {
                    let n = &self.nodes[(begin + *at) as usize];
                    *at = n.next as u32 + (row[n.what as usize] > n.under) as u32;
                }
            }
            at.iter().zip(begins).enumerate().take(self.len - k * ABREAST).for_each(|(i, (at, begin))| f(k * ABREAST + i, self.leaves[(begin + at) as usize]));
        }
    }

    /// The sum of all trees.
    pub fn sum(&self, row: &[f32]) -> f32 {
        let mut out = 0.0;
        self.each(row, |_, x| out += x);
        out
    }

    /// The sums of `n` lots of trees that take turns.
    pub fn answers(&self, row: &[f32], n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n];
        self.each(row, |k, x| out[k % n] += x);
        out
    }
}

impl Patterns {
    pub fn read(b: &[u8]) -> Result<Patterns, String> {
        Ok(Patterns(Forest::read(b, WIDE)?))
    }

    /// The hp such a position brought, ours less theirs.
    pub fn worth(&self, row: &Row) -> f32 {
        self.0.sum(row)
    }

    /// What each way brings fighter `x`: the hp of this tick and what positions like the one after it brought, by the other's likely moves. `theirs`: its likely
    /// turns, the weapon too, in place of `replies` (`Guess::turns`).
    #[allow(clippy::too_many_arguments)]
    pub fn ways(&self, o: &OnePass, e: &Engine, s: &State, x: usize, ways: &[Weighed], replies: &[(usize, f32)], theirs: Option<&[(RawTurn, f32)]>) -> Vec<f32> {
        let near = near_waits(o.c.m);
        let by_habit: Vec<(RawTurn, f32)>;
        let likely = match theirs {
            Some(t) => t,
            None => { by_habit = likely(replies, LIKELY, usize::MAX).into_iter().map(|(h, p)| (turn_of(h), p)).collect(); &by_habit }
        };
        ways.iter().map(|w| {
            let ours = played(o, e, s, x, w, replies);
            likely.iter().map(|(h, p)| {
                let (hp, n) = after(e, s, x, ours, *h);
                p * (hp + n.map_or_else(|won| WIN * won, |n| self.worth(&look(o, e, &n, x, &near))))
            }).sum()
        }).collect()
    }

    /// `meets` by what positions like those brought.
    pub fn met(&self, o: &OnePass, e: &Engine, s: &State, x: usize, there: &[(P, Wait, f32)]) -> [f32; GOS] {
        let near = near_waits(o.c.m);
        meets(e, s, x, there, |n| self.worth(&look(o, e, n, x, &near)))
    }
}

/// What each move brings fighter `x`, out of the other's sight, by the two seeing each other after it, each such position by `worth`. `there`: where the other can be then, how it waits,
/// how likely (`Unseen::soon`). Who has just stepped into the other's view was 1.4 hp worse off after 24 ticks in the ladder's games on columns, the one that waited as much better.
fn meets(e: &Engine, s: &State, x: usize, there: &[(P, Wait, f32)], worth: impl Fn(&State) -> f32) -> [f32; GOS] {
    std::array::from_fn(|go| {
        if !may(e, s, x, go) {
            return 0.0;
        }
        let (mut n, mut turns) = (*s, [RawTurn::IDLE; 2]);
        turns[x] = turn_of(go);
        e.step(&mut n, &turns);
        let at = n.fighters[x].pos;
        there.iter().filter(|t| t.0 != at && can_see(&e.rules, &e.map, at, t.0)).map(|(b, wait, p)| {
            let mut n = n;
            let f = &mut n.fighters[1 - x];
            (f.pos, f.cd_move, f.cd_dash) = (*b, wait.step, wait.dash);
            p * worth(&n)
        }).sum()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(nodes: &[(u16, [i16; 2], f32)], leaves: &[f32]) -> Vec<u8> {
        let mut b = (leaves.len() as u16).to_le_bytes().to_vec();
        for (what, to, under) in nodes {
            b.extend(what.to_le_bytes());
            to.iter().for_each(|t| b.extend(t.to_le_bytes()));
            b.extend(under.to_le_bytes());
        }
        leaves.iter().for_each(|l| b.extend(l.to_le_bytes()));
        b
    }

    #[test]
    fn trees_add_up() {
        // over 3 in number 2: 5, else by number 0 up to -1 or not; and a tree of one leaf
        let mut b = tree(&[(2, [1, -1], 3.0), (0, [-2, -3], -1.0)], &[5.0, 7.0, 11.0]);
        b.extend(tree(&[], &[0.5]));
        let p = Patterns::read(&b).unwrap();
        let mut row = [0.0; WIDE];
        assert_eq!(p.worth(&row), 11.5);
        row[0] = -1.0;
        assert_eq!(p.worth(&row), 7.5);
        row[2] = 3.5;
        assert_eq!(p.worth(&row), 5.5);
        assert!(Patterns::read(&b[..b.len() - 1]).is_err());
        assert!(Patterns::read(&tree(&[(2, [4, -1], 3.0)], &[5.0, 7.0])).is_err());
    }

    #[test]
    fn only_moves_into_view_meet_anyone() {
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(1);
        (s.fighters[0].pos, s.fighters[1].pos) = ([5, 7], [17, 17]);
        /// Hidden from [5, 7] by the pillar between; a step north or south from there sees it.
        const BEHIND: P = [10, 7];
        let there = [(BEHIND, Wait { step: 1, dash: 5, held: 0 }, 0.5)];
        let met = meets(&e, &s, 0, &there, |n| {
            assert_eq!((n.fighters[1].pos, n.fighters[1].cd_move, n.fighters[1].cd_dash), (BEHIND, 1, 5));
            if n.fighters[0].cd_move > 0 { -3.0 } else { 3.0 }
        });
        assert_eq!([met[0], met[1], met[5]], [0.0, -1.5, -1.5]);
        // (and one that comes out itself is met by standing still)
        assert_eq!(meets(&e, &s, 0, &[([5, 3], there[0].1, 1.0)], |n| if n.fighters[0].cd_move > 0 { -3.0 } else { 3.0 })[0], 3.0);
    }

    #[test]
    fn a_kill_is_a_win() {
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(1);
        (s.fighters[0].pos, s.fighters[1].pos, s.fighters[1].hp) = ([10, 4], [10, 5], 5);
        let push = RawTurn { attack: AttackIn::Named { attack: weapons(&e)[1] as u8, target: TargetIn::Missing }, ..RawTurn::IDLE };
        assert_eq!(after(&e, &s, 0, push, RawTurn::IDLE).1.err(), Some(1.0));
        assert_eq!(after(&e, &s, 1, RawTurn::IDLE, push).1.err(), Some(-1.0));
        assert!(after(&e, &s, 0, RawTurn::IDLE, RawTurn::IDLE).1.is_ok());
    }

    #[test]
    fn likeliest_moves_add_up_to_one() {
        let l = likely(&[(0, 0.05), (3, 0.6), (4, 0.35)], 0.9, 5);
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 4]);
        assert!((l.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-6);
        assert_eq!(likely(&[(0, 0.5), (1, 0.5)], 0.93, 1).len(), 1);
    }
}
