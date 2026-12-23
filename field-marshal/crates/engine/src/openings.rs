//! What a turn out of the other's sight opens to it, and to us: the setups (`setuppack`, solved with both sides at their best) that are on right after each
//! of our turns, over where the other can be then. What we wait for after a turn counts too: a gun just fired blind, or a step slowed by a frost on the
//! ground, can put one on by itself. Mike's rule for every turn: never move into a bad position; the plan for a hidden opponent (`seek`) comes after that.

use crate::geom::{chebyshev, P};
use crate::movemap::MoveMap;
use crate::setupbook::{waits, weapons, Waits};
use crate::setuppack::{fits, query, Pack, OWN};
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

/// Where the other can be after one of the next turns, and how its attacks and its power-up stand then.
pub struct There {
    /// by its tile: that tile, its place, and with how it stands then how likely that is
    at: Vec<(u16, usize, Vec<((Waits, i32), f32)>)>,
}

impl Unseen<'_> {
    /// `There` after turn `k` from now (0: the one to come). `theirs`: what their push and frost wait for now, as far as we know (their gun the picture knows).
    pub(crate) fn there(&self, k: usize, theirs: [i32; 2]) -> There {
        let (t, m) = (self.t, self.t.m);
        let power = (self.their_power() - self.tick - 1 - k as i32).max(0);
        let [push, frost] = theirs.map(|x| (x - 1 - k as i32).max(0) as u8);
        let loads: Vec<(u8, f32)> = self.their_gun(k).iter().enumerate().filter(|x| *x.1 > 0.02).map(|(k, p)| (k as u8, *p)).collect();
        let at = self.after(k).chunks(t.w).enumerate().filter_map(|(b, r)| {
            let stands = r.iter().zip(&m.waits).filter(|x| *x.0 > LEAST).flat_map(|(p, w)| {
                loads.iter().map(move |(gun, load)| (([w.held as u8, w.step as u8, w.dash as u8, *gun, push, frost], power), p * load))
            }).collect::<Vec<_>>();
            (!stands.is_empty()).then_some((m.tiles[b], b, stands))
        }).collect();
        There { at }
    }

    /// Hp of the setups they have on us with our feet on tile `a` and with these waits, each times how likely they stand so: while we see each other, and while
    /// we don't.
    pub(crate) fn opens_to(&self, packs: &[Pack], there: &There, a: u16, mine: &(Waits, i32)) -> [f32; 2] {
        let from = self.t.m.place(a);
        let (mut out, mut lists) = ([0.0; 2], Vec::new());
        for (tile, b, stands) in there.at.iter().filter(|x| packs.iter().any(|k| k.any(x.0 as usize, a as usize))) {
            // (few of the setups for these two tiles can be on against one that waits as we do: those are looked up once, the rest never)
            let Some(((first, power), _)) = stands.first() else { continue };
            lists.clear();
            for (k, pack) in packs.iter().enumerate() {
                lists.extend(pack.may_be(*tile as usize, a as usize, query(&([0, 0, 0, 0, first[4], first[5]], *power), mine)).map(|(ask, net, gain)| (ask, net, gain, k)));
            }
            lists.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.3.cmp(&a.3)));
            let mut n = 0;
            for k in 0..lists.len() {
                if !lists[..n].iter().any(|x| fits(lists[k].0 & OWN, x.0)) {
                    lists[n] = lists[k];
                    n += 1;
                }
            }
            let sum: f32 = stands.iter().map(|(them, p)| {
                let asked = query(them, mine);
                p * lists[..n].iter().find(|x| fits(asked, x.0)).map_or(0.0, |x| x.2)
            }).sum();
            out[!self.t.sees[from][*b] as usize] += sum;
        }
        out
    }

    /// For each of `turns`, how we stand after it (`stands`; None: we can't make it). `theirs`: as for `there`.
    pub fn openings(&self, packs: &[Pack], turns: &[Option<(P, (Waits, i32))>], theirs: [i32; 2]) -> Vec<Option<Open>> {
        let there = self.there(0, theirs);
        turns.iter().map(|x| {
            let (pos, mine) = (*x)?;
            let a = self.t.m.tile_at(pos);
            let [seen, hidden] = self.opens_to(packs, &there, a, &mine);
            let mut ours = [0.0; 2];
            for (tile, b, stands) in there.at.iter().filter(|x| packs.iter().any(|k| k.any(a as usize, x.0 as usize))) {
                let sum: f32 = stands.iter().map(|(them, p)| p * wins(packs, a, *tile, query(&mine, them))).sum();
                ours[!self.t.sees[self.t.m.place(a)][*b] as usize] += sum;
            }
            Some(Open { seen, hidden, ours_seen: ours[0], ours_hidden: ours[1] })
        }).collect()
    }
}

/// What the best setup that is on for a fighter on tile `who` against one on `on` brings it.
fn wins(packs: &[Pack], who: u16, on: u16, asked: u64) -> f32 {
    packs.iter().filter_map(|k| k.best(who as usize, on as usize, asked).map(|o| k.win(o))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain)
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
