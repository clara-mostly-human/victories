//! What positions like this one brought in real games: trees over what a position looks like (`look`), learned from every turn in sight of the ladder's games on a
//! map (`bin/patterns` writes them down, `searcher/patterns/train.py` learns them), and what a way to play the turn brings by them (`Patterns::ways`).

use crate::crossing::onepass::{oneturn::near_waits, OnePass};
use crate::geom::{chebyshev, P};
use crate::habits::may;
use crate::movemap::{turn_of, GOS};
use crate::observe::can_see;
use crate::setupbook::weapons;
use crate::state::{State, NO_BUFF};
use crate::step::zone_radius_at;
use crate::tactics::{by_habit, played, Weighed};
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
const LIKELY: f32 = 0.93;
/// How many moves of the other's a turn after this one is held against at most, and how many of our turns there are looked at closely.
const REPLIES: usize = 5;
const FEW: usize = 6;

#[derive(Clone, Copy)]
struct Node {
    under: f32,
    what: u16,
    /// under it or as much, over it: the next, or a leaf (the number of it, negative, less one)
    to: [i16; 2],
}

struct Tree {
    nodes: Vec<Node>,
    leaves: Vec<f32>,
}

pub struct Patterns {
    trees: Vec<Tree>,
}

/// What each of the two loses to the shots and frosts on the board within some ticks: standing still, with the best first move, and how many first moves lose no more.
fn danger(e: &Engine, s: &State) -> [[f32; 3]; 2] {
    if s.projectiles().is_empty() && s.areas().is_empty() {
        return [[0.0, 0.0, GOS as f32]; 2];
    }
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
    let all: [[f32; 2]; GOS] = std::array::from_fn(run);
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

/// The hp a turn of `x` and a move of the other's bring at once, and the position after it, if both live.
pub fn after(e: &Engine, s: &State, x: usize, ours: RawTurn, h: usize) -> (f32, Option<State>) {
    let mut turns = [turn_of(h); 2];
    turns[x] = ours;
    let mut n = *s;
    e.step(&mut n, &turns);
    let lost = [x, 1 - x].map(|i| (s.fighters[i].hp - n.fighters[i].hp) as f32);
    let on = n.result.is_none() && n.fighters.iter().all(|f| f.alive);
    (lost[1] - lost[0], on.then_some(n))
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

impl Patterns {
    /// `b`: for each tree the number of leaves (u16), its nodes (what: u16, to: 2 x i16, under: f32) and its leaves (f32), one after another.
    pub fn read(b: &[u8]) -> Result<Patterns, String> {
        let mut at = 0;
        let mut take = |n: usize| {
            at += n;
            b.get(at - n..at).ok_or("the patterns end in the middle of a tree")
        };
        let mut trees = Vec::new();
        let mut left = b.len();
        while left > 0 {
            let n = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
            let two = |b: &[u8]| i16::from_le_bytes(b.try_into().unwrap());
            let nodes: Vec<Node> = take((n - 1) * 10)?.chunks_exact(10).map(|c| Node { what: two(&c[..2]) as u16, to: [two(&c[2..4]), two(&c[4..6])], under: f32::from_le_bytes(c[6..].try_into().unwrap()) }).collect();
            let leaves: Vec<f32> = take(n * 4)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let fine = |k: &i16| if *k < 0 { ((-1 - k) as usize) < n } else { (*k as usize) < n - 1 };
            if !nodes.iter().all(|x| x.to.iter().all(fine) && (x.what as usize) < WIDE) {
                return Err("the patterns lead nowhere".into());
            }
            left -= 2 + (n - 1) * 10 + n * 4;
            trees.push(Tree { nodes, leaves });
        }
        Ok(Patterns { trees })
    }

    /// The hp such a position brought, ours less theirs.
    pub fn worth(&self, row: &Row) -> f32 {
        self.trees.iter().map(|t| {
            let mut k = 0i16;
            while k >= 0 && !t.nodes.is_empty() {
                let n = &t.nodes[k as usize];
                k = n.to[(row[n.what as usize] > n.under) as usize];
            }
            t.leaves[if t.nodes.is_empty() { 0 } else { (-1 - k) as usize }]
        }).sum()
    }

    /// What each way brings fighter `x`: the hp of this tick and what the position after it brought, by the other's likely moves. `next`: instead of that what the
    /// best of our turns after it brings, looked at the same way (the weights of the other's moves, `Part::All`).
    pub fn ways(&self, o: &OnePass, e: &Engine, s: &State, x: usize, ways: &[Weighed], replies: &[(usize, f32)], next: Option<&[f32]>) -> Vec<f32> {
        let near = near_waits(o.c.m);
        let likely = likely(replies, LIKELY, usize::MAX);
        ways.iter().map(|w| {
            let ours = played(o, e, s, x, w, replies);
            likely.iter().map(|(h, p)| {
                let (hp, n) = after(e, s, x, ours, *h);
                p * (hp + n.map_or(0.0, |n| match next {
                    None => self.worth(&look(o, e, &n, x, &near)),
                    Some(all) => self.best(o, e, &n, x, &near, all),
                }))
            }).sum()
        }).collect()
    }

    /// What the best turn of fighter `x` brings there by its likely moves: all of ours against the likeliest, then the best few against more of them.
    fn best(&self, o: &OnePass, e: &Engine, s: &State, x: usize, near: &[u8], all: &[f32]) -> f32 {
        let theirs = likely(&by_habit(o, e, s, 1 - x, all), LIKELY, REPLIES);
        let brings = |t: RawTurn, h: usize| {
            let (hp, n) = after(e, s, x, t, h);
            hp + n.map_or(0.0, |n| self.worth(&look(o, e, &n, x, near)))
        };
        let mut list: Vec<(f32, RawTurn)> = turns(o, e, s, x, theirs[0].0).into_iter().map(|t| (brings(t, theirs[0].0), t)).collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        list.truncate(FEW);
        list.iter().map(|(first, t)| theirs[0].1 * first + theirs[1..].iter().map(|(h, p)| p * brings(*t, *h)).sum::<f32>()).fold(f32::MIN, f32::max)
    }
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
    fn likeliest_moves_add_up_to_one() {
        let l = likely(&[(0, 0.05), (3, 0.6), (4, 0.35)], 0.9, 5);
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 4]);
        assert!((l.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-6);
        assert_eq!(likely(&[(0, 0.5), (1, 0.5)], 0.93, 1).len(), 1);
    }
}
