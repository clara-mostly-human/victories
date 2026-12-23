//! What a turn out of the other's sight opens to it, and to us: the setups (`setuppack`, solved with both sides at their best) that are on right after each
//! of our turns, over where the other can be then. What we wait for after a turn counts too: a gun just fired blind, or a step slowed by a frost on the
//! ground, can put one on by itself. Mike's rule for every turn: never move into a bad position; the plan for a hidden opponent (`seek`) comes after that.

use crate::geom::{chebyshev, P};
use crate::movemap::MoveMap;
use crate::setupbook::{waits, weapons, Waits};
use crate::setuppack::{query, Pack};
use crate::state::{FState, State};
use crate::stayout::go_of;
use crate::unseen::Unseen;
use crate::{Engine, RawTurn};

/// Hp of setups after a move, each times how likely the other stands so: those it has on us while we see each other, and while we don't; and ours on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub seen: f32,
    pub hidden: f32,
    pub ours_seen: f32,
    pub ours_hidden: f32,
}

impl Unseen<'_> {
    /// For each of `turns`, how we stand after it (`stands`; None: we can't make it). `theirs`: what their push and frost wait for now, as far as we know
    /// (their gun the picture knows).
    pub fn openings(&self, packs: &[Pack], turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2]) -> Vec<Option<Open>> {
        let t = self.t;
        let m = t.m;
        let feet: Vec<[u8; 3]> = m.waits.iter().map(|w| [w.held as u8, w.step as u8, w.dash as u8]).collect();
        let power = (self.their_power() - self.tick - 1).max(0);
        let [push, frost] = theirs.map(|x| (x - 1).max(0) as u8);
        let loads: Vec<(u8, f32)> = self.their_gun().iter().enumerate().filter(|x| *x.1 > 0.02).map(|(k, p)| (k as u8, *p)).collect();
        let there: Vec<(usize, usize, f32)> = self.after_next().chunks(t.w).enumerate().flat_map(|(b, r)| r.iter().enumerate().filter(|x| *x.1 > LEAST).map(move |(x, p)| (b, x, *p))).collect();
        let their: Vec<Vec<((Waits, i32), f32)>> = feet.iter().map(|f| loads.iter().map(|(gun, p)| (([f[0], f[1], f[2], *gun, push, frost], power), *p)).collect()).collect();
        turns.iter().map(|x| {
            let (pos, mine) = (*x)?;
            let a = m.tile_at(pos);
            let from = m.place(a);
            let mut out = Open::default();
            for (b, x, p) in &there {
                let tile = m.tiles[*b];
                if !packs.iter().any(|k| k.any(tile as usize, a as usize) || k.any(a as usize, tile as usize)) {
                    continue;
                }
                let seen = t.sees[from][*b];
                for (them, load) in &their[*x] {
                    let p = p * load;
                    let win = |who: u16, on: u16, q: u64| packs.iter().filter_map(|k| k.best(who as usize, on as usize, q).map(|o| k.win(o))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
                    let (theirs, ours) = (win(tile, a, query(them, &mine)), win(a, tile, query(&mine, them)));
                    if seen {
                        (out.seen, out.ours_seen) = (out.seen + p * theirs, out.ours_seen + p * ours);
                    } else {
                        (out.hidden, out.ours_hidden) = (out.hidden + p * theirs, out.ours_hidden + p * ours);
                    }
                }
            }
            Some(out)
        }).collect()
    }
}

/// How fighter `i` stands after each of `turns` with the other out of its way: where, and what everything waits for by the rules (a gun just fired; a step
/// slowed by a frost on the ground). None: it can't move so.
pub fn stands(e: &Engine, m: &MoveMap, s: &State, i: usize, turns: &[RawTurn]) -> Vec<Option<(P, (Waits, i32))>> {
    let me = &s.fighters[i];
    let far = m.tiles.iter().map(|t| m.tile(*t)).max_by_key(|t| chebyshev(*t, me.pos)).unwrap();
    let all = weapons(e);
    turns.iter().map(|turn| {
        let g = go_of(turn);
        let may = g == 0 || me.state == FState::Idle && if g < 9 { me.cd_move == 0 } else { me.cd_dash == 0 };
        if !may || (g > 0 && m.alone(m.tile_at(me.pos), g) == m.tile_at(me.pos)) {
            return None;
        }
        let (mut n, mut both) = (*s, [RawTurn::default(); 2]);
        n.fighters[1 - i].pos = far;
        both[i] = *turn;
        e.step(&mut n, &both);
        Some((n.fighters[i].pos, waits(&n, i, &all)))
    }).collect()
}

/// Less likely places than this are left out.
const LEAST: f32 = 1e-4;
