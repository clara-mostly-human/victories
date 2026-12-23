//! What the power pads add to the settled tables: both coming in the same tick, or one of them alone. Once one is taken, or comes back, what is left is
//! the table for the other alone.

use crate::map::PadKind;
use crate::movemap::facts::Facts;
use crate::movemap::MoveMap;
use crate::state::State;
use crate::Engine;

/// The ticks until the pads come that there are tables for: 0 (they lie there), 2, 4 to `(TICKS - 1) * EVERY`.
const TICKS: usize = 8;
const EVERY: usize = 2;
/// The numbers of the tables to 1 hp.
const PER_HP: f32 = 5.0;

pub struct PadTables {
    /// by the ticks: what we get by position as in the settled tables, then what they get, both pads there
    both: Vec<Vec<i8>>,
    /// the same with the first pad alone, by our tile in the half of the map left of its middle line
    one: Vec<Vec<i8>>,
    /// by place: its number in that half; none: right of it
    left: Vec<Option<u32>>,
    /// by place: its image left to right, and top to bottom
    across: Vec<u16>,
    down: Vec<u16>,
    /// the power pads of the map
    pads: [usize; 2],
    n: usize,
    w: usize,
}

/// A power pad that lies there or comes: which of the two, how many ticks until it does.
pub type Coming = (usize, usize);

impl PadTables {
    /// `b`: the tables with both pads, then those with the first alone, a signed byte a number.
    pub fn read(e: &Engine, m: &MoveMap, b: &[u8]) -> Result<PadTables, String> {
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
        let (both, one) = b.split_at(TICKS * sizes[0]);
        let read = |b: &[u8], size: usize| b.chunks_exact(size).map(|t| t.iter().map(|x| *x as i8).collect()).collect();
        Ok(PadTables { both: read(both, sizes[0]), one: read(one, sizes[1]), left, across, down, pads: pads.try_into().map_err(|_| "pads: not two")?, n, w })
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
        let two = |t: &[i8], k: usize| [t[k] as f32 / PER_HP, t[t.len() / 2 + k] as f32 / PER_HP];
        match coming {
            [(_, x), (_, y)] if x / EVERY == y / EVERY => two(&self.both[x / EVERY], settled),
            _ => coming.iter().fold([0.0; 2], |s, (pad, ticks)| {
                let [a, b] = if *pad == 0 { [a, b] } else { [a, b].map(|k| self.down[k] as usize) };
                let (home, b) = self.left[a].map_or_else(|| (self.left[self.across[a] as usize].unwrap(), self.across[b] as usize), |h| (h, b));
                let x = two(&self.one[ticks / EVERY], ((home as usize * self.w + wa) * self.w + wb) * self.n + b);
                [s[0] + x[0], s[1] + x[1]]
            }),
        }
    }
}
