//! What we get and what they get from us, with one move of ours for both (`pass.metal`).

use super::seek::{ODDS, SEEN, WENT};
use super::*;

const PASS: [u32; 2] = [40, 41];
const SHOTS: u32 = 42;
const ANSWERED: u32 = 43;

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
}

impl MoveGpu<'_> {
    /// How likely a shot of the one on place `a` hits the one on `b` with the wait `w`: `of(a, b, w)`, ours and theirs. (What
    /// counts is a sixth of 12 hp, or 18, of it a tick.)
    pub fn shots(&mut self, of: [&dyn Fn(usize, usize, usize) -> f32; 2]) {
        let (n, w) = (self.places, self.waits);
        for (to, of) in self.buf::<f32>(SHOTS, 2 * n * n * w).chunks_mut(n * n * w).zip(of) {
            to.iter_mut().enumerate().for_each(|(i, x)| *x = of(i / w / n, i / w % n, i % w));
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

    fn pass_setups(&self, power: usize) -> Result<f64, String> {
        let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
        bufs[8] = NONE;
        let hot = Run { kernel: self.hot, bufs, from: [0; NARGS], consts: self.with(power, Answer::Sees, 0), grid: [(self.homes * self.places) as u32, 1, 1], group: 32, by: NONE, alone: 0 };
        self.go(&[hot])
    }

    fn with(&self, power: usize, answer: Answer, waits: u32) -> [u32; 12] {
        // (bit 4 of `power`: what a setup brings is not counted)
        let arms = [0, 1].map(|z| Arms { waits: [0; 3], power: if power >> z & 1 != 0 { self.running[z] } else { 0 } });
        let [ours, theirs] = self.asks(arms, 0, 0).map(|q| q & !(0xfff | 0xfff << 24));
        let homes = self.homes as u32;
        let (answer, share) = match answer { Answer::Sees => (0, 0.0), Answer::Mixes => (1, 0.0), Answer::Odds => (2, 0.0), Answer::SeesFor(x) => (3, x), Answer::MixesFor(x) => (4, x), Answer::Habit => (5, 0.0) };
        [0, 0, waits, 0, homes, homes, answer, power as u32 | ((share * 1024.0) as u32) << 8, ours as u32, (ours >> 32) as u32, theirs as u32, (theirs >> 32) as u32]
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
            (x.pass[if held { 2 } else { mixing as usize }], at - x.waits.len() as u32, x.waits.len() as u32)
        }).collect();
        let mut runs = Vec::new();
        for _ in 0..ticks {
            let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
            (bufs[0], bufs[1], bufs[8]) = (PASS[self.at], PASS[1 - self.at], NONE);
            (bufs[20], bufs[21], bufs[22], bufs[23], bufs[24]) = (ODDS, SEEN, WENT, SHOTS, ANSWERED);
            for (i, (kernel, waits, n)) in kinds.iter().enumerate() {
                runs.push(Run { kernel: *kernel, bufs, from: [0; NARGS], consts: { let mut c = self.with(power | (bare as usize) << 2, answer, *waits); (c[0], c[1]) = (after[0].to_bits(), after[1].to_bits()); c }, grid: [places, n * homes, 1], group: 64, by: NONE, alone: (i > 0) as u32 });
            }
            self.at = 1 - self.at;
        }
        self.go(&runs)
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
