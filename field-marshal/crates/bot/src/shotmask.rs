//! What the shots in the air cost each move, laid on top of an answer solved without them.
//!
//! Positions are solved and stored with no shot in the air. The shots are laid on here: for each of a
//! fighter's 17 moves the least hp it loses to them over the next ticks, when it goes on as well as it
//! can after that move (steps, a dash, waiting), less what it would lose without the shots.
//!
//!     let air = Air::new(&engine, &state, 7);     // once a position: the tiles by tick of both sides' shots
//!     let cost = air.costs(seat);                 // [i32; 17] hp: stay, 8 steps, 8 dashes
//!     let hp = cost[slot(&turn)];                 // of any turn, whatever it attacks with
//!
//! The turn to play has the least (hp it gives up in the stored answer + its cost). Inside a search the
//! same `Air` serves every position below: `costs_of(seat, &feet, other's tile, ticks gone, shots used up)`,
//! and a shot fired on the way is added with `fire`.
//!
//! The other fighter is taken to stand still: what it can do is in the stored answer. Frost about to
//! land, the zone and health pads are in the stored answer too; they are looked at here only for what
//! dodging makes of them (a dodge into the frost costs what the frost takes). Dying costs `DYING` more.
//! A shot is used up by its first hit.
//!
//! Sets of tiles are rows of bits, so one tick of every way to go on is a few shifts.

use crate::flight::{flown, Rays};
use std::sync::Mutex;
use victris_engine::geom::{chebyshev, DIR_VEC, P};
use victris_engine::map::{MapData, PadKind};
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, Projectile, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::{Engine, State};

/// What dying costs on top of the hp it takes, as a kill counts in the solver.
pub const DYING: i32 = 130;
/// Most ticks a mask can look ahead: a fighter goes no farther than `FAR` tiles in them.
pub const TICKS: usize = 9;
const FAR: i32 = 7;
/// Rows of a set, enough for `FAR` tiles up and down, and rows kept for a map (`FAR` + 1 empty ones around it).
const ROWS: usize = 16;
const EDGE: i32 = 8;
const ALL: usize = 32 + 2 * EDGE as usize;

/// Which of the 17 costs a turn has: 0 stay, 1 to 8 a step, 9 to 16 a dash.
pub fn slot(t: &RawTurn) -> usize {
    match (t.mv, t.dash) {
        (DirIn::None, DirIn::Dir(d)) => 9 + d as usize,
        (DirIn::Dir(d), DirIn::None) => 1 + d as usize,
        _ => 0,
    }
}

/// What the shots in the air of `s` cost fighter `x`'s 17 moves over the next `ticks` ticks (`slot`).
pub fn costs(e: &Engine, s: &State, x: usize, ticks: u32) -> [i32; 17] {
    if s.projectiles().iter().all(|p| p.owner as usize == x) {
        return [0; 17];
    }
    Air::new(e, s, ticks).costs(x)
}

/// The least and the most hp that the other's shots in the air alone can take from fighter `x` after each of its moves (`slot`),
/// wherever it goes then, whatever the other does. None: they can kill it.
pub fn bounds(e: &Engine, s: &State, x: usize, ticks: u32) -> Option<([i32; 17], [i32; 17])> {
    if s.projectiles().iter().all(|p| p.owner as usize == x) {
        return Some(([0; 17], [0; 17]));
    }
    let mut air = Air::empty(e, s, ticks);
    // (no frost, zone or pads: only the shots)
    air.outside = vec![None; ticks as usize];
    for p in s.projectiles() {
        air.fire(p, 0);
    }
    let most = air.most(x);
    let (me, other) = (&s.fighters[x], &s.fighters[1 - x]);
    if most.iter().max() >= Some(&me.hp) {
        return None;
    }
    // (a push can take it out of a shot's way)
    let pushes = e.rules.attacks.iter().zip(&other.cd_attack).any(|(a, cd)| a.is_burst() && *cd < ticks as i32) && chebyshev(me.pos, other.pos) <= 2 * FAR;
    let far = [-2 * EDGE, -2 * EDGE];
    Some((if pushes { [0; 17] } else { air.costs_of(x, &Feet::of(s, x), far, 0, 0) }, most))
}

/// The same with frost in the air counted too, what it takes and how it slows: for an answer solved with neither.
pub fn costs_with_frost(e: &Engine, s: &State, x: usize, ticks: u32) -> [i32; 17] {
    let mut bare = *s;
    (bare.n_projectiles, bare.n_areas) = (0, 0);
    let (mut air, mut calm) = (Air::empty(e, s, ticks), Air::empty(e, &bare, ticks));
    air.frost = true;
    for p in s.projectiles() {
        air.fire(p, 0);
    }
    if air.outside.is_empty() {
        air.beside();
    }
    calm.beside();
    if air.slow[x].is_empty() && !air.harms.iter().any(|h| h.of == x) {
        return [0; 17];
    }
    let (feet, other) = (Feet::of(s, x), s.fighters[1 - x].pos);
    Walk::new(&air, x, &feet, other, 0, 0).costs(Some(&Walk::new(&calm, x, &feet, other, 0, 0)))
}

/// Tiles of the rows around a fighter, a bit each.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(align(64))]
struct Set([u32; ROWS]);

impl Set {
    const NONE: Set = Set([0; ROWS]);
    #[inline(always)]
    fn with(&self, o: &Set, f: impl Fn(u32, u32) -> u32) -> Set {
        let mut r = [0; ROWS];
        for i in 0..ROWS {
            r[i] = f(self.0[i], o.0[i]);
        }
        Set(r)
    }
    #[inline(always)]
    fn and(&self, o: &Set) -> Set {
        self.with(o, |a, b| a & b)
    }
    #[inline(always)]
    fn or(&self, o: &Set) -> Set {
        self.with(o, |a, b| a | b)
    }
    #[inline(always)]
    fn less(&self, o: &Set) -> Set {
        self.with(o, |a, b| a & !b)
    }
    #[inline(always)]
    fn none(&self) -> bool {
        self.0.iter().fold(0, |a, v| a | v) == 0
    }
    /// Every tile moved by `d` (never off the rows, nor off the map: a wall or `Set::and` sees to that).
    #[inline(always)]
    fn moved(&self, d: P) -> Set {
        let mut r = [0; ROWS + 2];
        for i in 0..ROWS {
            r[(i as i32 + 1 + d[1]) as usize] = match d[0] {
                0 => self.0[i],
                1 => self.0[i] << 1,
                _ => self.0[i] >> 1,
            };
        }
        let mut s = [0; ROWS];
        s.copy_from_slice(&r[1..ROWS + 1]);
        Set(s)
    }
}

/// Tiles of a whole map.
#[derive(Clone, Copy)]
struct Tiles([u32; ALL]);

impl Tiles {
    const NONE: Tiles = Tiles([0; ALL]);
    fn add(&mut self, p: P) {
        self.0[(p[1] + EDGE) as usize] |= 1 << p[0];
    }
    fn has(&self, p: P) -> bool {
        self.0[(p[1] + EDGE) as usize] >> p[0] & 1 != 0
    }
    fn none(&self) -> bool {
        self.0.iter().all(|r| *r == 0)
    }
    /// The rows from `top` on.
    #[inline(always)]
    fn around(&self, top: i32) -> Set {
        let from = (top + EDGE) as usize;
        Set(self.0[from..from + ROWS].try_into().unwrap())
    }
}

/// What a map lets a fighter do, made once.
struct Ground {
    /// by direction, the tiles a step that way can be taken from
    open: [Tiles; 8],
    floor: Tiles,
}

fn ground(map: &MapData) -> &'static Ground {
    static KEPT: Mutex<Vec<(String, u64, &'static Ground)>> = Mutex::new(Vec::new());
    // (the walls too: a map of the same name can be another)
    let walls = map.floor_tiles().fold(0u64, |h, p| (h ^ (p[1] * 64 + p[0]) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23));
    let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(k) = kept.iter().find(|k| k.0 == map.name && k.1 == walls) {
        return k.2;
    }
    let mut g = Ground { open: [Tiles::NONE; 8], floor: Tiles::NONE };
    for p in map.floor_tiles() {
        g.floor.add(p);
        for d in (0..8).filter(|d| !map.step_blocked(p, *d)) {
            g.open[d as usize].add(p);
        }
    }
    let g: &'static Ground = Box::leak(Box::new(g));
    kept.push((map.name.clone(), walls, g));
    g
}

/// Something that takes hp off fighter `of` when it stands there in time: a shot (once), or a frost.
struct Harm {
    of: usize,
    shot: bool,
    by_tick: [Tiles; TICKS],
    takes: [i32; TICKS],
}

/// How a fighter stands: its tile, the ticks until it can step and until it can dash, its hp, and for how
/// long it has been outside the zone.
#[derive(Clone, Copy, Debug)]
pub struct Feet {
    pub pos: P,
    pub step: i32,
    pub dash: i32,
    pub hp: i32,
    pub outside: i32,
}

impl Feet {
    pub fn of(s: &State, x: usize) -> Feet {
        let f = &s.fighters[x];
        let busy = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).max(1) };
        Feet { pos: f.pos, step: f.cd_move.max(busy), dash: f.cd_dash.max(busy), hp: f.hp, outside: f.ticks_outside }
    }
}

/// The shots in the air of a position, and what else dodging them can run into.
pub struct Air<'a> {
    e: &'a Engine,
    s: &'a State,
    ground: &'static Ground,
    rays: Option<&'static Rays>,
    ticks: usize,
    harms: Vec<Harm>,
    /// the tiles where the other's frost slows a step, by fighter and tick
    slow: [Vec<(usize, Tiles)>; 2],
    /// by tick, when any
    outside: Vec<Option<Tiles>>,
    /// health pads: their tile, and from which tick there is something on them
    pads: Vec<(P, i32)>,
    /// frost is laid on as the shots are, and not taken to be in the answer (`costs_with_frost`)
    frost: bool,
}

/// The ways of a fighter that lost the same hp and used the same things up: its tiles by the ticks until
/// it can step (0 to 3), and by whether it has dashed.
#[derive(Clone, Copy)]
struct Ways {
    lost: i32,
    used: u32,
    at: [[Set; 2]; 4],
}

impl Ways {
    fn new(lost: i32, used: u32) -> Ways {
        Ways { lost, used, at: [[Set::NONE; 2]; 4] }
    }
    fn none(&self) -> bool {
        self.at.iter().flatten().all(Set::none)
    }
}

impl<'a> Air<'a> {
    /// `ticks`: how far the answer it is laid on looks ahead (1 to `TICKS`).
    pub fn new(e: &'a Engine, s: &'a State, ticks: u32) -> Air<'a> {
        let mut air = Air::empty(e, s, ticks);
        for p in s.projectiles() {
            air.fire(p, 0);
        }
        air
    }

    fn empty(e: &'a Engine, s: &'a State, ticks: u32) -> Air<'a> {
        assert!((1..=TICKS).contains(&(ticks as usize)) && e.map.w <= 32 && e.map.h <= 32, "shotmask: {ticks} ticks on {}", e.map.name);
        let ticks = ticks as usize;
        let speed = s.projectiles().first().map_or(0, |p| p.speed);
        Air { e, s, ground: ground(&e.map), rays: if speed > 0 { Rays::of(speed) } else { None }, ticks, harms: Vec::new(), slow: Default::default(), outside: Vec::new(), pads: Vec::new(), frost: false }
    }

    /// Whether a shot is in the air that can hit fighter `x`.
    pub fn any(&self, x: usize) -> bool {
        self.harms.iter().any(|h| h.shot && h.of == x)
    }

    /// Adds a shot that flies for the first time in tick `from` (0: the first): its number, for what is used up.
    pub fn fire(&mut self, p: &Projectile, from: usize) -> u32 {
        let of = 1 - p.owner as usize;
        let mut h = Harm { of, shot: true, by_tick: [Tiles::NONE; TICKS], takes: [0; TICKS] };
        for (k, takes) in h.takes.iter_mut().enumerate() {
            *takes = self.takes(1 - of, p.damage, k);
        }
        if from < self.ticks {
            flown(self.rays.filter(|_| p.speed > 0), &self.e.map, p, (self.ticks - from) as i32, |k, t| h.by_tick[from + k as usize].add(t));
        }
        let first = self.harms.iter().take_while(|h| h.shot).count();
        self.harms.insert(first, h);
        // (the rest is looked at once, and only when there is a shot)
        if self.outside.is_empty() {
            self.beside();
        }
        first as u32
    }

    /// The tiles fighter `x` is hit on by a shot in tick `k`: an answer that leads over none of them in its
    /// tick stands as it is.
    pub fn hit(&self, x: usize, k: usize, p: P) -> bool {
        self.harms.iter().any(|h| h.shot && h.of == x && h.by_tick[k].has(p))
    }

    fn takes(&self, by: usize, damage: i32, k: usize) -> i32 {
        let hp = (damage - self.e.rules.armor).max(0);
        let (f, tick) = (&self.s.fighters[by], self.s.tick + k as i32);
        // (one that stands where a power-up is to come has it from then on)
        let comes = || self.e.map.pads.iter().zip(&self.s.pads).any(|(d, p)| d.kind == PadKind::Power && d.pos == f.pos && (p.available || p.respawn_tick <= tick));
        match self.e.rules.pickups.as_ref().and_then(|p| p.power) {
            Some(p) if f.power_until != NO_BUFF && f.power_until >= tick || comes() => (hp as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
            _ => hp,
        }
    }

    /// Frost, zone and health pads.
    fn beside(&mut self) {
        let (e, s) = (self.e, self.s);
        self.outside = vec![None; self.ticks];
        for a in s.areas() {
            let of = 1 - a.owner as usize;
            let mut on = Tiles::NONE;
            for y in a.pos[1] - a.radius..=a.pos[1] + a.radius {
                for x in a.pos[0] - a.radius..=a.pos[0] + a.radius {
                    if e.map.in_blast(a.pos, a.radius, [x, y]) {
                        on.add([x, y]);
                    }
                }
            }
            let lands = (a.explodes_tick - s.tick) as usize;
            if a.explodes_tick >= s.tick && lands < self.ticks {
                let mut h = Harm { of, shot: self.frost, by_tick: [Tiles::NONE; TICKS], takes: [0; TICKS] };
                (h.by_tick[lands], h.takes[lands]) = (on, self.takes(1 - of, a.damage, lands));
                self.harms.push(h);
            }
            if a.slow > 0 {
                for k in (0..self.ticks).filter(|k| (a.launched_tick + 1..=a.explodes_tick).contains(&(s.tick + *k as i32))) {
                    self.slow[of].push((k, on));
                }
            }
        }
        for k in 0..self.ticks {
            let r = if k == 0 { s.zone_radius } else { zone_radius_at(&e.rules, &e.map, s.tick + k as i32 - 1) };
            let ([cx, cy], mut on) = (e.map.center, self.ground.floor);
            let far = [cx, e.map.w - 1 - cx, cy, e.map.h - 1 - cy].into_iter().max().unwrap();
            if r < far {
                let inside = (cx - r..=cx + r).filter(|x| (0..32).contains(x)).fold(0u32, |a, x| a | 1 << x);
                for y in (cy - r).max(0)..=(cy + r).min(31) {
                    on.0[(y + EDGE) as usize] &= !inside;
                }
                self.outside[k] = Some(on).filter(|on| !on.none());
            }
        }
        if e.rules.pickups.as_ref().is_some_and(|p| p.health.is_some()) {
            for (def, pad) in e.map.pads.iter().zip(&s.pads).filter(|(d, _)| d.kind == PadKind::Health) {
                let from = if pad.available { 0 } else { (pad.respawn_tick - s.tick).max(0) };
                if from < self.ticks as i32 {
                    self.pads.push((def.pos, from));
                }
            }
        }
    }

    /// The most the shots can take from fighter `x` after each move: every shot that comes over a tile it can be on by then.
    fn most(&self, x: usize) -> [i32; 17] {
        let (r, me, other) = (&self.e.rules, &self.s.fighters[x], &self.s.fighters[1 - x]);
        let push = r.attacks.iter().zip(&other.cd_attack).find_map(|(a, cd)| match a.kind {
            AttackKind::Burst { push } => Some((push, *cd)),
            _ => None,
        });
        // how far it can be from where the first move took it, `k` ticks later
        let gone = |k: i32, dashed: bool| {
            let steps = (k + (r.move_cooldown - 2).max(0)) / (r.move_cooldown - 1).max(1);
            let dash = if !dashed && k > 0 && me.cd_dash <= k { r.dash_distance } else { 0 };
            steps + dash + push.filter(|p| p.1 <= k).map_or(0, |p| p.0)
        };
        let power = r.pickups.as_ref().and_then(|p| p.power).map_or((1, 1), |p| (p.mul_num as i64, p.mul_den as i64));
        std::array::from_fn(|m| {
            let (dir, far) = if m == 0 { ([0, 0], 0) } else { (DIR_VEC[(m - 1) % 8], if m < 9 { 1 } else { r.dash_distance }) };
            let tile = |i: i32| [me.pos[0] + dir[0] * i, me.pos[1] + dir[1] * i];
            // (a dash can end early, a step fail only where the other can stand by then or at a wall)
            let free = m > 0 && m < 9 && !self.e.map.step_blocked(me.pos, m as u8 - 1) && chebyshev(other.pos, tile(1)) > 1 + r.dash_distance;
            let from = if free { 1 } else { 0 };
            let hits = |h: &Harm, k: usize| {
                let go = gone(k as i32, m > 8);
                (from..=far).any(|i| {
                    let c = tile(i);
                    (c[1] - go..=c[1] + go).any(|y| (0..32).contains(&y) && (c[0] - go..=c[0] + go).any(|x| (0..32).contains(&x) && h.by_tick[k].has([x, y])))
                })
            };
            let of = |h: &Harm| (0..self.ticks).filter(|k| hits(h, *k)).map(|k| h.takes[k]).max().unwrap_or(0);
            // (as if the other had its power-up, where there is one)
            let all: i64 = self.harms.iter().filter(|h| h.shot && h.of == x).map(|h| of(h) as i64).sum();
            (all * power.0 + power.1 - 1).div_euclid(power.1) as i32
        })
    }

    /// What each of fighter `x`'s 17 moves costs it in hp because of the other's shots in the air (`slot`).
    /// A move it cannot make costs what staying does.
    pub fn costs(&self, x: usize) -> [i32; 17] {
        self.costs_of(x, &Feet::of(self.s, x), self.s.fighters[1 - x].pos, 0, 0)
    }

    /// The same for a fighter that stands like `feet` when `gone` ticks have passed, the other on `other`, and
    /// the shots of `used` (a bit each, by `fire`'s number: the shots of the position in their order) used up.
    pub fn costs_of(&self, x: usize, feet: &Feet, other: P, gone: usize, used: u32) -> [i32; 17] {
        if gone >= self.ticks || !self.harms.iter().enumerate().any(|(j, h)| h.shot && h.of == x && used >> j & 1 == 0) {
            return [0; 17];
        }
        Walk::new(self, x, feet, other, gone, used).costs(None)
    }
}

/// By tick, by the ticks until a step and by whether it has dashed: see `Walk::safe`.
type Safe = [[[Set; 2]; 4]; TICKS + 1];

/// `Ways::used`: the shots by their number, then the health pads.
const PADS: u32 = 24;

/// One fighter's ways through the ticks.
struct Walk<'a> {
    air: &'a Air<'a>,
    feet: Feet,
    gone: usize,
    top: i32,
    /// by direction, from where a step can be taken with the other where it is
    open: [Set; 8],
    /// by tick, where a step is slowed
    slow: [Set; TICKS],
    /// ticks until the next step after one, as the next tick begins: as usual, and slowed
    wait: [usize; 2],
    /// what can happen to it on the way: harms, the ground outside the zone by tick, health pads
    harms: Vec<(u32, bool, [Set; TICKS], &'a [i32; TICKS])>,
    outside: [Set; TICKS],
    pads: Vec<(u32, i32, Set)>,
}

impl<'a> Walk<'a> {
    fn new(air: &'a Air<'a>, x: usize, feet: &Feet, other: P, gone: usize, used: u32) -> Walk<'a> {
        let top = feet.pos[1] - FAR;
        let rules = &air.e.rules;
        let mut open = air.ground.open.map(|t| t.around(top));
        for (d, v) in DIR_VEC.iter().enumerate() {
            let (c, r) = (other[0] - v[0], other[1] - v[1] - top);
            if (0..ROWS as i32).contains(&r) && (0..32).contains(&c) {
                open[d].0[r as usize] &= !(1 << c);
            }
        }
        let mut slow = [Set::NONE; TICKS];
        air.slow[x].iter().for_each(|(k, on)| slow[*k] = slow[*k].or(&on.around(top)));
        let more = air.s.areas().iter().map(|a| a.slow).max().unwrap_or(0);
        let wait = [0, more].map(|m| (rules.move_cooldown + m - 1).clamp(0, 3) as usize);
        let mut w = Walk { air, feet: *feet, gone, top, open, slow, wait, harms: Vec::new(), outside: [Set::NONE; TICKS], pads: Vec::new() };
        // no farther from where it stands than a dash and a step every second tick
        let far = |k: usize| rules.dash_distance + ((k - gone) as i32 - feet.step.max(0)).max(-2).div_euclid(rules.move_cooldown.max(1)) + 1;
        let about = |k: usize| {
            let (n, mut on) = (far(k), Set::NONE);
            let (from, to) = ((feet.pos[0] - n).max(0), (feet.pos[0] + n).min(31));
            let row = (u32::MAX >> (31 - to)) & (u32::MAX << from);
            on.0[(FAR - n).max(0) as usize..=(FAR + n).min(ROWS as i32 - 1) as usize].fill(row);
            on
        };
        let near: [Set; TICKS] = std::array::from_fn(|k| if k < gone || k >= air.ticks { Set::NONE } else { about(k) });
        for (j, h) in air.harms.iter().enumerate().filter(|(j, h)| h.of == x && !(h.shot && used >> j & 1 != 0)) {
            let on: [Set; TICKS] = std::array::from_fn(|k| h.by_tick[k].around(top).and(&near[k]));
            if on.iter().any(|v| !v.none()) {
                w.harms.push((1 << j, h.shot, on, &h.takes));
            }
        }
        for (k, on) in air.outside.iter().enumerate() {
            if let Some(on) = on {
                w.outside[k] = on.around(top).and(&near[k]);
            }
        }
        for (j, (p, from)) in air.pads.iter().enumerate().filter(|(_, (p, _))| *p != other) {
            if chebyshev(*p, feet.pos) <= far(air.ticks - 1).min(FAR) {
                w.pads.push((1 << (PADS + j as u32), *from, w.tile(*p)));
            }
        }
        if feet.hp < rules.max_hp && !w.pads.is_empty() && w.harms.iter().any(|h| h.1) {
            // (only those it can truly get to in time)
            let (mut at, mut got) = (w.start(), 0);
            for k in gone..air.ticks {
                let mut over = w.tile(feet.pos);
                let (a, b) = (w.walks(&at, k, None), w.dashes(&at, k, &mut over));
                for (v, (a, b)) in at.at.iter_mut().flatten().zip(a.at.iter().flatten().zip(b.at.iter().flatten())) {
                    *v = a.or(b);
                    over = over.or(v);
                }
                got |= w.pads.iter().filter(|p| p.1 <= k as i32 && !p.2.and(&over).none()).fold(0, |a, p| a | p.0);
            }
            w.pads.retain(|p| got & p.0 != 0);
        }
        w
    }

    fn start(&self) -> Ways {
        let mut at = Ways::new(0, 0);
        at.at[self.feet.step.clamp(0, 3) as usize][0] = self.tile(self.feet.pos);
        at
    }

    fn tile(&self, p: P) -> Set {
        let mut on = Set::NONE;
        on.0[(p[1] - self.top) as usize] = 1 << p[0];
        on
    }

    /// Tick `k` for those that wait or step (`only`: the direction all of them step in).
    #[inline]
    fn walks(&self, w: &Ways, k: usize, only: Option<usize>) -> Ways {
        let mut to = Ways::new(w.lost, w.used);
        for d in 0..2 {
            if only.is_none() {
                for r in 0..4usize {
                    to.at[r.saturating_sub(1)][d] = to.at[r.saturating_sub(1)][d].or(&w.at[r][d]);
                }
            }
            let from = w.at[0][d];
            if from.none() {
                continue;
            }
            let (late, now) = (from.and(&self.slow[k]), from.less(&self.slow[k]));
            for (from, wait) in [(now, self.wait[0]), (late, self.wait[1])].iter().filter(|(from, _)| !from.none()) {
                for v in only.map_or(0..8, |v| v..v + 1) {
                    to.at[*wait][d] = to.at[*wait][d].or(&from.and(&self.open[v]).moved(DIR_VEC[v]));
                }
            }
        }
        to
    }

    /// Whether it can dash in tick `k`, not having dashed before.
    fn springs(&self, k: usize) -> bool {
        (k - self.gone) as i32 >= self.feet.dash
    }

    /// The ticks until a step, after a dash with `r` of them left.
    fn landed(&self, r: usize) -> usize {
        r.saturating_sub(1).max(self.air.e.rules.dash_recovery as usize).min(3)
    }

    /// Tick `k` for those that dash; `over`: the tiles they pass, too.
    #[inline]
    fn dashes(&self, w: &Ways, k: usize, over: &mut Set) -> Ways {
        let mut to = Ways::new(w.lost, w.used);
        if self.springs(k) {
            let mut from = [Set::NONE; 4];
            (0..4).for_each(|r| from[self.landed(r)] = from[self.landed(r)].or(&w.at[r][0]));
            for (r, from) in from.iter().enumerate().filter(|(_, f)| !f.none()) {
                for v in 0..8 {
                    let mut at = *from;
                    for _ in 0..self.air.e.rules.dash_distance {
                        at = at.less(&self.open[v]).or(&at.and(&self.open[v]).moved(DIR_VEC[v]));
                        *over = over.or(&at);
                    }
                    to.at[r][1] = to.at[r][1].or(&at);
                }
            }
        }
        to
    }

    /// `dashes` where a health pad may lie on the way.
    fn dashes_over_pads(&self, w: &Ways, k: usize, only: Option<usize>, out: &mut Vec<Ways>) {
        if !self.springs(k) {
            return;
        }
        for v in only.map_or(0..8, |v| v..v + 1) {
            let mut parts = vec![Ways::new(w.lost, w.used)];
            (0..4).for_each(|r| parts[0].at[self.landed(r)][1] = parts[0].at[self.landed(r)][1].or(&w.at[r][0]));
            for _ in 0..self.air.e.rules.dash_distance {
                for at in parts.iter_mut().flat_map(|p| p.at.iter_mut().flatten()) {
                    *at = at.less(&self.open[v]).or(&at.and(&self.open[v]).moved(DIR_VEC[v]));
                }
                self.heal(&mut parts, k);
            }
            out.extend(parts.into_iter().filter(|p| !p.none()));
        }
    }

    /// Those of `parts` on a health pad with something on it take it.
    fn heal(&self, parts: &mut Vec<Ways>, k: usize) {
        let rules = &self.air.e.rules;
        let Some(amount) = rules.pickups.as_ref().and_then(|p| p.health).map(|h| h.amount) else { return };
        for (bit, _, on) in self.pads.iter().filter(|p| p.1 <= k as i32) {
            for i in 0..parts.len() {
                if parts[i].used & bit != 0 {
                    continue;
                }
                let hp = (self.feet.hp - parts[i].lost + amount).min(rules.max_hp);
                if let Some(q) = split(&mut parts[i], on, self.feet.hp - hp, *bit) {
                    parts.push(q);
                }
            }
        }
    }

    /// Tick `k`: every way on (`only`: with this move) from `ways`, `shots` or not. `least`: the least hp a
    /// way loses that ends in death.
    fn tick(&self, ways: &[Ways], k: usize, only: Option<usize>, shots: bool, least: &mut i32) -> Vec<Ways> {
        let mut next: Vec<Ways> = Vec::with_capacity(8);
        for w in ways {
            let mut parts = vec![*w];
            self.heal(&mut parts, k);
            for w in &parts {
                let mut stand = Vec::with_capacity(4);
                let mut dash = Vec::new();
                match only {
                    None => {
                        stand.push(self.walks(w, k, None));
                        if self.pads.is_empty() { dash.push(self.dashes(w, k, &mut Set::NONE.clone())) } else { self.dashes_over_pads(w, k, None, &mut dash) }
                    }
                    Some(0) => stand.push(self.stays(w)),
                    Some(m @ 1..=8) => {
                        let to = self.walks(w, k, Some(m - 1));
                        stand.push(if to.none() { self.stopped(w, k, m - 1) } else { to });
                    }
                    Some(m) => {
                        if self.springs(k) { self.dashes_over_pads(w, k, Some(m - 9), &mut dash) } else { stand.push(self.stays(w)) }
                    }
                }
                self.heal(&mut stand, k);
                for (bit, shot, on, takes) in self.harms.iter().filter(|h| (shots || !h.1) && !h.2[k].none()) {
                    for i in 0..stand.len() {
                        if *shot && stand[i].used & bit != 0 {
                            continue;
                        }
                        let lost = stand[i].lost + takes[k];
                        if let Some(q) = split(&mut stand[i], &on[k], lost, if *shot { *bit } else { 0 }) {
                            stand.push(q);
                        }
                    }
                }
                stand.append(&mut dash);
                if !self.outside[k].none() {
                    let z = &self.air.e.rules.zone;
                    let long = if self.feet.outside > 0 { self.feet.outside + (k - self.gone) as i32 } else { 0 };
                    for i in 0..stand.len() {
                        let lost = stand[i].lost + z.damage_base + z.damage_step * long.div_euclid(z.damage_step_ticks);
                        if let Some(q) = split(&mut stand[i], &self.outside[k], lost, 0) {
                            stand.push(q);
                        }
                    }
                }
                for w in stand.iter().filter(|w| !w.none()) {
                    if w.lost >= self.feet.hp {
                        *least = (*least).min(self.feet.hp + DYING);
                    } else if let Some(o) = next.iter_mut().find(|o| o.lost == w.lost && o.used == w.used) {
                        o.at.iter_mut().flatten().zip(w.at.iter().flatten()).for_each(|(a, b)| *a = a.or(b));
                    } else {
                        next.push(*w);
                    }
                }
            }
        }
        // a way that lost no less, with no shot more used up and no pad less, is no better
        if next.len() > 1 {
            next.sort_unstable_by_key(|w| w.lost);
            let (shots, pads) = ((1 << PADS) - 1, !((1u32 << PADS) - 1));
            for j in 1..next.len() {
                let (before, w) = next.split_at_mut(j);
                let (used, w) = (w[0].used, &mut w[0]);
                for b in before.iter().filter(|b| used & shots & !b.used == 0 && b.used & pads & !used == 0) {
                    w.at.iter_mut().flatten().zip(b.at.iter().flatten()).for_each(|(a, b)| *a = a.less(b));
                }
            }
            next.retain(|w| !w.none());
        }
        next
    }

    fn stays(&self, w: &Ways) -> Ways {
        let mut to = Ways::new(w.lost, w.used);
        for d in 0..2 {
            for r in 0..4usize {
                to.at[r.saturating_sub(1)][d] = to.at[r.saturating_sub(1)][d].or(&w.at[r][d]);
            }
        }
        to
    }

    /// A step that goes nowhere: against a wall it is none, against the other fighter it is spent.
    fn stopped(&self, w: &Ways, k: usize, d: usize) -> Ways {
        if self.feet.step > 0 || self.air.ground.open[d].around(self.top).and(&self.tile(self.feet.pos)).none() {
            return self.stays(w);
        }
        let mut to = Ways::new(w.lost, w.used);
        let slowed = !w.at[0][0].and(&self.slow[k]).none();
        to.at[self.wait[slowed as usize]] = w.at[0];
        to
    }

    /// The least a fighter loses that goes on from `ways`, when tick `k` begins; `least`: what one way is known to lose.
    fn least(&self, mut ways: Vec<Ways>, k: usize, shots: bool, safe: &Safe, mut least: i32) -> i32 {
        let rules = &self.air.e.rules;
        let heals = rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        // the least a way can still come to: with every pad it has not had
        let at_best = |w: &Ways| {
            let pads = self.pads.iter().filter(|p| w.used & p.0 == 0).count() as i32;
            (w.lost - pads * heals).max(if pads > 0 { self.feet.hp - rules.max_hp } else { i32::MIN })
        };
        for k in k..self.air.ticks {
            // (nothing more is lost where it can keep out of everything)
            for w in &ways {
                if w.lost < least && w.at.iter().flatten().zip(safe[k].iter().flatten()).any(|(a, b)| !a.and(b).none()) {
                    least = w.lost;
                }
            }
            ways.retain(|w| at_best(w) < least);
            if ways.is_empty() {
                return least;
            }
            ways = self.tick(&ways, k, None, shots, &mut least);
        }
        ways.iter().map(|w| w.lost).min().unwrap_or(i32::MAX).min(least)
    }

    /// By the ticks until a step and whether it has dashed, the tiles where a fighter can still keep out of
    /// everything that takes hp from tick `from` on.
    fn safe(&self, from: usize) -> Safe {
        let mut all = [[[Set([!0; ROWS]); 2]; 4]; TICKS + 1];
        let mut safe = all[TICKS];
        for k in (from..self.air.ticks).rev() {
            let danger = self.harms.iter().fold(self.outside[k], |a, h| a.or(&h.2[k]));
            // (one that dashes is out of reach of all but the zone)
            let zone = &self.outside[k];
            let mut now = [[Set::NONE; 2]; 4];
            for d in 0..2 {
                for r in 0..4usize {
                    now[r][d] = safe[r.saturating_sub(1)][d].less(&danger);
                }
                let to = self.wait.map(|w| safe[w][d].less(&danger));
                let slowed = !self.slow[k].none();
                for v in 0..8 {
                    let back = [-DIR_VEC[v][0], -DIR_VEC[v][1]];
                    let mut on = to[0].moved(back);
                    if slowed {
                        on = on.less(&self.slow[k]).or(&to[1].moved(back).and(&self.slow[k]));
                    }
                    now[0][d] = now[0][d].or(&on.and(&self.open[v]));
                }
            }
            if self.springs(k) {
                // (three of the four waits come to the same)
                let mut had: [Option<Set>; 4] = [None; 4];
                for r in 0..4 {
                    let l = self.landed(r);
                    let on = *had[l].get_or_insert_with(|| {
                        (0..8).fold(Set::NONE, |all, v| {
                            let back = [-DIR_VEC[v][0], -DIR_VEC[v][1]];
                            all.or(&(0..self.air.e.rules.dash_distance).fold(safe[l][1].less(zone), |to, _| to.less(&self.open[v]).or(&to.moved(back).and(&self.open[v]))))
                        })
                    });
                    now[r][0] = now[r][0].or(&on);
                }
            }
            safe = now;
            all[k] = now;
        }
        all
    }

    /// Whether the fighter loses nothing in tick `gone` with move `m`, and can keep out of everything after it.
    fn clear(&self, m: usize, safe: &Safe) -> bool {
        let (f, has) = (&self.feet, |on: &Set, p: P| on.0[(p[1] - self.top) as usize] >> p[0] & 1 != 0);
        let k = self.gone;
        let r = f.step.clamp(0, 3) as usize;
        let (mut p, mut wait, mut dashed) = (f.pos, r.saturating_sub(1), false);
        match m {
            1..=8 if f.step <= 0 => {
                if has(&self.open[m - 1], p) {
                    wait = self.wait[has(&self.slow[k], p) as usize];
                    p = [p[0] + DIR_VEC[m - 1][0], p[1] + DIR_VEC[m - 1][1]];
                } else if self.air.ground.open[m - 1].has(p) {
                    // (the other is in the way: the step is spent)
                    wait = self.wait[has(&self.slow[k], p) as usize];
                }
            }
            9.. if self.springs(k) => {
                (wait, dashed) = (self.landed(r), true);
                for _ in 0..self.air.e.rules.dash_distance {
                    if has(&self.open[m - 9], p) {
                        p = [p[0] + DIR_VEC[m - 9][0], p[1] + DIR_VEC[m - 9][1]];
                    }
                }
            }
            _ => {}
        }
        !has(&self.outside[k], p) && (dashed || self.harms.iter().all(|h| !has(&h.2[k], p))) && has(&safe[k + 1][wait][dashed as usize], p)
    }

    /// `calm`: the same fighter with nothing in the air, where what is laid on is more than the shots.
    fn costs(&self, calm: Option<&Walk>) -> [i32; 17] {
        let mut costs = [0; 17];
        if calm.is_none() && !self.harms.iter().any(|h| h.1) {
            return costs;
        }
        let calm = calm.unwrap_or(self);
        // where it can keep out of everything there is nothing to pay (but for a health pad it might have got)
        let k = self.gone;
        let whole = self.pads.is_empty() && calm.pads.is_empty() || self.feet.hp >= self.air.e.rules.max_hp;
        let safe = self.safe(k + 1);
        let start = [self.start()];
        let beside = !calm.pads.is_empty() || calm.harms.iter().any(|h| !h.1) || calm.outside.iter().any(|on| !on.none());
        for m in 0..17 {
            if whole && self.clear(m, &safe) {
                continue;
            }
            // (a move it is not ready for is none)
            if (1..=8).contains(&m) && self.feet.step > 0 || m > 8 && !self.springs(k) {
                costs[m] = costs[0];
                continue;
            }
            let mut least = i32::MAX;
            let after = self.tick(&start, k, Some(m), true, &mut least);
            costs[m] = self.least(after, k + 1, true, &safe, least);
            if beside {
                let mut least = i32::MAX;
                let after = calm.tick(&start, k, Some(m), false, &mut least);
                costs[m] -= calm.least(after, k + 1, false, &safe, least);
            }
        }
        costs
    }
}

/// Takes those of `w` that stand on `on` out of it: they have lost `lost` and used `bit` up.
fn split(w: &mut Ways, on: &Set, lost: i32, bit: u32) -> Option<Ways> {
    if w.at.iter().flatten().all(|a| a.and(on).none()) {
        return None;
    }
    let mut q = Ways::new(lost, w.used | bit);
    for (a, b) in w.at.iter_mut().flatten().zip(q.at.iter_mut().flatten()) {
        (*b, *a) = (a.and(on), a.less(on));
    }
    Some(q)
}
