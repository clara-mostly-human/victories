//! What a fighter in sight does this very turn, its weapon and where that is aimed too: learned from the turns of played games (`patterns TABLES moves` writes them
//! down, `searcher/patterns/guess.py` learns them), where `habits` knows the move alone. Three lots of trees over what the position looks like to it (`patterns::look`):
//! which weapon, which move with that weapon, where it is aimed with both.

use crate::crossing::onepass::OnePass;
use crate::geom::{DIR_VEC, P};
use crate::habits::may;
use crate::movemap::{turn_of, GOS};
use crate::patterns::{look, Forest, Row, WIDE};
use crate::setupbook::weapons;
use crate::state::State;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// None, frost, gun, push.
const WEAPONS: usize = 4;
/// Which move of the other's it goes for (`aimed`), or none.
const AIMS: usize = GOS + 1;
/// A turn less likely than this is left out.
pub const RARE: f32 = 0.004;
/// How many moves of the other's a weapon is aimed at in `Guess::both`.
const AIMED: usize = 2;

pub struct Guess {
    weapon: Forest,
    go: Forest,
    aim: Forest,
}

/// A move from `at` as it is with the map folded over like in `look`; done twice it is itself again.
pub fn folded(e: &Engine, at: P, go: usize) -> usize {
    if go == 0 {
        return 0;
    }
    let (kind, d) = ((go - 1) / 8, DIR_VEC[(go - 1) % 8]);
    let d = [if 2 * at[0] > e.map.w as i32 - 1 { -d[0] } else { d[0] }, if 2 * at[1] > e.map.h as i32 - 1 { -d[1] } else { d[1] }];
    1 + 8 * kind + DIR_VEC.iter().position(|v| *v == d).unwrap()
}

/// How long a shot or a frost is followed.
const FLOWN: usize = 8;

/// After which of the other's moves the attack of fighter `i`'s `turn` would hit it, if it stays there.
fn hits(e: &Engine, s: &State, i: usize, turn: &RawTurn) -> [bool; GOS] {
    let mut alone = *s;
    (alone.n_projectiles, alone.n_areas) = (0, 0);
    alone.fighters.iter_mut().for_each(|f| f.hp = e.rules.max_hp);
    std::array::from_fn(|h| {
        if !may(e, s, 1 - i, h) {
            return false;
        }
        let (mut n, mut turns) = (alone, [turn_of(h); 2]);
        turns[i] = *turn;
        for _ in 0..FLOWN {
            e.step(&mut n, &turns);
            turns = [RawTurn::IDLE; 2];
            if n.result.is_some() || n.projectiles().is_empty() && n.areas().is_empty() {
                break;
            }
        }
        // (what the zone takes is nobody's)
        n.fighters[i].damage_dealt > s.fighters[i].damage_dealt
    })
}

/// Which move of the other's the shot or frost of fighter `i`'s `turn` goes for. One aimed at a tile beyond it hits all the same, so it is the move whose own tile is hit after the same
/// moves as nearly as can be. None: it hits after none of them.
pub fn aimed(o: &OnePass, e: &Engine, s: &State, i: usize, turn: &RawTurn) -> Option<usize> {
    goes_for(e, s, i, turn, |h| o.c.landing(h, s.fighters[1 - i].pos))
}

/// The same, `tile`: where each move of the other's ends.
fn goes_for(e: &Engine, s: &State, i: usize, turn: &RawTurn, tile: impl Fn(usize) -> P) -> Option<usize> {
    let AttackIn::Named { attack, target: TargetIn::Tile(at) } = turn.attack else { return None };
    let really = hits(e, s, i, turn);
    if really == [false; GOS] {
        return None;
    }
    let can = (0..GOS).filter(|h| may(e, s, 1 - i, *h));
    can.clone().find(|h| tile(*h) == at).or_else(|| {
        let apart = |h: usize| hits(e, s, i, &RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(tile(h)) }, ..*turn }).iter().zip(&really).filter(|(a, b)| a != b).count();
        can.min_by_key(|h| apart(*h))
    })
}

impl Guess {
    /// `b`: how many bytes each of the three lots takes (u32), then the lots as `Forest::read` has them, a tree for each answer in turn.
    pub fn read(b: &[u8]) -> Result<Guess, String> {
        let short = || "the guess of the turn is cut short".to_string();
        let long: Vec<usize> = b.get(..12).ok_or_else(short)?.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap()) as usize).collect();
        let mut at = 12;
        let mut lot = |n: usize, wide: usize, answers: usize| {
            let f = Forest::read(b.get(at..at + n).ok_or_else(short)?, wide)?;
            at += n;
            if f.len() % answers == 0 { Ok(f) } else { Err(format!("{} trees for {answers} answers", f.len())) }
        };
        Ok(Guess { weapon: lot(long[0], WIDE, WEAPONS)?, go: lot(long[1], WIDE + 1, GOS)?, aim: lot(long[2], WIDE + 2, AIMS)? })
    }

    /// Every weapon and move (as the map is folded over) fighter `i` may use now, with the odds of both together, but for weapons rarer than `rare`. `row`: what the position looks like to it.
    fn plain(&self, e: &Engine, s: &State, i: usize, row: &Row, rare: f32) -> Vec<(usize, usize, f32)> {
        let f = &s.fighters[i];
        let mut row: Vec<f32> = [&row[..], &[0.0]].concat();
        // (the weapons as the lessons have them: by their number in the rules)
        let ready = |w: usize| w == 0 || f.cd_attack[w - 1] == 0;
        let can: Vec<usize> = (0..GOS).filter(|g| may(e, s, i, *g)).map(|g| folded(e, f.pos, g)).collect();
        let mut out = Vec::new();
        for (w, p) in odds(&self.weapon.answers(&row[..WIDE], WEAPONS), ready) {
            if p < rare {
                continue;
            }
            row[WIDE] = w as f32;
            out.extend(odds(&self.go.answers(&row, GOS), |g| can.contains(&g)).into_iter().map(|(g, q)| (w, g, p * q)).filter(|x| x.2 >= RARE));
        }
        out
    }

    /// The turns fighter `i` may make now and their odds, the likeliest first, `most` at most and no more than make up `share` of all; as if there were no others.
    pub fn turns(&self, o: &OnePass, e: &Engine, s: &State, i: usize, near: &[u8], share: f32, most: usize) -> Vec<(RawTurn, f32)> {
        let (at, other) = (s.fighters[i].pos, s.fighters[1 - i].pos);
        let row = look(o, e, s, i, near);
        let mut aims = [&row[..], &[0.0, 0.0]].concat();
        let mut out = made(o, e, at, other, &self.plain(e, s, i, &row, RARE), |w, g| {
            (aims[WIDE], aims[WIDE + 1]) = (w as f32, g as f32);
            odds(&self.aim.answers(&aims, AIMS), |_| true).into_iter().map(|(a, r)| (if a < GOS { folded(e, at, a) } else { a }, r)).collect()
        });
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut sum = 0.0;
        let all: f32 = out.iter().map(|x| x.1).sum();
        let n = out.iter().take_while(|x| { let go = sum < share * all; sum += x.1; go }).count().clamp(1, most.max(1));
        out.truncate(n);
        let all: f32 = out.iter().map(|x| x.1).sum();
        out.iter_mut().for_each(|x| x.1 /= all);
        out
    }

    /// The turns of both and their odds, their weapons aimed at the likeliest `AIMED` moves of the one they are meant for: a fraction of the work of `turns`, for the many
    /// positions of a search. `rows`: what the position looks like to each; one without does not choose and is taken to stay. Weapons rarer than `rare` are left out.
    pub fn both(&self, o: &OnePass, e: &Engine, s: &State, rows: [Option<&Row>; 2], rare: f32) -> [Vec<(RawTurn, f32)>; 2] {
        let plain = [0, 1].map(|i| rows[i].map_or_else(|| vec![(0, 0, 1.0)], |row| self.plain(e, s, i, row, rare)));
        [0, 1].map(|i| {
            let (at, other) = (s.fighters[i].pos, s.fighters[1 - i].pos);
            let mut goes = [0.0f32; GOS];
            plain[1 - i].iter().for_each(|x| goes[folded(e, other, x.1)] += x.2);
            let mut likely: Vec<(usize, f32)> = goes.into_iter().enumerate().filter(|x| x.1 > 0.0).collect();
            likely.sort_by(|a, b| b.1.total_cmp(&a.1));
            likely.truncate(AIMED);
            let all: f32 = likely.iter().map(|x| x.1).sum();
            likely.iter_mut().for_each(|x| x.1 /= all);
            let mut out = made(o, e, at, other, &plain[i], |_, _| likely.clone());
            let all: f32 = out.iter().map(|x| x.1).sum();
            out.iter_mut().for_each(|x| x.1 /= all);
            out
        })
    }
}

/// The turns of a fighter at `at` from its weapons and moves (`Guess::plain`), each weapon aimed at where the `other`'s moves lead it by `aims` (of a weapon and a move: a move of the
/// other's, or `GOS` for none, and its odds).
fn made(o: &OnePass, e: &Engine, at: P, other: P, plain: &[(usize, usize, f32)], mut aims: impl FnMut(usize, usize) -> Vec<(usize, f32)>) -> Vec<(RawTurn, f32)> {
    let [gun, push, frost] = weapons(e);
    let mut out: Vec<(RawTurn, f32)> = Vec::new();
    for &(w, g, pq) in plain {
        let t = turn_of(folded(e, at, g));
        let with = |target: TargetIn| RawTurn { attack: AttackIn::Named { attack: (w - 1) as u8, target }, ..t };
        if w == 0 {
            out.push((t, pq));
        } else if w - 1 == push {
            out.push((with(TargetIn::Missing), pq));
        } else {
            debug_assert!(w - 1 == gun || w - 1 == frost);
            let from = o.c.landing(folded(e, at, g), at);
            // (one that hits nobody is spent all the same: away from the other)
            let away = [0, 1].map(|k| (2 * from[k] - other[k]).clamp(0, [e.map.w, e.map.h][k] as i32 - 1));
            for (a, r) in aims(w, g) {
                let to = if a < GOS { o.c.landing(a, other) } else { away };
                let turn = if to == from { t } else { with(TargetIn::Tile(to)) };
                match out.iter_mut().find(|x| x.0 == turn) {
                    Some(x) => x.1 += pq * r,
                    None => out.push((turn, pq * r)),
                }
            }
        }
    }
    out
}

/// The odds of the answers there can be, from what the trees say of each.
fn odds(said: &[f32], can: impl Fn(usize) -> bool) -> Vec<(usize, f32)> {
    let l: Vec<(usize, f32)> = said.iter().copied().enumerate().filter(|x| can(x.0)).collect();
    let most = l.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    let all: f32 = l.iter().map(|x| (x.1 - most).exp()).sum();
    l.into_iter().map(|(k, x)| (k, (x - most).exp() / all)).collect()
}

/// How likely each move is, whatever goes with it.
pub fn moves(turns: &[(RawTurn, f32)]) -> Vec<(usize, f32)> {
    let mut out: Vec<(usize, f32)> = Vec::new();
    for (t, p) in turns {
        let go = crate::stayout::go_of(t);
        match out.iter_mut().find(|x| x.0 == go) {
            Some(x) => x.1 += p,
            None => out.push((go, *p)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_twice_changes_nothing() {
        let e = Engine::shipped("columns-21");
        for at in [[3, 4], [17, 4], [3, 17], [17, 17], [10, 10]] {
            for go in 0..GOS {
                assert_eq!(folded(&e, at, folded(&e, at, go)), go);
            }
        }
        // (on the other side of the map east is west)
        assert_ne!(folded(&e, [17, 10], 3), 3);
        assert_eq!(folded(&e, [3, 10], 3), 3);
    }

    #[test]
    fn a_shot_past_the_other_goes_for_it() {
        // tick 42 of the ladder's game g6316260: with a dash north from [12, 11] a shot at [11, 2], no tile the other can be on after this turn; it hit the other on [12, 6]
        let e = Engine::shipped("columns-21");
        let mut s = e.new_match(1);
        (s.fighters[0].pos, s.fighters[1].pos) = ([12, 11], [12, 6]);
        let shot = |at: P| RawTurn { attack: AttackIn::Named { attack: weapons(&e)[0] as u8, target: TargetIn::Tile(at) }, ..turn_of(9) };
        let ends = |h: usize| {
            let (mut n, mut turns) = (s, [RawTurn::IDLE; 2]);
            turns[1] = turn_of(h);
            e.step(&mut n, &turns);
            n.fighters[1].pos
        };
        assert!((0..GOS).all(|h| ends(h) != [11, 2]));
        let past = goes_for(&e, &s, 0, &shot([11, 2]), ends).unwrap();
        assert!(hits(&e, &s, 0, &shot([11, 2]))[0] && hits(&e, &s, 0, &shot(ends(past)))[0]);
        // (one at a tile the other can be on goes for that move, one the other way for none)
        assert_eq!(goes_for(&e, &s, 0, &shot(ends(8)), ends), Some(8));
        assert_eq!(goes_for(&e, &s, 0, &shot([12, 19]), ends), None);
    }

    #[test]
    fn odds_leave_out_what_cannot_be() {
        let l = odds(&[0.0, 50.0, 0.0], |k| k != 1);
        assert_eq!(l, [(0, 0.5), (2, 0.5)]);
    }

    #[test]
    fn moves_add_up() {
        let shot = RawTurn { attack: AttackIn::Named { attack: 1, target: TargetIn::Tile([1, 1]) }, ..turn_of(3) };
        assert_eq!(moves(&[(turn_of(3), 0.5), (turn_of(0), 0.2), (shot, 0.25)]), [(3, 0.75), (0, 0.2)]);
    }
}
