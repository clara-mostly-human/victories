//! What it changes in the settled tables that a fighter's push isn't ready yet, or is: a table for each tick it still has to wait. The settled tables are the mean
//! over all waits, so there is a change for a ready push as well.

use crate::crossing::Crossing;
use crate::movemap::parallel;
use std::borrow::Cow;

/// The ticks there are tables for: ready, 1 to `WAITS - 1`.
pub const WAITS: usize = 12;
/// The numbers of the tables to 1 hp.
const PER_HP: f32 = 8.0;

/// Both fighters treated alike (`Settled::both_ways`), so one table a wait does for both sides.
pub struct Cooling {
    /// signed bytes: by the wait of the push, then by position as in the settled tables (its owner in our seat), how much better off its owner is for it
    all: Cow<'static, [u8]>,
    n: usize,
}

impl Cooling {
    pub fn read(b: Cow<'static, [u8]>, n: usize) -> Result<Cooling, String> {
        if b.len() != WAITS * n {
            return Err(format!("cooling: {} bytes", b.len()));
        }
        Ok(Cooling { all: b, n })
    }

    /// The table of one wait from what is worked out for a push of ours and for one of theirs with that wait: signed bytes, what we get in every position and
    /// then what they get.
    pub fn table(c: &Crossing, ours: &[u8], theirs: &[u8]) -> Vec<u8> {
        let (n, w) = (c.m.tiles.len(), c.m.n_waits());
        let all = c.m.homes.len() * w * w * n;
        let net = |x: &[u8], k: usize| x[k] as i8 as i32 - x[all + k] as i8 as i32;
        parallel(c.m.homes.len(), |h| {
            (0..w * w * n).map(|k| {
                let seen = c.from_there(h, (k / n / w, k / n % w), k % n);
                ((net(ours, h * w * w * n + k) - net(theirs, seen)) / 2).clamp(-127, 127) as i8 as u8
            }).collect::<Vec<u8>>()
        })
        .concat()
    }

    /// In hp, for the owner of the push. `k`: the position with its owner in our seat.
    pub fn at(&self, wait: usize, k: usize) -> f32 {
        self.all[wait.min(WAITS - 1) * self.n + k] as i8 as f32 / PER_HP
    }
}
