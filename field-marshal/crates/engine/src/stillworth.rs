//! What a position is worth in hp from there on, by the settled tables of the whole-map solver: what we get less what they get, for every
//! pair of tiles and waits once every weapon is ready (files `*.still`, a power-up of ours or of theirs with 30 ticks left beside the one with none).

use crate::movemap::{parallel, MoveMap};

/// 1 hp in the tables.
const HP: f32 = 512.0;
/// The ticks a power-up lasts in the tables that have one.
const LASTS: f32 = 30.0;

pub struct Worth {
    n: usize,
    w: usize,
    /// nobody powered, we, they: ours less theirs by our home tile, our wait, their wait and tile
    net: [Vec<i16>; 3],
    /// by tile, its home and mirror; by mirror and tile, the tile in it
    home: Vec<(usize, usize)>,
    mirrored: Vec<Vec<u16>>,
}

impl Worth {
    /// `files`: with nobody powered, us and them.
    pub fn read(m: &MoveMap, files: [&[u8]; 3]) -> Result<Worth, String> {
        let all = m.homes.len() * m.n_waits().pow(2) * m.tiles.len();
        if files.iter().any(|f| f.len() != 5 * all) {
            return Err(format!("settled tables of {:?} bytes, not {}", files.map(|f| f.len()), 5 * all));
        }
        let word = |f: &[u8], k: usize| u16::from_le_bytes([f[2 * k], f[2 * k + 1]]) as i32;
        Ok(Worth::with(m, files.map(|f| (0..all).map(|k| (word(f, k) - word(f, all + k)).clamp(i16::MIN as i32, i16::MAX as i32) as i16).collect())))
    }

    /// The three in one file (`packed`).
    pub fn unpacked(m: &MoveMap, file: &[u8]) -> Result<Worth, String> {
        let all = m.homes.len() * m.n_waits().pow(2) * m.tiles.len();
        if file.len() != 6 * all {
            return Err(format!("worths of {} bytes, not {}", file.len(), 6 * all));
        }
        Ok(Worth::with(m, [0, 1, 2].map(|k| file[2 * k * all..][..2 * all].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())))
    }

    /// The same for two fighters as good as each other: what a position is worth to us less what it is worth to them in our place, by half. Where
    /// the tables have one side get more wherever the two stand, every position far from the other looks good, and that is no place to win from.
    pub fn even(&self) -> Worth {
        let (n, w) = (self.n, self.w);
        let at = |k: usize, a: usize, wa: usize, b: usize, wb: usize| {
            let (home, mirror) = self.home[a];
            self.net[k][((home * w + wa) * w + wb) * n + self.mirrored[mirror][b] as usize] as i32
        };
        let homes: Vec<usize> = (0..n).filter(|a| self.home[*a].1 == 0).collect();
        // (with us powered it is the table with them powered seen from the other side)
        let net = [(0, 0), (1, 2), (2, 1)].map(|(k, other)| {
            parallel(homes.len(), |h| {
                let a = homes[h];
                let mut out = Vec::with_capacity(w * w * n);
                for (wa, wb, b) in (0..w).flat_map(|wa| (0..w).flat_map(move |wb| (0..n).map(move |b| (wa, wb, b)))) {
                    out.push(((at(k, a, wa, b, wb) - at(other, b, wb, a, wa)) / 2) as i16);
                }
                out
            }).concat()
        });
        Worth { n, w, net, home: self.home.clone(), mirrored: self.mirrored.clone() }
    }

    pub fn packed(&self) -> Vec<u8> {
        self.net.iter().flatten().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn with(m: &MoveMap, net: [Vec<i16>; 3]) -> Worth {
        let nr = |x| m.mirrors.iter().position(|y| *y == x).unwrap();
        let home = m.tiles.iter().map(|t| m.home_of(*t)).map(|(h, x)| (m.homes.binary_search(&h).unwrap(), nr(x))).collect();
        let mirrored = m.mirrors.iter().map(|x| m.tiles.iter().map(|t| m.place(m.image(*t, *x)) as u16).collect()).collect();
        Worth { n: m.tiles.len(), w: m.n_waits(), net, home, mirrored }
    }

    /// With us at place `a` with wait `wa` and them at `b` with `wb`. `left`: the ticks our power-up and theirs last.
    pub fn at(&self, (a, wa): (usize, usize), (b, wb): (usize, usize), left: [i32; 2]) -> f32 {
        let (home, mirror) = self.home[a];
        let k = ((home * self.w + wa) * self.w + wb) * self.n + self.mirrored[mirror][b] as usize;
        let plain = self.net[0][k] as f32;
        (plain + (0..2).filter(|x| left[*x] > 0).map(|x| (left[x] as f32 / LASTS).min(50.0 / LASTS) * (self.net[x + 1][k] as f32 - plain)).sum::<f32>()) / HP
    }

    /// With us on tile `a` (its place) with wait `wa`, over where they are (`them`: by tile and wait, how likely). `left`: the ticks our power-up
    /// and theirs last.
    pub fn over(&self, a: usize, wa: usize, them: &[f32], left: [i32; 2]) -> f32 {
        let (home, mirror) = self.home[a];
        let share = left.map(|l| (l as f32 / LASTS).clamp(0.0, 50.0 / LASTS));
        let part = |k: usize| {
            let from = &self.net[k][(home * self.w + wa) * self.w * self.n..][..self.w * self.n];
            let (mut sum, mut all) = (0.0f32, 1e-9f32);
            for (b, r) in them.chunks(self.w).enumerate() {
                let b = self.mirrored[mirror][b] as usize;
                for (wb, p) in r.iter().enumerate().filter(|x| *x.1 > 1e-5) {
                    sum += p * from[wb * self.n + b] as f32;
                    all += p;
                }
            }
            sum / all / HP
        };
        let plain = part(0);
        plain + (0..2).filter(|k| share[*k] > 0.0).map(|k| share[k] * (part(k + 1) - plain)).sum::<f32>()
    }
}
