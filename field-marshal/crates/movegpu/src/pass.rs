//! What we get and what they get from us, with one move of ours for both (`pass.metal`).

use super::seek::{ODDS, SEEN, WENT};
use super::*;

const PASS: [u32; 2] = [40, 41];
const SHOTS: u32 = 42;
const ANSWERED: u32 = 43;
const LEAN: u32 = 47;
/// what `taken` in `pass.metal` reads: which pads a move enters (ours, theirs, where the two get in each other's way), the tables once
/// one is taken, and what the one that is left adds
const PAD: [u32; 5] = [48, 49, 50, 51, 52];

/// How they answer in what they get.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// they see our move of the tick and take the best against it
    Sees,
    /// they know how likely each of our moves is, not which it is
    Mixes,
    /// they move by their odds here too
    Odds,
    /// one and the same other in both numbers: this share of the time it takes the answer that leaves us worst off, knowing our
    /// move of the tick, else it moves by its odds
    SeesFor(f32),
    /// the same, but it knows only how likely each of our moves is
    MixesFor(f32),
    /// both move by the odds, we by the other's: no choice of ours, to hold the numbers against real games
    Habit,
    /// both begin with their odds (as `all_habits` has them) and answer each other so many times: a move is likelier by
    /// e^(the first number) for every hp it leaves the one who makes it against the odds the other had before
    Answers(f32, u32),
}
impl Answer {
    /// Neither of the two picks one move.
    pub fn by_odds(&self) -> bool {
        matches!(self, Answer::Habit | Answer::Answers(..))
    }

    /// `Answers`: by how much the logarithm of a move's odds goes up for one of the tables' numbers, as the GPU counts it.
    pub fn slope(&self, hp: f32) -> f64 {
        match self { Answer::Answers(x, _) => bits(*x, hp) as f64 / (1u64 << 32) as f64, _ => 0.0 }
    }
}
fn bits(x: f32, hp: f32) -> u32 {
    let k = (x as f64 / hp as f64 * (1u64 << 32) as f64).round();
    assert!((0.0..(1 << 24) as f64).contains(&k), "{x} a hp");
    k as u32
}

/// The nearest number of 16 bits (0 to 65,504; nothing below 0, and what is under 0.00006 is 0).
fn to_half(x: f32) -> u16 {
    if x < 0.0 { return to_half(-x) | 0x8000 }
    assert!((0.0..65504.0).contains(&x), "{x}");
    if x < 6.2e-5 { 0 } else { (((x.to_bits() + 0x1000) >> 13) - (112 << 10)) as u16 }
}

/// The number as the GPU has it after `to_half`.
pub fn half(x: f32) -> f32 {
    if x < 0.0 { return -half(-x) }
    let h = to_half(x) as u32;
    if h == 0 { 0.0 } else { f32::from_bits((h + (112 << 10)) << 13) }
}

impl MoveGpu<'_> {
    /// How likely a shot of the one on place `a` hits the one on `b` with the wait `w`: `of(a, b, w)`, ours and theirs. (What
    /// counts is a sixth of 12 hp, or 18, of it a tick.)
    pub fn shots(&mut self, of: [&dyn Fn(usize, usize, usize) -> f32; 2]) {
        let (n, w) = (self.places, self.waits);
        for (to, of) in self.buf::<[u16; 2]>(SHOTS, 2 * n * n * w).chunks_mut(n * n * w).zip(of) {
            to.iter_mut().enumerate().for_each(|(i, x)| x[0] = to_half(of(i / w / n, i / w % n, i % w)));
        }
    }

    /// How often in a tick a setup is on for the one on place `a` against the one on `b` with the wait `w` that is not one with
    /// every weapon ready, ours and theirs; what it brings is `Paid::other`.
    pub fn waiting(&mut self, of: [&dyn Fn(usize, usize, usize) -> f32; 2]) {
        let (n, w) = (self.places, self.waits);
        for (to, of) in self.buf::<[u16; 2]>(SHOTS, 2 * n * n * w).chunks_mut(n * n * w).zip(of) {
            to.iter_mut().enumerate().for_each(|(i, x)| x[1] = to_half(of(i / w / n, i / w % n, i % w)));
        }
    }

    /// Everything 0, with every weapon ready and the power-ups of `power` (1 ours, 2 theirs).
    pub fn pass_begin(&mut self, power: usize) -> Result<f64, String> {
        assert!(self.form.fine && !self.form.alone);
        self.buf::<[u32; 2]>(HOTS, 2 * SETUPS);
        self.buf::<[f32; 2]>(PASS[self.at], self.rows() * self.places).fill([0.0; 2]);
        self.buf::<u16>(ANSWERED, self.rows() * self.places);
        self.buf::<[f32; 2]>(PASS[1 - self.at], self.rows() * self.places);
        self.running = [15; 2];
        self.pass_setups(power)
    }

    /// Goes on from this table (as `both` gives one) with the power-ups of `power` that still run for `ticks` ticks (ours, theirs)
    /// in the tick before it: which setups are on is worked out anew.
    pub fn pass_running(&mut self, table: Option<&[[f32; 2]]>, power: usize, ticks: [i32; 2]) -> Result<f64, String> {
        if let Some(t) = table {
            self.buf::<[f32; 2]>(PASS[self.at], self.rows() * self.places).copy_from_slice(t);
        }
        let ticks = ticks.map(|t| t.clamp(0, 15));
        if table.is_none() && ticks == self.running {
            return Ok(0.0);
        }
        self.running = ticks;
        self.pass_setups(power)
    }

    /// From here on gun, push and frost of ours and of theirs still wait for so long: which setups are on is worked out anew.
    pub fn cold(&mut self, waits: [[i32; 3]; 2], power: usize) -> Result<f64, String> {
        self.waiting = waits;
        self.pass_setups(power)
    }

    fn pass_setups(&self, power: usize) -> Result<f64, String> {
        let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
        bufs[8] = NONE;
        let hot = Run { kernel: self.hot, bufs, from: [0; NARGS], consts: self.with(power, Answer::Sees, 0), grid: [(self.homes * self.places) as u32, 1, 1], group: 32, by: NONE, alone: 0 };
        self.go(&[hot])
    }

    fn with(&self, power: usize, answer: Answer, waits: u32) -> [u32; 12] {
        // (bit 4 of `power`: what a setup brings is not counted)
        let arms = [0, 1].map(|z| Arms { waits: self.waiting[z], power: if power >> z & 1 != 0 { self.running[z] } else { 0 } });
        let [ours, theirs] = self.asks(arms, 0, 0).map(|q| q & !(0xfff | 0xfff << 24));
        let homes = self.homes as u32;
        let kept = answer;
        let (answer, share) = match answer { Answer::Sees => (0, 0.0), Answer::Mixes => (1, 0.0), Answer::Odds => (2, 0.0), Answer::SeesFor(x) => (3, x), Answer::MixesFor(x) => (4, x), Answer::Habit => (5, 0.0), Answer::Answers(_, n) => (6 | n << 8, 0.0) };
        [0, 0, waits, 0, homes, homes, answer, power as u32 | self.there << 4 | (if let Answer::Answers(x, _) = kept { bits(x, self.form.hp) } else { (share * 1024.0) as u32 }) << 8, ours as u32, (ours >> 32) as u32, theirs as u32, (theirs >> 32) as u32]
    }

    fn go(&self, runs: &[Run]) -> Result<f64, String> {
        let (mut ms, mut err) = (0.0, [0 as c_char; 4096]);
        let ok = unsafe { mg_run(self.p, runs.as_ptr(), runs.len() as i32, &mut ms, err.as_mut_ptr(), err.len()) };
        if ok != 0 { Err(text(&err)) } else { Ok(ms) }
    }

    /// `ticks` more ticks back; how many ms the GPU worked on it.
    /// `after`: what both numbers count for once a setup is over (in 1/`Form::hp` hp): the game goes on.
    /// `bare`: a setup ends it as ever, but brings nothing: what is left is the guns' part.
    /// `held`: with the moves the last tick had, ours and their best answer, and whoever came first then.
    pub fn pass(&mut self, power: usize, answer: Answer, ticks: usize, held: bool, bare: bool, after: [f32; 2]) -> Result<f64, String> {
        let lists = self.buf::<u32>(LISTS, MOST_TICKS * (self.waits * self.waits + self.m.mirrors.len() * (self.homes + self.places)));
        let (homes, places) = (self.homes as u32, self.places as u32);
        (0..homes).for_each(|i| lists[i as usize] = i);
        (0..places).for_each(|i| lists[(homes + i) as usize] = i);
        let mut at = homes + places;
        let kinds: Vec<(u32, u32, u32)> = self.kinds.iter().map(|x| {
            lists[at as usize..][..x.waits.len()].copy_from_slice(&x.waits);
            at += x.waits.len() as u32;
            let mixing = matches!(answer, Answer::Mixes | Answer::MixesFor(_)) && x.pass[1] != NONE;
            (x.pass[if held { 2 } else if matches!(answer, Answer::Answers(..)) { 3 } else { mixing as usize }], at - x.waits.len() as u32, x.waits.len() as u32)
        }).collect();
        let mut runs = Vec::new();
        for _ in 0..ticks {
            let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
            (bufs[0], bufs[1], bufs[8]) = (PASS[self.at], PASS[1 - self.at], NONE);
            (bufs[20], bufs[21], bufs[22], bufs[23], bufs[24]) = (ODDS, SEEN, WENT, SHOTS, ANSWERED);
            bufs[25] = if self.form.leans { LEAN } else { NONE };
            if self.form.pads[0] != u16::MAX {
                (bufs[8], bufs[10], bufs[11], bufs[12], bufs[13]) = (PAD[0], PAD[1], PAD[2], PAD[3], PAD[4]);
            }
            for (i, (kernel, waits, n)) in kinds.iter().enumerate() {
                runs.push(Run { kernel: *kernel, bufs, from: [0; NARGS], consts: { let mut c = self.with(power | (bare as usize) << 2, answer, *waits); (c[0], c[1]) = (after[0].to_bits(), after[1].to_bits()); c }, grid: [places, n * homes, 1], group: 64, by: NONE, alone: (i > 0) as u32 });
            }
            self.at = 1 - self.at;
        }
        self.go(&runs)
    }

    /// Which of the pads one enters that goes from `from` to `to` by `go`, as seen from the home of our tile `a2` (bit 0 the first of
    /// `Form::pads`, bit 1 the second; above them when, as `who_takes` in `pass.metal` reads it). Standing still: the one it stands on.
    fn enters(&self, from: u16, to: u16, go: usize, by: Mirror) -> u8 {
        let m = self.m;
        let bit = |t: u16| self.form.pads.iter().position(|p| *p != u16::MAX && *p == m.image(t, by)).map_or(0, |i| 1 << i);
        if go == 0 {
            return bit(from);
        }
        let (mut p, mut out, mut n) = (m.tile(from), 0, 0);
        while p != m.tile(to) {
            p = add(p, DIR_VEC[(go - 1) % 8]);
            n += 1;
            let is = bit(m.tile_at(p));
            // (a dash is shorter than the way from one to the other)
            assert!(is == 0 || out == 0);
            if is != 0 { out = is | (if go < 9 { 7 } else { n }) << 2 }
        }
        out
    }

    /// The tables of `Form::pads`, in the order of `tables`.
    pub(super) fn pad_tables(&self, hits: usize) {
        let (m, p) = (self.m, self.m.parts());
        let ours = self.buf::<u8>(PAD[0], self.homes * GOS);
        for (h, a) in m.homes.iter().enumerate() {
            for go in 0..GOS {
                ours[h * GOS + go] = p.solo[m.place(*a)][go].map_or(0, |t| self.enters(*a, t, go, m.home_of(t).1));
            }
        }
        let theirs = self.buf::<u8>(PAD[1], m.mirrors.len() * self.places * GOS);
        for (i, by) in m.mirrors.iter().enumerate() {
            for (b, t) in m.tiles.iter().enumerate() {
                for go in 0..GOS {
                    theirs[(i * self.places + b) * GOS + go] = p.solo[b][go].map_or(0, |to| self.enters(*t, to, go, *by));
                }
            }
        }
        let (rows, pairs) = (self.buf::<[u32; 2]>(ROWS, 1).as_ptr(), self.buf::<u32>(PAIRS, self.homes * self.places));
        let out = self.buf::<u8>(PAD[2], hits.max(1));
        let mut filled = 0;
        for (h, a) in m.homes.iter().enumerate() {
            for ga in 0..GOS {
                for gb in 0..GOS {
                    for (b, a2, b2) in &p.clashes[(h * GOS + ga) * GOS + gb] {
                        let row = unsafe { *rows.add((pairs[h * self.places + m.place(*b)] as usize - 1) * GOS + ga) };
                        assert!(row[0] >> gb & 1 != 0);
                        let by = m.home_of(*a2).1;
                        out[(row[1] + (row[0] & ((1 << gb) - 1)).count_ones()) as usize] = match (self.enters(*a, *a2, ga, by), self.enters(*b, *b2, gb, by)) {
                            (x, y) if x & y & 3 != 0 => if x >> 2 < y >> 2 { x & 3 } else { (y & 3) << 2 },
                            (x, y) => x & 3 | (y & 3) << 2,
                        };
                        filled += 1;
                    }
                }
            }
        }
        assert_eq!(filled, hits);
    }

    /// What `there` leads to: `took` the tables (as `both` gives them) once we have a power-up, once they have one, and with none;
    /// `left` what one that still lies there adds, the first and the second.
    pub fn pads(&mut self, took: [&[[f32; 2]]; 3], left: [&[[f32; 2]]; 2]) {
        let n = self.rows() * self.places;
        for (to, x) in self.buf::<[f32; 2]>(PAD[3], 3 * n).chunks_mut(n).zip(took) {
            to.copy_from_slice(x);
        }
        for (to, x) in self.buf::<[f32; 2]>(PAD[4], 2 * n).chunks_mut(n).zip(left) {
            if x.is_empty() { to.fill([0.0; 2]) } else { to.copy_from_slice(x) }
        }
    }

    /// How much likelier than by its odds the other makes each move (`Form::leans`): [its place * waits + its wait][move].
    pub fn lean(&mut self, of: &[[f32; GOS]]) {
        assert!(self.form.leans && of.len() == self.places * self.waits);
        self.buf::<[f32; GOS]>(LEAN, of.len()).copy_from_slice(of);
    }

    /// `shots` for one pair of places and one wait: `who` shoots, 0 we.
    pub fn shot_at(&mut self, who: usize, a: usize, b: usize, wait: usize, x: f32) {
        let (n, w) = (self.places, self.waits);
        self.buf::<[u16; 2]>(SHOTS, 2 * n * n * w)[((who * n + a) * n + b) * w + wait][0] = to_half(x);
    }

    /// Adds to the table what the zone takes from whoever stands on each place: from the other to what we get, from us to what they get.
    pub fn toll(&mut self, of: &[f32]) {
        let (n, homes) = (self.places, self.homes);
        let ours: Vec<f32> = self.m.homes.iter().map(|a| of[self.m.place(*a)] * self.form.hp).collect();
        let theirs: Vec<f32> = of.iter().map(|x| x * self.form.hp).collect();
        let table = self.buf::<[f32; 2]>(PASS[self.at], self.rows() * n);
        let part = table.len() / homes / n / 8 + 1;
        std::thread::scope(|s| for some in table.chunks_mut(part * homes * n) {
            let (ours, theirs) = (&ours, &theirs);
            s.spawn(move || for (i, row) in some.chunks_mut(n).enumerate() {
                for (x, t) in row.iter_mut().zip(theirs) {
                    x[0] += if x[0] < 0.0 { -t } else { *t };
                    x[1] += ours[i % homes];
                }
            });
        });
    }

    /// Adds what a push of someone right beside costs on top because of the zone: for each (who pushes, who is pushed, where it ends;
    /// all places) `more(to, at, wait)` hp in a tick on average.
    pub fn pushed(&mut self, of: &[(usize, usize, usize)], more: &dyn Fn(usize, usize, usize) -> f32) {
        let (n, w, homes, hp) = (self.places, self.waits, self.homes, self.form.hp);
        let m = self.m;
        let table = self.buf::<[f32; 2]>(PASS[self.at], self.rows() * n);
        for (a, b, to) in of {
            for x in 0..w {
                let more = more(*to, *b, x) * hp;
                if more <= 0.0 { continue }
                // (we push: what we get, from our place a to theirs b with their wait x; they push: what they get, with a theirs)
                let mut add = |us: u16, them: u16, k: usize, mine: bool| {
                    let (h, by) = m.home_of(us);
                    if h != us { return }
                    let i = (k * homes + m.homes.binary_search(&h).unwrap()) * n + m.place(m.image(them, by));
                    let at = &mut table[i];
                    if mine { at[0] += if at[0] < 0.0 { -more } else { more } } else { at[1] += more }
                };
                for y in 0..w {
                    add(m.tiles[*a], m.tiles[*b], y * w + x, true);
                    add(m.tiles[*b], m.tiles[*a], x * w + y, false);
                }
            }
        }
    }

    /// Goes on from this table, nobody with a power-up.
    pub fn pass_from(&mut self, table: &[[f32; 2]]) {
        self.buf::<[f32; 2]>(PASS[self.at], self.rows() * self.places).copy_from_slice(table);
    }

    /// The table and that of a tick later, in 1/`Form::hp` hp: what we get (-1 - it where we start a setup), what they get.
    pub fn both(&self) -> [&[[f32; 2]]; 2] {
        [self.at, 1 - self.at].map(|i| &*self.buf::<[f32; 2]>(PASS[i], self.rows() * self.places))
    }
}

impl MoveGpu<'_> {
    /// By position our move (5 bits), also where one of the two starts a setup, and above it their best answer.
    pub fn answers(&self) -> &[u16] {
        self.buf(ANSWERED, self.rows() * self.places)
    }
}
