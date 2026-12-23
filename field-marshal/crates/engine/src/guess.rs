//! What a fighter in sight does this very turn, its weapon and where that is aimed too: learned from the turns of played games (`patterns TABLES moves` writes them
//! down, `searcher/patterns/guess.py` learns them), where `habits` knows the move alone. Three lots of trees over what the position looks like to it (`patterns::look`):
//! which weapon, which move with that weapon, where it is aimed with both.

use crate::crossing::onepass::OnePass;
use crate::geom::{DIR_VEC, P};
use crate::habits::may;
use crate::movemap::{turn_of, GOS};
use crate::patterns::{look, Forest, WIDE};
use crate::setupbook::weapons;
use crate::state::State;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// None, frost, gun, push.
const WEAPONS: usize = 4;
/// Where it is aimed: at the tile the other is on after that move of its, or at none of them.
const AIMS: usize = GOS + 1;
/// A turn less likely than this is left out.
const RARE: f32 = 0.004;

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

    /// The turns fighter `i` may make now and their odds, the likeliest first, `most` at most and no more than make up `share` of all; as if there were no others.
    pub fn turns(&self, o: &OnePass, e: &Engine, s: &State, i: usize, near: &[u8], share: f32, most: usize) -> Vec<(RawTurn, f32)> {
        let f = &s.fighters[i];
        let (at, other) = (f.pos, s.fighters[1 - i].pos);
        let mut row = look(o, e, s, i, near).to_vec();
        row.extend([0.0, 0.0]);
        let [gun, push, frost] = weapons(e);
        // (the weapons as the lessons have them: by their number in the rules)
        let ready = |w: usize| w == 0 || f.cd_attack[w - 1] == 0;
        let can: Vec<usize> = (0..GOS).filter(|g| may(e, s, i, *g)).collect();
        let mut out: Vec<(RawTurn, f32)> = Vec::new();
        for (w, p) in odds(&self.weapon.answers(&row[..WIDE], WEAPONS), ready) {
            if p < RARE {
                continue;
            }
            row[WIDE] = w as f32;
            for (g, q) in odds(&self.go.answers(&row[..WIDE + 1], GOS), |g| can.contains(&folded(e, at, g))) {
                let (t, pq) = (turn_of(folded(e, at, g)), p * q);
                if pq < RARE {
                    continue;
                }
                let with = |target: TargetIn| RawTurn { attack: AttackIn::Named { attack: (w - 1) as u8, target }, ..t };
                if w == 0 {
                    out.push((t, pq));
                } else if w - 1 == push {
                    out.push((with(TargetIn::Missing), pq));
                } else {
                    debug_assert!(w - 1 == gun || w - 1 == frost);
                    row[WIDE + 1] = g as f32;
                    // (aimed at none of the tiles the other can be on it hits nobody now: as if it was not used)
                    let from = o.c.landing(folded(e, at, g), at);
                    for (a, r) in odds(&self.aim.answers(&row, AIMS), |_| true) {
                        let to = if a < GOS { o.c.landing(folded(e, at, a), other) } else { from };
                        let turn = if to == from { t } else { with(TargetIn::Tile(to)) };
                        match out.iter_mut().find(|x| x.0 == turn) {
                            Some(x) => x.1 += pq * r,
                            None => out.push((turn, pq * r)),
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut sum = 0.0;
        let all: f32 = out.iter().map(|x| x.1).sum();
        let n = out.iter().take_while(|x| { let go = sum < share * all; sum += x.1; go }).count().clamp(1, most.max(1));
        out.truncate(n);
        let all: f32 = out.iter().map(|x| x.1).sum();
        out.iter_mut().for_each(|x| x.1 /= all);
        out
    }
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
