//! The strategy's side of the pads: what a health pad that comes back later is worth to us less what it is worth to them, by how far the two are from it on foot, the
//! turns until it is there and how much hp each misses, as the ladder's games went (`bin/patterns heals` writes them down, `searcher/patterns/heals.py` makes the table).
//! The tactics know a pad once it is there (`healths`); by then it belongs to whoever started for it 15 ticks before. So this is a nudge toward it, in the same hp.

use crate::crossing::Crossing;
use crate::geom::chebyshev;
use crate::habits::may;
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{turn_of, GOS};
use crate::state::State;
use crate::step::zone_radius_at;
use crate::{Engine, RawTurn};

/// Turns until it is there, hp missed (we, they), turns on foot (we, they; the last: as many or more).
const CLOCKS: [f32; 23] = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0, 32.0, 34.0, 36.0, 38.0, 40.0, 50.0, 60.0];
const MISSED: [f32; 8] = [0.0, 8.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0];
const FOOT: usize = 31;
/// Of a hp.
const PER_HP: f32 = 4.0;
/// Turns it takes at the least from now until someone has it, for the zone.
const SOON: i32 = 6;

pub struct Heals {
    table: Vec<u8>,
    /// the health pads of the map, and by place and wait the turns to each on foot
    pads: Vec<(usize, Vec<u8>)>,
    waits: usize,
    full: i32,
}

/// One pad at one moment: hp by our turns to it and theirs.
pub struct Race {
    which: usize,
    hp: Vec<f32>,
}

/// The two numbers of the list around `x`, and how much each counts.
fn between(list: &[f32], x: f32) -> [(usize, f32); 2] {
    let k = list.iter().rposition(|m| *m <= x).unwrap_or(0);
    let Some(next) = list.get(k + 1) else { return [(k, 1.0), (k, 0.0)] };
    let q = ((x - list[k]) / (next - list[k])).clamp(0.0, 1.0);
    [(k, 1.0 - q), (k + 1, q)]
}

impl Heals {
    pub fn read(e: &Engine, c: &Crossing, table: Vec<u8>) -> Result<Heals, String> {
        if table.len() != CLOCKS.len() * MISSED.len().pow(2) * FOOT * FOOT {
            return Err(format!("heals: {} bytes", table.len()));
        }
        let waits = c.m.waits.len();
        let pads = e.map.pads.iter().enumerate().filter(|p| p.1.kind == PadKind::Health).map(|(k, p)| {
            (k, (0..c.m.tiles.len() * waits).map(|x| c.facts.steps_to((c.m.tiles[x / waits], x % waits), p.pos).min(FOOT - 1) as u8).collect())
        }).collect();
        Ok(Heals { table, pads, waits, full: e.rules.max_hp })
    }

    /// The health pads that come back later than in `known` turns, as they are `ahead` turns after `s` with so much hp of ours and theirs: those that are there within a
    /// minute, and then still in the zone.
    pub fn races(&self, e: &Engine, s: &State, known: usize, ahead: usize, hp: [i32; 2]) -> Vec<Race> {
        let missed = hp.map(|x| between(&MISSED, (self.full - x) as f32));
        self.pads.iter().enumerate().filter(|p| Facts::pad_clock(s, p.1 .0) > known).filter_map(|(which, (pad, _))| {
            let clock = Facts::pad_clock(s, *pad).saturating_sub(ahead);
            let there = s.tick + ahead as i32 + (clock as i32).max(SOON);
            if clock > CLOCKS[CLOCKS.len() - 1] as usize || chebyshev(e.map.pads[*pad].pos, e.map.center) > zone_radius_at(&e.rules, &e.map, there) {
                return None;
            }
            let mut hp = vec![0.0; FOOT * FOOT];
            for (c, p) in between(&CLOCKS, clock as f32) {
                for (us, q) in missed[0] {
                    for (them, r) in missed[1] {
                        let (from, by) = (((c * MISSED.len() + us) * MISSED.len() + them) * FOOT * FOOT, p * q * r / PER_HP);
                        if by > 0.0 {
                            hp.iter_mut().zip(&self.table[from..]).for_each(|(h, x)| *h += by * *x as i8 as f32);
                        }
                    }
                }
            }
            Some(Race { which, hp })
        }).collect()
    }

    /// What they are worth to us less what they are worth to them: our place and wait, theirs.
    pub fn at<'a>(&self, races: impl Iterator<Item = &'a Race>, seats: [(usize, usize); 2]) -> f32 {
        races.map(|r| {
            let [us, them] = seats.map(|(a, w)| self.pads[r.which].1[a * self.waits + w] as usize);
            r.hp[us * FOOT + them]
        }).sum()
    }
    /// The nudge of each move of fighter `x`, 0 for standing and for one it does not have: what it changes in them, for those that come back later than in `known` turns.
    /// A dash counts as the best step at most (it is worth more kept).
    pub fn nudges(&self, facts: &Facts, e: &Engine, s: &State, x: usize, known: usize) -> [f32; GOS] {
        let races = self.races(e, s, known, 1, [x, 1 - x].map(|i| s.fighters[i].hp));
        let place = |s: &State, i: usize| facts.at(s, i).map(|(tile, wait)| (facts.m.place(tile), wait));
        let after = |go: usize| {
            let (mut n, mut both) = (*s, [RawTurn::IDLE; 2]);
            both[x] = turn_of(go);
            e.step(&mut n, &both);
            Some(self.at(races.iter(), [place(&n, x)?, place(&n, 1 - x)?]))
        };
        let Some(stand) = after(0).filter(|_| !races.is_empty()) else { return [0.0; GOS] };
        let mut nudges: [f32; GOS] = std::array::from_fn(|go| if go > 0 && may(e, s, x, go) { after(go).map_or(0.0, |v| v - stand) } else { 0.0 });
        let most = nudges[..9].iter().copied().fold(0.0, f32::max);
        nudges[9..].iter_mut().for_each(|n| *n = n.min(most));
        nudges
    }
}
