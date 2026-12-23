//! A turn played out in the engine itself, many times over (Mike, Dec 23 2026: "you have the movement that you can sample SUPER SUPER fast"):
//! our turn now, then both sides as they really play. Every move is drawn by habit (`habits`), every weapon that is ready is used as often as it
//! is there (`hot`), the gun and the frost at the tile the other is expected on; shots, frost, pushes, walls, pads, power-ups and the zone are the
//! engine's own. What counts is the hp each side loses, and what the settled tables say of the places both end on.

use crate::crossing::onepass::OnePass;
use crate::habits::{marks, odds, Part};
use crate::movemap::{turn_of, wait_of};
use crate::observe::can_see;
use crate::setupbook::{waits, weapons};
use crate::state::State;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// After so many ticks the hp are noted.
pub const AFTER: [usize; 3] = [6, 12, 24];

/// What came of a turn on average: by `AFTER`, the hp they lost less the hp we lost, and ours less theirs by the settled tables from there on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Came {
    pub hp: [f32; AFTER.len()],
    pub then: [f32; AFTER.len()],
}

/// Numbers from 0 to 1, the same for the same seed.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn of(&mut self, moves: &[(usize, f32)]) -> usize {
        let mut left = self.next();
        for (go, p) in moves {
            left -= p;
            if left < 0.0 {
                return *go;
            }
        }
        moves.last().unwrap().0
    }
}

impl OnePass<'_> {
    /// How fighter `i` of `s` moves by habit; `all`: the weights of `Part::All`.
    fn by_habit(&self, e: &Engine, s: &State, i: usize, all: &[f32]) -> Vec<(usize, f32)> {
        let moves = marks(self.c.facts, e, s, i, s.fighters[1 - i].pos, Part::All);
        moves.iter().map(|m| m.0).zip(odds(all, &moves)).collect()
    }

    /// The wait of fighter `i` by its place in `MoveMap::waits` (one there is no place for: the first held as long).
    fn wait_at(&self, s: &State, i: usize) -> usize {
        let (w, all) = (wait_of(s, i), &self.c.m.waits);
        all.iter().position(|v| *v == w).or_else(|| all.iter().position(|v| v.held >= w.held)).unwrap_or(0)
    }

    /// The weapon fighter `i` uses, if any: `side` 0 plays like us in the tables, 1 like the other; `aim` is where the other is expected.
    fn weapon(&self, e: &Engine, s: &State, i: usize, side: usize, aim: crate::geom::P, dice: &mut Dice) -> AttackIn {
        let kinds = weapons(e);
        let wait = waits(s, i, &kinds).0;
        let draws = [dice.next(), dice.next(), dice.next()];
        if wait[0] > 0 {
            return AttackIn::None;
        }
        let m = self.c.m;
        let place = |i: usize| m.place(m.tile_at(s.fighters[i].pos));
        let at = (place(i) * m.tiles.len() + place(1 - i)) * m.n_waits() + self.wait_at(s, 1 - i);
        for k in [1, 0, 2] {
            if wait[3 + k] == 0 && draws[k] < self.hot.of(side, k, at).used {
                let target = if k == 1 { TargetIn::Missing } else { TargetIn::Tile(aim) };
                return AttackIn::Named { attack: kinds[k] as u8, target };
            }
        }
        AttackIn::None
    }

    /// Ours less theirs by the settled tables where both stand in `s`.
    fn from_there(&self, s: &State, x: usize) -> f32 {
        let m = self.c.m;
        let (home, mirror) = m.home_of(m.tile_at(s.fighters[x].pos));
        let w = m.n_waits();
        let at = ((m.homes.binary_search(&home).unwrap() * w + self.wait_at(s, x)) * w + self.wait_at(s, 1 - x)) * m.tiles.len() + m.place(m.image(m.tile_at(s.fighters[1 - x].pos), mirror));
        let power = [x, 1 - x].map(|i| (s.fighters[i].power_until.saturating_sub(s.tick) + 1).max(0));
        let (ours, theirs) = self.settled.at(at, &self.settled.mix(power));
        ours - theirs
    }

    /// `turn` of fighter `x` in `s`, played out `times` times.
    pub fn play_out(&self, e: &Engine, s: &State, x: usize, turn: &RawTurn, all: &[f32], times: usize, seed: u64) -> Came {
        let mut out = Came::default();
        let start = [0, 1].map(|i| self.by_habit(e, s, i, all));
        for k in 0..times {
            // (the same dice for every turn held against another)
            let mut dice = Dice(seed ^ (k as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93));
            let mut n = *s;
            let mut net = 0;
            let mut t = 0;
            for (q, ticks) in AFTER.iter().enumerate() {
                while t < *ticks && n.result.is_none() {
                    let later;
                    let moves = if t == 0 { &start } else { later = [0, 1].map(|i| self.by_habit(e, &n, i, all)); &later };
                    let expected = [0, 1].map(|i| self.c.landing(dice.of(&moves[i]), n.fighters[i].pos));
                    let turns = [0, 1].map(|i| {
                        let go = dice.of(&moves[i]);
                        let attack = self.weapon(e, &n, i, (i != x) as usize, expected[1 - i], &mut dice);
                        if t == 0 && i == x { *turn } else { RawTurn { attack, ..turn_of(go) } }
                    });
                    let was = n.fighters.map(|f| f.hp);
                    e.step(&mut n, &turns);
                    // (healing isn't hp dealt)
                    let lost = [0, 1].map(|i| (was[i] - n.fighters[i].hp).max(0));
                    net += lost[1 - x] - lost[x];
                    t += 1;
                }
                out.hp[q] += net as f32;
                out.then[q] += if n.result.is_none() { self.from_there(&n, x) } else { 0.0 };
            }
        }
        out.hp.iter_mut().chain(&mut out.then).for_each(|v| *v /= times as f32);
        out
    }

    /// Whether the two of `s` see one another.
    pub fn in_sight(&self, e: &Engine, s: &State) -> bool {
        can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos)
    }
}
