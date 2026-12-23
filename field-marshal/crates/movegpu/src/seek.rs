//! The settled table of one seeker while the other moves by odds (`seek.metal`).

use super::*;

pub(super) const ODDS: u32 = 44;
pub(super) const SEEN: u32 = 45;
pub(super) const WENT: u32 = 46;

impl MoveGpu<'_> {
    /// How the other moves: `of(seen, can, go, b)`, the odds of its go from place `b` when it sees the seeker on place `seen`
    /// and may do `can` (1 step, 2 dash, 3 both).
    pub fn habits(&mut self, of: impl Fn(usize, usize, usize, usize) -> f32) {
        self.all_habits(|_, seen, can, go, b| of(seen, can, go, b));
    }

    /// The same by set: 0 theirs while the seeker's dash is ready, 1 theirs while it is not, 2 and 3 the seeker's own, as the
    /// other sees it, while the other's dash is ready and while it is not (`seek` knows only the first); 4 and 5 are 1 and 3 while
    /// that dash is far off (`habits::FAR_OFF`).
    pub fn all_habits(&mut self, of: impl Fn(usize, usize, usize, usize, usize) -> f32) {
        assert!(self.form.fine);
        let n = self.places;
        let odds = self.buf::<f32>(ODDS, 6 * n * 4 * n * GOS);
        for (at, to) in odds.chunks_mut(n * GOS).enumerate() {
            (0..n * GOS).for_each(|i| to[i] = of(at / 4 / n, at / 4 % n, at % 4, i % GOS, i / GOS));
        }
        let seen = self.buf::<u32>(SEEN, self.homes * GOS);
        for (h, a) in self.m.homes.iter().enumerate() {
            (0..GOS).for_each(|g| seen[h * GOS + g] = self.m.place(self.m.alone(*a, g)) as u32);
        }
        self.buf::<u8>(WENT, self.rows() * n);
    }

    /// Goes back with every weapon ready until no position changes by more than `least` hp from one tick to the next (at most
    /// `most` ticks): how many ticks, and how many ms the GPU worked on it. `fine` has the worths, `best_goes` the seeker's
    /// moves (255: a setup is on, take it).
    pub fn seek(&mut self, power: usize, least: f32, most: usize) -> Result<(usize, f64), String> {
        let (mut ms, mut ticks) = (self.far_part(power, 0)?, 0);
        while ticks < most {
            ms += self.seek_back(power, 8)?;
            ticks += 8;
            let far = self.fine().iter().zip(self.older_fine()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) / self.form.hp;
            if far <= least {
                break;
            }
        }
        Ok((ticks, ms))
    }

    /// `ticks` more ticks back.
    fn seek_back(&mut self, power: usize, ticks: usize) -> Result<f64, String> {
        let arms = [1, 2].map(|z| Arms { waits: [0; 3], power: if power & z != 0 { 15 } else { 0 } });
        let [ours, theirs] = self.asks(arms, 0, 0).map(|q| q & !(0xfff | 0xfff << 24));
        let lists = self.buf::<u32>(LISTS, MOST_TICKS * (self.waits * self.waits + self.m.mirrors.len() * (self.homes + self.places)));
        let (homes, places) = (self.homes as u32, self.places as u32);
        (0..homes).for_each(|i| lists[i as usize] = i);
        (0..places).for_each(|i| lists[(homes + i) as usize] = i);
        let mut at = homes + places;
        let mut runs = Vec::new();
        let kinds: Vec<(u32, u32, u32)> = self.kinds.iter().map(|x| {
            lists[at as usize..][..x.waits.len()].copy_from_slice(&x.waits);
            at += x.waits.len() as u32;
            (x.seek, at - x.waits.len() as u32, x.waits.len() as u32)
        }).collect();
        for _ in 0..ticks {
            let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
            (bufs[0], bufs[1], bufs[8]) = (V[self.at], V[1 - self.at], NONE);
            (bufs[20], bufs[21], bufs[22]) = (ODDS, SEEN, WENT);
            for (i, (kernel, waits, n)) in kinds.iter().enumerate() {
                let consts = [0, 0, *waits, 0, homes, homes, 0, 0, ours as u32, (ours >> 32) as u32, theirs as u32, (theirs >> 32) as u32];
                runs.push(Run { kernel: *kernel, bufs, from: [0; NARGS], consts, grid: [places, n * homes, 1], group: 64, by: NONE, alone: (i > 0) as u32 });
            }
            self.at = 1 - self.at;
        }
        let (mut ms, mut err) = (0.0, [0 as c_char; 4096]);
        let ok = unsafe { mg_run(self.p, runs.as_ptr(), runs.len() as i32, &mut ms, err.as_mut_ptr(), err.len()) };
        if ok != 0 { Err(text(&err)) } else { Ok(ms) }
    }

    pub fn best_goes(&self) -> &[u8] {
        self.buf(WENT, self.rows() * self.places)
    }
}
