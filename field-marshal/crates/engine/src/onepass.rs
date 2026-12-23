//! One pass over the ticks to come for both sides (Mike's searcher, Dec 23 2026; the rule is in searcher/crossing/FORM.md).
//!
//! Each position keeps two numbers: what we get and what they get. One move of ours is picked for both, by their difference, and one opponent
//! answers it in both: it moves by its habits, but `guard` of the time it takes the answer that is worst for us. (With their habits in the one number and
//! their best answer in the other the two never settled.) The setup that is on first is paid and ends the other side's prize there, so a danger a tick
//! away goes before a prize ten ticks away, and no prize is counted that we could only run for by standing in that danger.

use super::{kind, Crossing, FADE, PER_HP};
use crate::cooling::Cooling;
use crate::heals::Heals;
use crate::healths::Healths;
use crate::late::Late;
use crate::geom::chebyshev;
use crate::habits::Odds;
use crate::movemap::{parallel, Wait, GOS};
use crate::rules::AttackKind;
use crate::shots::FLIGHT;
use crate::step::{fired, fly_on};
use crate::Engine;

#[path = "oneturn.rs"]
pub mod oneturn;
#[path = "playouts.rs"]
pub mod playouts;
#[path = "pushes.rs"]
pub mod pushes;
#[path = "settled.rs"]
pub mod settled;
#[path = "struck.rs"]
pub mod struck;
#[path = "icy.rs"]
pub mod icy;
pub mod ring;
#[path = "padtables.rs"]
pub mod padtables;
#[path = "hot.rs"]
pub mod hot;
#[path = "afar.rs"]
pub mod afar;
use hot::Hot;
use icy::Icy;
use oneturn::Kept;
use padtables::PadTables;
use settled::Settled;
use struck::Struck;

/// How often a move into a shot it sees is made, as a share of what habit says (17,411 real gun shots, `bin/shots`).
pub const SEEN: f32 = 0.02;
/// `OnePass::guard` (from what songbird really got on 28,548 turns of 1,674 games: 26.93 hp; with this share the tables say 26.9).
pub const GUARD: f32 = 0.35;
/// From how many ticks on a dash comes too late to leave where a frost thrown now goes off.
pub const NO_DASH: u8 = 7;
/// What a frost brings then, with all that follows on the one it slows: by whether the other is within 2 tiles, and whether the thrower's push is ready
/// within 6 ticks (1,247 kinds of real turns, solved 7 ticks deep).
const CAUGHT: [[f32; 2]; 2] = [[8.1, 10.6], [4.6, 8.5]];
/// The same with the other stunned and its dash ready.
const STUNNED: [f32; 2] = [0.4, 5.0];
/// In place of a move of ours: a setup is on, start it.
pub const BEGIN: u8 = 255;

/// What a position is worth to both once every weapon is ready, and our move: by our home tile, our wait, theirs and their tile.
#[derive(Clone)]
pub struct Worths {
    pub ours: Vec<u16>,
    pub theirs: Vec<u16>,
    pub go: Vec<u8>,
}

pub struct OnePass<'a> {
    pub c: &'a Crossing<'a>,
    /// what gun, push and frost bring where no setup is on
    pub hot: Hot,
    /// the odds of the other's moves with every weapon ready, by whether our dash is
    pub odds: [Odds; 2],
    pub(crate) kept: Kept,
    /// what a setup played brings and costs
    pub paid: Paid,
    /// what every position is worth once every weapon is ready
    pub settled: Settled,
    /// what the power pads add to that; none: they count only in the ticks gone through
    pub pads: Option<PadTables>,
    /// what their gun and push take from each of our moves; none: by the place alone
    pub struck: Option<Struck>,
    /// whether that is looked at in the ticks ahead
    pub strikes_ahead: bool,
    /// the ticks gone through with the real waits at most
    pub deep: usize,
    /// what a gun, a push, a frost and a dash of ours in this very turn bring beside all else, in hp
    pub uses: [f32; 4],
    /// how much of the nudge towards the other counts while our dash loads: with it ready the nudge brought 0.25 hp a turn in 12 ticks (258 real turns ahead in
    /// hp), without it it cost 0.6 to 0.8 (125 turns)
    pub press: f32,
    /// who is pushed is where the push throws it, and held there; without it the place is taken to be the same
    pub thrown: bool,
    /// a push of ours that slams the other is paid like a setup of ours, as theirs is: with what comes while it is held
    pub slams: bool,
    /// a frost thrown in this very turn is looked at until it goes off: 0 not, 1 where it is thrown, 2 and every other weapon as far
    pub own: u8,
    /// a push that slams nobody counts what the zone takes from where it throws the one it hits
    pub shoved: bool,
    /// the other moves without knowing which weapon we use this very turn; without it its answers are those to that weapon
    pub blind: bool,
    /// a frost is aimed from where the move ends, by move; without it from where we stand before it
    pub moved: bool,
    /// a push of theirs that brings much is used as often as counted in games (`oneturn::taken`): 1 in this very turn, 2 in the ticks ahead too
    pub taken: u8,
    /// a setup of theirs that is on now is played, whatever we do
    pub played: bool,
    /// the way to a pad is counted in steps (`modes`)
    pub walk: bool,
    /// how much of what a frost brings on one that can't leave counts, for ours and for theirs (`caught`)
    pub caught: [f32; 2],
    /// what a push that isn't ready changes, or one that is; none: by what it hits (`OnePass::late`)
    pub cooling: Option<Cooling>,
    /// what the zone takes, exactly; none: by the rules of thumb of `Crossing::zone`
    pub ring: Option<ring::Ring>,
    /// what positions near the middle are worth at the end of the game
    pub closing: Option<Late>,
    /// what the health pads that lie there add to the settled tables
    pub healths: Option<Healths>,
    /// the strategy's nudge toward the health pads that come back later
    pub heals: Option<Heals>,
    /// what a frost brings there by the place and all waits; none: by `caught`
    pub icy: Option<Icy>,
    /// the frosts that go off after the last tick gone through count as well, a dash to leave one as so many hp; none: they don't
    pub later_frosts: Option<f32>,
    /// A shot the other can fire in this very turn takes from us what it does on its way too, however well we get out of it from the move we make now; a dash we need for that
    /// costs so many hp. None: only what it takes in this turn.
    pub flown: Option<f32>,
    /// Which tiles a frost is thrown at: 0 the ones it hits likeliest at by habit, 1 where the other stands alone, 2 both, 3 every one in reach.
    pub tiles: u8,
    /// What our gun brings in this very turn is worked out from where the other can go (`OnePass::fires`), a dash it needs to get out of the way worth so many hp to us. None:
    /// by the table of what shots bring on average at those two places.
    pub fires: Option<f32>,
    /// up to how many ticks are gone through to see a frost go off that one of the two is in
    pub follow: [usize; 2],
    /// what we and they get at an average place, for `work_out` (the live turn has it in `settled`)
    pub mean: [f32; 2],
    /// how often the other takes the answer that is worst for us in place of moving by habit (`GUARD`)
    pub guard: f32,
    /// for how many ticks of a live turn, this one first, we go on with our best move and the other finds its best answer; after them both go on as they
    /// really do, as in the settled tables of the form 6h
    pub plan: usize,
    /// how both go on in the ticks of a live turn: the odds of a move are those by habit to the power of the first, times e to the power of the second times what the
    /// move brings the one who makes it, in hp got less hp lost; the second 0: by habit alone
    pub answer: [f32; 2],
    /// the live turn goes through that many ticks and counts the weapons as the settled tables do, on average whether ready or not (to hold the
    /// two against each other)
    pub steady: Option<usize>,
}

/// `both`, over the whole map while it is worked out.
struct Now {
    ours: Vec<f32>,
    theirs: Vec<f32>,
    /// (on a tile that is not a home only `BEGIN` holds: the moves are those of its home)
    go: Vec<u8>,
}

/// What a setup played brings and costs really, beside the hp it wins for sure, in its three ticks (counted in real games on each map); then the game
/// goes on, from an average place.
#[derive(Clone, Copy, Debug)]
pub struct Paid {
    /// what ours brings us: the lesser of two lines, each a number and a share of the hp won for sure
    ours: [f32; 4],
    /// what theirs brings them
    theirs: [f32; 2],
    /// what they get while we play ours, what we get while they play theirs
    cost: [f32; 2],
    /// the share of what we and they get at an average place that is still to come after ours, and after theirs
    after: [[f32; 2]; 2],
    /// how much of that is by the place it is played at, as it is worth without the setup
    pub here: f32,
    /// how much of what ours and theirs change against going on comes in truth
    pub share: [f32; 2],
    /// all of that by the kind of place, in the place of `ours`, `theirs`, `cost` and `after`
    kinds: Option<&'static Kinds>,
}

/// What a setup brings by the kind of place it is started at (`Kinds::of`).
#[derive(Debug)]
struct Kinds {
    /// by whose it is and kind: what its owner gets beside the hp won for sure, and what the other gets
    of: [Vec<[f32; 2]>; 2],
    /// how much of the hp won for sure comes, up to `slope[2]` of them and past that
    slope: [[f32; 3]; 2],
    /// the share of what its owner and the other get at an average place that is still to come
    after: [[f32; 2]; 2],
}

/// Where a setup of each side would be started, for `Kinds`: the kind of place, and whether its owner has a power-up.
pub type Started = [(usize, bool); 2];

/// Not known (for `Paid` without `kinds`).
pub const AVERAGE: Started = [(0, false); 2];

/// What the hp that one with a power-up gets are more.
const POWERED: f32 = 1.5;

impl Kinds {
    /// The kind of place for one whose other is `apart` tiles away with this wait.
    fn of(apart: i32, other: Wait) -> usize {
        let band = match apart { 0 => return 70, 1 => 0, 2 => 1, 3..=4 => 2, 5..=6 => 3, 7..=8 => 4, 9..=12 => 5, _ => 6 };
        let dash = match other.dash.max(other.held) { ..=0 => 0, 1..=3 => 1, 4..=6 => 2, 7..=9 => 3, _ => 4 };
        10 * band + 2 * dash + (other.held <= 0 && other.step <= 0) as usize
    }

    fn read(v: &serde_json::Value) -> Result<Kinds, String> {
        let of: [Vec<[f32; 8]>; 2] = serde_json::from_value(v["of"].clone()).map_err(|e| format!("paid: of: {e}"))?;
        let get = |k: &str| v[k].clone();
        Ok(Kinds { of: of.map(|l| l.iter().map(|x| [x[4], x[5]]).collect()), slope: serde_json::from_value(get("slope")).map_err(|e| format!("paid: slope: {e}"))?, after: serde_json::from_value(get("after")).map_err(|e| format!("paid: after: {e}"))? })
    }

    /// What its owner and the other get where side `q` starts one that wins `net`, with `rest` what each gets after it (the owner first).
    fn start(&self, q: usize, net: f32, at: Started, rest: [f32; 2]) -> [f32; 2] {
        let ([base, cost], [low, high, bend]) = (self.of[q][at[q].0], self.slope[q]);
        let more = |p: bool| if p { POWERED } else { 1.0 };
        [more(at[q].1) * base + low * net.min(bend) + high * (net - bend).max(0.0) + self.after[q][0] * rest[0], more(at[1 - q].1) * cost + self.after[q][1] * rest[1]]
    }
}

impl Default for Paid {
    /// Columns (7,283 setups in 1,674 games with songbird).
    fn default() -> Paid {
        Paid { ours: [-2.6, 1.65, 11.3, 0.6], theirs: [3.35, 1.05], cost: [3.15, 2.2], after: [[1.03, 1.05], [1.065, 1.07]], here: 0.0, share: [1.0; 2], kinds: None }
    }
}

/// What a ready frost brings on someone in sight, `apart` tiles away, with the thrower's push ready in `push` ticks.
pub fn caught(wait: Wait, apart: i32, push: usize) -> f32 {
    let near = (apart <= 2) as usize;
    if wait.dash.max(wait.held) as u8 >= NO_DASH { CAUGHT[near][(push <= 6) as usize] } else if wait.held > 1 { STUNNED[near] } else { 0.0 }
}

impl Paid {
    /// `v`: "ours", "theirs", "cost" and "after" as in `Paid`, and "here" if it is not 0.
    pub fn read(v: &serde_json::Value) -> Result<Paid, String> {
        fn of<const N: usize>(v: &serde_json::Value, k: &str) -> Result<[f32; N], String> {
            let n: Vec<f32> = v.as_array().into_iter().flatten().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
            n.try_into().map_err(|_| format!("paid: {k}: {N} numbers are needed"))
        }
        let here = v["here"].as_f64().unwrap_or(0.0) as f32;
        if let Some(kinds) = v.get("classes") {
            return Ok(Paid { here, kinds: Some(Box::leak(Box::new(Kinds::read(kinds)?))), ..Paid::default() });
        }
        let (ours, theirs, cost, after) = (&v["ours"], &v["theirs"], &v["cost"], &v["after"]);
        Ok(Paid { ours: of(ours, "ours")?, theirs: of(theirs, "theirs")?, cost: of(cost, "cost")?, after: [of(&after[0], "after")?, of(&after[1], "after")?], here, share: [1.0; 2], kinds: None })
    }

    /// What each gets after a setup: from an average place and the one it is played at, which is worth `then` without it.
    pub(crate) fn rest(&self, then: [f32; 2], mean: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| self.here * then[i] + (1.0 - self.here) * mean[i])
    }

    /// What we and they get where ours is started (`on`: what ours and theirs win for sure), `mean`: what each gets at an average place.
    pub(crate) fn we_start(&self, on: [f32; 2], mean: [f32; 2], at: Started) -> [f32; 2] {
        if let Some(kinds) = self.kinds {
            let [g, l] = kinds.start(0, on[0], at, mean);
            return [g, if on[1] > 0.0 { self.they_start(on, mean, at)[1] } else { l }];
        }
        let [a, b, c, d] = self.ours;
        let l = if on[1] > 0.0 { self.they_start(on, mean, at)[1] } else { self.cost[0] + self.after[0][1] * mean[1] };
        [f32::min(a + b * on[0], c + d * on[0]) + self.after[0][0] * mean[0], l]
    }

    /// The same where only theirs is played.
    pub(crate) fn they_start(&self, on: [f32; 2], mean: [f32; 2], at: Started) -> [f32; 2] {
        if let Some(kinds) = self.kinds {
            let [l, g] = kinds.start(1, on[1], at, [mean[1], mean[0]]);
            return [g, l];
        }
        [self.cost[1] + self.after[1][0] * mean[0], self.theirs[0] + self.theirs[1] * on[1] + self.after[1][1] * mean[1]]
    }
}

/// What comes first in a position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum First {
    /// no setup: both go on
    None,
    Ours,
    Theirs,
}

/// `on`: what our setup and theirs win (0: none is on), `then`: what we and they get if both go on, `mean`: what each gets at an average place, for
/// the game goes on after a setup, `at`: where they would be started. What each gets, and whose setup is first.
pub fn first(on: [f32; 2], then: [f32; 2], mean: [f32; 2], paid: &Paid, at: Started) -> ([f32; 2], First) {
    let (go_on, mean) = (then[0] - then[1], paid.rest(then, mean));
    let part = |k: usize, v: [f32; 2]| [0, 1].map(|i| then[i] + paid.share[k] * (v[i] - then[i]));
    let (ours, theirs) = (|| part(0, paid.we_start(on, mean, at)), || part(1, paid.they_start(on, mean, at)));
    let worth = |p: [f32; 2]| p[0] - p[1];
    match on {
        [g, l] if g > 0.0 && l > 0.0 => (ours(), First::Ours),
        [_, l] if l > 0.0 && worth(theirs()) <= go_on => (theirs(), First::Theirs),
        [g, _] if g > 0.0 && worth(ours()) >= go_on => (ours(), First::Ours),
        _ => (then, First::None),
    }
}

/// What we and they get when the other answers by habit, `guard` of the time by what is worst for us: from how likely each answer is and what
/// we and they get after it.
pub fn answered(guard: f32, answers: impl Iterator<Item = (f32, f32, f32)>) -> (f32, f32) {
    let (g, l, all, worst) = answers.fold((0.0, 0.0, 0.0, (f32::MAX, 0.0f32)), |s, (q, g, l)| (s.0 + q * g, s.1 + q * l, s.2 + q, if g - l < s.3 .0 - s.3 .1 { (g, l) } else { s.3 }));
    let all = f32::max(all, 1e-9);
    ((1.0 - guard) * g / all + guard * worst.0, (1.0 - guard) * l / all + guard * worst.1)
}

impl<'a> OnePass<'a> {
    /// Where setups started on tiles `a` (ours) and `b` with these waits are for `Paid`, `power`: who has a power-up then.
    pub fn started(&self, [a, b]: [usize; 2], waits: [Wait; 2], power: [bool; 2]) -> Started {
        if self.paid.kinds.is_none() {
            return AVERAGE;
        }
        let m = self.c.m;
        let apart = chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[b]));
        [(Kinds::of(apart, waits[1]), power[0]), (Kinds::of(apart, waits[0]), power[1])]
    }

    /// `c` with the weights "weapons, now": the other's move by where we stand before ours and by the weapons that are ready.
    pub fn new(e: &Engine, c: &'a Crossing<'a>, hot: Hot) -> OnePass<'a> {
        let mut s = super::calm(e);
        s.fighters[1].cd_dash = 5;
        let n = c.m.tiles.len();
        let odds = [Odds::from_sums(n, &crate::habits::sums(c.facts, e, &s, 0, &c.habits)), Odds::from_sums(n, &c.plain)];
        OnePass { c, hot, odds, kept: Kept::new(e, c), mean: [0.0; 2], paid: Paid::default(), settled: Settled::default(), pads: None, struck: None, strikes_ahead: true, deep: c.real, uses: [0.0; 4], press: 0.0, thrown: false, slams: true, moved: true, shoved: true, blind: true, own: 1, taken: 2, played: true, walk: true, caught: [1.0; 2], cooling: None, ring: None, closing: None, healths: None, heals: None, icy: None, later_frosts: Some(5.0), flown: None, fires: None, tiles: 0, follow: [5, 4_000_000], guard: GUARD, plan: usize::MAX, answer: [1.0, 0.0], steady: None }
    }

    fn spread<T: Copy>(&self, homes: &[T], a: usize, stride: usize) -> Vec<T> {
        let n = self.c.m.tiles.len();
        let (home, mirror) = self.c.home[a];
        let from = &homes[home * stride * n..][..stride * n];
        (0..stride).flat_map(|k| self.c.mirrored[mirror].iter().map(move |b| from[k * n + *b as usize])).collect()
    }

    /// The setups on in every position with every weapon ready: ours by our tile, wait, their wait and tile.
    fn on(&self, power: [bool; 2]) -> Vec<f32> {
        let (n, w) = (self.c.m.tiles.len(), self.c.m.n_waits());
        let ready = |p: bool| ([0u8; 6], if p { 15 } else { 0 });
        let hot = self.c.pack.hot(&ready(power[0]), &ready(power[1]), 0);
        let mut l = super::Layer { hp: vec![0.0; n * n * w * w], go: vec![0; n * n * w * w] };
        self.c.lay(&mut l, &hot);
        l.hp
    }

    /// The table for one power-up case, begun at `from` (or nothing) and gone back until nothing changes by more than `least` hp or for `most` ticks; the ticks it took.
    pub fn work_out(&self, e: &Engine, power: [bool; 2], from: Option<&Worths>, least: f32, most: usize) -> (Worths, usize) {
        let (c, n, w) = (self.c, self.c.m.tiles.len(), self.c.m.n_waits());
        let row = n * w * w;
        let ours_on = self.on(power);
        let theirs_on = {
            // (the same pack with the sides swapped)
            let on = self.on([power[1], power[0]]);
            parallel(n, |a| {
                let mut out = vec![0.0f32; row];
                for wa in 0..w {
                    for wb in 0..w {
                        for b in 0..n {
                            out[(wa * w + wb) * n + b] = on[((b * w + wb) * w + wa) * n + a];
                        }
                    }
                }
                out
            })
            .concat()
        };
        let pay = power.map(|p| more(e, p));
        let homes: Vec<usize> = c.m.homes.iter().map(|h| c.m.place(*h)).collect();
        let mut now = Now { ours: vec![0.0; n * row], theirs: vec![0.0; n * row], go: vec![0; n * row] };
        if let Some(x) = from {
            for (to, from) in [(&mut now.ours, &x.ours), (&mut now.theirs, &x.theirs)] {
                let from: Vec<f32> = from.iter().map(|x| *x as f32 / PER_HP).collect();
                *to = parallel(n, |a| self.spread(&from, a, w * w)).concat();
            }
            now.go = parallel(n, |a| self.spread(&x.go, a, w * w)).concat();
        }
        let mut ticks = 0;
        for t in 1..=most {
            let rows: Vec<Now> = parallel(homes.len(), |h| self.row(homes[h], &now, [&ours_on, &theirs_on], pay));
            let far = rows.iter().zip(&homes).map(|(r, a)| {
                let was = [&now.ours[a * row..][..row], &now.theirs[a * row..][..row]];
                r.ours.iter().zip(was[0]).chain(r.theirs.iter().zip(was[1])).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
            }).fold(0.0, f32::max);
            let all = [0, 1].map(|k| rows.iter().flat_map(|r| [&r.ours, &r.theirs][k].iter().copied()).collect::<Vec<f32>>());
            let go: Vec<u8> = rows.iter().flat_map(|r| r.go.iter().copied()).collect();
            let full = parallel(n, |a| (self.spread(&all[0], a, w * w), self.spread(&all[1], a, w * w), self.spread(&go, a, w * w)));
            for (a, (g, l, go)) in full.into_iter().enumerate() {
                now.ours[a * row..][..row].copy_from_slice(&g);
                now.theirs[a * row..][..row].copy_from_slice(&l);
                now.go[a * row..][..row].copy_from_slice(&go);
            }
            ticks = t;
            if far < least {
                break;
            }
        }
        let words = |v: &[f32]| homes.iter().flat_map(|a| v[a * row..][..row].iter().map(|x| (x * PER_HP).round().clamp(0.0, 65535.0) as u16)).collect();
        (Worths { ours: words(&now.ours), theirs: words(&now.theirs), go: homes.iter().flat_map(|a| now.go[a * row..][..row].iter().copied()).collect() }, ticks)
    }

    /// One tick back for all positions with us on `a`.
    fn row(&self, a: usize, then: &Now, on: [&[f32]; 2], pay: [f32; 2]) -> Now {
        let (c, n, w) = (self.c, self.c.m.tiles.len(), self.c.m.n_waits());
        let row = n * w * w;
        let mut out = Now { ours: vec![0.0; row], theirs: vec![0.0; row], go: vec![0; row] };
        let (mut g, mut l, mut all) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        let (mut worst, mut gw, mut lw) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        let guard = self.guard;
        for wa in 0..w {
            let odds = &self.odds[(c.m.waits[wa].dash == 0) as usize];
            for wb in 0..w {
                let can = c.can[wb];
                let at = (wa * w + wb) * n;
                let mut best = vec![(f32::MIN, 0.0f32, 0.0f32, 0u8); n];
                let mut take = |b: usize, go: usize, g: f32, l: f32| {
                    if g - l > best[b].0 {
                        best[b] = (g - l, g, l, go as u8);
                    }
                };
                // (positions where the two can get in each other's way are done by themselves)
                let near: Vec<(usize, &super::Cell)> = c.bumps(a, wa, wb).collect();
                let mut by_hand = vec![false; n];
                near.iter().for_each(|x| by_hand[x.0] = true);
                for (go, wa2) in c.goes(a, wa) {
                    let from = (c.to[go][a] as usize * w + wa2) * w * n;
                    [&mut g, &mut l, &mut all].iter_mut().for_each(|v| v.fill(0.0));
                    worst.fill(f32::MAX);
                    for h in (0..GOS).filter(|h| *h == 0 || can >> (kind(*h) - 1) & 1 != 0) {
                        let k = from + c.next[wb][kind(h)] * n;
                        let (go2, lo2, st2) = (&then.ours[k..][..n], &then.theirs[k..][..n], &then.go[k..][..n]);
                        let (p, to) = (odds.of(a, can, h), &c.to[h]);
                        for b in 0..n {
                            let b2 = to[b] as usize;
                            let q = if can == 0 { 1.0 } else { p[b] };
                            // (a move it does not have has no odds)
                            if q > 0.0 {
                                let q = if st2[b2] == BEGIN { q * c.clear } else { q };
                                (g[b], l[b], all[b]) = (g[b] + q * go2[b2], l[b] + q * lo2[b2], all[b] + q);
                                if go2[b2] - lo2[b2] < worst[b] {
                                    (worst[b], gw[b], lw[b]) = (go2[b2] - lo2[b2], go2[b2], lo2[b2]);
                                }
                            }
                        }
                    }
                    for b in (0..n).filter(|b| !by_hand[*b] && *b != a) {
                        take(b, go, (1.0 - guard) * g[b] / all[b] + guard * gw[b], (1.0 - guard) * l[b] / all[b] + guard * lw[b]);
                    }
                    for (b, cell) in &near {
                        let answers = c.goes(*b, wb).map(|(h, wb2)| {
                            let (a2, b2) = cell[go][h];
                            let k = ((a2 as usize * w + wa2) * w + wb2) * n + b2 as usize;
                            let q = if can == 0 { 1.0 } else { odds.of(a, can, h)[*b] };
                            (if then.go[k] == BEGIN { q * c.clear } else { q }, then.ours[k], then.theirs[k])
                        });
                        let (g, l) = answered(guard, answers);
                        take(*b, go, g, l);
                    }
                }
                for b in (0..n).filter(|b| *b != a) {
                    let k = a * row + at + b;
                    let (_, g, l, go) = best[b];
                    // (what the weapons bring is no part of what is to come after a setup, so it is no part of the choice either)
                    let ([g, l], first) = first([on[0][k], on[1][k]], [FADE * g, FADE * l], self.mean, &self.paid, AVERAGE);
                    let shots = if first == First::None { [pay[0] * self.hot.mean(0, (a * n + b) * w + wb), pay[1] * self.hot.mean(1, (b * n + a) * w + wa)] } else { [0.0; 2] };
                    out.ours[at + b] = g + shots[0];
                    out.theirs[at + b] = l + shots[1];
                    out.go[at + b] = if first == First::Ours { BEGIN } else { go };
                }
            }
        }
        out
    }
}

impl Worths {
    pub fn bytes(&self) -> Vec<u8> {
        self.ours.iter().chain(&self.theirs).flat_map(|v| v.to_le_bytes()).chain(self.go.iter().copied()).collect()
    }

    /// Reads tables of `n` positions each (`bytes`), one after another.
    pub fn read(all: &[u8], n: usize) -> Result<Vec<Worths>, String> {
        let tables = all.len() / (5 * n);
        if tables == 0 || all.len() != tables * 5 * n {
            return Err(format!("{} bytes for tables of {n} positions", all.len()));
        }
        let words = |b: &[u8]| b.chunks(2).map(|x| u16::from_le_bytes([x[0], x[1]])).collect();
        Ok(parallel(tables, |k| { let b = &all[k * 5 * n..]; Worths { ours: words(&b[..2 * n]), theirs: words(&b[2 * n..4 * n]), go: b[4 * n..5 * n].to_vec() } }))
    }
}

/// What a power-up makes of the damage.
pub fn more(e: &Engine, power: bool) -> f32 {
    e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| power).map_or(1.0, |p| p.mul_num as f32 / p.mul_den as f32)
}

/// How likely the best shot hits, by both tiles and the other's wait. `corners`: also where the two don't see each other (else 0 there).
pub fn gun_hits(e: &Engine, c: &Crossing, odds: &Odds, corners: bool) -> Vec<f32> {
    let (n, w) = (c.m.tiles.len(), c.m.n_waits());
    let gun = crate::shots::far(e)[0];
    debug_assert!(matches!(e.rules.attacks[gun].kind, AttackKind::Projectile { .. }));
    let homes = parallel(c.m.homes.len(), |h| {
        let from = c.m.tile(c.m.homes[h]);
        let a = c.m.place(c.m.homes[h]);
        let mut best = vec![0.0f32; n * w];
        let sees: Vec<bool> = c.m.tiles.iter().map(|t| crate::observe::can_see(&e.rules, &e.map, from, c.m.tile(*t))).collect();
        let mut dirs: Vec<[i32; 2]> = c.m.tiles.iter().map(|t| c.m.tile(*t)).map(|t| [t[0] - from[0], t[1] - from[1]]).filter(|d| *d != [0, 0]).map(crate::shots::shortest).collect();
        dirs.sort_unstable();
        dirs.dedup();
        for d in dirs {
            let Some(mut p) = fired(&e.rules, gun, from, d) else { continue };
            let (mut paths, mut tiles) = (vec![vec![false; n]; FLIGHT], Vec::new());
            for path in paths.iter_mut() {
                let on = fly_on(&e.map, &mut p, &mut tiles);
                tiles.iter().for_each(|t| path[c.m.place(c.m.tile_at(*t))] = true);
                if !on {
                    break;
                }
            }
            // how likely each place is hit from there on, tick by tick back
            let mut then = vec![0.0f32; n * w];
            for t in (0..FLIGHT).rev() {
                let eps = if t == 0 { 1.0 } else { SEEN };
                let mut now = vec![0.0f32; n * w];
                for b in (0..n).filter(|b| *b != a) {
                    for wb in 0..w {
                        let can = c.can[wb];
                        let (mut hit, mut all) = (0.0f32, 0.0f32);
                        for (g, wb2) in c.goes(b, wb) {
                            let to = c.to[g][b] as usize;
                            // (nothing hits a fighter in the turn it dashes)
                            let h = if paths[t][to] && kind(g) < 2 { 1.0 } else { then[to * w + wb2] };
                            let q = if can == 0 { 1.0 } else { odds.of(a, can, g)[b] } * (eps * h + 1.0 - h);
                            (hit, all) = (hit + q * h, all + q);
                        }
                        now[b * w + wb] = if all > 0.0 { hit / all } else { 1.0 };
                    }
                }
                then = now;
            }
            best.iter_mut().zip(&then).for_each(|(b, x)| *b = b.max(*x));
        }
        (0..n).filter(|b| !(sees[*b] || corners) || *b == a).for_each(|b| best[b * w..][..w].fill(0.0));
        best
    });
    // to all tiles by the mirrors
    parallel(n, |a| {
        let (home, mirror) = c.home[a];
        (0..n).flat_map(|b| { let b = c.mirrored[mirror][b] as usize; homes[home][b * w..][..w].iter().copied() }).collect::<Vec<f32>>()
    })
    .concat()
}

#[cfg(test)]
mod tests {
    use super::{answered, first, First, Kinds, Paid, AVERAGE};
    use crate::movemap::Wait;

    /// The position worked by hand in FORM.md, and the counted setups.
    #[test]
    fn as_worked_by_hand() {
        let near = |x: f32, y: f32| assert!((x - y).abs() < 1e-4, "{x} {y}");
        let m1 = answered(0.1, [(0.75, 12.0, 0.0), (0.25, 0.0, 12.0)].into_iter());
        let m2 = answered(0.1, [(0.75, 4.0, 0.0), (0.25, 4.0, 1.0)].into_iter());
        [(m1.0, 8.1), (m1.1, 3.9), (m2.0, 4.0), (m2.1, 0.325)].into_iter().for_each(|(x, y)| near(x, y));
        let is = |on: [f32; 2], then: [f32; 2], mean: [f32; 2], y: [f32; 2], w: First| {
            let x = first(on, then, mean, &Paid::default(), AVERAGE);
            (near(x.0[0], y[0]), near(x.0[1], y[1]));
            assert_eq!(x.1, w);
        };
        let (then, mean) = ([20.0, 20.0], [20.0, 20.0]);
        is([0.0, 0.0], then, mean, then, First::None);
        // 13 hp for sure: 18.85 really (the second line: 19.1), 20.6 after it; they get 3.15 + 21
        is([13.0, 0.0], then, mean, [18.85 + 20.6, 24.15], First::Ours);
        is([20.0, 0.0], then, mean, [23.3 + 20.6, 24.15], First::Ours);
        is([13.0, 0.0], [40.0, 20.0], mean, [40.0, 20.0], First::None);
        is([0.0, 10.0], then, mean, [2.2 + 21.3, 3.35 + 10.5 + 21.4], First::Theirs);
        is([0.0, 10.0], [20.0, 35.0], mean, [20.0, 35.0], First::None);
        is([13.0, 10.0], [90.0, 0.0], mean, [18.85 + 20.6, 35.25], First::Ours);
    }

    /// Setups paid by the kind of place: the rule of the Air's columns-8e.json with numbers of our own.
    #[test]
    fn paid_by_kind() {
        let wait = |held: i32, step: i32, dash: i32| Wait { held, step, dash };
        // next to it, free with its dash: 1; 3 away, locked, dash back in 8: 20 + 6; both on one tile: 70
        assert_eq!([Kinds::of(1, wait(0, 0, 0)), Kinds::of(3, wait(0, 1, 8)), Kinds::of(0, wait(0, 0, 0)), Kinds::of(13, wait(2, 0, 11))], [1, 26, 70, 68]);
        let of = |own: f32| (0..71).map(|k| [0.0, 0.0, 0.0, 0.0, own + k as f32, 2.0, 0.0, 0.0]).collect::<Vec<_>>();
        let v = serde_json::json!({ "here": 0.25, "classes": { "of": [of(10.0), of(20.0)], "slope": [[0.5, 1.0, 12.0], [0.25, 1.0, 12.0]], "after": [[1.0, 0.5], [0.75, 1.0]] } });
        let paid = Paid::read(&v).unwrap();
        // ours wins 14 from kind 1, we have a power-up: 1.5 x 11 + 6 + 2 and what is to come, a quarter of it by the place
        let at = [(1, true), (26, false)];
        let (worth, played) = first([14.0, 0.0], [8.0, 4.0], [4.0, 4.0], &paid, at);
        assert_eq!((worth, played), ([24.5 + 5.0, 2.0 + 0.5 * 4.0], First::Ours));
        // both have one: each what its owner gets
        assert_eq!(first([14.0, 8.0], [8.0, 4.0], [4.0, 4.0], &paid, at).0, [29.5, 46.0 + 2.0 + 0.75 * 4.0]);
    }
}
