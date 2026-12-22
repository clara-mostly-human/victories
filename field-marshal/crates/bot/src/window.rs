//! What can change the next few ticks of a position, and nothing else.
//!
//! `Window::key` is the fingerprint of a position for the next `d` ticks, seen from one fighter:
//! two positions with one key are worth the same over those ticks, turn for turn. It is made
//! of what can still come about in that time:
//!   - how far each fighter can get (its steps and dashes as their timers allow, and a push when
//!     the other can come to touch it with a repulsor ready), and the ticks until its step, dash
//!     and each attack that can matter are ready, counting the time it is busy;
//!   - where the other one stands, only if they can touch, or one can hit the other;
//!   - shots in the air: tick by tick the tiles they cross that the fighter can be on by then;
//!   - frost, only if it goes off, or slows a step that is followed by another, in that time;
//!   - the map's edge and the zone's edge as far as they can be met, pads that can be reached
//!     once they are stocked;
//!   - whether the other's hits are powered, if it can hit at all;
//!   - a fighter's exact hp only when it can lose all of it, or be healed to the full, in time.
//!
//! Where nothing stands on the map but its edge, the fight can be anywhere on it and turned or
//! mirrored any of 8 ways (`Sym`): the key is made in a picture that depends only on how the
//! two stand to each other, and the picture used comes back with the key. On maps with walls
//! the key holds the place itself.

use crate::flight::{flown, Rays};
use crate::store::{Sym, SYMS};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, FState, State};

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
    e: &'a Engine,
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
    /// `[ticks][wait for a step][wait for a dash]`: the farthest it can get by itself
    far: Vec<i32>,
    rays: Option<&'static Rays>,
}

/// A fighter's part of the key before it is put into a picture.
struct Side {
    far: [i32; TICKS + 1],
    wait: Wait,
    gun: bool,
    burst: bool,
    frost: bool,
}

#[derive(Clone, Copy)]
struct Wait {
    step: i32,
    dash: i32,
    gun: i32,
    burst: i32,
    frost: i32,
}

impl<'a> Window<'a> {
    pub fn new(e: &'a Engine) -> Window<'a> {
        let mut h = Mix(0x4528_21E6_38D0_1377, 0xBE54_66CF_34E9_0C6C);
        for b in e.rules.hash.bytes() {
            h.add(b as u64);
        }
        h.add(e.rules.legacy_pickups as u64);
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
        if walls {
            for b in map.name.bytes() {
                h.add(b as u64);
            }
        }
        // how far a fighter can get by itself in `k` ticks: a step or a dash a tick, each on
        // its timer, and after a dash the time it takes to recover
        let n = TICKS + 1;
        let mut far = vec![0; n * n * n];
        let r = &e.rules;
        for k in 1..n {
            for s in 0..n {
                for d in 0..n {
                    let less = |k: usize, s: i32, d: i32| far[(k * n + (s.max(0) as usize).min(n - 1)) * n + (d.max(0) as usize).min(n - 1)];
                    let (si, di) = (s as i32, d as i32);
                    let mut best = less(k - 1, si - 1, di - 1);
                    if s == 0 {
                        best = best.max(1 + less(k - 1, r.move_cooldown - 1, di - 1));
                    }
                    if d == 0 {
                        best = best.max(r.dash_distance + less(k - 1, (si - 1).max(r.dash_recovery), (r.dash_cooldown - 1).max(r.dash_recovery)));
                    }
                    far[(k * n + s) * n + d] = best;
                }
            }
        }
        Window { e, seed: h.0 ^ h.1, gun, burst, frost, fuse: fuse_, late: fuse_.min(r.move_cooldown + 1), slam: r.wall_slam_damage, lo, hi, walls, far, rays: if gun.at < 0 { None } else { Rays::of(gun.far) } }
    }

    /// `v` hp of damage from a powered fighter.
    fn powered(&self, v: i32) -> i32 {
        match self.e.rules.pickups.as_ref().and_then(|p| p.power) {
            Some(p) => (v as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
            None => v,
        }
    }

    /// The key of `s` for the next `d` ticks seen from fighter `x`, and the picture it was made
    /// in (`Sym::v` takes a tile as seen from the fighter into the picture).
    pub fn key(&self, s: &State, x: usize, d: u32) -> (u128, Sym) {
        let d = (d as usize).min(TICKS);
        let di = d as i32;
        let n = TICKS + 1;
        let pos = [s.fighters[0].pos, s.fighters[1].pos];
        let apart = cheb(pos[0], pos[1]);
        // ticks until each thing is ready, no more than the ticks there are
        let wait = |i: usize| {
            let f = &s.fighters[i];
            let busy = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).max(1) };
            let on = |a: Arm| if a.at < 0 { di } else { f.cd_attack[a.at as usize].max(busy).clamp(0, di) };
            Wait { step: f.cd_move.max(busy).clamp(0, di), dash: f.cd_dash.max(busy).clamp(0, di), gun: on(self.gun), burst: on(self.burst), frost: on(self.frost) }
        };
        let wait = [wait(0), wait(1)];
        let own = |i: usize, k: usize| self.far[(k * n + wait[i].step as usize) * n + wait[i].dash as usize];
        let meet = apart <= own(0, d) + own(1, d) + 1;
        let burst = [meet && wait[0].burst < di, meet && wait[1].burst < di];
        let mut far = [[0i32; TICKS + 1]; 2];
        for i in 0..2 {
            for k in 1..=d {
                far[i][k] = own(i, k) + if burst[1 - i] { uses(wait[1 - i].burst, self.burst.every, k as i32) * self.burst.far } else { 0 };
            }
        }
        // a shot fired after `k` ticks flies for the rest of them
        let gun = |i: usize| (wait[i].gun..di).any(|k| apart <= far[i][k as usize + 1] + far[1 - i][d] + self.gun.far * (di - k) + 1);
        let gun = [gun(0), gun(1)];
        let frost = |i: usize| di - wait[i].frost > self.late && apart <= far[0][d] + far[1][d] + self.frost.far;
        let frost = [frost(0), frost(1)];
        let touch = meet || gun[0] || gun[1] || frost[0] || frost[1];
        let side = |i: usize| Side { far: far[i], wait: wait[i], gun: gun[i], burst: burst[i], frost: frost[i] };
        let sides = [side(0), side(1)];
        // the picture: the other fighter to the right, no higher than it is far (where they
        // stand on a line or a diagonal two pictures show that: the lesser key is taken)
        let rel = [pos[1 - x][0] - pos[x][0], pos[1 - x][1] - pos[x][1]];
        if self.walls || rel == [0, 0] {
            return (self.print(s, x, d, &sides, touch, SYMS[0]), SYMS[0]);
        }
        let mut best = (u128::MAX, SYMS[0]);
        for t in SYMS {
            let v = t.v(rel);
            if v[0] >= v[1] && v[1] >= 0 {
                let k = self.print(s, x, d, &sides, touch, t);
                if k < best.0 {
                    best = (k, t);
                }
            }
        }
        best
    }

    /// The key in one picture.
    fn print(&self, s: &State, x: usize, d: usize, sides: &[Side; 2], touch: bool, t: Sym) -> u128 {
        let (e, map, di) = (self.e, &self.e.map, d as i32);
        let mut h = Mix(0x5BD1_E995_9D1C_A3E5 ^ self.seed, 0x27D4_EB2F_1656_67C5);
        // the ticks, and the game's last one when it is among them
        h.add(d as u64 | ((e.rules.max_ticks - s.tick).clamp(0, di) as u64) << 8 | (touch as u64) << 16);
        if touch {
            let (a, b) = (s.fighters[x].pos, s.fighters[1 - x].pos);
            let v = t.v([b[0] - a[0], b[1] - a[1]]);
            h.add(((v[0] + 512) as u64) << 16 | (v[1] + 512) as u64);
        }
        // the zone's radius in each of the ticks (it moves at the end of a tick)
        let mut radius = [0i32; TICKS];
        for (k, r) in radius[..d].iter_mut().enumerate() {
            *r = if k == 0 { s.zone_radius } else { zone_radius_at(&e.rules, map, s.tick + k as i32 - 1).min(s.zone_radius) };
        }
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|p| p.amount).unwrap_or(0);
        // the four distances (left, right, up, down) as the picture shows them
        let shown = |q: [i32; 4]| -> [i32; 4] {
            let mut out = [0; 4];
            for (i, u) in [[-1, 0], [1, 0], [0, -1], [0, 1]].into_iter().enumerate() {
                let v = t.v(u);
                out[if v[0] < 0 { 0 } else if v[0] > 0 { 1 } else if v[1] < 0 { 2 } else { 3 }] = q[i];
            }
            out
        };
        for i in [x, 1 - x] {
            let (f, o) = (&s.fighters[i], 1 - i);
            let (me, it) = (&sides[i], &sides[o]);
            let far = &me.far;
            let mut sum = Sum::default();
            // the most hp it can lose, each hit counted as unpowered and as powered
            let mut most = [0i32; 2];
            let mut lose = |v: i32, times: i32| {
                most[0] += v * times;
                most[1] += self.powered(v) * times;
            };
            let mut hurt = false;
            let mut here = touch;
            for p in s.projectiles().iter().filter(|p| p.owner as usize == o) {
                if cheb(p.pos, f.pos) > far[d] + p.speed.max(1) * di + 1 {
                    continue;
                }
                let mut on = Sum::default();
                let mut any = false;
                flown(self.rays, map, p, di, |k, a| {
                    if cheb(a, f.pos) <= far[k as usize + 1] {
                        on.at(SHOT, t.v([a[0] - f.pos[0], a[1] - f.pos[1]]), k as u64);
                        any = true;
                    }
                });
                if any {
                    // the tiles of one shot belong together: it hits once
                    sum.put(GROUP << 56 ^ on.0 ^ on.1.rotate_left(23) ^ (p.damage as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    lose((p.damage - e.rules.armor).max(1), 1);
                    hurt = true;
                    here = true;
                }
            }
            // frost already thrown: it hurts when it goes off in time, and slows a step that
            // could be followed by another in time
            let steps = me.wait.step + e.rules.move_cooldown < di;
            for a in s.areas().iter().filter(|a| a.owner as usize == o) {
                let left = (a.explodes_tick - s.tick).max(0);
                let (blast, slow) = (left < di, a.slow > 0 && steps);
                let by = if blast && !slow { far[left as usize + 1] } else { far[d] };
                if !(blast || slow) || cheb(a.pos, f.pos) > by + a.radius {
                    continue;
                }
                let v = left.min(di) as u64 | (if blast { a.damage as u64 & 0xFF } else { 0 }) << 5 | (if slow { a.slow as u64 & 15 } else { 0 }) << 13 | (a.radius as u64 & 15) << 17;
                sum.at(FROST, t.v([a.pos[0] - f.pos[0], a.pos[1] - f.pos[1]]), v);
                here = true;
                if blast {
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
                sum.at(PAD, t.v([pad.pos[0] - f.pos[0], pad.pos[1] - f.pos[1]]), (if wait <= first { 0 } else { wait as u64 }) | (health as u64) << 8);
                heals += health as i32;
                here = true;
            }
            // the zone's edges, in each tick it could be outside them
            let c = map.center;
            let mut outside = false;
            for k in 0..d {
                let (r, w) = (radius[k], far[k + 1]);
                let q = [f.pos[0] - c[0] + r, c[0] + r - f.pos[0], f.pos[1] - c[1] + r, c[1] + r - f.pos[1]];
                if q.iter().any(|v| *v < w) {
                    let q = shown(q);
                    sum.put(ZONE << 56 | (k as u64) << 48 | q.iter().fold(0u64, |a, v| a << 8 | ((*v).clamp(-w - 1, w) + 100) as u64));
                    outside = true;
                }
            }
            if outside {
                let z = &e.rules.zone;
                let mut all = 0;
                for k in 0..di {
                    let v = z.damage_base + z.damage_step * (f.ticks_outside + k).div_euclid(z.damage_step_ticks);
                    sum.put(ZONE << 56 | 1 << 55 | (k as u64) << 32 | v as u64);
                    all += v;
                }
                // (nobody's hit: never powered)
                most[0] += all;
                most[1] += all;
                here = true;
            }
            if !here {
                // nothing can happen to it, and it can do nothing
                h.add(1 << 63);
                continue;
            }
            // the map's edge, as far as it can be moved, or a shot can come back from
            let wide = far[d] + if sides[0].gun || sides[1].gun { self.gun.far * di / 2 + 1 } else { 0 };
            let mut wall = true;
            if self.walls {
                h.add(1 << 62 | (f.pos[0] as u64) << 16 | f.pos[1] as u64);
            } else {
                let q = [f.pos[0] - self.lo[0], self.hi[0] - f.pos[0], f.pos[1] - self.lo[1], self.hi[1] - f.pos[1]];
                wall = q.iter().any(|v| *v < far[d]);
                if q.iter().any(|v| *v < wide) {
                    sum.put(EDGE << 56 | shown(q).iter().fold(0u64, |a, v| a << 8 | (*v).min(wide) as u64));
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
            let most = if runs > 0 || gets { most[1] } else { most[0] };
            let hp = if f.hp <= most || (heals > 0 && f.hp + heal * heals > e.rules.max_hp) { f.hp.max(0) as u64 + 1 } else { 0 };
            let w = &me.wait;
            let when = |on: bool, v: i32| (if on { v } else { di }) as u64;
            h.add(w.step as u64 | (w.dash as u64) << 5 | when(me.gun, w.gun) << 10 | when(me.burst, w.burst) << 15 | when(me.frost, w.frost) << 20 | (runs as u64) << 25 | hp << 30 | (wide as u64) << 40 | (f.alive as u64) << 50 | (f.invulnerable as u64) << 51);
            h.add(sum.0);
            h.add(sum.1);
        }
        ((h.0 as u128) << 64) | h.1 as u128
    }
}
