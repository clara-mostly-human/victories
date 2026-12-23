//! What can change the next few ticks of a position, and nothing else.
//!
//! `Window::key` is the fingerprint of a position for the next `d` ticks, seen from one fighter:
//! two positions with one key are worth the same over those ticks, turn for turn. It is made
//! of what can still come about in that time:
//!   - how far each fighter can get (its steps and dashes as their timers allow, and a push when
//!     the other can come to touch it with a repulsor ready), and the ticks until its step, dash
//!     and each attack that can matter are ready, counting the time it is busy;
//!   - where the other one stands, only if they can touch, or one can hit the other;
//!   - shots in the air: tick by tick the tiles they cross that the fighter can be on by then
//!     (not by a dash in that very tick: nothing hits or pushes a fighter that is dashing);
//!   - frost, only if it goes off, or slows a step that is followed by another, in that time;
//!   - the map's edge and the zone's edge as far as they can be met, pads that can be reached
//!     once they are stocked;
//!   - whether the other's hits are powered, if it can hit at all;
//!   - a fighter's exact hp only when it can lose all of it, or be healed to the full, in time;
//!   - what a kill is worth (`KILL`), only when one can die in time.
//!
//! The fight can be anywhere on the map and turned or mirrored any of 8 ways (`Sym`): the key is
//! made in a picture that depends only on how the two stand to each other, and the picture used
//! comes back with the key. The key holds the map's edge, and on maps with walls the walls, only
//! as far as they can matter in the time: where a fighter can get, and half the way of a shot or
//! of a throw farther (whatever stands on such a way is that near to one of the two).

use crate::endworth;
use crate::flight::{flown, Rays};
use crate::store::{Sym, SYMS};
use victris_engine::geom::{DIR_VEC, P};
use std::sync::{Arc, Mutex};
use victris_engine::map::{MapData, PadKind};
use victris_engine::rules::{AttackKind, MAX_ATTACKS};
use victris_engine::state::{Area, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, FState, State};

/// What a kill is worth on top of the hp it takes, and what dying costs on top. With 130, a
/// fighter's full hp, no hp makes up for a certain kill or death: 129 is the most that can be lost
/// and lived through. When both die in one tick it cancels out: the rules call that a draw. 0: a
/// kill is worth the hp it takes and no more.
pub static KILL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(130);

#[inline]
fn kill() -> i32 {
    KILL.load(std::sync::atomic::Ordering::Relaxed)
}

/// What a fighter with `hp` left counts for. The lead of one over the other is the difference.
#[inline]
pub fn counts(hp: i32) -> i32 {
    if hp > 0 { hp } else { -kill() }
}

/// How much less a fighter with `hp` left (over 0) counts for after losing `v` of it.
#[inline]
pub fn loses(v: i32, hp: i32) -> i32 {
    if v < hp { v } else { hp + kill() }
}

/// The most ticks a key can be made for.
pub const TICKS: usize = 16;

#[inline]
fn cheb(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// How often something ready in `wait` ticks, and then every `every`, can be used in `d` ticks.
#[inline]
fn uses(wait: i32, every: i32, d: i32) -> i32 {
    if wait >= d {
        0
    } else {
        1 + (d - 1 - wait) / every.max(1)
    }
}

/// Things hashed in a fixed order.
struct Mix(u64, u64);
impl Mix {
    #[inline]
    fn add(&mut self, x: u64) {
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
}

/// Things that have no order: the same things give the same sum.
#[derive(Clone, Copy, Default)]
struct Sum(u64, u64);
impl Sum {
    #[inline]
    fn put(&mut self, x: u64) {
        let a = (x ^ 0x2545_F491_4F6C_DD1D).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let a = (a ^ a >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let b = (x ^ 0xA076_1D64_78BD_642F).wrapping_mul(0xE703_7ED1_A0B4_28DB);
        let b = (b ^ b >> 29).wrapping_mul(0x8EBC_6AF0_9C88_C6E3);
        self.0 = self.0.wrapping_add(a ^ a >> 32);
        self.1 = self.1.wrapping_add(b ^ b >> 32);
    }
    #[inline]
    fn and(&mut self, more: &Sum) {
        self.0 = self.0.wrapping_add(more.0);
        self.1 = self.1.wrapping_add(more.1);
    }
    /// a thing of kind `what` at `at` with a detail `v` (24 bits)
    #[inline]
    fn at(&mut self, what: u64, at: P, v: u64) {
        self.put(what << 56 | ((at[0] + 128) as u64 & 0xFFFF) << 40 | ((at[1] + 128) as u64 & 0xFFFF) << 24 | v);
    }
}

const SHOT: u64 = 1;
const GROUP: u64 = 2;
const FROST: u64 = 3;
const PAD: u64 = 4;
const EDGE: u64 = 5;
const ZONE: u64 = 6;
const KILLS: u64 = 7;
const ENDS: u64 = 8;

/// The three weapons as the key needs them.
#[derive(Clone, Copy, Default)]
struct Arm {
    /// index in the rules, -1: none
    at: i32,
    every: i32,
    damage: i32,
    /// tiles a tick (gun), tiles of a push (repulsor), range and radius together (frost)
    far: i32,
}

pub struct Window<'a> {
    pub e: &'a Engine,
    seed: u64,
    gun: Arm,
    burst: Arm,
    frost: Arm,
    fuse: i32,
    /// with this many ticks left or fewer frost thrown now changes nothing
    late: i32,
    slam: i32,
    /// the box of tiles that are not the map's edge, and whether anything else is a wall
    lo: P,
    hi: P,
    walls: bool,
    /// on a map with walls: `[picture][tile][radius]`, the walls around a tile in one number
    around: Arc<Vec<u64>>,
    /// `[ticks][wait for a step][wait for a dash]`: the farthest it can get by itself
    far: Vec<i32>,
    /// the same with no dash in the last of the ticks: where it can be hit in that tick
    still: Vec<i32>,
    rays: Option<&'static Rays>,
    quick: Quick,
    /// more than the hp counts at the end (`endworth`)
    ends: bool,
}

/// What `Window::keys` reads instead of working it out for every position.
struct Quick {
    /// `[wait for a step][wait for a dash]`: `Look::far` and `Look::hit` by ticks for one who is
    /// not pushed
    reach: Vec<[[i32; TICKS + 1]; 2]>,
    /// `around` of a tile and a radius, the same number in every picture
    walls: Vec<u64>,
    /// the zone's radius by tick
    zone: Vec<i32>,
    /// by how long it has been outside: what the zone adds to the key and the hp it takes, up to
    /// each of the ticks
    tolls: Vec<[(Sum, i32); TICKS + 1]>,
    /// `Window::powered` of the first numbers
    powered: Vec<i32>,
    /// by how the other stands (`stands`): the pictures of the first fighter, then those of the
    /// second, two each, and whether the two are different
    pictures: Vec<([u8; 4], bool)>,
    /// for each picture, by how many bits each of the four distances (left, right, up, down) is
    /// shifted in it
    shown: [[u32; 4]; 8],
}

/// How the other stands, as far as it says which pictures are used.
#[inline]
fn stands(rel: P) -> usize {
    ((rel[0].signum() + 1) * 9 + (rel[1].signum() + 1) * 3 + (rel[0].abs() - rel[1].abs()).signum() + 1) as usize
}

/// A fighter's part of the key before it is put into a picture.
struct Side {
    /// how far it can get in so many ticks, and how far to where it can be hit in the last
    far: [i32; TICKS + 1],
    hit: [i32; TICKS + 1],
    wait: Wait,
    gun: bool,
    burst: bool,
    frost: bool,
}

/// For how many numbers of ticks at a time `Window::keys` can be asked.
pub const DEPTHS: usize = 8;

/// The keys of a position for `least` to `most` ticks, in that order.
pub struct Keys {
    pub least: u32,
    pub most: u32,
    /// for each number of ticks, by fighter: `Window::key`
    pub of: [[(u128, Sym); 2]; DEPTHS],
    /// for each number of ticks: `Window::can_die`
    pub dies: [bool; DEPTHS],
}

/// What the two can do to each other within one number of ticks.
#[derive(Clone, Copy, Default)]
struct Deed {
    /// can be pushed by the other
    pushed: [bool; 2],
    gun: [bool; 2],
    burst: [bool; 2],
    frost: [bool; 2],
    /// any of the three, by any of the two
    act: bool,
    /// can come to where the other can
    meet: bool,
}

/// `Look` for some numbers of ticks at once.
struct Near<'a> {
    least: usize,
    n: usize,
    wait: [Wait; 2],
    /// `Look::far` and `Look::hit` of each when it is not pushed
    reach: [&'a [[i32; TICKS + 1]; 2]; 2],
    /// the same when it can be pushed (made only where one can)
    shoved: [[[i32; TICKS + 1]; 2]; 2],
    at: [Deed; DEPTHS],
}

impl Near<'_> {
    #[inline]
    fn far(&self, i: usize, g: &Deed) -> &[i32; TICKS + 1] {
        if g.pushed[i] { &self.shoved[i][0] } else { &self.reach[i][0] }
    }
    #[inline]
    fn hit(&self, i: usize, g: &Deed) -> &[i32; TICKS + 1] {
        if g.pushed[i] { &self.shoved[i][1] } else { &self.reach[i][1] }
    }
}

/// Two numbers made into one.
#[inline]
fn fold(a: u64, b: u64) -> u64 {
    let v = (a ^ 0xA076_1D64_78BD_642F) as u128 * (b ^ 0xE703_7ED1_A0B4_28DB) as u128;
    v as u64 ^ (v >> 64) as u64
}

/// What can come about between the two in the ticks asked for.
pub struct Look {
    d: usize,
    sides: [Side; 2],
    /// near enough to be in each other's way, or to be pushed
    meet: bool,
    /// one of them can hit the other
    act: bool,
}

impl Look {
    /// One of them can hit the other within the ticks (never a false no; what is already in the
    /// air, pads and the zone are not counted).
    pub fn act(&self) -> bool {
        self.act
    }
    /// Whether they can come to do with each other: then the key holds how they stand to each other
    /// and what lies around both.
    pub fn touch(&self) -> bool {
        self.act || self.meet
    }
}

#[derive(Clone, Copy)]
struct Wait {
    step: i32,
    dash: i32,
    gun: i32,
    burst: i32,
    frost: i32,
}

/// The things a fighter can have to wait for: its step, dash, gun, repulsor and frostburst.
pub const THINGS: usize = 5;

/// What two fighters have at hand where they stand: first the one it is told for, then the other. Only what can matter in the
/// ticks looked at; the rest is 0. More for the one or less for the other is never worse for the one (`Means::no_better`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Means {
    /// ticks until each of its things is ready
    pub waits: [[u8; THINGS]; 2],
    /// its frost in the air: where from the other, in the picture, and when it goes off (`Means::frost`). 0: none
    pub frost: [u16; 2],
    /// ticks its power-up lasts
    pub power: [u8; 2],
    /// its hp; where it cannot lose all of it whatever is at hand, and lacks more than the health pads it can get to give, as if it
    /// lacked just that much
    pub hp: [u8; 2],
    /// the most hp it can lose with what is at hand
    pub most: [u8; 2],
}

impl Means {
    /// Is the first fighter no better off with these than with `to`? Then it gets no more, on the same tiles.
    ///
    /// Hp: a pad is taken in any case and gives the more the more is lacking, so to lack more is no worse as long as neither hp can be
    /// lost: for the first with what the other has at hand in `to` (no more than here), for the other with what the first has here.
    /// `full`: `Family::full` of both.
    pub fn no_better(&self, to: &Means, full: &[u8; 2]) -> bool {
        // (what `i` has in `b` is no less than in `a`)
        let of = |a: &Means, b: &Means, i: usize| {
            let ready = a.waits[i].iter().zip(&b.waits[i]).all(|w| w.0 >= w.1);
            let (v, w) = (a.hp[i], b.hp[i]);
            let hp = v == w || v.min(w) > b.most[i] && v.max(full[i]) >= w.max(full[i]);
            ready && (a.frost[i] == 0 || a.frost[i] == b.frost[i]) && a.power[i] <= b.power[i] && hp
        };
        of(self, to, 0) && of(to, self, 1)
    }

    /// How many of these are as in `to`.
    pub fn alike(&self, to: &Means) -> usize {
        let of = |i: usize| {
            let waits = self.waits[i].iter().zip(&to.waits[i]).filter(|w| w.0 == w.1).count();
            waits + (self.frost[i] == to.frost[i]) as usize + (self.power[i] == to.power[i]) as usize + (self.hp[i] == to.hp[i]) as usize
        };
        of(0) + of(1)
    }

    /// Frost `at` tiles from the one it is meant for that goes off after `left` ticks (0: in the next one).
    fn frost(at: P, left: i32) -> u16 {
        1 << 15 | (left as u16 & 7) << 12 | ((at[0] + 32) as u16 & 63) << 6 | (at[1] + 32) as u16 & 63
    }
}

/// The positions that are the same but for what the two have at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: u128,
    /// for each, the hp from which on less of it changes what the health pads it can get to give
    pub full: [u8; 2],
}

/// What a family's name leaves out, as far as `Means` needs it.
#[derive(Clone, Copy, Default)]
struct Left {
    /// the most hp it can lose
    most: [i32; 2],
    /// what the health pads it can get to give
    heals: [i32; 2],
    /// can be hit by the other's weapons
    hit: [bool; 2],
    /// the other's frost that can matter to it: which one, and that somewhere there is more than one
    frost: [Option<u8>; 2],
    more: bool,
    /// nothing can happen: one name for all such positions
    quiet: bool,
}

/// The radii `Window::around` holds: the last one is the whole map.
const RADII: usize = 21;

/// `Window::around` of a map, made once for all the games on it.
fn around(map: &MapData) -> Arc<Vec<u64>> {
    static KEPT: Mutex<Vec<(Vec<bool>, i32, Arc<Vec<u64>>)>> = Mutex::new(Vec::new());
    let walls: Vec<bool> = (0..map.h).flat_map(|y| (0..map.w).map(move |x| [x, y])).map(|p| map.is_wall(p)).collect();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = kept.iter().find(|k| k.0 == walls && k.1 == map.w) {
        return k.2.clone();
    }
    assert!(map.w.max(map.h) <= RADII as i32, "a map of more than {RADII} tiles a side");
    let mut out = Vec::with_capacity(8 * walls.len() * RADII);
    for t in SYMS {
        for y in 0..map.h {
            for x in 0..map.w {
                let mut sum = Sum::default();
                for r in 0..RADII as i32 {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if cheb([dx, dy], [0, 0]) == r && map.is_wall([x + dx, y + dy]) {
                                sum.at(EDGE, t.v([dx, dy]), 0);
                            }
                        }
                    }
                    out.push(sum.0 ^ sum.1.rotate_left(32));
                }
            }
        }
    }
    let out = Arc::new(out);
    kept.push((walls, map.w, out.clone()));
    out
}

impl<'a> Window<'a> {
    pub fn new(e: &'a Engine) -> Window<'a> {
        let mut h = Mix(0x4528_21E6_38D0_1377, 0xBE54_66CF_34E9_0C6C);
        for b in e.rules.hash.bytes() {
            h.add(b as u64);
        }
        h.add(e.rules.legacy_pickups as u64);
        // (what is worth something at the end: answers by one count are no use to another)
        if endworth::on() {
            endworth::settings().iter().for_each(|v| h.add(*v as u64));
        }
        let (mut gun, mut burst, mut frost) = (Arm { at: -1, ..Default::default() }, Arm { at: -1, ..Default::default() }, Arm { at: -1, ..Default::default() });
        let mut fuse_ = 0;
        for (i, a) in e.rules.attacks.iter().enumerate() {
            let arm = |far: i32| Arm { at: i as i32, every: a.cooldown, damage: (a.damage - e.rules.armor).max(1), far };
            match a.kind {
                AttackKind::Projectile { speed, .. } => gun = arm(speed.max(1)),
                AttackKind::Burst { push } => burst = arm(push),
                AttackKind::Area { range, fuse, radius, .. } => {
                    frost = arm(range + radius);
                    fuse_ = fuse;
                }
            }
        }
        let map = &e.map;
        // peel off the rows and columns that are wall all along
        let (mut lo, mut hi) = ([0, 0], [map.w - 1, map.h - 1]);
        let row = |y: i32| (0..map.w).all(|x| map.is_wall([x, y]));
        let col = |x: i32| (0..map.h).all(|y| map.is_wall([x, y]));
        while lo[1] < hi[1] && row(lo[1]) {
            lo[1] += 1;
        }
        while hi[1] > lo[1] && row(hi[1]) {
            hi[1] -= 1;
        }
        while lo[0] < hi[0] && col(lo[0]) {
            lo[0] += 1;
        }
        while hi[0] > lo[0] && col(hi[0]) {
            hi[0] -= 1;
        }
        let walls = (lo[1]..=hi[1]).any(|y| (lo[0]..=hi[0]).any(|x| map.is_wall([x, y])));
        // how far a fighter can get by itself in `k` ticks: a step or a dash a tick, each on
        // its timer, and after a dash the time it takes to recover
        let n = TICKS + 1;
        let r = &e.rules;
        let reach = |last: bool| {
            let mut far = vec![0; n * n * n];
            for k in 1..n {
                for s in 0..n {
                    for d in 0..n {
                        let less = |k: usize, s: i32, d: i32| far[(k * n + (s.max(0) as usize).min(n - 1)) * n + (d.max(0) as usize).min(n - 1)];
                        let (si, di) = (s as i32, d as i32);
                        let mut best = less(k - 1, si - 1, di - 1);
                        if s == 0 {
                            best = best.max(1 + less(k - 1, r.move_cooldown - 1, di - 1));
                        }
                        if d == 0 && (last || k > 1) {
                            best = best.max(r.dash_distance + less(k - 1, (si - 1).max(r.dash_recovery), (r.dash_cooldown - 1).max(r.dash_recovery)));
                        }
                        far[(k * n + s) * n + d] = best;
                    }
                }
            }
            far
        };
        let (far, still) = (reach(true), reach(false));
        let mut w = Window {
            e,
            seed: h.0 ^ h.1,
            gun,
            burst,
            frost,
            fuse: fuse_,
            late: fuse_.min(r.move_cooldown + 1),
            slam: r.wall_slam_damage,
            lo,
            hi,
            walls,
            around: if walls { around(map) } else { Default::default() },
            far,
            still,
            rays: if gun.at < 0 { None } else { Rays::of(gun.far) },
            quick: Quick { reach: Vec::new(), walls: Vec::new(), zone: Vec::new(), tolls: Vec::new(), powered: Vec::new(), pictures: Vec::new(), shown: [[0; 4]; 8] },
            ends: endworth::on(),
        };
        w.quick = w.quick();
        w
    }

    fn quick(&self) -> Quick {
        let (e, n) = (self.e, TICKS + 1);
        let reach = (0..n * n)
            .map(|w| {
                let mut l = [&self.far, &self.still].map(|t| std::array::from_fn(|k| t[k * n * n + w]));
                l[0][1] = l[0][1].max(l[1][1]);
                l
            })
            .collect();
        let one = self.around.len() / 8;
        let walls = (0..one).map(|i| (0..8).map(|t| self.around[t * one + i]).min().unwrap()).collect();
        let zone = (0..e.rules.max_ticks.max(0) + n as i32).map(|t| zone_radius_at(&e.rules, &e.map, t)).collect();
        let z = &e.rules.zone;
        let toll = |out: i32| {
            let mut now = (Sum::default(), 0);
            std::array::from_fn(|k| {
                if k > 0 {
                    let v = z.damage_base + z.damage_step * (out + k as i32 - 1).div_euclid(z.damage_step_ticks);
                    now.0.put(ZONE << 56 | 1 << 55 | (k as u64 - 1) << 32 | v as u64);
                    now.1 += v;
                }
                now
            })
        };
        let mut pictures = vec![([0; 4], false); 27];
        for y in -2..=2 {
            for x in -2..=2 {
                let of = |rel: P| {
                    let mut l = (0..8).filter(|i| {
                        let v = SYMS[*i as usize].v(rel);
                        v[0] >= v[1] && v[1] >= 0
                    });
                    let first = l.next().unwrap();
                    (first, l.next())
                };
                if [x, y] != [0, 0] {
                    let (a, b) = (of([x, y]), of([-x, -y]));
                    pictures[stands([x, y])] = ([a.0, a.1.unwrap_or(a.0), b.0, b.1.unwrap_or(b.0)], a.1.is_some());
                }
            }
        }
        let shown = SYMS.map(|t| {
            [[-1, 0], [1, 0], [0, -1], [0, 1]].map(|u| {
                let v = t.v(u);
                24 - 8 * if v[0] < 0 { 0 } else if v[0] > 0 { 1 } else if v[1] < 0 { 2 } else { 3 }
            })
        });
        Quick { reach, walls, zone, tolls: (0..64).map(toll).collect(), powered: (0..64).map(|v| self.powered(v)).collect(), pictures, shown }
    }

    /// `v` hp of damage from a powered fighter.
    fn powered(&self, v: i32) -> i32 {
        match self.e.rules.pickups.as_ref().and_then(|p| p.power) {
            Some(p) => (v as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
            None => v,
        }
    }

    /// Ticks until each thing of fighter `i` is ready, no more than the `most` that there are.
    #[inline]
    fn wait(&self, s: &State, i: usize, most: i32) -> Wait {
        let f = &s.fighters[i];
        let busy = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).max(1) };
        let on = |a: Arm| if a.at < 0 { most } else { f.cd_attack[a.at as usize].max(busy).clamp(0, most) };
        Wait { step: f.cd_move.max(busy).clamp(0, most), dash: f.cd_dash.max(busy).clamp(0, most), gun: on(self.gun), burst: on(self.burst), frost: on(self.frost) }
    }

    /// What all positions have in common that are the same but for what the two have at hand (`Means`), as a name, and what that is
    /// in `s`; for fighter `x` over the next `d` ticks. The name is that of the position where neither has to wait and both have the
    /// power-up: what cannot matter there cannot matter where one has less. None: more than one frost of a fighter in the air, or
    /// more than the hp counts at the end.
    pub fn family(&self, s: &State, x: usize, d: u32) -> Option<(Family, Means)> {
        let (name, means, _, left) = self.kin(s, x, d)?;
        Some((Family { name, full: [x, 1 - x].map(|i| (self.e.rules.max_hp - left.heals[i]).clamp(0, 255) as u8) }, means))
    }

    fn kin(&self, s: &State, x: usize, d: u32) -> Option<(u128, Means, Sym, Left)> {
        // (where more than the hp counts at the end nobody has looked whether more at hand can hurt)
        if self.ends {
            return None;
        }
        let mut free = *s;
        for f in &mut free.fighters {
            f.state = FState::Idle;
            (f.cd_move, f.cd_dash) = (0, 0);
            f.cd_attack = [0; MAX_ATTACKS];
        }
        let look = self.look(&free, d);
        let mut left = Left::default();
        let (name, t) = self.pictured(&free, x, |ts| match *ts {
            (t, None) => [self.prints(&free, x, &look, [t], Some((&mut left, true))).0[0]; 2],
            (t, Some(u)) => self.prints(&free, x, &look, [t, u], Some((&mut left, true))).0,
        });
        if left.more {
            return None;
        }
        let mut m = Means::default();
        if left.quiet {
            return Some((name, m, t, left));
        }
        let di = look.d as i32;
        let mut real = Left::default();
        self.prints(s, x, &self.look(s, d), [t], Some((&mut real, false)));
        for (k, i) in [x, 1 - x].into_iter().enumerate() {
            let (f, o, can) = (&s.fighters[i], 1 - i, &look.sides[i]);
            let w = self.wait(s, i, di);
            let when = |on: bool, v: i32| if on { v as u8 } else { 0 };
            m.waits[k] = [w.step as u8, w.dash as u8, when(can.gun, w.gun), when(can.burst, w.burst), when(can.frost, w.frost)];
            if let Some(a) = left.frost[o] {
                let (a, on) = (&s.areas[a as usize], s.fighters[o].pos);
                m.frost[k] = Means::frost(t.v([a.pos[0] - on[0], a.pos[1] - on[1]]), (a.explodes_tick - s.tick).clamp(0, di));
            }
            if left.hit[o] && f.power_until != NO_BUFF {
                m.power[k] = ((f.power_until - s.tick).clamp(0, di - 1) + 1) as u8;
            }
            let hp = if f.hp > left.most[i] { f.hp.max(self.e.rules.max_hp - left.heals[i]) } else { f.hp };
            (m.hp[k], m.most[k]) = (hp.clamp(0, 255) as u8, real.most[i].min(255) as u8);
        }
        Some((name, m, t, left))
    }

    /// `s` with other `means` for the two, those of a position of the same family.
    pub fn with(&self, s: &State, x: usize, d: u32, means: &Means) -> Option<State> {
        let (_, here, t, left) = self.kin(s, x, d)?;
        let old = s.areas;
        let mut s = *s;
        s.n_areas = 0;
        for (k, i) in [x, 1 - x].into_iter().enumerate() {
            let (w, o) = (means.waits[k], 1 - i);
            let (from, on) = (s.fighters[i].pos, s.fighters[o].pos);
            let f = &mut s.fighters[i];
            f.state = FState::Idle;
            (f.cd_move, f.cd_dash) = (w[0] as i32, w[1] as i32);
            for (a, v) in [self.gun, self.burst, self.frost].iter().zip(&w[2..]) {
                if a.at >= 0 {
                    f.cd_attack[a.at as usize] = *v as i32;
                }
            }
            // (also where it is as here: what does not matter here can matter there)
            f.power_until = if means.power[k] == 0 { NO_BUFF } else { s.tick + means.power[k] as i32 - 1 };
            f.hp = means.hp[k] as i32;
            let v = means.frost[k];
            let frost = if v == here.frost[k] {
                left.frost[o].map(|a| old[a as usize])
            } else if v == 0 {
                None
            } else {
                let atk = self.e.rules.attacks.get(usize::try_from(self.frost.at).ok()?)?;
                let AttackKind::Area { fuse, radius, slow, .. } = atk.kind else { return None };
                let at = t.back().v([(v >> 6 & 63) as i32 - 32, (v & 63) as i32 - 32]);
                let off = s.tick + (v >> 12 & 7) as i32;
                let id = s.next_projectile_id;
                s.next_projectile_id += 1;
                Some(Area { id, owner: i as u8, attack: self.frost.at as u8, pos: [on[0] + at[0], on[1] + at[1]], origin: from, launched_tick: off - fuse, explodes_tick: off, radius, damage: atk.damage, slow })
            };
            if let Some(a) = frost {
                s.areas[s.n_areas as usize] = a;
                s.n_areas += 1;
            }
        }
        Some(s)
    }

    /// What can come about between the two in the next `d` ticks.
    pub fn look(&self, s: &State, d: u32) -> Look {
        let d = (d as usize).min(TICKS);
        let di = d as i32;
        let n = TICKS + 1;
        let pos = [s.fighters[0].pos, s.fighters[1].pos];
        let apart = cheb(pos[0], pos[1]);
        let wait = [self.wait(s, 0, di), self.wait(s, 1, di)];
        let own = |i: usize, k: usize| self.far[(k * n + wait[i].step as usize) * n + wait[i].dash as usize];
        let still = |i: usize, k: usize| self.still[(k * n + wait[i].step as usize) * n + wait[i].dash as usize];
        let burst = |i: usize| wait[i].burst < di && apart <= own(i, d) + still(1 - i, d) + 1;
        let burst = [burst(0), burst(1)];
        // in each other's way, or near enough to be pushed
        let meet = apart <= own(0, d) + own(1, d) || burst[0] || burst[1];
        let mut far = [[0i32; TICKS + 1]; 2];
        let mut hit = [[0i32; TICKS + 1]; 2];
        for i in 0..2 {
            for k in 1..=d {
                let push = if burst[1 - i] { uses(wait[1 - i].burst, self.burst.every, k as i32) * self.burst.far } else { 0 };
                hit[i][k] = still(i, k) + push;
                // (in a single tick it is pushed or it dashes, not both)
                far[i][k] = if k == 1 { own(i, k).max(hit[i][k]) } else { own(i, k) + push };
            }
        }
        // a shot fired after `k` ticks flies for the rest of them
        let gun = |i: usize| (wait[i].gun..di).any(|k| apart <= far[i][k as usize + 1] + hit[1 - i][d] + self.gun.far * (di - k) + 1);
        let gun = [gun(0), gun(1)];
        let frost = |i: usize| di - wait[i].frost > self.late && apart <= far[0][d] + far[1][d] + self.frost.far;
        let frost = [frost(0), frost(1)];
        let side = |i: usize| Side { far: far[i], hit: hit[i], wait: wait[i], gun: gun[i], burst: burst[i], frost: frost[i] };
        Look { d, sides: [side(0), side(1)], meet, act: gun[0] || gun[1] || burst[0] || burst[1] || frost[0] || frost[1] }
    }

    /// The change in fighter `x`'s hp lead over the one tick of `look`, where that takes no
    /// game: neither can hit the other or get to a pad or out of the zone, and what each has to
    /// lose to what is already in the air it can have whatever the other does.
    pub fn settled(&self, s: &State, x: usize, look: &Look) -> Option<i32> {
        self.settled_on(s, x, look).map(|v| v.0)
    }

    /// `settled`, and for each fighter the tile it is on when it loses no more than that (none
    /// for a dash, which cannot be hit).
    pub fn settled_on(&self, s: &State, x: usize, look: &Look) -> Option<(i32, [Option<P>; 2])> {
        if look.act || look.d != 1 || self.fuse < 1 {
            return None;
        }
        if self.ends && endworth::matters(self.e, s, 1, [look.sides[0].far[1], look.sides[1].far[1]]).any {
            return None;
        }
        let map = &self.e.map;
        let mut lost = [0; 2];
        let mut on = [None; 2];
        for i in 0..2 {
            let (f, me) = (&s.fighters[i], &look.sides[i]);
            let far = me.far[1];
            if !f.alive || f.hp <= 0 || cheb(f.pos, map.center) + far > s.zone_radius {
                return None;
            }
            if map.pads.iter().zip(&s.pads).any(|(p, q)| q.available && cheb(p.pos, f.pos) <= far) {
                return None;
            }
            // a dash cannot be hit, even one that gets nowhere
            // (where the end counts it costs something: only a fighter nothing hits is sure to
            // stay)
            if me.wait.dash < 1 && !self.ends {
                continue;
            }
            let runs = s.fighters[1 - i].power_until != NO_BUFF;
            let hurt = |v: i32| {
                let v = (v - self.e.rules.armor).max(1);
                if runs { self.powered(v) } else { v }
            };
            // what each tile it can be on costs, by the 9 steps from -1, -1
            let mut cost = [0i32; 9];
            let at = |p: P| ((p[1] - f.pos[1] + 1) * 3 + p[0] - f.pos[0] + 1) as usize;
            for p in s.projectiles().iter().filter(|p| p.owner as usize != i && cheb(p.pos, f.pos) <= p.speed.max(1) + 2) {
                let mut hit = [false; 9];
                flown(self.rays, map, p, 1, |_, a| {
                    if cheb(a, f.pos) <= 1 {
                        hit[at(a)] = true;
                    }
                });
                for (c, h) in cost.iter_mut().zip(hit) {
                    *c += if h { hurt(p.damage) } else { 0 };
                }
            }
            for a in s.areas().iter().filter(|a| a.owner as usize != i && a.explodes_tick == s.tick && cheb(a.pos, f.pos) <= a.radius + 1) {
                for (k, c) in cost.iter_mut().enumerate() {
                    if map.in_blast(a.pos, a.radius, [f.pos[0] + k as i32 % 3 - 1, f.pos[1] + k as i32 / 3 - 1]) {
                        *c += hurt(a.damage);
                    }
                }
            }
            let stay = cost[4];
            if stay != 0 && me.wait.dash < 1 {
                return None;
            }
            let mut best = stay;
            on[i] = Some(f.pos);
            if stay != 0 && me.wait.step <= 0 {
                for d in (0..8u8).filter(|d| !map.step_blocked(f.pos, *d)) {
                    let p = [f.pos[0] + DIR_VEC[d as usize][0], f.pos[1] + DIR_VEC[d as usize][1]];
                    if cost[at(p)] < best {
                        best = cost[at(p)];
                        on[i] = Some(p);
                    }
                }
            }
            if best < stay && look.meet {
                return None;
            }
            lost[i] = loses(best, f.hp);
        }
        Some((lost[1 - x] - lost[x], on))
    }

    /// The key of `s` for the next `d` ticks seen from fighter `x`, and the picture it was made
    /// in (`Sym::v` takes a tile as seen from the fighter into the picture).
    pub fn key(&self, s: &State, x: usize, d: u32) -> (u128, Sym) {
        self.key_of(s, x, &self.look(s, d))
    }

    /// The key of every position in which nothing can happen to either fighter for `d` ticks.
    pub fn quiet(&self, s: &State, d: u32) -> u128 {
        let d = (d as usize).min(TICKS);
        let mut h = Mix(0x5BD1_E995_9D1C_A3E5 ^ self.seed, 0x27D4_EB2F_1656_67C5);
        h.add(d as u64 | ((self.e.rules.max_ticks - s.tick).clamp(0, d as i32) as u64) << 8);
        if self.ends {
            // (as `prints` has it when neither the pads nor the power-up can matter)
            [(self.e.rules.max_ticks - s.tick).clamp(0, d as i32 + 1) as u64, 0, 0].iter().for_each(|v| h.add(*v));
        }
        h.add(1 << 63);
        h.add(1 << 63);
        ((h.0 as u128) << 64) | h.1 as u128
    }

    /// `key` of a position already looked at.
    pub fn key_of(&self, s: &State, x: usize, look: &Look) -> (u128, Sym) {
        self.pictured(s, x, |ts| match *ts {
            (t, None) => [self.print(s, x, look, t).0; 2],
            (t, Some(u)) => self.prints(s, x, look, [t, u], None).0,
        })
    }

    /// The picture that `s` is shown in and its number there: `numbers` gives those of one picture or of two.
    #[inline]
    fn pictured(&self, s: &State, x: usize, mut numbers: impl FnMut(&(Sym, Option<Sym>)) -> [u128; 2]) -> (u128, Sym) {
        let pos = [s.fighters[0].pos, s.fighters[1].pos];
        // the picture: the other fighter to the right, no higher than it is far (where they
        // stand on a line or a diagonal two pictures show that: the lesser key is taken)
        let rel = [pos[1 - x][0] - pos[x][0], pos[1 - x][1] - pos[x][1]];
        if rel == [0, 0] {
            return (numbers(&(SYMS[0], None))[0], SYMS[0]);
        }
        let mut l = SYMS.into_iter().filter(|t| {
            let v = t.v(rel);
            v[0] >= v[1] && v[1] >= 0
        });
        match (l.next().unwrap(), l.next()) {
            (t, None) => (numbers(&(t, None))[0], t),
            (t, Some(u)) => {
                let k = numbers(&(t, Some(u)));
                if k[1] < k[0] { (k[1], u) } else { (k[0], t) }
            }
        }
    }

    /// `key` of `s` for both fighters and every number of ticks from `least` to `most` in one go,
    /// and what `can_die` says for each: the same numbers for a small part of the work, since
    /// most of what can happen in 7 ticks is what can happen in 5 and a little more.
    pub fn keys(&self, s: &State, least: u32, most: u32) -> Keys {
        let (least, most) = (least.clamp(1, TICKS as u32), most.clamp(1, TICKS as u32));
        assert!(least <= most && most - least < DEPTHS as u32, "keys for {least} to {most} ticks");
        let mut out = Keys { least, most, of: [[(0, SYMS[0]); 2]; DEPTHS], dies: [false; DEPTHS] };
        let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
        let rel = [b[0] - a[0], b[1] - a[1]];
        if rel == [0, 0] || least < 2 {
            for d in least..=most {
                let i = (d - least) as usize;
                out.of[i] = [self.key(s, 0, d), self.key(s, 1, d)];
                out.dies[i] = self.can_die(s, d);
            }
            return out;
        }
        self.keys_near(s, &self.near(s, least, most), &mut out);
        out
    }

    #[inline]
    fn keys_near(&self, s: &State, near: &Near, out: &mut Keys) {
        let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
        let (p, two) = self.quick.pictures[stands([b[0] - a[0], b[1] - a[1]])];
        if two {
            self.keys_in(s, near, &p.map(|i| i as usize), out);
        } else {
            self.keys_in(s, near, &[p[0] as usize, p[2] as usize], out);
        }
    }

    /// `keys`, but only if one of the numbers of ticks has a `gist` that `may` is true for: a small
    /// part of the work where none has.
    #[inline]
    pub fn keys_if(&self, s: &State, least: u32, most: u32, may: impl Fn(u64) -> bool) -> Option<Keys> {
        if s.fighters[0].pos == s.fighters[1].pos || least < 2 {
            return Some(self.keys(s, least, most));
        }
        let near = self.near(s, least, most);
        let mut any = false;
        for k in 0..near.n {
            any |= may(self.gist_of(s, &near, k));
        }
        if !any {
            return None;
        }
        let mut out = Keys { least, most, of: [[(0, SYMS[0]); 2]; DEPTHS], dies: [false; DEPTHS] };
        self.keys_near(s, &near, &mut out);
        Some(out)
    }

    /// A number made of a few of the things that `key` is made of: the same for all positions with
    /// the same key (of either fighter), so that where it is not known the key is not either.
    /// None: every position has to be asked for by its key.
    pub fn gist(&self, s: &State, d: u32) -> Option<u64> {
        (d >= 2 && s.fighters[0].pos != s.fighters[1].pos).then(|| self.gist_of(s, &self.near(s, d, d), 0))
    }

    #[inline]
    fn gist_of(&self, s: &State, near: &Near, k: usize) -> u64 {
        let g = &near.at[k];
        let d = (near.least + k) as i32;
        let start = d as u64 | ((self.e.rules.max_ticks - s.tick).clamp(0, d) as u64) << 8;
        if !g.act {
            // (whether the two matter to each other hangs on more than is looked at here)
            return fold(start, 0x9E37_79B9_7F4A_7C15);
        }
        let f = &s.fighters;
        let rel = [(f[1].pos[0] - f[0].pos[0]).unsigned_abs() as u64, (f[1].pos[1] - f[0].pos[1]).unsigned_abs() as u64];
        let each = [0, 1].map(|i| {
            let at = f[i].pos;
            let wide = self.wide(near, g, i, d);
            let stands = if self.walls {
                self.quick.walls[(at[1] * self.e.map.w + at[0]) as usize * RADII + (wide as usize).min(RADII - 1)]
            } else {
                let [a, b, c, e] = [at[0] - self.lo[0], self.hi[0] - at[0], at[1] - self.lo[1], self.hi[1] - at[1]].map(|v| v.min(wide) as u64);
                let (v, w) = (a + b | a * b << 8, c + e | c * e << 8);
                v + w | (v * w) << 32
            };
            fold(self.told(near, g, i, d) | (f[i].alive as u64) << 50 | (f[i].invulnerable as u64) << 51 ^ 0x5851_F42D_4C95_7F2D, stands ^ 0x1405_7B7E_F767_814F)
        });
        fold(start | rel[0].max(rel[1]) << 16 | rel[0].min(rel[1]) << 32, each[0].wrapping_add(each[1]) | 1)
    }

    /// The part of the map around `i` that is told by the key.
    #[inline]
    fn wide(&self, near: &Near, g: &Deed, i: usize, d: i32) -> i32 {
        let far = near.far(i, g)[d as usize];
        let wide = far + if g.gun[0] || g.gun[1] { self.gun.far * d / 2 + 1 } else { 0 };
        if self.walls && (g.frost[0] || g.frost[1]) { wide.max(far + self.frost.far / 2 + 2) } else { wide }
    }

    /// The waits of `i` as far as they matter, and `wide`.
    #[inline]
    fn told(&self, near: &Near, g: &Deed, i: usize, d: i32) -> u64 {
        let w = &near.wait[i];
        let when = |on: bool, v: i32| (if on { v.min(d) } else { d }) as u64;
        w.step.min(d) as u64 | (w.dash.min(d) as u64) << 5 | when(g.gun[i], w.gun) << 10 | when(g.burst[i], w.burst) << 15 | when(g.frost[i], w.frost) << 20 | (self.wide(near, g, i, d) as u64) << 40
    }

    /// What the two can do to each other in each of the numbers of ticks (`look`).
    #[inline]
    fn near(&self, s: &State, least: u32, most: u32) -> Near {
        let (least, last) = (least as usize, most as usize);
        let n = last - least + 1;
        let f = &s.fighters;
        let apart = cheb(f[0].pos, f[1].pos);
        let t16 = TICKS as i32;
        let wait = [0, 1].map(|i| self.wait(s, i, t16));
        // (a wait of as many ticks as there are, or more, is never over in them: the same reach)
        let reach = [0, 1].map(|i| &self.quick.reach[wait[i].step as usize * (TICKS + 1) + wait[i].dash as usize]);
        let mut near = Near { least, n, wait, reach, shoved: [[[0; TICKS + 1]; 2]; 2], at: [Deed::default(); DEPTHS] };
        // from which of the depths on each can be pushed (the longer it takes the more so)
        let pushed = [0, 1].map(|i| {
            let o = 1 - i;
            (0..n).find(|k| wait[o].burst < (least + k) as i32 && apart <= reach[o][0][least + k] + reach[i][1][least + k] + 1).unwrap_or(n)
        });
        for i in 0..2 {
            if pushed[i] < n {
                for k in 1..=last {
                    let push = uses(wait[1 - i].burst, self.burst.every, k as i32) * self.burst.far;
                    near.shoved[i][1][k] = reach[i][1][k] + push;
                    near.shoved[i][0][k] = if k == 1 { reach[i][0][1].max(near.shoved[i][1][1]) } else { reach[i][0][k] + push };
                }
            }
        }
        // the furthest a shot of each can be from where it stands now, fired in time
        let mut shot = [[i32::MIN / 2; 2]; 2];
        for k in 1..=last {
            for i in 0..2 {
                if wait[i].gun < k as i32 {
                    shot[i][0] = shot[i][0].max(reach[i][0][k]) + self.gun.far;
                    if pushed[i] < n {
                        shot[i][1] = shot[i][1].max(near.shoved[i][0][k]) + self.gun.far;
                    }
                }
            }
            if k < least {
                continue;
            }
            let i = k - least;
            let mut g = Deed { pushed: [i >= pushed[0], i >= pushed[1]], ..Default::default() };
            g.burst = [g.pushed[1], g.pushed[0]];
            let far = [near.far(0, &g)[k], near.far(1, &g)[k]];
            let hit = [near.hit(0, &g)[k], near.hit(1, &g)[k]];
            g.gun = [0, 1].map(|i| apart <= shot[i][g.pushed[i] as usize] + hit[1 - i] + 1);
            g.frost = [0, 1].map(|i| k as i32 - wait[i].frost.min(k as i32) > self.late && apart <= far[0] + far[1] + self.frost.far);
            g.act = g.gun[0] || g.gun[1] || g.burst[0] || g.burst[1] || g.frost[0] || g.frost[1];
            g.meet = apart <= reach[0][0][k] + reach[1][0][k] || g.burst[0] || g.burst[1];
            near.at[i] = g;
        }
        near
    }

    #[inline]
    fn power(&self, v: i32) -> i32 {
        self.quick.powered.get(v as usize).copied().unwrap_or_else(|| self.powered(v))
    }

    /// `keys` in the pictures `ts` (places in `SYMS`): the first half are the first fighter's.
    fn keys_in<const N: usize>(&self, s: &State, near: &Near, ts: &[usize; N], out: &mut Keys) {
        let (e, map, q) = (self.e, &self.e.map, &self.quick);
        let (least, n) = (near.least, near.n);
        let syms = ts.map(|i| SYMS[i]);
        let f = &s.fighters;
        let wait = &near.wait;
        #[derive(Clone, Copy)]
        struct Around<const N: usize> {
            sum: [Sum; N],
            most: [i32; 2],
            hurt: bool,
            heals: i32,
            stir: bool,
        }
        let none = Around { sum: [Sum::default(); N], most: [0; 2], hurt: false, heals: 0, stir: false };
        let mut all = [[none; DEPTHS]; 2];
        let armor = e.rules.armor;
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|p| p.amount).unwrap_or(0);
        for i in 0..2 {
            let (at, o) = (f[i].pos, 1 - i);
            let pushed = near.at[..n].iter().position(|g| g.pushed[i]).unwrap_or(n);
            // the depths at which it cannot be pushed, and those at which it can
            for (from, to) in [(0, pushed), (pushed, n)] {
                if from >= to {
                    continue;
                }
                let (far, hit) = (near.far(i, &near.at[from]), near.hit(i, &near.at[from]));
                let top = least + to - 1;
                let all = &mut all[i][from..to];
                let first = least + from;
                for p in s.projectiles().iter().filter(|p| p.owner as usize == o) {
                    let near = cheb(p.pos, at);
                    if near > hit[top] + p.speed.max(1) * top as i32 + 1 {
                        continue;
                    }
                    let mut on = [Sum::default(); N];
                    let mut any = false;
                    let mut done = 0;
                    let mut told = |on: &[Sum; N], any: bool, k: usize| {
                        if any && near <= hit[first + k] + p.speed.max(1) * (first + k) as i32 + 1 {
                            let a = &mut all[k];
                            for (to, on) in a.sum.iter_mut().zip(on) {
                                to.put(GROUP << 56 ^ on.0 ^ on.1.rotate_left(23) ^ (p.damage as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                            }
                            let v = (p.damage - armor).max(1);
                            a.most[0] += v;
                            a.most[1] += self.power(v);
                            a.hurt = true;
                            a.stir = true;
                        }
                    };
                    flown(self.rays, map, p, top as i32, |k, a| {
                        while k as usize >= first + done {
                            told(&on, any, done);
                            done += 1;
                        }
                        let r = [a[0] - at[0], a[1] - at[1]];
                        if r[0].abs().max(r[1].abs()) <= hit[k as usize + 1] {
                            for (on, t) in on.iter_mut().zip(&syms) {
                                on.at(SHOT, t.v(r), k as u64);
                            }
                            any = true;
                        }
                    });
                    for k in done..to - from {
                        told(&on, any, k);
                    }
                }
                for a in s.areas().iter().filter(|a| a.owner as usize == o) {
                    let left = (a.explodes_tick - s.tick).max(0);
                    let near = cheb(a.pos, at);
                    for (k, all) in all.iter_mut().enumerate() {
                        let d = first + k;
                        let di = d as i32;
                        let steps = wait[i].step.min(di) + e.rules.move_cooldown < di;
                        let (blast, slow) = (left < di, a.slow > 0 && steps);
                        let by = if blast && !slow { hit[left as usize + 1] } else { far[d] };
                        if !(blast || slow) || near > by + a.radius {
                            continue;
                        }
                        let v = left.min(di) as u64 | (if blast { a.damage as u64 & 0xFF } else { 0 }) << 5 | (if slow { a.slow as u64 & 15 } else { 0 }) << 13 | (a.radius as u64 & 15) << 17;
                        for (to, t) in all.sum.iter_mut().zip(&syms) {
                            to.at(FROST, t.v([a.pos[0] - at[0], a.pos[1] - at[1]]), v);
                        }
                        if blast {
                            let v = (a.damage - armor).max(1);
                            all.most[0] += v;
                            all.most[1] += self.power(v);
                            all.hurt = true;
                            all.stir = true;
                        }
                    }
                }
                for (k, pad) in map.pads.iter().enumerate() {
                    let c = cheb(pad.pos, at);
                    let wait = if s.pads[k].available { 0 } else { (s.pads[k].respawn_tick - s.tick).max(1) };
                    if c > far[top] || wait >= top as i32 {
                        continue;
                    }
                    let soon = (0..top).find(|k| far[*k + 1] >= c).unwrap_or(top) as i32;
                    let health = matches!(pad.kind, PadKind::Health);
                    let v = (if wait <= soon { 0 } else { wait as u64 }) | (health as u64) << 8;
                    let one = syms.map(|t| { let mut one = Sum::default(); one.at(PAD, t.v([pad.pos[0] - at[0], pad.pos[1] - at[1]]), v); one });
                    for (k, all) in all.iter_mut().enumerate() {
                        let d = first + k;
                        if c <= far[d] && wait < d as i32 {
                            all.sum.iter_mut().zip(&one).for_each(|(to, one)| to.and(one));
                            all.heals += health as i32;
                            all.stir = true;
                        }
                    }
                }
                // the zone's edges, in each tick it could be outside them
                let c = map.center;
                let off = cheb(at, c);
                let mut zone = [Sum::default(); N];
                let mut outside = false;
                for k in 0..top {
                    let r = if k == 0 { s.zone_radius } else { q.zone.get(s.tick as usize + k - 1).copied().unwrap_or_else(|| zone_radius_at(&e.rules, map, s.tick + k as i32 - 1)).min(s.zone_radius) };
                    let w = far[k + 1];
                    if r - off < w {
                        let l = [at[0] - c[0] + r, c[0] + r - at[0], at[1] - c[1] + r, c[1] + r - at[1]].map(|v| (v.clamp(-w - 1, w) + 100) as u64);
                        for (to, t) in zone.iter_mut().zip(ts) {
                            let by = &q.shown[*t];
                            to.put(ZONE << 56 | (k as u64) << 48 | l[0] << by[0] | l[1] << by[1] | l[2] << by[2] | l[3] << by[3]);
                        }
                        outside = true;
                    }
                    if outside && k + 1 >= first {
                        let all = &mut all[k + 1 - first];
                        let (toll, hp) = self.toll(f[i].ticks_outside, k + 1);
                        all.sum.iter_mut().zip(&zone).for_each(|(to, z)| { to.and(z); to.and(&toll) });
                        all.most[0] += hp;
                        all.most[1] += hp;
                        all.stir = true;
                    }
                }
            }
        }
        for k in 0..n {
            let d = least + k;
            let di = d as i32;
            let g = &near.at[k];
            let (gun, burst, frost) = (g.gun, g.burst, g.frost);
            let both = [&all[0][k], &all[1][k]];
            let touch = g.act || g.meet && (both[0].stir || both[1].stir);
            let mut dies = false;
            // what of each fighter's part is the same in every picture
            let mut same = [0u64; 2];
            let mut wide = [0i32; 2];
            for i in 0..2 {
                let (me, o) = (both[i], 1 - i);
                if !(touch || me.stir) {
                    continue;
                }
                let at = f[i].pos;
                let mut most = me.most;
                let mut wall = true;
                wide[i] = self.wide(near, g, i, di);
                if !self.walls {
                    wall = [at[0] - self.lo[0], self.hi[0] - at[0], at[1] - self.lo[1], self.hi[1] - at[1]].iter().any(|v| *v < near.far(i, g)[d]);
                }
                let mut lose = |v: i32, times: i32| {
                    most[0] += v * times;
                    most[1] += self.power(v) * times;
                };
                if gun[o] {
                    lose(self.gun.damage, uses(wait[o].gun, self.gun.every, di));
                }
                if burst[o] {
                    let times = uses(wait[o].burst, self.burst.every, di);
                    lose(self.burst.damage, times);
                    if wall {
                        lose(self.slam, times);
                    }
                }
                let ices = frost[o] && di - wait[o].frost > self.fuse;
                if ices {
                    lose(self.frost.damage, uses(wait[o].frost, self.frost.every, di - self.fuse));
                }
                let hits = me.hurt || gun[o] || burst[o] || ices;
                let left = f[o].power_until;
                let runs = if hits && left != NO_BUFF { (left - s.tick).clamp(0, di - 1) + 1 } else { 0 };
                let gets = map.pads.iter().enumerate().any(|(k, p)| matches!(p.kind, PadKind::Power) && cheb(p.pos, f[o].pos) <= near.far(o, g)[d] && (s.pads[k].available || s.pads[k].respawn_tick - s.tick < di));
                let most = if runs > 0 || gets { most[1] } else { most[0] };
                dies |= f[i].hp <= most;
                let hp = if f[i].hp <= most || (me.heals > 0 && f[i].hp + heal * me.heals > e.rules.max_hp) { f[i].hp.max(0) as u64 + 1 } else { 0 };
                same[i] = self.told(near, g, i, di) | (runs as u64) << 25 | hp << 30 | (f[i].alive as u64) << 50 | (f[i].invulnerable as u64) << 51;
            }
            let start = d as u64 | ((e.rules.max_ticks - s.tick).clamp(0, di) as u64) << 8 | (touch as u64) << 16;
            let mut best = [(u128::MAX, SYMS[0]); 2];
            for (n, (t, i)) in syms.iter().zip(ts).enumerate() {
                let x = n / (N / 2);
                let mut h = Mix(0x5BD1_E995_9D1C_A3E5 ^ self.seed, 0x27D4_EB2F_1656_67C5);
                h.add(start);
                if touch {
                    let (a, b) = (f[x].pos, f[1 - x].pos);
                    let v = t.v([b[0] - a[0], b[1] - a[1]]);
                    h.add(((v[0] + 512) as u64) << 16 | (v[1] + 512) as u64);
                }
                for i_ in [x, 1 - x] {
                    if !(touch || both[i_].stir) {
                        h.add(1 << 63);
                        continue;
                    }
                    let at = f[i_].pos;
                    let mut sum = both[i_].sum[n];
                    if self.walls {
                        h.add(self.around[((*i as i32 * map.h + at[1]) * map.w + at[0]) as usize * RADII + (wide[i_] as usize).min(RADII - 1)]);
                    } else {
                        let l = [at[0] - self.lo[0], self.hi[0] - at[0], at[1] - self.lo[1], self.hi[1] - at[1]];
                        if l.iter().any(|v| *v < wide[i_]) {
                            let by = &q.shown[*i];
                            sum.put(EDGE << 56 | (0..4).fold(0u64, |a, k| a | (l[k].min(wide[i_]) as u64) << by[k]));
                        }
                    }
                    h.add(same[i_]);
                    h.add(sum.0);
                    h.add(sum.1);
                }
                if dies && kill() != 0 {
                    h.add(KILLS << 56 | kill() as u32 as u64);
                }
                let h = ((h.0 as u128) << 64) | h.1 as u128;
                if h < best[x].0 {
                    best[x] = (h, *t);
                }
            }
            out.of[k] = best;
            out.dies[k] = dies;
        }
    }

    /// What `ticks` ticks from now on in the zone add to the key when it has been there for `out`, and the hp.
    #[inline]
    fn toll(&self, out: i32, ticks: usize) -> (Sum, i32) {
        if let Some(l) = self.quick.tolls.get(out as usize) {
            return l[ticks];
        }
        let z = &self.e.rules.zone;
        let mut now = (Sum::default(), 0);
        for k in 0..ticks as i32 {
            let v = z.damage_base + z.damage_step * (out + k).div_euclid(z.damage_step_ticks);
            now.0.put(ZONE << 56 | 1 << 55 | (k as u64) << 32 | v as u64);
            now.1 += v;
        }
        now
    }

    /// Can a fighter lose all it has in the next `d` ticks? (Never no when one can.)
    pub fn can_die(&self, s: &State, d: u32) -> bool {
        self.print(s, 0, &self.look(s, d), SYMS[0]).1
    }

    /// The tiles shot `p` crosses in the next `ticks` ticks, with no fighter in the way.
    pub fn flight(&self, p: &victris_engine::state::Projectile, ticks: i32, see: impl FnMut(i32, P)) {
        flown(self.rays, &self.e.map, p, ticks, see);
    }

    /// The key in one picture, and whether a fighter can lose all it has in the time.
    fn print(&self, s: &State, x: usize, look: &Look, t: Sym) -> (u128, bool) {
        let ([k], dies) = self.prints(s, x, look, [t], None);
        (k, dies)
    }

    /// `print` in several pictures at a time. With `left` also what is needed to tell `Means`; and if it says so the name of a
    /// family (`Window::family`), without what `Means` tells.
    fn prints<const N: usize>(&self, s: &State, x: usize, look: &Look, ts: [Sym; N], left: Option<(&mut Left, bool)>) -> ([u128; N], bool) {
        let name = left.as_ref().is_some_and(|l| l.1);
        let (d, sides) = (look.d, &look.sides);
        let (e, map, di) = (self.e, &self.e.map, d as i32);
        let mut h = [0; N].map(|_| Mix(0x5BD1_E995_9D1C_A3E5 ^ self.seed, 0x27D4_EB2F_1656_67C5));
        // the zone's radius in each of the ticks (it moves at the end of a tick)
        let mut radius = [0i32; TICKS];
        for (k, r) in radius[..d].iter_mut().enumerate() {
            *r = if k == 0 { s.zone_radius } else { zone_radius_at(&e.rules, map, s.tick + k as i32 - 1).min(s.zone_radius) };
        }
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|p| p.amount).unwrap_or(0);
        // the four distances (left, right, up, down) as the picture shows them
        let shown = |t: Sym, q: [i32; 4]| -> [i32; 4] {
            let mut out = [0; 4];
            for (i, u) in [[-1, 0], [1, 0], [0, -1], [0, 1]].into_iter().enumerate() {
                let v = t.v(u);
                out[if v[0] < 0 { 0 } else if v[0] > 0 { 1 } else if v[1] < 0 { 2 } else { 3 }] = q[i];
            }
            out
        };
        /// what is around one fighter
        struct Around<const N: usize> {
            sum: [Sum; N],
            most: [i32; 2],
            hurt: bool,
            heals: i32,
            /// something can change its hp whatever the other does
            stir: bool,
            /// the other's frost that can matter to it, and that there is more than one
            frost: Option<u8>,
            more: bool,
        }
        // what counts at the end by the place they are on (`endworth`)
        let place = if self.ends { endworth::matters(e, s, d as u32, [sides[0].far[d], sides[1].far[d]]) } else { Default::default() };
        let gather = |i: usize| -> Around<N> {
            let (f, o) = (&s.fighters[i], 1 - i);
            let me = &sides[i];
            let (far, hit) = (&me.far, &me.hit);
            let mut sum = [Sum::default(); N];
            // the most hp it can lose, each hit counted as unpowered and as powered
            let mut most = [0i32; 2];
            let mut lose = |v: i32, times: i32| {
                most[0] += v * times;
                most[1] += self.powered(v) * times;
            };
            let mut hurt = false;
            let mut stir = false;
            for p in s.projectiles().iter().filter(|p| p.owner as usize == o) {
                if cheb(p.pos, f.pos) > hit[d] + p.speed.max(1) * di + 1 {
                    continue;
                }
                let mut on = [Sum::default(); N];
                let mut any = false;
                flown(self.rays, map, p, di, |k, a| {
                    if cheb(a, f.pos) <= hit[k as usize + 1] {
                        // (in a single tick a shot is on every tile of its way at once: which
                        // shot a tile's damage comes from does not matter)
                        let to = if d == 1 { &mut sum } else { &mut on };
                        for (to, t) in to.iter_mut().zip(&ts) {
                            to.at(SHOT, t.v([a[0] - f.pos[0], a[1] - f.pos[1]]), if d == 1 { p.damage as u64 & 0xFFFF } else { k as u64 });
                        }
                        any = true;
                    }
                });
                if any {
                    // the tiles of one shot belong together: it hits once
                    if d > 1 {
                        for (sum, on) in sum.iter_mut().zip(&on) {
                            sum.put(GROUP << 56 ^ on.0 ^ on.1.rotate_left(23) ^ (p.damage as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                        }
                    }
                    lose((p.damage - e.rules.armor).max(1), 1);
                    hurt = true;
                    stir = true;
                }
            }
            // frost already thrown: it hurts when it goes off in time, and slows a step that
            // could be followed by another in time
            // (where the pads count at the end, so does every step still to wait for)
            let steps = if place.any { me.wait.step < di } else { me.wait.step + e.rules.move_cooldown < di };
            let (mut frost, mut more) = (None, false);
            for (n, a) in s.areas().iter().enumerate().filter(|a| a.1.owner as usize == o) {
                let left = (a.explodes_tick - s.tick).max(0);
                let (blast, slow) = (left < di, a.slow > 0 && steps);
                let by = if blast && !slow { hit[left as usize + 1] } else { far[d] };
                if !(blast || slow) || cheb(a.pos, f.pos) > by + a.radius {
                    continue;
                }
                more |= frost.replace(n as u8).is_some();
                if name {
                    if blast {
                        lose((a.damage - e.rules.armor).max(1), 1);
                        hurt = true;
                    }
                    continue;
                }
                let v = left.min(di) as u64 | (if blast { a.damage as u64 & 0xFF } else { 0 }) << 5 | (if slow { a.slow as u64 & 15 } else { 0 }) << 13 | (a.radius as u64 & 15) << 17;
                sum.iter_mut().zip(&ts).for_each(|(sum, t)| sum.at(FROST, t.v([a.pos[0] - f.pos[0], a.pos[1] - f.pos[1]]), v));
                if blast {
                    stir = true;
                    lose((a.damage - e.rules.armor).max(1), 1);
                    hurt = true;
                }
            }
            // pads it can get to, and until when it has to wait for them (when that matters)
            let mut heals = 0;
            for (k, pad) in map.pads.iter().enumerate() {
                let c = cheb(pad.pos, f.pos);
                let wait = if s.pads[k].available { 0 } else { (s.pads[k].respawn_tick - s.tick).max(1) };
                if c > far[d] || wait >= di {
                    continue;
                }
                let first = (0..di).find(|k| far[*k as usize + 1] >= c).unwrap_or(di);
                let health = matches!(pad.kind, PadKind::Health);
                sum.iter_mut().zip(&ts).for_each(|(sum, t)| sum.at(PAD, t.v([pad.pos[0] - f.pos[0], pad.pos[1] - f.pos[1]]), (if wait <= first { 0 } else { wait as u64 }) | (health as u64) << 8));
                heals += health as i32;
                stir = true;
            }
            // the zone's edges, in each tick it could be outside them
            let c = map.center;
            let mut outside = false;
            for k in 0..d {
                let (r, w) = (radius[k], far[k + 1]);
                let q = [f.pos[0] - c[0] + r, c[0] + r - f.pos[0], f.pos[1] - c[1] + r, c[1] + r - f.pos[1]];
                if q.iter().any(|v| *v < w) {
                    for (sum, t) in sum.iter_mut().zip(&ts) {
                        sum.put(ZONE << 56 | (k as u64) << 48 | shown(*t, q).iter().fold(0u64, |a, v| a << 8 | ((*v).clamp(-w - 1, w) + 100) as u64));
                    }
                    outside = true;
                }
            }
            if outside {
                let z = &e.rules.zone;
                let mut all = 0;
                for k in 0..di {
                    let v = z.damage_base + z.damage_step * (f.ticks_outside + k).div_euclid(z.damage_step_ticks);
                    sum.iter_mut().for_each(|sum| sum.put(ZONE << 56 | 1 << 55 | (k as u64) << 32 | v as u64));
                    all += v;
                }
                // (nobody's hit: never powered)
                most[0] += all;
                most[1] += all;
                stir = true;
            }
            Around { sum, most, hurt, heals, stir, frost, more }
        };
        let both = [gather(x), gather(1 - x)];
        // the ticks, and the game's last one when it is among them
        // (a family where only frost in the air can matter has a name of its own, with all that is around the two)
        let alone = name && !look.act && (both[0].frost.is_some() || both[1].frost.is_some());
        let any = look.act || both[0].stir || both[1].stir || alone || place.any;
        let touch = any && (look.act || look.meet || alone);
        let mut told = Left { more: both[0].more || both[1].more, quiet: !any, ..Default::default() };
        for (h, t) in h.iter_mut().zip(&ts) {
            h.add(d as u64 | ((e.rules.max_ticks - s.tick).clamp(0, di) as u64) << 8 | (touch as u64) << 16 | (alone as u64) << 17);
            if touch {
                let (a, b) = (s.fighters[x].pos, s.fighters[1 - x].pos);
                let v = t.v([b[0] - a[0], b[1] - a[1]]);
                h.add(((v[0] + 512) as u64) << 16 | (v[1] + 512) as u64);
            }
        }
        if self.ends {
            let near = |v: i32, most: i32| v.clamp(0, most) as u64;
            // whether the game is over by the clock at the end, and the power-up a new one would replace
            let mut all = [near(e.rules.max_ticks - s.tick, di + 1) | (place.any as u64) << 32, 0, 0];
            for (v, i) in all[1..].iter_mut().zip([x, 1 - x]) {
                let (f, me) = (&s.fighters[i], &sides[i]);
                let power = map.pads.iter().zip(&s.pads).any(|(p, q)| matches!(p.kind, PadKind::Power) && cheb(p.pos, f.pos) <= me.far[d] && (q.available || q.respawn_tick - s.tick < di));
                *v = if power && f.power_until != NO_BUFF { near(f.power_until - s.tick, 254) + 1 } else { 0 };
                if place.any {
                    // when each can step and dash, by when it has recovered, and the hp a health pad
                    // could still give it
                    *v |= near(f.cd_move, 15) << 16 | near(f.cd_dash, di + endworth::DASH_SOON) << 20 | (me.wait.step as u64) << 26 | (me.wait.dash as u64) << 31 | (if place.health { endworth::room(f.hp) as u64 } else { 0 }) << 36;
                }
            }
            h.iter_mut().for_each(|h| all.iter().for_each(|v| h.add(*v)));
            if place.any {
                // where the pads and the zone lie from each
                for (h, t) in h.iter_mut().zip(&ts) {
                    let from = |p: P| {
                        let [a, b] = [x, 1 - x].map(|i| t.v([p[0] - s.fighters[i].pos[0], p[1] - s.fighters[i].pos[1]]));
                        [a[0], a[1], b[0], b[1]].iter().fold(ENDS, |h, v| h << 8 | (v + 128) as u64 & 0xFF) << 16
                    };
                    let mut sum = Sum::default();
                    for (p, q) in map.pads.iter().zip(&place.pads) {
                        if let Some((wait, open)) = q {
                            sum.put(from(p.pos) | *wait as u64 | (*open as u64) << 6 | (matches!(p.kind, PadKind::Health) as u64) << 12);
                        }
                    }
                    if place.zone > 0 {
                        sum.put(from(map.center) | place.zone as u64 | 1 << 13);
                    }
                    h.add(sum.0);
                    h.add(sum.1);
                }
            }
        }
        let mut dies = false;
        for (i, Around { mut sum, mut most, hurt, heals, stir, frost, .. }) in [x, 1 - x].into_iter().zip(both) {
            let (f, o) = (&s.fighters[i], 1 - i);
            let (me, it) = (&sides[i], &sides[o]);
            let far = &me.far;
            if !(touch || stir || place.any) {
                // nothing can happen to it, and it can do nothing
                h.iter_mut().for_each(|h| h.add(1 << 63));
                continue;
            }
            // the map's edge, as far as it can be moved, or a shot can come back from
            let mut wide = far[d] + if sides[0].gun || sides[1].gun { self.gun.far * di / 2 + 1 } else { 0 };
            let mut wall = true;
            if name {
                wide = wide.max(far[d] + self.frost.far / 2 + 2);
            }
            if self.walls {
                // (frost is thrown only at what is in sight)
                if sides[0].frost || sides[1].frost {
                    wide = wide.max(far[d] + self.frost.far / 2 + 2);
                }
                for (h, t) in h.iter_mut().zip(&ts) {
                    let i = SYMS.iter().position(|q| q == t).unwrap_or(0);
                    h.add(self.around[((i as i32 * map.h + f.pos[1]) * map.w + f.pos[0]) as usize * RADII + (wide as usize).min(RADII - 1)]);
                }
            } else {
                let q = [f.pos[0] - self.lo[0], self.hi[0] - f.pos[0], f.pos[1] - self.lo[1], self.hi[1] - f.pos[1]];
                wall = q.iter().any(|v| *v < far[d]);
                if q.iter().any(|v| *v < wide) {
                    sum.iter_mut().zip(&ts).for_each(|(sum, t)| sum.put(EDGE << 56 | shown(*t, q).iter().fold(0u64, |a, v| a << 8 | (*v).min(wide) as u64)));
                }
            }
            {
                let mut lose = |v: i32, times: i32| {
                    most[0] += v * times;
                    most[1] += self.powered(v) * times;
                };
                if it.gun {
                    lose(self.gun.damage, uses(it.wait.gun, self.gun.every, di));
                }
                if it.burst {
                    let times = uses(it.wait.burst, self.burst.every, di);
                    lose(self.burst.damage, times);
                    // (the one pushed goes away from the other: they never collide)
                    if wall {
                        lose(self.slam, times);
                    }
                }
                if it.frost && di - it.wait.frost > self.fuse {
                    lose(self.frost.damage, uses(it.wait.frost, self.frost.every, di - self.fuse));
                }
            }
            // can the other hit it at all, and are its hits powered (or can they come to be)
            let hits = hurt || it.gun || it.burst || (it.frost && di - it.wait.frost > self.fuse);
            let left = s.fighters[o].power_until;
            let runs = if hits && left != NO_BUFF { (left - s.tick).clamp(0, di - 1) + 1 } else { 0 };
            let gets = map.pads.iter().enumerate().any(|(k, p)| matches!(p.kind, PadKind::Power) && cheb(p.pos, s.fighters[o].pos) <= it.far[d] && (s.pads[k].available || s.pads[k].respawn_tick - s.tick < di));
            let most = if name || runs > 0 || gets { most[1] } else { most[0] };
            dies |= f.hp <= most;
            let hp = if f.hp <= most || (heals > 0 && f.hp + heal * heals > e.rules.max_hp) { f.hp.max(0) as u64 + 1 } else { 0 };
            let (runs, hp) = if name { (0, 0) } else { (runs, hp) };
            (told.most[i], told.heals[i], told.hit[i], told.frost[i]) = (most, heal * heals, hits, frost);
            let w = &me.wait;
            let when = |on: bool, v: i32| (if on { v } else { di }) as u64;
            let own = w.step as u64 | (w.dash as u64) << 5 | when(me.gun, w.gun) << 10 | when(me.burst, w.burst) << 15 | when(me.frost, w.frost) << 20 | (runs as u64) << 25 | hp << 30 | (wide as u64) << 40 | (f.alive as u64) << 50 | (f.invulnerable as u64) << 51;
            for (h, sum) in h.iter_mut().zip(&sum) {
                h.add(own);
                h.add(sum.0);
                h.add(sum.1);
            }
        }
        // (where nobody can die an answer is the same whatever a kill is worth)
        if dies && kill() != 0 && !name {
            h.iter_mut().for_each(|h| h.add(KILLS << 56 | kill() as u32 as u64));
        }
        if let Some((left, _)) = left {
            *left = told;
        }
        (h.map(|h| ((h.0 as u128) << 64) | h.1 as u128), dies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Bits;
    use std::collections::HashMap;
    use victris_engine::turn::RawTurn;
    use victris_engine::Engine;

    /// `keys` against `key` and `can_die`, and one gist for each key, in games of turns at random.
    #[test]
    fn all_keys_in_one_go_are_the_same_keys() {
        for map in ["columns-21", "pillars-21", "arena-21"] {
            let e = Engine::shipped(map);
            let win = Window::new(&e);
            let mut z = 0x9E37_79B9_7F4A_7C15u64;
            let mut roll = move |n: usize| {
                z ^= z << 13;
                z ^= z >> 7;
                z ^= z << 17;
                (z >> 20) as usize % n
            };
            let mut gist: HashMap<u128, u64> = HashMap::new();
            let mut l = [Vec::new(), Vec::new()];
            for seed in 0..20 {
                let mut s = e.new_match(seed);
                while s.result.is_none() {
                    let of = win.keys(&s, 1, 8);
                    for d in 1..=8u32 {
                        let i = d as usize - 1;
                        assert_eq!(of.of[i], [win.key(&s, 0, d), win.key(&s, 1, d)], "{map} seed {seed} tick {} ticks {d}", s.tick);
                        assert_eq!(of.dies[i], win.can_die(&s, d));
                        if let Some(g) = win.gist(&s, d) {
                            for k in of.of[i] {
                                assert_eq!(*gist.entry(k.0).or_insert(g), g, "{map} seed {seed} tick {} ticks {d}", s.tick);
                            }
                            let one = Bits::of([g].into_iter());
                            assert!(win.keys_if(&s, 5, 7, |v| one.may(v)).is_some() || !(5..=7).contains(&d));
                        }
                    }
                    for x in 0..2 {
                        l[x].clear();
                        victris_engine::pvnet::turns(&e, &s, x, &mut l[x]);
                    }
                    let t: [RawTurn; 2] = [0, 1].map(|i| if l[i].is_empty() { RawTurn::IDLE } else { l[i][roll(l[i].len())] });
                    e.step(&mut s, &t);
                }
            }
        }
    }
}
