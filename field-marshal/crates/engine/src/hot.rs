//! What gun, push and frost bring where no setup is on (Mike, Dec 23 2026: a shot is a tactic too), counted in real games by tiles and the other's
//! wait: for each tick in which the weapon is ready the hp, and how often it is used then. A weapon that was used is gone until it is loaded again,
//! so what a ready one still brings falls by that share from tick to tick (`oneturn`).

use crate::movemap::MoveMap;
use crate::setupbook::weapons;
use crate::Engine;

/// A weapon at one pair of places: hp a tick it is ready, and how often it is used then.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ready {
    pub hp: f32,
    pub used: f32,
}

impl Ready {
    /// What one use brings.
    pub fn shot(&self) -> f32 {
        if self.used > 0.0 { self.hp / self.used } else { 0.0 }
    }
}

pub struct Hot {
    /// ours and theirs, by the shooter's tile, the other's and the other's wait: for gun, push and frost the place in `kinds`
    at: [Vec<[u8; 3]>; 2],
    kinds: [[Vec<Ready>; 3]; 2],
    /// the ticks each takes to load
    pub loads: [i32; 3],
    /// what the three together bring a tick there on average, ready or not, as counted; none: worked out from the rest
    pub counted: Option<[Vec<f32>; 2]>,
}

impl Hot {
    /// `hp` and `used`: f32 each by [ours, theirs][gun, push, frost][shooter's tile][the other's][the other's wait].
    pub fn from_tables(e: &Engine, m: &MoveMap, hp: &[u8], used: &[u8]) -> Result<Hot, String> {
        let size = m.tiles.len() * m.tiles.len() * m.n_waits();
        if hp.len() != 24 * size || used.len() != 24 * size {
            return Err(format!("weapons: {} and {} bytes, not {}", hp.len(), used.len(), 24 * size));
        }
        let float = |b: &[u8], k: usize| f32::from_le_bytes(b[4 * k..][..4].try_into().unwrap());
        let mut at = [vec![[0u8; 3]; size], vec![[0u8; 3]; size]];
        let mut kinds: [[Vec<Ready>; 3]; 2] = Default::default();
        for (side, k) in (0..2).flat_map(|s| (0..3).map(move |k| (s, k))) {
            let of = (side * 3 + k) * size;
            let kinds = &mut kinds[side][k];
            for (i, to) in at[side].iter_mut().enumerate() {
                let here = Ready { hp: float(hp, of + i), used: float(used, of + i) };
                let known = kinds.iter().position(|x: &Ready| *x == here);
                to[k] = known.unwrap_or_else(|| { kinds.push(here); kinds.len() - 1 }).try_into().map_err(|_| "weapons: over 256 kinds of places")?;
            }
        }
        Ok(Hot { at, kinds, loads: weapons(e).map(|a| e.rules.attacks[a].cooldown), counted: None })
    }

    /// `counted` from f32, ours first.
    pub fn mean_of(b: &[u8]) -> [Vec<f32>; 2] {
        let all: Vec<f32> = b.chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
        [all[..all.len() / 2].to_vec(), all[all.len() / 2..].to_vec()]
    }

    /// The tables as a file: the kinds of places of each weapon (their number as u32, then hp and use as f32), ours first, then the places.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for kinds in self.kinds.iter().flatten() {
            out.extend((kinds.len() as u32).to_le_bytes());
            kinds.iter().for_each(|x| out.extend(x.hp.to_le_bytes().into_iter().chain(x.used.to_le_bytes())));
        }
        self.at.iter().flatten().for_each(|x| out.extend(x));
        out
    }

    pub fn read(e: &Engine, m: &MoveMap, mut b: &[u8]) -> Result<Hot, String> {
        let size = m.tiles.len() * m.tiles.len() * m.n_waits();
        let mut four = || -> Result<[u8; 4], String> {
            let (x, rest) = b.split_at_checked(4).ok_or("weapons: too short")?;
            b = rest;
            Ok(x.try_into().unwrap())
        };
        let mut kinds: [[Vec<Ready>; 3]; 2] = Default::default();
        for kinds in kinds.iter_mut().flatten() {
            for _ in 0..u32::from_le_bytes(four()?) {
                kinds.push(Ready { hp: f32::from_le_bytes(four()?), used: f32::from_le_bytes(four()?) });
            }
        }
        if b.len() != 6 * size {
            return Err(format!("weapons: {} bytes of places, not {}", b.len(), 6 * size));
        }
        let of = |b: &[u8]| -> Vec<[u8; 3]> { b.chunks_exact(3).map(|x| x.try_into().unwrap()).collect() };
        let at = [of(&b[..3 * size]), of(&b[3 * size..])];
        if (0..2).any(|s| at[s].iter().any(|x| (0..3).any(|k| x[k] as usize >= kinds[s][k].len()))) {
            return Err("weapons: a place of no kind".into());
        }
        Ok(Hot { at, kinds, loads: weapons(e).map(|a| e.rules.attacks[a].cooldown), counted: None })
    }

    /// Weapon `k` (gun, push, frost) of `side` (0: ours) at `place`: (the shooter's tile, the other's tile, the other's wait).
    #[inline]
    pub fn of(&self, side: usize, k: usize, place: usize) -> Ready {
        self.kinds[side][k][self.at[side][place][k] as usize]
    }

    /// How much of the time a weapon is ready that is used like this at every chance.
    pub fn share(&self, k: usize, used: f32) -> f32 {
        1.0 / (1.0 + used * (self.loads[k] - 1) as f32)
    }

    /// What the three bring a tick there in the long run, ready or not.
    pub fn mean(&self, side: usize, place: usize) -> f32 {
        if let Some(x) = &self.counted {
            return x[side][place];
        }
        (0..3).map(|k| { let x = self.of(side, k, place); x.hp * self.share(k, x.used) }).sum()
    }
}
