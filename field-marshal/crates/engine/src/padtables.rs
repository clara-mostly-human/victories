//! What the power pads add to the settled tables: both coming in the same tick, or one of them alone. Once one is taken, or comes back, what is left is
//! the table for the other alone.

use crate::crossing::Crossing;
use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::{parallel, MoveMap};
use crate::state::State;
use crate::Engine;
use std::borrow::Cow;

/// The ticks until the pads come that there are tables for: 0 (they lie there), 2, 4 to `(TICKS - 1) * EVERY`.
const TICKS: usize = 8;
const EVERY: usize = 2;
/// The numbers of the tables to 1 hp, with both pads and with one, where the map's file of weights doesn't say.
pub const PER_HP: [f32; 2] = [5.0; 2];

pub struct PadTables {
    /// signed bytes: by the ticks what we get by position as in the settled tables, then what they get, both pads there; then the same with the first pad alone,
    /// by our tile in the half of the map left of its middle line
    all: Cow<'static, [u8]>,
    /// how many numbers a table has, with both and with one
    sizes: [usize; 2],
    /// by place: its number in that half; none: right of it
    left: Vec<Option<u32>>,
    /// by place: its image left to right, and top to bottom
    across: Vec<u16>,
    down: Vec<u16>,
    /// the power pads of the map
    pads: [usize; 2],
    per_hp: [f32; 2],
    n: usize,
    w: usize,
}

/// A power pad that lies there or comes: which of the two, how many ticks until it does.
pub type Coming = (usize, usize);

impl PadTables {
    /// `b`: the tables with both pads, then those with the first alone, a signed byte a number, so many to 1 hp.
    pub fn read(e: &Engine, m: &MoveMap, b: Cow<'static, [u8]>, per_hp: [f32; 2]) -> Result<PadTables, String> {
        let (n, w) = (m.tiles.len(), m.n_waits());
        let at = |k: usize| m.tile(m.tiles[k]);
        let far = e.map.center[0] * 2;
        let place = |p: [i32; 2]| (0..n).find(|k| at(*k) == p).map(|k| k as u16).ok_or("pads: the map is not the same both ways");
        let across = (0..n).map(|k| place([far - at(k)[0], at(k)[1]])).collect::<Result<Vec<_>, _>>()?;
        let down = (0..n).map(|k| place([at(k)[0], e.map.center[1] * 2 - at(k)[1]])).collect::<Result<Vec<_>, _>>()?;
        let mut half = 0;
        let left: Vec<Option<u32>> = (0..n).map(|k| (at(k)[0] <= e.map.center[0]).then(|| { half += 1; half - 1 })).collect();
        let mut pads: Vec<usize> = (0..e.map.pads.len()).filter(|k| e.map.pads[*k].kind == PadKind::Power).collect();
        pads.sort_by_key(|k| e.map.pads[*k].pos[1]);
        let sizes = [m.homes.len(), half as usize].map(|h| 2 * h * w * w * n);
        if b.len() != TICKS * (sizes[0] + sizes[1]) {
            return Err(format!("pads: {} bytes", b.len()));
        }
        Ok(PadTables { all: b, sizes, left, across, down, pads: pads.try_into().map_err(|_| "pads: not two")?, per_hp, n, w })
    }

    /// The same tables with both fighters treated alike (`Settled::both_ways`).
    pub fn both_ways(&self, c: &Crossing) -> Vec<u8> {
        let (n, w) = (self.n, self.w);
        let mut places = [c.m.homes.iter().map(|h| c.m.place(*h)).collect(), vec![0; self.sizes[1] / (2 * w * w * n)]];
        self.left.iter().enumerate().for_each(|(a, k)| if let Some(k) = k { places[1][*k as usize] = a });
        // (by our tile and wait and theirs: where the same is seen from them)
        let seen = |one: usize, (a, wa): (usize, usize), (b, wb): (usize, usize)| {
            let (home, a) = match one {
                0 => return c.number((b, wb), (a, wa)),
                _ => self.left[b].map_or_else(|| (self.left[self.across[b] as usize].unwrap() as usize, self.across[a] as usize), |h| (h as usize, a)),
            };
            ((home * w + wb) * w + wa) * n + a
        };
        (0..2)
            .flat_map(|one| (0..TICKS).map(move |t| (one, t)))
            .flat_map(|(one, t)| {
                let half = self.sizes[one] / 2;
                let table = &self.all[one * TICKS * self.sizes[0] + t * self.sizes[one]..][..2 * half];
                let mean = parallel(places[one].len(), |h| {
                    let row = |k: usize| (h * w * w * n + k, seen(one, (places[one][h], k / n / w), (k % n, k / n % w)));
                    let of = |x: u8, y: u8| ((x as i8 as i16 + y as i8 as i16) >> 1) as i8 as u8;
                    (0..w * w * n).map(row).map(|(k, s)| [of(table[k], table[half + s]), of(table[half + k], table[s])]).collect::<Vec<_>>()
                })
                .concat();
                (0..2).flat_map(|side| mean.iter().map(|x| x[side]).collect::<Vec<u8>>()).collect::<Vec<u8>>()
            })
            .collect()
    }

    /// The power pads that lie there `ahead` ticks from now, or come soon enough after that.
    pub fn coming(&self, s: &State, ahead: usize) -> Vec<Coming> {
        let clock = |k: usize| Facts::pad_clock(s, self.pads[k]).saturating_sub(ahead);
        (0..2).map(|k| (k, clock(k))).filter(|x| x.1 < TICKS * EVERY).collect()
    }

    /// Which pad of the map one of the two is.
    pub fn pad(&self, k: usize) -> usize {
        self.pads[k]
    }

    /// What the pads of `coming` add for us and for them. `settled`: the position's number in the settled tables; our place and wait, theirs.
    pub fn at(&self, coming: &[Coming], settled: usize, (a, wa): (usize, usize), (b, wb): (usize, usize)) -> [f32; 2] {
        // (`one`: 0 both pads, 1 one)
        let two = |one: usize, ticks: usize, k: usize| {
            let from = one * TICKS * self.sizes[0] + ticks / EVERY * self.sizes[one] + k;
            [from, from + self.sizes[one] / 2].map(|k| self.all[k] as i8 as f32 / self.per_hp[one])
        };
        match coming {
            [(_, x), (_, y)] if x / EVERY == y / EVERY => two(0, *x, settled),
            _ => coming.iter().fold([0.0; 2], |s, (pad, ticks)| {
                let [a, b] = if *pad == 0 { [a, b] } else { [a, b].map(|k| self.down[k] as usize) };
                let (home, b) = self.left[a].map_or_else(|| (self.left[self.across[a] as usize].unwrap(), self.across[b] as usize), |h| (h, b));
                let x = two(1, *ticks, ((home as usize * self.w + wa) * self.w + wb) * self.n + b);
                [s[0] + x[0], s[1] + x[1]]
            }),
        }
    }
}
