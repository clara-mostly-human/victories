//! What every position is worth to both once every weapon is ready, for every state of the power-ups: tables for nobody having one, for ours
//! lasting 10, 20 to 50 ticks more and for theirs, with a straight line between them. With both powered the two are added up, less what they
//! hold in common, with what is missing on average then (`Running::add`).

use super::{OnePass, Worths, BEGIN};
use crate::crossing::{Crossing, PER_HP};
use crate::movemap::parallel;
use crate::setupbook::{waits, weapons};
use crate::state::State;
use crate::Engine;
use serde_json::Value;
use std::borrow::Cow;

/// The power-ups looked at: 0, 10 to 50 ticks.
const BLOCKS: usize = 6;
const BLOCK: f32 = 10.0;
/// The tables of a file with all of them: nobody powered, ours from 10 ticks on, theirs.
const TABLES: usize = 2 * BLOCKS - 1;

/// In hp for us and for them, by how long our power-up and theirs last (`BLOCKS`).
type Grid = [[[f32; 2]; BLOCKS]; BLOCKS];

/// What the tables were made with, beside the tables.
pub struct Running {
    /// what we and they get at an average place three ticks later, when a setup played now is over
    mean: Grid,
    /// both powered: what the sum of the two tables lacks
    add: Grid,
}

impl Running {
    /// `v`: "nobody", "ours-10" and so on, each with "after"; "both": "pairs": "10,10" and so on, each with "after" and "add".
    pub fn read(v: &Value) -> Result<Running, String> {
        let (mut mean, mut add) = (Grid::default(), Grid::default());
        for (a, b) in (0..BLOCKS).flat_map(|a| (0..BLOCKS).map(move |b| (a, b))) {
            let (x, y) = (10 * a, 10 * b);
            let of = match (a, b) {
                (0, 0) => &v["nobody"],
                (_, 0) => &v[format!("ours-{x}")],
                (0, _) => &v[format!("theirs-{y}")],
                _ => &v["both"]["pairs"][format!("{x},{y}")],
            };
            let two = |k: &str| -> Result<[f32; 2], String> { serde_json::from_value(of[k].clone()).map_err(|e| format!("running {x},{y}: {k}: {e}")) };
            mean[a][b] = two("after")?;
            if a * b > 0 {
                add[a][b] = two("add")?;
            }
        }
        Ok(Running { mean, add })
    }

    /// Both treated alike (`Settled::both_ways`).
    pub fn both_ways(&self) -> Running {
        let of = |g: &Grid| std::array::from_fn(|a| std::array::from_fn(|b| [0, 1].map(|k| (g[a][b][k] + g[b][a][1 - k]) / 2.0)));
        Running { mean: of(&self.mean), add: of(&self.add) }
    }
}

/// The block at or under a power-up of `left` ticks, and how far it is to the next.
fn block(left: i32) -> (usize, f32) {
    let x = (left.max(0) as f32 / BLOCK).min((BLOCKS - 1) as f32);
    let k = (x as usize).min(BLOCKS - 2);
    (k, x - k as f32)
}

fn between(g: &Grid, left: [i32; 2]) -> [f32; 2] {
    let [(a, x), (b, y)] = left.map(block);
    [0, 1].map(|k| (1.0 - x) * ((1.0 - y) * g[a][b][k] + y * g[a][b + 1][k]) + x * ((1.0 - y) * g[a + 1][b][k] + y * g[a + 1][b + 1][k]))
}

/// How the tables are put together for one state of the power-ups.
#[derive(Clone, Debug, Default)]
pub struct Mix {
    /// a table and its share
    parts: Vec<(usize, f32)>,
    add: [f32; 2],
    /// the table that says whether we start a setup
    begun: usize,
}

#[derive(Default)]
pub struct Settled {
    tables: usize,
    /// by position, then by table: what we get and what they get
    hp: Cow<'static, [[u16; 2]]>,
    /// by position, a bit a table: whether we start a setup
    begun: Cow<'static, [u16]>,
    /// none: the one table for all states
    running: Option<Running>,
    mean: [f32; 2],
}

impl Settled {
    /// `all`: tables of `n` positions each (`Worths::bytes`): the one with nobody powered, or all of them with what they were made with.
    /// `mean`: what we and they get at an average place, where nobody is powered.
    pub fn read(all: &[u8], n: usize, mean: [f32; 2], running: Option<Running>) -> Result<Settled, String> {
        let worths = Worths::read(all, n)?;
        let tables = worths.len();
        if tables != if running.is_some() { TABLES } else { 1 } {
            return Err(format!("{tables} settled tables"));
        }
        const PART: usize = 1 << 16;
        let parts = parallel(n.div_ceil(PART), |p| {
            let of = p * PART..n.min((p + 1) * PART);
            let hp: Vec<[u16; 2]> = of.clone().flat_map(|k| worths.iter().map(move |w| [w.ours[k], w.theirs[k]])).collect();
            let begun: Vec<u16> = of.map(|k| worths.iter().enumerate().map(|(t, w)| ((w.go[k] == BEGIN) as u16) << t).sum()).collect();
            (hp, begun)
        });
        let (mut hp, mut begun) = (Vec::with_capacity(n * tables), Vec::with_capacity(n));
        for (h, b) in parts {
            hp.extend(h);
            begun.extend(b);
        }
        Ok(Settled { tables, hp: hp.into(), begun: begun.into(), running, mean })
    }

    /// The tables for all power-ups as `pack` put them down, looked up where they are.
    pub fn packed(all: &'static [u8], n: usize, mean: [f32; 2], running: Running) -> Result<Settled, String> {
        if cfg!(target_endian = "big") || all.len() != n * (4 * TABLES + 2) {
            return Err(format!("{} bytes for {n} positions with {TABLES} tables", all.len()));
        }
        let (hp, begun) = all.split_at(n * 4 * TABLES);
        let (a, hp, _) = unsafe { hp.align_to::<[u16; 2]>() };
        let (b, begun, _) = unsafe { begun.align_to::<u16>() };
        if !a.is_empty() || !b.is_empty() {
            return Err("the tables are not at an even place in memory".into());
        }
        Ok(Settled { tables: TABLES, hp: hp.into(), begun: begun.into(), running: Some(running), mean })
    }

    /// Puts the tables down for `packed`.
    pub fn pack(&self, to: &mut impl std::io::Write) -> std::io::Result<()> {
        for part in self.hp.chunks(1 << 16) {
            to.write_all(&part.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        self.begun.chunks(1 << 16).try_for_each(|part| to.write_all(&part.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()))
    }

    /// The same tables with both fighters treated alike: what each gets is the mean of what the tables give it in its own seat and in the other's. Two fighters
    /// in the same place with the same waits are then level.
    pub fn both_ways(&self, c: &Crossing) -> Settled {
        let (n, w) = (c.m.tiles.len(), c.m.n_waits());
        let other = |t: usize| if t == 0 { 0 } else { (t - 1 + BLOCKS - 1) % (TABLES - 1) + 1 };
        let hp = parallel(c.m.homes.len(), |h| {
            let mut out = Vec::with_capacity(w * w * n * self.tables);
            for k in 0..w * w * n {
                let seen = c.from_there(h, (k / n / w, k / n % w), k % n);
                let (ours, theirs) = (&self.hp[(h * w * w * n + k) * self.tables..][..self.tables], &self.hp[seen * self.tables..][..self.tables]);
                let mean = |x: u16, y: u16| ((x as u32 + y as u32) / 2) as u16;
                out.extend((0..self.tables).map(|t| [mean(ours[t][0], theirs[other(t)][1]), mean(ours[t][1], theirs[other(t)][0])]));
            }
            out
        });
        let running = self.running.as_ref().map(Running::both_ways);
        Settled { tables: self.tables, hp: hp.concat().into(), begun: self.begun.clone(), running, mean: [self.mean.iter().sum::<f32>() / 2.0; 2] }
    }

    /// Whether the power-ups are in the tables.
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// What we and they get at an average place, with the power-ups lasting `left` ticks more.
    pub fn mean(&self, left: [i32; 2]) -> [f32; 2] {
        self.running.as_ref().map_or(self.mean, |r| between(&r.mean, left))
    }

    /// `left`: how long our power-up and theirs last.
    pub fn mix(&self, left: [i32; 2]) -> Mix {
        let Some(r) = &self.running else { return Mix { parts: vec![(0, 1.0)], ..Mix::default() } };
        let mut share = [0.0f32; TABLES];
        let mut begun = 0;
        for (side, left) in left.into_iter().enumerate().filter(|x| x.1 > 0) {
            let (k, x) = block(left);
            let table = |k: usize| if k == 0 { 0 } else { side * (BLOCKS - 1) + k };
            share[table(k)] += 1.0 - x;
            share[table(k + 1)] += x;
            // (ours decide what we start; theirs where only they have one)
            begun = if begun == 0 { table(if x < 0.5 { k } else { k + 1 }) } else { begun };
        }
        share[0] += 1.0 - left.iter().filter(|l| **l > 0).count() as f32;
        Mix { parts: share.into_iter().enumerate().filter(|x| x.1 != 0.0).collect(), add: between(&r.add, left), begun }
    }

    /// What position `k` is worth to us and to them.
    pub fn at(&self, k: usize, mix: &Mix) -> (f32, f32) {
        let here = &self.hp[k * self.tables..][..self.tables];
        let sum = mix.parts.iter().fold([0.0f32; 2], |s, (t, q)| [s[0] + q * here[*t][0] as f32, s[1] + q * here[*t][1] as f32]);
        ((sum[0] / PER_HP + mix.add[0]).max(0.0), (sum[1] / PER_HP + mix.add[1]).max(0.0))
    }

    /// Whether a setup of ours is started there.
    pub fn begins(&self, k: usize, mix: &Mix) -> bool {
        self.begun[k] >> mix.begun & 1 != 0
    }
}

impl OnePass<'_> {
    /// What fighter `x` and the other get at an average place with their power-ups as they are now.
    pub fn mean_now(&self, e: &Engine, s: &State, x: usize) -> [f32; 2] {
        let kinds = weapons(e);
        self.settled.mean([x, 1 - x].map(|i| waits(s, i, &kinds).1))
    }
}

#[cfg(test)]
mod tests {
    use super::{Grid, Running, Settled};

    /// Four positions, each table worth its place in hp more to us and twice that to them.
    #[test]
    fn between_the_tables() {
        let n = 4;
        let all: Vec<u8> = (0..11u16).flat_map(|t| {
            let words = |by: u16| (0..n as u16).flat_map(move |k| ((k + by * t) * 512).to_le_bytes());
            words(1).chain(words(2)).chain((0..n as u8).map(move |k| if k as u16 == t % 4 { 255 } else { 0 })).collect::<Vec<u8>>()
        }).collect();
        let (mut mean, mut add) = (Grid::default(), Grid::default());
        (mean[0][0], mean[1][0], mean[0][1], mean[1][1]) = ([1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0]);
        add[1][1] = [0.5, -0.5];
        let s = Settled::read(&all, n, [1.0, 2.0], Some(Running { mean, add })).unwrap();
        let at = |k: usize, left: [i32; 2]| s.at(k, &s.mix(left));
        assert_eq!(at(3, [0, 0]), (3.0, 3.0));
        assert_eq!(at(3, [10, 0]), (4.0, 5.0));
        assert_eq!(at(3, [15, 0]), (4.5, 6.0));
        assert_eq!(at(0, [50, 0]), (5.0, 10.0));
        assert_eq!(at(0, [80, 0]), (5.0, 10.0));
        assert_eq!(at(0, [0, 10]), (6.0, 12.0));
        assert_eq!(at(1, [10, 10]), (1.0 + 7.0 + 0.5, 1.0 + 14.0 - 0.5));
        assert_eq!(at(1, [5, 10]), (1.0 + 6.5 + 0.25, 1.0 + 13.0 - 0.25));
        assert_eq!((s.mean([0, 0]), s.mean([5, 0]), s.mean([10, 10]), s.mean([5, 5])), ([1.0, 2.0], [2.0, 3.0], [7.0, 8.0], [4.0, 5.0]));
        assert!(s.begins(1, &s.mix([10, 0])) && s.begins(0, &s.mix([0, 0])) && s.begins(2, &s.mix([0, 10])) && s.begins(1, &s.mix([10, 30])));
        assert!(Settled::read(&all, n, [0.0; 2], None).is_err());
        // (the same from the file of all of them)
        let mut packed = Vec::new();
        s.pack(&mut packed).unwrap();
        let p = Settled::packed(Box::leak(packed.into_boxed_slice()), n, [1.0, 2.0], Running { mean, add }).unwrap();
        assert!((0..n).all(|k| [[0, 0], [15, 0], [5, 30]].iter().all(|l| p.at(k, &p.mix(*l)) == s.at(k, &s.mix(*l)) && p.begins(k, &p.mix(*l)) == s.begins(k, &s.mix(*l)))));
    }
}
