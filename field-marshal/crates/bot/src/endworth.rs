//! What a position is worth beyond the hp when a solve runs out of ticks.
//!
//! Counted from real games (`solver-race/end-worth/README.md`): who can be sooner at each pad, the
//! power-up that is left, and what still has to load. With it every worth inside a solve is in parts
//! of an hp (`unit`), and a solve is of another kind than one of hp alone: its keys differ
//! (`Window::new`), and the two never serve each other.
//!
//! What counts is known to an hp or two only, and it is rounded to those parts: worths that are the
//! same instead of nearly the same are found again more often, and more games come out plain.
//!
//! - What a turn uses up is paid in the tick it is used (`left_over`): the wait that will be left
//!   at the end of the ticks asked for. So a wait that runs from before costs nothing, and a
//!   timer that cannot run out in time still does not matter, but for the dash and the step.
//! - The pads are counted once, at the end of the last tick (`Pads`): each goes to who gets there
//!   sooner, by the tile it is on, its waits for a step and a dash, and the pad's own. A health pad
//!   is worth no more than the hp that are missing, and a pad the zone has closed over by then
//!   nothing. Who stands outside the zone still loses what it takes until it is back in.

use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::state::{Fighter, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, State};
use crate::window::counts;

/// --left dash,frost,gun,push,power: hundredths of an hp for a tick each still has to wait at
/// the end, and for a tick of power-up left
static LEFT: [AtomicI32; 5] = [const { AtomicI32::new(0) }; 5];
/// --pads-left: percent of what the pads count for
static PADS: AtomicI32 = AtomicI32::new(0);

/// --unit: parts of an hp all is rounded to
static UNIT: AtomicI32 = AtomicI32::new(100);

/// The most pads this has room for.
pub const MOST_PADS: usize = 4;
/// A pad counts for a fighter that can be there within this many ticks.
const SOON: i32 = 25;
/// The most hp of a health pad that count (`healed` divides by it).
const HEAL: i32 = 32;
/// A pad that is stocked again this many ticks after the end, or later, counts for nobody.
pub const LATE: i32 = SOON + 1;
/// A dash that is ready this many ticks after the end, or later, brings nobody sooner to a pad:
/// it saves less than 4 ticks and the wait for a step, which is at most cooldown and slow.
pub const DASH_SOON: i32 = 8;
/// Later than this at a pad is as good as never.
const NEVER: i32 = 99;

/// What the end counts for, from now on. To be set before anything is solved.
pub fn set(left: [i32; 5], pads: i32, unit: i32) {
    assert!((1..=100).contains(&unit), "an hp has 1 to 100 parts");
    UNIT.store(unit, Relaxed);
    LEFT.iter().zip(left).for_each(|(l, v)| l.store(v, Relaxed));
    PADS.store(pads, Relaxed);
}

/// The settings as one list: all 0 when only hp count.
pub fn settings() -> [i32; 7] {
    std::array::from_fn(|i| match i {
        0..=4 => LEFT[i].load(Relaxed),
        5 => PADS.load(Relaxed),
        _ if on() => UNIT.load(Relaxed),
        _ => 0,
    })
}

/// Whether anything but the hp counts.
#[inline]
pub fn on() -> bool {
    PADS.load(Relaxed) != 0 || LEFT.iter().any(|l| l.load(Relaxed) != 0)
}

/// What one hp is in the worths of a solve.
#[inline]
pub fn unit() -> i32 {
    if on() { UNIT.load(Relaxed) } else { 1 }
}

/// Hundredths of an hp in `unit`s.
#[inline]
fn round(v: i32) -> i32 {
    (v * UNIT.load(Relaxed) + 50).div_euclid(100)
}

/// What one tick from `s` to `st` brings fighter `x`, `r` ticks from the end before it.
pub fn gain(e: &Engine, s: &State, st: &State, r: u32, x: usize) -> i32 {
    let lead = |s: &State| counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp);
    let hp = lead(st) - lead(s);
    if !on() {
        return hp;
    }
    unit() * hp + left_over(s, st, r, x) + if r == 1 { pads_left(e, st, x) } else { 0 }
}

/// Ticks of power-up fighter `f` has left at `end`.
#[inline]
fn power(f: &Fighter, end: i32) -> i32 {
    if f.power_until == NO_BUFF { 0 } else { (f.power_until - end).max(0) }
}

/// What using a weapon or a dash with a wait of `every` costs, `r` ticks from the end before the
/// tick: the wait that is left there. `what`: 0 the dash, 1 + k the attack k.
#[inline]
pub fn costs(what: usize, every: i32, r: u32) -> i32 {
    round(LEFT[what].load(Relaxed) * (every - r as i32).max(0))
}

/// What a tick changes in what is left over at the end, to fighter `x`.
pub fn left_over(s: &State, st: &State, r: u32, x: usize) -> i32 {
    let c: [i32; 5] = std::array::from_fn(|i| LEFT[i].load(Relaxed));
    if st.result.is_some() {
        return 0;
    }
    let r = r as i32;
    let of = |z: usize| {
        let (a, b) = (&s.fighters[z], &st.fighters[z]);
        let left = |c: i32, was: i32, now: i32| if now < was { 0 } else { round(c * (now - (r - 1)).max(0)) - round(c * (was - r).max(0)) };
        round(c[4] * power(b, s.tick + r)) - round(c[4] * power(a, s.tick + r)) - left(c[0], a.cd_dash, b.cd_dash) - (0..3).map(|k| left(c[1 + k], a.cd_attack[k], b.cd_attack[k])).sum::<i32>()
    };
    of(x) - of(1 - x)
}

/// What the end brings fighter `x` by the pads.
pub fn pads_left(e: &Engine, s: &State, x: usize) -> i32 {
    if s.result.is_some() {
        return 0;
    }
    let pads = Pads::at_end(e, s);
    let [a, b] = [x, 1 - x].map(|i| pads.arrives(s.fighters[i].pos, s.fighters[i].cd_move, s.fighters[i].cd_dash));
    pads.split(&a, &b).with([x, 1 - x].map(|i| room(s.fighters[i].hp)))
}

/// Whether the zone can be over a pad or a fighter in the ticks after `end` that count.
#[inline]
fn closing(e: &Engine, end: i32) -> bool {
    let z = &e.rules.zone;
    end + SOON + 1 >= z.start_tick
}

/// The hp a health pad could still give, as far as they count.
#[inline]
pub fn room(hp: i32) -> i32 {
    (130 - hp).clamp(0, HEAL)
}

/// Ticks until a fighter is on each pad and can take it, and last those until it is inside the zone.
pub type Arrives = [i32; MOST_PADS + 1];

#[inline]
fn apart(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// Ticks until a fighter that waits so long for its next step and dash is `d` tiles on: by steps
/// alone, or with one dash as soon as it is ready.
#[inline]
fn way(d: i32, step: i32, dash: i32) -> i32 {
    if d <= 0 {
        return 0;
    }
    let walk = step.max(0) + 1 + 2 * (d - 1);
    let dash = dash.max(0) + 1 + if d <= 3 { 0 } else { 2 * (d - 3) };
    walk.min(dash)
}

/// The pads at the end of the ticks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pads {
    n: usize,
    at: [P; MOST_PADS],
    health: [bool; MOST_PADS],
    /// ticks until it is stocked
    wait: [i32; MOST_PADS],
    /// for so many ticks after the end the zone is not over it
    open: [i32; MOST_PADS],
    much: i32,
    center: P,
    /// how far the zone reaches in the tick after the end, and what a tick outside it costs
    radius: i32,
    burns: i32,
}

impl Pads {
    /// The pads of `s`, whose tick is the end.
    pub fn at_end(e: &Engine, s: &State) -> Pads {
        Pads::by(e, s, s.tick)
    }

    /// The pads as they are at the tick `end` if none is taken until then.
    pub fn by(e: &Engine, s: &State, end: i32) -> Pads {
        let mut v = Pads { n: 0, at: [[0, 0]; MOST_PADS], health: [false; MOST_PADS], wait: [NEVER; MOST_PADS], open: [SOON; MOST_PADS], much: PADS.load(Relaxed), center: e.map.center, radius: i32::MAX / 2, burns: 0 };
        if v.much == 0 {
            return v;
        }
        assert!(e.map.pads.len() <= MOST_PADS, "more than {MOST_PADS} pads");
        for (p, q) in e.map.pads.iter().zip(&s.pads) {
            v.at[v.n] = p.pos;
            v.health[v.n] = p.kind == PadKind::Health;
            v.wait[v.n] = if q.available { 0 } else { (q.respawn_tick - end).clamp(0, NEVER) };
            v.n += 1;
        }
        if closing(e, end) {
            v.radius = zone_radius_at(&e.rules, &e.map, end + 1);
            v.burns = round(e.rules.zone.damage_base * v.much);
            let last = zone_radius_at(&e.rules, &e.map, end + SOON);
            for k in 0..v.n {
                let d = apart(v.at[k], v.center);
                if d > last {
                    v.open[k] = (0..=SOON).find(|n| d > zone_radius_at(&e.rules, &e.map, end + n)).unwrap_or(SOON + 1) - 1;
                }
            }
        }
        v
    }

    /// All that `by` reads of the zone, as a number: 0 where it does not matter yet.
    pub fn zone_key(e: &Engine, end: i32) -> u64 {
        if PADS.load(Relaxed) == 0 || !closing(e, end) {
            return 0;
        }
        // (when it closes over each of the pads hangs on how far it is by then, and when it
        // closes in next)
        let z = &e.rules.zone;
        let next = z.interval - (end - z.start_tick).rem_euclid(z.interval);
        1 + (zone_radius_at(&e.rules, &e.map, end + 1) as u64) + ((next.min(SOON + 1) as u64) << 8)
    }

    /// When a fighter on `from` that waits so long for its next step and dash is at each pad.
    #[inline]
    pub fn arrives(&self, from: P, step: i32, dash: i32) -> Arrives {
        let mut out = [NEVER; MOST_PADS + 1];
        for k in 0..self.n {
            out[k] = way(apart(from, self.at[k]), step, dash).max(self.wait[k]);
        }
        out[MOST_PADS] = way(apart(from, self.center) - self.radius, step, dash);
        out
    }

    /// What the pads bring the fighter that arrives as `a` says against one that does as `b` says.
    #[inline]
    pub fn split(&self, a: &Arrives, b: &Arrives) -> Share {
        let mut v = Share { power: self.burns * (b[MOST_PADS] - a[MOST_PADS]), heals: [0; 2] };
        for k in 0..self.n {
            let (near, gap) = (a[k].min(b[k]), (a[k] - b[k]).abs());
            if near > self.open[k] || gap == 0 {
                continue;
            }
            let z = (b[k] < a[k]) as usize;
            if self.health[k] {
                let most = match near { 0..=5 => 1700, 6..=9 => 1200, 10..=14 => 1000, _ => 700 };
                v.heals[z] += round(most * if gap <= 3 { 80 } else { 100 } / 100 * self.much / 100);
            } else {
                let most = match (near <= 5, gap <= 3) { (true, true) => 250, (true, false) => 450, (false, true) => 200, (false, false) => 350 };
                let most = round(most * self.much / 100);
                v.power += if z == 0 { most } else { -most };
            }
        }
        v
    }
}

/// Which of what the end counts by the place of the fighters can still differ after `r` more ticks,
/// whatever is played: the others are out of a position's fingerprint.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Counts {
    /// for each pad that can: its wait at the end and for how long the zone is not over it, plus one
    pub pads: [Option<(u8, u8)>; MOST_PADS],
    /// one of them is a health pad
    pub health: bool,
    /// one can be outside the zone at the end: how far that reaches then, plus one
    pub zone: u8,
    /// any of that
    pub any: bool,
}

/// `Counts` of `s` with `r` ticks to go, when each fighter gets no farther than `far` in them.
pub fn matters(e: &Engine, s: &State, r: u32, far: [i32; 2]) -> Counts {
    let mut v = Counts::default();
    if PADS.load(Relaxed) == 0 {
        return v;
    }
    let end = s.tick + r as i32;
    if end >= e.rules.max_ticks {
        return v;
    }
    let slow = closing(e, end);
    let last = if slow { zone_radius_at(&e.rules, &e.map, end + SOON) } else { i32::MAX };
    let most = e.rules.move_cooldown + e.rules.attacks.iter().map(|a| match a.kind { AttackKind::Area { slow, .. } => slow, _ => 0 }).max().unwrap_or(0);
    for (k, (p, q)) in e.map.pads.iter().zip(&s.pads).enumerate() {
        let wait = if q.available { 0 } else { (q.respawn_tick - end).max(0) };
        if wait > SOON {
            continue;
        }
        let d = apart(p.pos, e.map.center);
        let open = if d > last { (0..=SOON).find(|n| d > zone_radius_at(&e.rules, &e.map, end + n)).unwrap_or(SOON + 1) - 1 } else { SOON };
        // no sooner than this can either be there, no later than that by steps alone
        let near = [0, 1].map(|i| way(apart(s.fighters[i].pos, p.pos) - far[i], 0, 0));
        let soon = near[0].min(near[1]);
        if soon.max(wait) > open {
            continue;
        }
        let late = |i: usize| s.fighters[i].cd_move.max(most) + 1 + 2 * (apart(s.fighters[i].pos, p.pos) + far[i]);
        if late(0).max(late(1)) <= wait {
            continue;
        }
        v.pads[k] = Some((if wait <= soon { 0 } else { wait as u8 }, (open + 1) as u8));
        v.health |= p.kind == PadKind::Health;
        v.any = true;
    }
    if slow {
        let radius = zone_radius_at(&e.rules, &e.map, end + 1);
        if (0..2).any(|i| apart(s.fighters[i].pos, e.map.center) + far[i] > radius) {
            v.zone = (radius + 1) as u8;
            v.any = true;
        }
    }
    v
}

/// What health pads that bring `all` to a fighter with nothing over bring one with `room` left.
#[inline]
pub fn healed(all: i32, room: i32) -> i32 {
    (all * room + HEAL / 2) >> 5
}

/// What the pads bring two fighters, before their hp are looked at: side 0 is the one asked for.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Share {
    /// to side 0 by the power pads, and by who is outside the zone
    pub power: i32,
    /// to each by the health pads it is sooner at, if it misses all the hp one gives
    pub heals: [i32; 2],
}

impl Share {
    /// To side 0, when so much `room` is left to each. What a hit takes always outweighs what it
    /// makes a health pad worth more: `heals` stays under an hp for each that is missing.
    #[inline]
    pub fn with(&self, room: [i32; 2]) -> i32 {
        self.power + healed(self.heals[0], room[0]) - healed(self.heals[1], room[1])
    }
}
