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
//! - Where a solve is given what the places at its end are worth (`Places`, from the settled tables of
//!   the look ahead), that counts in the same way, by the tiles both are on and their waits, in the
//!   place of the power pads.
//!
//! What counts is set for a solve and the threads it runs on (`During`).

use crate::window::counts;
use std::cell::Cell;
use victris_engine::crossing::onepass::oneturn::Ends;
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::movemap::{wait_of, Wait};
use victris_engine::state::{Fighter, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, State};

/// What counts at the end of a solve.
#[derive(Clone, Copy)]
pub struct Counted<'a> {
    /// hundredths of an hp for a tick each still has to wait at the end (dash, frost, gun, push), and
    /// for a tick of power-up left
    pub left: [i32; 5],
    /// percent of what the pads count for
    pub pads: i32,
    /// parts of an hp all is rounded to
    pub unit: i32,
    /// what the places are worth then
    pub places: Option<&'a Places<'a>>,
}

impl Counted<'_> {
    pub const HP: Counted<'static> = Counted { left: [0; 5], pads: 0, unit: 1, places: None };
}

/// `Ends` as a solve looks it up.
pub struct Places<'a> {
    ends: &'a Ends<'a>,
    /// no two have the same
    id: u64,
    /// which fighter is the first of `ends`
    who: usize,
    /// by fighter of `ends`, tile and wait: its number in the list; `NOT`: not in it
    at: [Vec<u16>; 2],
    /// `ends.worth` in units
    worth: Vec<Vec<i32>>,
    /// when each of `ends.pads` is there next as the board stands
    stocked: Vec<i32>,
    unit: i32,
}

impl std::fmt::Debug for Places<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Places {}", self.id)
    }
}

const NOT: u16 = u16::MAX;
/// Room for the waits of the tables.
const WAITS: usize = 32;

impl<'a> Places<'a> {
    /// `ends`: of fighter `who` of `s`.
    pub fn new(ends: &'a Ends<'a>, s: &State, who: usize, unit: i32) -> Places<'a> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let at = ends.lists.each_ref().map(|l| {
            let mut at = vec![NOT; (l.iter().map(|x| x.0).max().unwrap_or(0) as usize + 1) * WAITS];
            l.iter().enumerate().for_each(|(k, x)| at[x.0 as usize * WAITS + x.1 as usize] = k as u16);
            at
        });
        let worth = ends.worth.iter().map(|l| l.iter().map(|v| (v * unit as f32).round() as i32).collect()).collect();
        let stocked = ends.pads.iter().map(|k| s.pads[*k].respawn_tick).collect();
        Places { ends, id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), who, at, worth, stocked, unit }
    }

    /// Which of the power pads nobody has taken since.
    fn there(&self, s: &State) -> usize {
        self.ends.pads.iter().zip(&self.stocked).enumerate().filter(|(_, (k, t))| s.pads[**k].available || s.pads[**k].respawn_tick == **t).fold(0, |a, (i, _)| a | 1 << i)
    }

    /// To the fighter that is at `a` against the one at `b`, each as `Pads::arrives` has it.
    #[inline]
    fn worth(&self, there: usize, a: &Arrives, b: &Arrives) -> i32 {
        let ours = a[WHO] as usize == self.who;
        let [p, q] = if ours { [a, b] } else { [b, a] }.map(|x| x[PLACE] as usize);
        let v = match [self.at[0].get(p), self.at[1].get(q)] {
            [Some(&i), Some(&j)] if i != NOT && j != NOT => self.worth[there][i as usize * self.ends.lists[1].len() + j as usize],
            // (pushed or stunned)
            _ => (self.ends.of(there, ((p / WAITS) as u16, (p % WAITS) as u8), ((q / WAITS) as u16, (q % WAITS) as u8)) * self.unit as f32).round() as i32,
        };
        if ours { v } else { -v }
    }
}

struct Now {
    left: Cell<[i32; 5]>,
    pads: Cell<i32>,
    unit: Cell<i32>,
    /// (only while `During` has it)
    places: Cell<*const Places<'static>>,
    on: Cell<bool>,
}

thread_local!(static NOW: Now = const { Now { left: Cell::new([0; 5]), pads: Cell::new(0), unit: Cell::new(1), places: Cell::new(std::ptr::null()), on: Cell::new(false) } });

/// What counts on this thread for as long as this is kept.
pub struct During<'a> {
    before: ([i32; 5], i32, i32, *const Places<'static>, bool),
    kept: std::marker::PhantomData<&'a Places<'a>>,
}

impl<'a> During<'a> {
    pub fn new(c: Counted<'a>) -> During<'a> {
        assert!((1..=100).contains(&c.unit), "an hp has 1 to 100 parts");
        let places = c.places.map_or(std::ptr::null(), |p| p as *const Places<'a> as *const Places<'static>);
        let on = c.pads != 0 || c.left != [0; 5] || c.places.is_some();
        let before = NOW.with(|n| (n.left.replace(c.left), n.pads.replace(c.pads), n.unit.replace(c.unit), n.places.replace(places), n.on.replace(on)));
        During { before, kept: std::marker::PhantomData }
    }
}

impl Drop for During<'_> {
    fn drop(&mut self) {
        let (left, pads, unit, places, on) = self.before;
        NOW.with(|n| { n.left.set(left); n.pads.set(pads); n.unit.set(unit); n.places.set(places); n.on.set(on) });
    }
}

/// What the places are worth in the solve that runs on this thread.
#[inline]
fn places<'a>() -> Option<&'a Places<'a>> {
    // SAFETY: only `During` sets it, and takes it back before what it points to can go.
    unsafe { (NOW.with(|n| n.places.get()) as *const Places<'a>).as_ref() }
}

#[inline]
fn left_of(what: usize) -> i32 {
    NOW.with(|n| n.left.get()[what])
}

#[inline]
fn pads_count() -> i32 {
    NOW.with(|n| n.pads.get())
}

/// What tells the places of one solve from those of another, and the power pads nobody has taken: a part of every key. None: the places don't count.
pub fn places_id(s: &State) -> Option<u64> {
    places().map(|p| p.id << 4 | p.there(s) as u64)
}

/// How long a fighter is still held.
pub fn held(s: &State, i: usize) -> i32 {
    wait_of(s, i).held
}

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
/// (The tables tell every wait apart.)
pub const DASH_SOON: i32 = 12;
/// Later than this at a pad is as good as never.
const NEVER: i32 = 99;

/// The settings as one list: all 0 when only hp count.
pub fn settings() -> [i32; 7] {
    std::array::from_fn(|i| match i {
        0..=4 => left_of(i),
        5 => pads_count(),
        _ if on() => unit(),
        _ => 0,
    })
}

/// Whether anything but the hp counts.
#[inline]
pub fn on() -> bool {
    NOW.with(|n| n.on.get())
}

/// What one hp is in the worths of a solve.
#[inline]
pub fn unit() -> i32 {
    NOW.with(|n| n.unit.get())
}

/// Hundredths of an hp in `unit`s.
#[inline]
fn round(v: i32) -> i32 {
    (v * unit() + 50).div_euclid(100)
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
    round(left_of(what) * (every - r as i32).max(0))
}

/// What a tick changes in what is left over at the end, to fighter `x`.
pub fn left_over(s: &State, st: &State, r: u32, x: usize) -> i32 {
    let c = NOW.with(|n| n.left.get());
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
    let [a, b] = [x, 1 - x].map(|i| pads.arrives(i, s.fighters[i].pos, wait_of(s, i)));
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

/// Ticks until a fighter is on each pad and can take it, then those until it is inside the zone, then which fighter it is and its place for `Places`.
pub type Arrives = [i32; MOST_PADS + 3];
const WHO: usize = MOST_PADS + 1;
const PLACE: usize = MOST_PADS + 2;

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
    /// of the power pads in `Places` those nobody has taken
    there: usize,
}

impl Pads {
    /// The pads of `s`, whose tick is the end.
    pub fn at_end(e: &Engine, s: &State) -> Pads {
        Pads::by(e, s, s.tick)
    }

    /// The pads as they are at the tick `end` if none is taken until then.
    pub fn by(e: &Engine, s: &State, end: i32) -> Pads {
        let mut v = Pads { n: 0, at: [[0, 0]; MOST_PADS], health: [false; MOST_PADS], wait: [NEVER; MOST_PADS], open: [SOON; MOST_PADS], much: pads_count(), center: e.map.center, radius: i32::MAX / 2, burns: 0, there: places().map_or(0, |p| p.there(s)) };
        if v.much == 0 {
            return v;
        }
        assert!(e.map.pads.len() <= MOST_PADS, "more than {MOST_PADS} pads");
        // (the tables have the power pads in them)
        let tables = places().is_some();
        for (p, q) in e.map.pads.iter().zip(&s.pads).filter(|x| !tables || x.0.kind == PadKind::Health) {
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
        if pads_count() == 0 || !closing(e, end) {
            return 0;
        }
        // (when it closes over each of the pads hangs on how far it is by then, and when it
        // closes in next)
        let z = &e.rules.zone;
        let next = z.interval - (end - z.start_tick).rem_euclid(z.interval);
        1 + (zone_radius_at(&e.rules, &e.map, end + 1) as u64) + ((next.min(SOON + 1) as u64) << 8)
    }

    /// When fighter `who` on `from` that waits so long for its next step and dash is at each pad.
    #[inline]
    pub fn arrives(&self, who: usize, from: P, wait: Wait) -> Arrives {
        let (step, dash) = (wait.step, wait.dash);
        let mut out = [NEVER; MOST_PADS + 3];
        out[WHO] = who as i32;
        if let Some(p) = places() {
            let (tile, wait) = p.ends.place(from, wait);
            out[PLACE] = (tile as usize * WAITS + wait as usize) as i32;
        }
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
        if let Some(p) = places() {
            v.power += p.worth(self.there, a, b);
        }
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
    let end = s.tick + r as i32;
    if end >= e.rules.max_ticks {
        return v;
    }
    let tables = places().is_some();
    v.any = tables;
    if pads_count() == 0 {
        return v;
    }
    let slow = closing(e, end);
    let last = if slow { zone_radius_at(&e.rules, &e.map, end + SOON) } else { i32::MAX };
    let most = e.rules.move_cooldown + e.rules.attacks.iter().map(|a| match a.kind { AttackKind::Area { slow, .. } => slow, _ => 0 }).max().unwrap_or(0);
    for (k, (p, q)) in e.map.pads.iter().zip(&s.pads).enumerate().filter(|x| !tables || x.1 .0.kind == PadKind::Health) {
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
