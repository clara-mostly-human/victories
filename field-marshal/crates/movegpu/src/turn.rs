//! The search for one board: from the far part back through the ticks in which weapons are not ready yet, only looking at
//! positions that can change (see turn.metal).

use super::*;

const IDX: u32 = 24;
const DATA: u32 = 25;
const WHEN: u32 = 26;
const LIST: u32 = 27;
const FRESH: u32 = 28;
const CHANGED: [u32; 2] = [29, 30];
const TURNED: u32 = 31;
const SETS: u32 = 32;
const TURN_HOTS: u32 = 33;
const TURN_MANY: u32 = 34;
const ROOMS: u32 = 35;
const TURN_OPEN: u32 = 36;
const REPLY: u32 = 37;
const SURE: u32 = 38;
const REST: u32 = 39;

/// The far part in blocks: only the pairs of places that have a worth above or below 0 with any waits.
#[derive(Default)]
pub(super) struct Far {
    /// by power and pair, the block (0: all zeros)
    idx: Vec<u32>,
    /// block after block, the block of zeros not among them
    data: Vec<i16>,
    /// for each worth, our go and theirs (<< 8) that settle it
    sure: Vec<u16>,
}
impl Far {
    /// The table of the next power, by waits and pair.
    pub(super) fn add(&mut self, v: &[i16], sure: &[u16], block: usize, pairs: usize) {
        for p in 0..pairs {
            let some = (0..block).any(|w| v[w * pairs + p] != 0);
            if some {
                self.data.extend((0..block).map(|w| v[w * pairs + p]));
                self.sure.extend((0..block).map(|w| sure[w * pairs + p]));
            }
            self.idx.push(if some { (self.data.len() / block) as u32 } else { 0 });
        }
    }
}

pub(super) struct Turns {
    hot: u32,
    reply: u32,
    plan: u32,
    groups: u32,
    rest: u32,
    /// by kind: `turn_try`; `turn_look` and `turn_mix` where both have a choice
    look: Vec<(u32, Option<[u32; 2]>)>,
    put: u32,
    /// by kind, how many positions there are of it at most
    most: Vec<usize>,
    /// how much of that the lists hold, and how much of all blocks there can be of our own
    room: f64,
    far: Far,
    setups: usize,
    /// by wait, the waits that are nowhere longer
    better: Vec<u32>,
    /// the most any list held, and the blocks written, in the last search
    pub(super) used: (f64, usize),
    /// ms on the GPU of `turn_hot`, `turn_reply`, `turn_plan`, `turn_try`, `turn_look`, `turn_mix`, `turn_put` and the small ones, if asked for
    pub(super) each: Vec<f64>,
}

/// What turn.metal needs to know of the waits, `can`: what each allows.
pub(super) fn head(can: &[u32]) -> String {
    let list = |v: &[u32]| v.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(", ");
    let cans: Vec<u32> = (0..4).map(|c| (0..can.len()).filter(|w| can[*w] == c).fold(0, |x, w| x | 1 << w)).collect();
    let mut kind = [0; 16];
    let some = (0..16).rev().filter(|c| cans[c / 4] != 0 && cans[c % 4] != 0);
    some.enumerate().for_each(|(k, c)| kind[c] = k as u32);
    format!("constant unsigned CANS[4] = {{{}}};\nconstant unsigned KIND_OF[16] = {{{}}};\n", list(&cans), list(&kind))
}

impl Turns {
    pub(super) fn new(kernel: &impl Fn(&str, [u32; 2]) -> Result<u32, String>, kinds: &[([u32; 2], usize)]) -> Result<Turns, String> {
        let look = kinds.iter().map(|(c, _)| {
            let many = |c: u32| if c == 3 { 17 } else { 9 };
            let both = if c[0] > 0 && c[1] > 0 { Some([kernel("turn_look", *c)?, kernel(&format!("turn_mix_{}_{}", many(c[0]), many(c[1])), *c)?]) } else { None };
            Ok((kernel("turn_try", *c)?, both))
        }).collect::<Result<_, String>>()?;
        let none = [0; 2];
        Ok(Turns {
            hot: kernel("turn_hot", none)?,
            reply: kernel("turn_reply", none)?,
            plan: kernel("turn_plan", none)?,
            groups: kernel("turn_groups", none)?,
            rest: kernel("turn_rest", none)?,
            look,
            put: kernel("turn_put", none)?,
            most: kinds.iter().map(|k| k.1).collect(),
            room: 0.125,
            far: Far::default(),
            setups: 0,
            better: Vec::new(),
            used: (0.0, 0),
            each: Vec::new(),
        })
    }
}

/// The fields of `asks` that the feet have no part in, as one word: gun, push and frost of both, both power-ups.
fn of_arms(q: u64) -> u32 {
    (q >> 12 & 0xfff | (q >> 36 & 0xfffff) << 12) as u32
}

impl MoveGpu<'_> {
    fn pairs(&self) -> usize {
        self.homes * self.places
    }
    fn block(&self) -> usize {
        self.waits * self.waits
    }

    pub(super) fn turn_setups(&mut self, p: &Pack) {
        // by the three fields of the feet, the waits they fit
        let feet: Vec<[u32; 2]> = (0..self.waits).map(|w| self.asks([Arms::default(); 2], w, w).map(|_| 0).iter().enumerate().fold([0; 2], |mut out, (z, _)| {
            let q = self.asks([Arms::default(); 2], w, w)[0];
            out[z] = if z == 0 { (q & 0xfff) as u32 } else { (q >> 24 & 0xfff) as u32 };
            out
        })).collect();
        let fits = |has: u32, needs: u32| (0..3).all(|k| has >> (4 * k) & 15 <= needs >> (4 * k) & 15);
        let by: [Vec<u32>; 2] = [0, 1].map(|z| (0..4096).map(|n| (0..self.waits).filter(|w| fits(feet[*w][z], n)).fold(0, |x, w| x | 1 << w)).collect());
        let hp = self.form.hp;
        let sets = self.buf::<[u32; 4]>(SETS, p.len().max(1));
        for ((x, q), win) in sets.iter_mut().zip(p.asks_for()).zip(p.wins()) {
            *x = [of_arms(*q), by[0][(q & 0xfff) as usize], by[1][(q >> 24 & 0xfff) as usize], (win.net * hp).round().clamp(0.0, 32767.0) as u32];
        }
        self.buf::<[u32; 2]>(TURN_HOTS, 2 * p.len().max(1));
        self.buf::<[u16; 2]>(TURN_MANY, self.pairs());
        self.turns.setups = p.len();
        let w = &self.m.waits;
        self.turns.better = w.iter().map(|x| (0..w.len()).filter(|y| w[*y].held <= x.held && w[*y].step <= x.step && w[*y].dash <= x.dash).fold(0, |b, y| b | 1 << y)).collect();
    }

    pub(super) fn turn_far(&mut self, far: Far) {
        self.turns.far = far;
        self.turn_room();
    }
    /// The buffers a search needs, with the far part in them.
    fn turn_room(&mut self) {
        let (pairs, block, t) = (self.pairs(), self.block(), &self.turns);
        let rooms = self.buf::<u32>(ROOMS, 32);
        let mut from = 0;
        for (k, most) in t.most.iter().enumerate() {
            let room = (*most as f64 * t.room) as usize;
            (rooms[k], rooms[16 + k]) = (from as u32, room as u32);
            from += room;
        }
        self.buf::<u32>(LIST, from);
        self.buf::<u32>(TURN_OPEN, from);
        self.buf::<u32>(REST, from);
        self.buf::<i16>(FRESH, from);
        self.buf::<u32>(IDX, pairs);
        self.buf::<u8>(WHEN, pairs);
        for b in [CHANGED[0], CHANGED[1], TURNED, REPLY] {
            self.buf::<u32>(b, pairs * (1 + self.waits));
        }
        self.buf::<i16>(DATA, self.blocks() * block)[block..][..t.far.data.len()].copy_from_slice(&t.far.data);
        self.buf::<u16>(SURE, self.blocks() * block)[block..][..t.far.sure.len()].copy_from_slice(&t.far.sure);
    }
    /// The first block a search writes, and how many blocks there are.
    fn own(&self) -> usize {
        1 + self.turns.far.data.len() / self.block()
    }
    fn blocks(&self) -> usize {
        self.own() + (self.pairs() as f64 * (4.0 * self.turns.room).min(1.0)) as usize
    }

    /// The far part as bytes, and from bytes (for the same map and setups).
    pub fn far_bytes(&self) -> Vec<u8> {
        let f = &self.turns.far;
        f.idx.iter().flat_map(|x| x.to_le_bytes()).chain(f.data.iter().flat_map(|x| x.to_le_bytes())).chain(f.sure.iter().flat_map(|x| x.to_le_bytes())).collect()
    }
    pub fn read_far(&mut self, bytes: &[u8], ticks: usize) -> Result<(), String> {
        let n = 16 * self.pairs();
        if bytes.len() < n || (bytes.len() - n) % (4 * self.block()) != 0 {
            return Err(format!("{} bytes for the far part", bytes.len()));
        }
        let half = (bytes.len() - n) / 2;
        let far = Far {
            idx: bytes[..n].chunks(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect(),
            data: bytes[n..n + half].chunks(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect(),
            sure: bytes[n + half..].chunks(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect(),
        };
        if far.idx.iter().any(|x| *x as usize > far.data.len() / self.block()) {
            return Err("the far part does not fit together".into());
        }
        self.far = ticks;
        self.turn_far(far);
        Ok(())
    }

    /// For every position of the last tick of a dense run, our go and theirs that settle it (0 for both where both mix).
    pub(super) fn sure_goes(&self) -> Vec<u16> {
        let (m, then, w, n) = (self.m, self.older(), self.waits, self.places);
        let goes = |t: u16, w: usize| (0..GOS).filter_map(|g| Some((g, m.may(t, w, g)?))).collect::<Vec<_>>();
        let home: Vec<(usize, usize)> = self.home_of.iter().map(|(h, by)| (*h as usize, m.mirrors.iter().position(|x| x == by).unwrap())).collect();
        let image: Vec<Vec<usize>> = m.mirrors.iter().map(|x| m.tiles.iter().map(|t| m.place(m.image(*t, *x))).collect()).collect();
        let (homes, index) = (self.homes, {
            let homes = self.homes;
            move |h: usize, wa: usize, wb: usize, b: usize| ((wa * w + wb) * homes + h) * n + b
        });
        let rows = victris_engine::movemap::parallel(homes * w, |k| {
            let (h, wa) = (k / w, k % w);
            let a = m.homes[h];
            let ours = goes(a, wa);
            let mut out = vec![0u16; w * n];
            for wb in 0..w {
                for (b, tile) in m.tiles.iter().enumerate().filter(|x| *x.1 != a) {
                    let theirs = goes(*tile, wb);
                    let (mut lo, mut most) = ((i16::MIN, 0), [i16::MIN; GOS]);
                    for (ga, wa2) in &ours {
                        let mut least = i16::MAX;
                        for (gb, wb2) in &theirs {
                            let (a2, b2) = m.after(a, *tile, *ga, *gb);
                            let (h2, by) = home[m.place(a2)];
                            let v = then[index(h2, *wa2, *wb2, image[by][m.place(b2)])];
                            least = least.min(v);
                            most[*gb] = most[*gb].max(v);
                        }
                        if least > lo.0 {
                            lo = (least, *ga);
                        }
                    }
                    let hi = theirs.iter().map(|x| x.0).min_by_key(|g| most[*g]).unwrap();
                    out[wb * n + b] = (lo.1 | hi << 8) as u16;
                }
            }
            out
        });
        let mut all = vec![0; self.rows() * n];
        for (k, r) in rows.iter().enumerate() {
            for wb in 0..w {
                all[index(k / w, k % w, wb, 0)..][..n].copy_from_slice(&r[wb * n..][..n]);
            }
        }
        all
    }

    /// By tile, in how many ticks a fighter can be there at the earliest, whatever the other does (255: not in `ticks`).
    fn soonest(&self, tile: u16, wait: usize, ticks: usize) -> Vec<u8> {
        let next = &self.next;
        let (mut when, mut seen) = (vec![255u8; self.places], vec![0u32; self.places]);
        let mut is = vec![(self.m.place(tile), wait)];
        (when[is[0].0], seen[is[0].0]) = (0, 1 << wait);
        for t in 1..=ticks as u8 {
            let mut then = Vec::new();
            for (i, w) in is {
                for go in 0..GOS {
                    let Some(w2) = next[w][(go > 0) as usize + (go > 8) as usize] else { continue };
                    for to in &self.paths[i][go] {
                        let j = self.m.place(*to);
                        // (who was here before with waits nowhere longer can do all this one can)
                        if seen[j] & self.turns.better[w2 as usize] == 0 {
                            seen[j] |= 1 << w2;
                            when[j] = when[j].min(t);
                            then.push((j, w2 as usize));
                        }
                    }
                }
            }
            is = then;
        }
        when
    }

    /// The worth of every position that can come up from `now` in `to` ticks (`worth`), through all ticks until every weapon is
    /// ready and on through the far part. How many ms the GPU worked on it.
    pub fn search(&mut self, now: &Now, to: usize) -> Result<f64, String> {
        assert!(self.far > 0, "`settle` or `read_far` first");
        loop {
            match self.try_search(now, to)? {
                Some(ms) => return Ok(ms),
                None if self.turns.room >= 1.0 => return Err("the lists are too short".into()),
                None => {
                    self.turns.room = (2.0 * self.turns.room).min(1.0);
                    self.turn_room();
                }
            }
        }
    }
    fn try_search(&mut self, now: &Now, to: usize) -> Result<Option<f64>, String> {
        // in how many ticks nothing changes any more
        let mut settled = now.arms.iter().flat_map(|a| a.waits).max().unwrap();
        for _ in 0..2 {
            settled = now.arms.iter().filter(|a| a.power < settled + self.lasts).fold(settled, |s, a| s.max(a.power));
        }
        let settled = settled as usize;
        let last = settled.max(to + 1) - 1;
        let lasts = now.arms.map(|a| a.power > settled as i32);
        let power = lasts[0] as usize + 2 * lasts[1] as usize;
        let (pairs, t) = (self.pairs(), &self.turns);
        self.buf::<u32>(IDX, pairs).copy_from_slice(&t.far.idx[power * pairs..][..pairs]);
        self.buf::<u32>(CHANGED[0], pairs).fill(0);
        let counts = self.buf::<u32>(OPENS, 128);
        counts.fill(0);
        let when = self.buf::<u8>(WHEN, pairs);
        when.fill(255);
        let [a, b] = [0, 1].map(|i| self.soonest(now.tiles[i], now.waits[i], last));
        let mirrored: Vec<Vec<u8>> = self.m.mirrors.iter().map(|by| {
            let mut out = vec![255; self.places];
            (0..self.places).for_each(|i| out[self.m.place(self.m.image(self.m.tiles[i], *by))] = b[i]);
            out
        }).collect();
        for (i, t) in a.iter().enumerate().filter(|x| *x.1 != 255) {
            let h = self.home_of[i].0;
            let row = &mut when[h as usize * self.places..][..self.places];
            // (a tile on an axis is its own mirror image: then there are two pictures of the pair, and a move can lead to either)
            for (by, b) in self.m.mirrors.iter().zip(&mirrored) {
                if self.m.image(self.m.tiles[i], *by) == self.m.homes[h as usize] {
                    row.iter_mut().zip(b).for_each(|(x, b)| *x = (*x).min(*b.max(t)));
                }
            }
        }

        let asks = |arms: [Arms; 2]| self.asks(arms, 0, 0).map(of_arms);
        let mut before = asks(lasts.map(|p| Arms { waits: [0; 3], power: if p { 15 } else { 0 } }));
        let mut runs = Vec::new();
        let mut then = 0;
        for j in (to..=last).rev() {
            let arms = asks(now.arms.map(|a| a.after(j as i32)));
            // (the first one also makes the lists of what is on)
            let changed = arms != before || j == last;
            let mut bufs = [NONE; NARGS];
            for (at, b) in [(0, IDX), (1, DATA), (2, OURS), (3, THEIRS), (4, NEXT), (5, PAIRS), (6, ROWS), (7, HITS), (8, WHEN), (9, LIST), (10, TURN_OPEN), (11, OPENS), (12, GROUPS),
                (13, FRESH), (14, STARTS), (15, SETS), (16, CHANGED[then]), (17, CHANGED[1 - then]), (18, TURNED), (19, TURN_HOTS), (20, TURN_MANY), (21, ROOMS), (22, REPLY), (23, SURE), (24, REST)] {
                bufs[at] = b;
            }
            let run = |kernel: u32, k: usize, grid: [u32; 3], group: u32, by: u32, alone: bool| Run {
                kernel, bufs, from: [0; NARGS], grid, group, by, alone: alone as u32,
                consts: [k as u32, j as u32, self.own() as u32, self.blocks() as u32, t.setups as u32, changed as u32, 0, 0, arms[0], arms[1], before[0], before[1]],
            };
            if changed {
                runs.push(run(t.hot, 0, [pairs as u32, 1, 1], 32, NONE, false));
            }
            runs.push(run(t.reply, 0, [pairs as u32, 1, 1], 32, NONE, false));
            runs.push(run(t.plan, 0, [pairs as u32, 1, 1], 32, NONE, false));
            runs.push(run(t.groups, 0, [t.look.len() as u32, 1, 1], 16, NONE, false));
            t.look.iter().enumerate().for_each(|(k, x)| runs.push(run(x.0, k, [16 * (16 + k as u32), 0, 0], 64, GROUPS, k > 0)));
            let both: Vec<_> = t.look.iter().enumerate().filter_map(|(k, x)| Some((k, x.1?))).collect();
            runs.push(run(t.rest, 0, [KINDS as u32, 1, 1], KINDS as u32, NONE, false));
            both.iter().enumerate().for_each(|(i, (k, x))| runs.push(run(x[0], *k, [16 * (32 + *k as u32), 0, 0], 64, GROUPS, i > 0)));
            runs.push(run(self.mix_groups, 0, [KINDS as u32, 1, 1], KINDS as u32, NONE, false));
            both.iter().enumerate().for_each(|(i, (k, x))| runs.push(run(x[1], *k, [16 * *k as u32, 0, 0], 32, GROUPS, i > 0)));
            (0..t.look.len()).for_each(|k| runs.push(run(t.put, k, [16 * (16 + k as u32), 0, 0], 64, GROUPS, k > 0)));
            (before, then) = (arms, 1 - then);
        }
        let (mut ms, mut err) = (0.0, [0 as c_char; 4096]);
        // (each run by itself, to see where the time goes)
        let each = if self.turns.each.is_empty() { runs.len().max(1) } else { 1 };
        for part in runs.chunks(each) {
            let mut one = 0.0;
            if unsafe { mg_run(self.p, part.as_ptr(), part.len() as i32, &mut one, err.as_mut_ptr(), err.len()) } != 0 {
                return Err(text(&err));
            }
            ms += one;
            if each == 1 && !self.turns.each.is_empty() {
                let t = &self.turns;
                let k = part[0].kernel;
                let at = if k == t.hot { 0 } else if k == t.reply { 1 } else if k == t.plan { 2 } else if t.look.iter().any(|x| x.0 == k) { 3 } else if t.look.iter().any(|x| x.1.is_some_and(|y| y[0] == k)) { 4 } else if t.look.iter().any(|x| x.1.is_some_and(|y| y[1] == k)) { 5 } else if k == t.put { 6 } else { 7 };
                self.turns.each[at] += one;
            }
        }
        let t = &self.turns;
        let rooms = self.buf::<u32>(ROOMS, 32);
        let full = (0..t.look.len()).map(|k| counts[64 + k] as f64 / t.most[k] as f64).fold(0.0, f64::max);
        let fits = (0..t.look.len()).all(|k| counts[64 + k] <= rooms[16 + k]) && self.own() + counts[32] as usize <= self.blocks();
        let used = (full, counts[32] as usize);
        self.went = (counts[48..64].iter().map(|x| *x as u64).sum(), last + 1 - to);
        self.turns.used = used;
        Ok(fits.then_some(ms))
    }

    /// How many positions of the last search had to be looked at with all goes against all.
    pub fn in_full(&self) -> u64 {
        self.buf::<u32>(OPENS, 128)[96..112].iter().map(|x| *x as u64).sum()
    }

    /// How far apart the bounds of a mixed position were at most in the last search, in hp.
    pub fn apart(&self) -> f32 {
        self.buf::<u32>(OPENS, 128)[112] as f32 / 16.0 / self.form.hp
    }

    /// The most any list was filled in the last search, of all there could be in it, and how many blocks it wrote.
    pub fn used(&self) -> (f64, usize) {
        self.turns.used
    }

    /// From here on every step is timed by itself (slower); what they took until now.
    pub fn each(&mut self) -> Vec<f64> {
        std::mem::replace(&mut self.turns.each, vec![0.0; 8])
    }

    /// The worth of a position after `search`, in 1/`HP` hp.
    pub fn worth(&self, a: u16, b: u16, wa: usize, wb: usize) -> i16 {
        let (h, by) = self.home_of[self.m.place(a)];
        let pair = h as usize * self.places + self.m.place(self.m.image(b, by));
        let block = self.buf::<u32>(IDX, self.pairs())[pair] as usize;
        self.buf::<i16>(DATA, self.blocks() * self.block())[block * self.block() + wa * self.waits + wb]
    }
}
