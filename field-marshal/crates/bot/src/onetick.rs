//! The last tick of a solve, as a lookup.
//!
//! Almost all the work of a solve is its last tick: a game of one tick at every situation the
//! ticks before can lead to. In one tick very little can matter (who stands where, what is
//! ready, what can hit right now), so the same small game comes back again and again under
//! situations that differ in things a tick cannot reach: a timer, a shot far off, the clock.
//!
//! - `OneTick::table`: the gains of every pair of turns from far fewer engine ticks: only the
//!   pairs of moves where a repulsor hits or a pad is taken are played by the engine.
//! - `Cache`: the games already worked out, shared by every thread, of a fixed size.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use victris_engine::geom::P;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use crate::flight::{flown, Rays};
use crate::window::counts;
use victris_engine::step::{fired, walked, Go};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};

/// What one tick is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worth {
    /// to the fighter the key was made for, neither seeing the other's turn
    pub v: f64,
    /// what that fighter, and the other, can guarantee itself when the one against it answers
    /// knowing its turn
    pub floor: [i32; 2],
}

#[inline]
fn cheb(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// The one-tick rules of one map and rule set.
pub struct OneTick<'a> {
    e: &'a Engine,
    /// tiles a shot covers in a tick
    fly: i32,
    rays: Option<&'static Rays>,
}

/// After the tick: hp (before this tick's shots) and tile of each, and whether its shot of this
/// tick was powered.
#[derive(Clone, Copy)]
struct End {
    hp: [i32; 2],
    at: [P; 2],
    powered: [bool; 2],
}

/// `OneTick::taken`: side 0 is the fighter it was asked for.
struct Taken {
    /// for every pair of bodies, side 0's times the number of side 1's plus side 1's
    ends: Vec<End>,
    dashes: [Vec<bool>; 2],
    /// for every turn its body
    of: [Vec<usize>; 2],
    /// for every turn and every body of the other side, what its shot takes
    takes: [Vec<i32>; 2],
    steps: u64,
}

/// Where both fighters end for every pair of bodies (moves with or without the repulsor), side 0
/// the one it was asked for: the tile as the bit `Slab::spot` of it, no bit for a dash, which
/// cannot be hit, and every bit for a tile that has none.
pub struct Ends {
    pub at: [Vec<u128>; 2],
    /// for every turn its body
    pub of: [Vec<usize>; 2],
    pub bodies: [usize; 2],
}

impl Ends {
    /// Every tile side `z` can be on in the tick with its turn `t`, whatever the other does.
    pub fn on(&self, z: usize, t: usize) -> u128 {
        let (b, [na, nb]) = (self.of[z][t], self.bodies);
        if z == 0 { self.at[0][b * nb..(b + 1) * nb].iter().fold(0, |a, v| a | v) } else { (0..na).fold(0, |a, i| a | self.at[1][i * nb + b]) }
    }
}

/// `v` hp of a weapon's damage from a powered fighter.
fn powered(e: &Engine, v: i32) -> i32 {
    match e.rules.pickups.as_ref().and_then(|p| p.power) {
        Some(p) => (v as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
        None => v,
    }
}

fn dealt(e: &Engine, damage: i32) -> i32 {
    (damage - e.rules.armor).max(1)
}

impl<'a> OneTick<'a> {
    pub fn new(e: &'a Engine) -> OneTick<'a> {
        let fly = e.rules.attacks.iter().filter_map(|a| match a.kind { AttackKind::Projectile { speed, .. } => Some(speed.max(1)), _ => None }).max().unwrap_or(0);
        OneTick { e, fly, rays: if fly > 0 { Rays::of(fly) } else { None } }
    }

    /// The change in fighter `x`'s lead (`counts`) over one tick for every pair of turns, row by row
    /// (`ours[a]` against `theirs[b]` is at `a * theirs.len() + b`), and the engine ticks it
    /// took. Turns that are the same as their move alone are taken out of the lists first:
    /// frost thrown now hurts nobody this tick, nor does a shot that meets nobody.
    ///
    /// Most pairs of moves only bring both to a tile, and what a tile costs is worked out once.
    /// The engine plays the pairs where more happens: a repulsor that hits, a pad taken.
    pub fn table(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> (Vec<i32>, u64) {
        let (g, _, steps) = self.table_on(s, x, ours, theirs);
        (g, steps)
    }

    /// `table`, and where both end.
    pub fn table_on(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> (Vec<i32>, Ends, u64) {
        let t = self.taken(s, x, ours, theirs);
        let nb = t.dashes[1].len();
        let na = t.dashes[0].len();
        let hp = [s.fighters[x].hp, s.fighters[1 - x].hp];
        let here = counts(hp[0]) - counts(hp[1]);
        let mut gains = Vec::with_capacity(ours.len() * theirs.len());
        for (i, a) in t.of[0].iter().enumerate() {
            for (j, b) in t.of[1].iter().enumerate() {
                let end = &t.ends[a * nb + b];
                gains.push(counts(end.hp[0] - t.takes[1][j * na + a]) - counts(end.hp[1] - t.takes[0][i * nb + b]) - here);
            }
        }
        let from = [s.fighters[x].pos, s.fighters[1 - x].pos];
        let mut at = [vec![0u128; na * nb], vec![0u128; na * nb]];
        for (n, end) in t.ends.iter().enumerate() {
            for z in 0..2 {
                if !t.dashes[z][if z == 0 { n / nb } else { n % nb }] {
                    at[z][n] = Slab::spot(from[z], end.at[z]).map_or(u128::MAX, |v| 1 << v);
                }
            }
        }
        (gains, Ends { at, of: t.of, bodies: [na, nb] }, t.steps)
    }

    /// `table` before every pair's gain is written out: enough for the floor and the ceiling.
    pub fn play(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> Tick {
        let hp = [s.fighters[x].hp, s.fighters[1 - x].hp];
        let t = self.taken(s, x, ours, theirs);
        let of = |l: &[usize]| l.iter().map(|k| *k as u32).collect();
        let [ta, tb] = t.takes;
        Tick { rows: of(&t.of[0]), cols: of(&t.of[1]), nb: [t.dashes[0].len(), t.dashes[1].len()], hp: t.ends.iter().map(|k| k.hp).collect(), ta, tb, here: counts(hp[0]) - counts(hp[1]), steps: t.steps }
    }

    /// What every pair of bodies (moves with or without the repulsor) comes to, and what every
    /// shot of this tick takes from the other side's bodies.
    fn taken(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> Taken {
        let (e, map) = (self.e, &self.e.map);
        let (us, them) = (x, 1 - x);
        let kind = |t: &RawTurn| match t.attack {
            AttackIn::Named { attack, .. } => Some(&e.rules.attacks[attack as usize].kind),
            _ => None,
        };
        /// a turn: its body (the move, with the repulsor or nothing) and maybe a shot
        type Shot = Option<(usize, P)>;
        #[derive(Clone, Copy)]
        struct Body {
            turn: RawTurn,
            go: Go,
            burst: bool,
            /// the same move without the repulsor
            bare: usize,
        }
        let split = |l: &mut Vec<RawTurn>| {
            l.retain(|t| !matches!(kind(t), Some(AttackKind::Area { fuse, .. }) if *fuse > 0));
            let mut bodies: Vec<Body> = Vec::with_capacity(40);
            let mut of: Vec<(usize, Shot)> = Vec::with_capacity(l.len());
            for t in l.iter() {
                let (body, shot) = match (t.attack, kind(t)) {
                    (AttackIn::Named { attack, target: TargetIn::Tile(p) }, Some(AttackKind::Projectile { .. })) => (RawTurn { attack: RawTurn::IDLE.attack, ..*t }, Some((attack as usize, p))),
                    _ => (*t, None),
                };
                let at = bodies.iter().rposition(|b| b.turn == body).unwrap_or_else(|| {
                    let go = match (body.mv, body.dash) {
                        (_, DirIn::Dir(d)) => Go::Dash(d),
                        (DirIn::Dir(d), _) => Go::Step(d),
                        _ => Go::Stay,
                    };
                    // (the move alone comes before the same move with an attack on every list)
                    let bare = bodies.iter().rposition(|b| b.go == go && !b.burst).unwrap_or(bodies.len());
                    bodies.push(Body { turn: body, go, burst: matches!(kind(&body), Some(AttackKind::Burst { .. })), bare });
                    bodies.len() - 1
                });
                of.push((at, shot));
            }
            (bodies, of)
        };
        let (ba, mut oa) = split(ours);
        let (bb, mut ob) = split(theirs);
        let who = [us, them];
        let start = [s.fighters[us].pos, s.fighters[them].pos];
        let runs = [s.fighters[us].power_until != NO_BUFF, s.fighters[them].power_until != NO_BUFF];
        // the pads that can be taken by foot
        let reach = e.rules.dash_distance.max(1);
        let pads: Vec<P> = if e.rules.pickups.is_some() { map.pads.iter().enumerate().filter(|(k, p)| s.pads[*k].available && start.iter().any(|q| cheb(*q, p.pos) <= reach)).map(|k| k.1.pos).collect() } else { Vec::new() };
        // on a stocked pad, or something this does not know: the engine plays every pair
        let plain = !pads.contains(&start[0]) && !pads.contains(&start[1]) && reach <= NEAR && !s.fighters.iter().any(|f| f.invulnerable || !f.alive || f.hp <= 0);
        // what standing on a tile costs side `z` by the end of the tick, worked out when asked
        let mut tiles: Vec<P> = Vec::new();
        let mut harm: [Vec<(Vec<P>, i32)>; 2] = [Vec::new(), Vec::new()];
        for z in 0..2 {
            for p in s.projectiles().iter().filter(|p| p.owner as usize == who[1 - z] && cheb(p.pos, start[z]) <= reach + p.speed.max(1) + 1) {
                let mut on = Vec::with_capacity(8);
                flown(self.rays, map, p, 1, |_, t| on.push(t));
                harm[z].push((on, p.damage));
            }
        }
        let mut cost = [[i32::MIN; ((2 * NEAR + 1) * (2 * NEAR + 1)) as usize]; 2];
        let hit = |damage: i32, z: usize| if runs[z] { powered(e, dealt(e, damage)) } else { dealt(e, damage) };
        let mut standing = |z: usize, p: P, dashing: bool| -> i32 {
            let zone = if cheb(p, map.center) > s.zone_radius { e.rules.zone.damage_base + e.rules.zone.damage_step * s.fighters[who[z]].ticks_outside.div_euclid(e.rules.zone.damage_step_ticks) } else { 0 };
            if dashing {
                return zone;
            }
            let c = &mut cost[z][((p[1] - start[z][1] + NEAR) * (2 * NEAR + 1) + p[0] - start[z][0] + NEAR) as usize];
            if *c == i32::MIN {
                *c = zone
                    + harm[z].iter().filter(|h| h.0.contains(&p)).map(|h| hit(h.1, 1 - z)).sum::<i32>()
                    + s.areas().iter().filter(|a| a.owner as usize == who[1 - z] && a.explodes_tick == s.tick && map.in_blast(a.pos, a.radius, p)).map(|a| hit(a.damage, 1 - z)).sum::<i32>();
            }
            *c
        };
        let dashes = |b: &Body| matches!(b.go, Go::Dash(_));
        let hp = [s.fighters[us].hp, s.fighters[them].hp];
        // where each body ends with nobody in its way, the tiles it is on in the tick (`bit`),
        // what standing there costs, and whether it takes a pad on the way
        struct Alone {
            at: P,
            path: u64,
            cost: i32,
            pad: bool,
        }
        let mut alone = |z: usize, l: &[Body]| -> Vec<Alone> {
            l.iter()
                .map(|b| {
                    // (the other one is put off the map, where nothing meets it)
                    let (mut pad, mut path, mut at) = (false, bit(start[z]), start[z]);
                    if plain && b.go != Go::Stay {
                        at = walked(&e.rules, map, [start[z], OFF], &[b.go, Go::Stay], |_, p| {
                            pad |= pads.contains(&p);
                            path |= bit(p);
                        })[0];
                        path |= bit(at);
                    }
                    let cost = if plain { standing(z, at, dashes(b)) } else { 0 };
                    Alone { at, path, cost, pad: pad || pads.contains(&at) }
                })
                .collect()
        };
        let (la, lb) = (alone(0, &ba), alone(1, &bb));
        let mut steps = 0;
        let mut ends: Vec<End> = Vec::with_capacity(ba.len() * bb.len());
        for (a, qa) in ba.iter().zip(&la) {
            for (b, qb) in bb.iter().zip(&lb) {
                let (mut at, mut pad, mut cost) = ([qa.at, qb.at], qa.pad || qb.pad || !plain, [qa.cost, qb.cost]);
                // they can only be in each other's way on a tile both are on in the tick
                if plain && qa.path & qb.path != 0 {
                    let mut go = [Go::Stay; 2];
                    let mut from = [start[0]; 2];
                    (go[us], go[them], from[us], from[them]) = (a.go, b.go, start[0], start[1]);
                    pad = false;
                    let to = walked(&e.rules, map, from, &go, |_, p| pad |= pads.contains(&p));
                    let to = [to[us], to[them]];
                    pad |= pads.contains(&to[0]) || pads.contains(&to[1]);
                    if to[0] != at[0] {
                        cost[0] = standing(0, to[0], dashes(a));
                    }
                    if to[1] != at[1] {
                        cost[1] = standing(1, to[1], dashes(b));
                    }
                    at = to;
                }
                let touch = (a.burst || b.burst) && cheb(at[0], at[1]) == 1 && ((a.burst && !dashes(b)) || (b.burst && !dashes(a)));
                if pad || touch {
                    let mut st = *s;
                    let mut pair = [RawTurn::IDLE; 2];
                    pair[us] = a.turn;
                    pair[them] = b.turn;
                    e.step(&mut st, &pair);
                    steps += 1;
                    // a buff that ran this tick shows before it or after it
                    let power = |i: usize| s.fighters[i].power_until != NO_BUFF || st.fighters[i].power_until != NO_BUFF;
                    ends.push(End { hp: [st.fighters[us].hp, st.fighters[them].hp], at: [st.fighters[us].pos, st.fighters[them].pos], powered: [power(us), power(them)] });
                } else {
                    ends.push(End { hp: [hp[0] - cost[0], hp[1] - cost[1]], at, powered: runs });
                }
            }
        }
        // the shots of this tick: aimed from where the shooter's move ended, fired from where a
        // push left it; a dashing fighter cannot be hit. What each takes against every body of
        // the other side; one that takes nothing from any is left out.
        let mut shots = |z: usize, turns: &mut Vec<RawTurn>, of: &mut Vec<(usize, Shot)>, mine: &[Body], other: &[Body]| -> Vec<i32> {
            let n = other.len();
            let mut takes: Vec<i32> = Vec::with_capacity(of.len() * n);
            let mut kept = 0;
            for t in 0..of.len() {
                let (b, shot) = of[t];
                let from = takes.len();
                takes.resize(from + n, 0);
                let mut any = shot.is_none();
                if let Some((k, aim)) = shot {
                    let mut last = None;
                    for (o, body) in other.iter().enumerate() {
                        let cell = |p: usize, q: usize| if z == 0 { p * bb.len() + q } else { q * bb.len() + p };
                        let end = &ends[cell(b, o)];
                        let (me, you) = (end.at[z], end.at[1 - z]);
                        if dashes(body) || cheb(me, you) > self.fly + 1 {
                            continue;
                        }
                        let moved = ends[cell(mine[b].bare, body.bare)].at[z];
                        if aim == moved {
                            continue;
                        }
                        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
                        if last != Some((me, dir)) {
                            tiles.clear();
                            if let Some(p) = fired(&e.rules, k, me, dir) {
                                flown(self.rays, map, &p, 1, |_, t| tiles.push(t));
                            }
                            last = Some((me, dir));
                        }
                        if tiles.contains(&you) {
                            let d = dealt(e, e.rules.attacks[k].damage);
                            takes[from + o] = if end.powered[z] { powered(e, d) } else { d };
                            any = true;
                        }
                    }
                }
                if any {
                    of[kept] = of[t];
                    turns[kept] = turns[t];
                    kept += 1;
                } else {
                    takes.truncate(from);
                }
            }
            of.truncate(kept);
            turns.truncate(kept);
            takes
        };
        let ta = shots(0, ours, &mut oa, &ba, &bb);
        let tb = shots(1, theirs, &mut ob, &bb, &ba);
        let far = |l: &[Body]| l.iter().map(|b| dashes(b)).collect::<Vec<bool>>();
        let of = |l: &[(usize, Shot)]| l.iter().map(|t| t.0).collect::<Vec<usize>>();
        Taken { ends, dashes: [far(&ba), far(&bb)], of: [of(&oa), of(&ob)], takes: [ta, tb], steps }
    }
}

/// The game of one tick with nothing in the air, in a form to which shots in the air can be
/// added: which tiles they cross in that tick is all it takes to know what they change.
///
/// It is made of what each side loses, so it serves fighters with any hp: who loses all it has
/// loses no more (and what dying costs: `window::loses`). Only one that a pad may heal to the full has its own hp in it (`own_hp`).
pub struct Slab {
    /// for every pair of bodies: the tiles both end on, as `Slab::spot` of each; `NO` for a
    /// fighter that dashes and cannot be hit; and whether each one's shots are powered
    pub at: [Vec<u8>; 2],
    pub powered: [Vec<bool>; 2],
    pub bodies: [usize; 2],
    /// all of those tiles, by side
    pub all: [u128; 2],
    /// for every pair of bodies what side 0 loses, the other's best shot with it included
    pub loses: Vec<i16>,
    /// the turns of side 0 none of which does as well as another against every body: the body,
    pub rows: Vec<u16>,
    /// and what each body of the other loses to it, turn after turn
    pub lost: Vec<i16>,
    /// something this has no room for
    pub bad: bool,
}

/// how far a fighter can end from its tile without a dash (a step and a push)
pub const SLAB_FAR: i32 = 5;
/// the bit of no tile
pub const NO: u8 = 127;
/// the hp both fighters are given for a slab
const SLAB_HP: i32 = 95;

impl Slab {
    /// The number of the tile `p` for a fighter that stands on `from`.
    #[inline]
    pub fn spot(from: P, p: P) -> Option<u8> {
        let (x, y) = (p[0] - from[0] + SLAB_FAR, p[1] - from[1] + SLAB_FAR);
        let n = 2 * SLAB_FAR + 1;
        (x >= 0 && y >= 0 && x < n && y < n).then_some((y * n + x) as u8)
    }
}

impl<'a> OneTick<'a> {
    /// The hp a shot of `damage` takes, by a powered fighter or not.
    pub fn hit(&self, damage: i32, power: bool) -> i32 {
        let d = dealt(self.e, damage);
        if power { powered(self.e, d) } else { d }
    }

    /// The tiles a shot in the air crosses in this tick, numbered from the tile `you` (`Slab::spot`).
    pub fn crosses(&self, p: &victris_engine::state::Projectile, you: P) -> u128 {
        let mut on = 0u128;
        flown(self.rays, &self.e.map, p, 1, |_, t| {
            if let Some(n) = Slab::spot(you, t) {
                on |= 1 << n;
            }
        });
        on
    }

    /// Whether a pad may heal fighter `i` to the full, so that its hp matters to a slab.
    pub fn own_hp(&self, s: &State, i: usize) -> bool {
        let (e, f) = (self.e, &s.fighters[i]);
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        f.hp + heal > e.rules.max_hp && e.map.pads.iter().zip(&s.pads).any(|(p, q)| q.available && p.kind == victris_engine::map::PadKind::Health && cheb(f.pos, p.pos) <= NEAR + 1)
    }

    fn slab_hp(&self, s: &State, i: usize) -> i32 {
        if self.own_hp(s, i) { s.fighters[i].hp } else { SLAB_HP }
    }

    /// Everything the game of one tick depends on when nothing is in the air, but for the hp.
    /// `lists`: of each fighter a digest of its turns, which say all that its timers and its
    /// state can (two that differ only in a weapon that reaches nobody have one list), and how
    /// far it can be from where it is by the end of the tick, pushed or not.
    pub fn slab_key(&self, s: &State, x: usize, lists: [(u64, i32); 2]) -> u128 {
        let e = self.e;
        let mut h = (0x9E37_79B9_7F4A_7C15u64, e as *const Engine as u64);
        let mut add = |v: i64| {
            h.0 = (h.0 ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
            h.1 = (h.1.rotate_left(31) ^ (v as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
        };
        for i in [x, 1 - x] {
            let f = &s.fighters[i];
            add(f.pos[0] as i64 | (f.pos[1] as i64) << 16 | (f.invulnerable as i64) << 48 | (f.alive as i64) << 49);
            let power = if f.power_until == NO_BUFF { 7 } else { (f.power_until - s.tick).clamp(-2, 2) as i64 & 7 };
            // (the zone where it can get out of it, and what being outside costs by now)
            let out = cheb(f.pos, e.map.center) + lists[i].1 > s.zone_radius;
            add(lists[i].0 as i64);
            add(self.slab_hp(s, i) as i64);
            add(power << 16 | (if out { s.zone_radius as i64 + 1 } else { 0 }) << 24 | (if out { f.ticks_outside as i64 + 1 } else { 0 }) << 40);
        }
        if e.rules.pickups.is_some() {
            for (n, (p, q)) in e.map.pads.iter().zip(&s.pads).enumerate() {
                if q.available && s.fighters.iter().zip(&lists).any(|(f, l)| cheb(f.pos, p.pos) <= l.1) {
                    add(1000 + n as i64);
                }
            }
        }
        for a in s.areas().iter().filter(|a| a.explodes_tick == s.tick) {
            let them = 1 - a.owner as usize;
            if cheb(a.pos, s.fighters[them].pos) > a.radius + lists[them].1 {
                continue;
            }
            let v = a.pos[0] as i64 | (a.pos[1] as i64) << 8 | (a.radius as i64) << 16 | (a.damage as i64) << 24 | ((a.owner as usize == x) as i64) << 40 | 1 << 41;
            add(v);
        }
        (h.0 as u128) << 64 | h.1 as u128
    }

    /// `ours` and `theirs`: every turn of both, fighter `x`'s first.
    pub fn slab(&self, s: &State, x: usize, mut ours: Vec<RawTurn>, mut theirs: Vec<RawTurn>) -> Slab {
        let mut st = s.clone();
        st.n_projectiles = 0;
        for i in 0..2 {
            st.fighters[i].hp = self.slab_hp(s, i);
        }
        let hp = [st.fighters[x].hp, st.fighters[1 - x].hp];
        let t = self.taken(&st, x, &mut ours, &mut theirs);
        let (na, nb) = (t.dashes[0].len(), t.dashes[1].len());
        let who = [st.fighters[x].pos, st.fighters[1 - x].pos];
        let mut bad = st.fighters.iter().any(|f| f.invulnerable || !f.alive) || nb > 64;
        let mut at = [vec![NO; na * nb], vec![NO; na * nb]];
        let mut power = [vec![false; na * nb], vec![false; na * nb]];
        for a in 0..na {
            for b in 0..nb {
                let n = a * nb + b;
                let end = &t.ends[n];
                for z in 0..2 {
                    power[z][n] = end.powered[z];
                    if !t.dashes[z][if z == 0 { a } else { b }] {
                        match Slab::spot(who[z], end.at[z]) {
                            Some(v) => at[z][n] = v,
                            None => bad = true,
                        }
                    }
                    bad |= end.hp[z] <= 0;
                }
            }
        }
        // against each body the best shot the other can add to it
        let mut loses = vec![0i16; na * nb];
        for (j, b) in t.of[1].iter().enumerate() {
            for a in 0..na {
                loses[a * nb + b] = loses[a * nb + b].max(t.takes[1][j * na + a] as i16);
            }
        }
        for (l, end) in loses.iter_mut().zip(&t.ends) {
            *l += (hp[0] - end.hp[0]) as i16;
        }
        let (mut rows, mut lost): (Vec<u16>, Vec<i16>) = (Vec::with_capacity(na), Vec::with_capacity(na * nb));
        let mut row = vec![0i16; nb];
        for (i, a) in t.of[0].iter().enumerate() {
            for (b, v) in row.iter_mut().enumerate() {
                *v = (hp[1] - t.ends[a * nb + b].hp[1] + t.takes[0][i * nb + b]) as i16;
            }
            let a = *a as u16;
            if rows.iter().zip(lost.chunks_exact(nb)).any(|(r, l)| *r == a && l.iter().zip(&row).all(|(r, q)| r >= q)) {
                continue;
            }
            // (those no better than it anywhere go)
            let mut kept = 0;
            for k in 0..rows.len() {
                if rows[k] == a && lost[k * nb..(k + 1) * nb].iter().zip(&row).all(|(p, q)| p <= q) {
                    continue;
                }
                if kept < k {
                    rows[kept] = rows[k];
                    lost.copy_within(k * nb..(k + 1) * nb, kept * nb);
                }
                kept += 1;
            }
            rows.truncate(kept);
            lost.truncate(kept * nb);
            rows.push(a);
            lost.extend_from_slice(&row);
        }
        let all = [0, 1].map(|z| at[z].iter().filter(|v| **v != NO).fold(0u128, |a, v| a | 1 << v));
        Slab { at, powered: power, bodies: [na, nb], all, loses, rows, lost, bad }
    }
}

/// the farthest a fighter can go by itself in a tick that `table` has room for
const NEAR: i32 = 6;
/// A tile as one bit of 64. Tiles eight apart share a bit, which only costs a second look.
fn bit(p: P) -> u64 {
    1 << ((p[1] & 7) * 8 + (p[0] & 7))
}

/// a tile off every map
const OFF: P = [-1000, -1000];

/// One-tick games already worked out: a table of fixed size every thread reads and writes
/// without a lock. A slot holds one game; a new game takes the slot of the old one. The key is
/// stored mixed with the answer, so a slot half written by two threads matches no key.
pub struct Cache {
    slots: Pages,
    mask: usize,
    /// a table of last ticks: its floors are kept short, next to the tiles the answer rests on
    /// (`last_put` in `ones.metal`)
    ones: bool,
}

/// What a last tick's floors are kept as, a side in 7 bits, and that it is not known on which tiles
/// the answer rests (25 bits a side, all of them set). One over 63 is kept as 63, which holds too; for
/// one under -63 nothing is said, `UNSAID`, and it comes back as `NO_FLOOR`.
const NO_TILES: u64 = !0 << 14;
const UNSAID: i32 = -64;
const NO_FLOOR: i32 = -1000;
fn short_floors(f: [i32; 2]) -> u64 {
    let q = |v: i32| v.clamp(UNSAID, 63) as u64 & 127;
    q(f[0]) << 7 | q(f[1])
}
fn long_floors(l: u64) -> [i32; 2] {
    [((l << 50) as i64 >> 57) as i32, ((l << 57) as i64 >> 57) as i32].map(|v| if v == UNSAID { NO_FLOOR } else { v })
}

/// Slots in whole pages of memory, so that the GPU can read them where they are.
struct Pages {
    at: *mut [AtomicU64; 4],
    n: usize,
}

/// bytes of a page
const PAGE: usize = 16384;

impl Pages {
    fn of(n: usize) -> std::alloc::Layout {
        std::alloc::Layout::from_size_align((n * 32).next_multiple_of(PAGE), PAGE).unwrap()
    }
    fn new(n: usize) -> Pages {
        // SAFETY: the size is not 0, and all zeros is a slot
        let at = unsafe { std::alloc::alloc_zeroed(Pages::of(n)) } as *mut [AtomicU64; 4];
        assert!(!at.is_null(), "no room for a table of {n}");
        Pages { at, n }
    }
}
impl std::ops::Deref for Pages {
    type Target = [[AtomicU64; 4]];
    #[inline]
    fn deref(&self) -> &[[AtomicU64; 4]] {
        // SAFETY: `n` slots were made there
        unsafe { std::slice::from_raw_parts(self.at, self.n) }
    }
}
impl Drop for Pages {
    fn drop(&mut self) {
        // SAFETY: made with this layout
        unsafe { std::alloc::dealloc(self.at as *mut u8, Pages::of(self.n)) }
    }
}
// SAFETY: atomics, and the memory is this value's alone
unsafe impl Send for Pages {}
unsafe impl Sync for Pages {}

impl Cache {
    /// `1 << bits` slots of 32 bytes.
    pub fn new(bits: u32) -> Cache {
        let n = 1usize << bits;
        Cache { slots: Pages::new(n), mask: n - 1, ones: false }
    }

    /// The same for last ticks, as the GPU keeps them too.
    pub fn new_ones(bits: u32) -> Cache {
        Cache { ones: true, ..Cache::new(bits) }
    }

    /// This key is about to be looked up.
    #[inline]
    pub fn soon(&self, key: u128) {
        crate::mill::soon(&self.slots[(key >> 64) as usize & self.mask]);
    }

    /// Where the slots are, the bytes there (whole pages), and the last slot's number.
    pub fn memory(&self) -> (*const u8, usize, u32) {
        (self.slots.at as *const u8, Pages::of(self.slots.n).size(), self.mask as u32)
    }

    pub fn get(&self, k: u128) -> Option<Worth> {
        let (v, l) = self.bits(k)?;
        if self.ones {
            return Some(Worth { v: f64::from_bits(v), floor: long_floors(l) });
        }
        Some(Worth { v: f64::from_bits(v), floor: [(l >> 32) as i32, l as i32] })
    }

    /// Two numbers kept under `k`.
    pub fn bits(&self, k: u128) -> Option<(u64, u64)> {
        let s = &self.slots[(k >> 64) as usize & self.mask];
        let (a, b, v, l) = (s[0].load(Relaxed), s[1].load(Relaxed), s[2].load(Relaxed), s[3].load(Relaxed));
        // (an empty slot is all zeros, and no key is)
        if a ^ v != (k >> 64) as u64 || b ^ l.rotate_left(17) ^ v != k as u64 {
            return None;
        }
        Some((v, l))
    }

    pub fn put(&self, k: u128, w: Worth) {
        self.put_bits(k, w.v.to_bits(), if self.ones { short_floors(w.floor) | NO_TILES } else { (w.floor[0] as u32 as u64) << 32 | w.floor[1] as u32 as u64 });
    }

    pub fn put_bits(&self, k: u128, v: u64, l: u64) {
        let s = &self.slots[(k >> 64) as usize & self.mask];
        s[0].store((k >> 64) as u64 ^ v, Relaxed);
        s[1].store(k as u64 ^ l.rotate_left(17) ^ v, Relaxed);
        s[2].store(v, Relaxed);
        s[3].store(l, Relaxed);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use victris_engine::pvnet::turns_full;

    /// a small generator, so the positions are the same on every run
    struct Dice(u64);
    impl Dice {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % n
        }
    }

    /// `turns_full`, the step onto the other's tile, which that leaves out (it goes there when the
    /// other moves off, and can be sure of the repulsor), and every shot also led onto the tiles
    /// around the other fighter
    pub(crate) fn turns(e: &Engine, s: &State, seat: usize) -> Vec<RawTurn> {
        let mut out = Vec::new();
        turns_full(e, s, seat, &[None; 3], 2, &mut out);
        let (f, at) = (&s.fighters[seat], s.fighters[1 - seat].pos);
        let on = (0..8u8).find(|d| [f.pos[0] + victris_engine::geom::DIR_VEC[*d as usize][0], f.pos[1] + victris_engine::geom::DIR_VEC[*d as usize][1]] == at && !e.map.step_blocked(f.pos, *d));
        if let (Some(d), true) = (on, f.cd_move <= 0 && f.state == victris_engine::state::FState::Idle && f.alive && s.fighters[1 - seat].alive) {
            out.push(RawTurn::step(d));
            if let Some(i) = e.rules.attacks.iter().enumerate().position(|(i, a)| f.cd_attack[i] <= 0 && matches!(a.kind, AttackKind::Burst { .. })) {
                out.push(RawTurn::step(d).with_burst(i as u8));
            }
        }
        for i in 0..out.len() {
            if let AttackIn::Named { attack, target: TargetIn::Tile(p) } = out[i].attack {
                if p == at && matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                    for d in victris_engine::geom::DIR_VEC {
                        let q = [p[0] + d[0], p[1] + d[1]];
                        if !e.map.is_wall(q) {
                            out.push(RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(q) }, ..out[i] });
                        }
                    }
                }
            }
        }
        out
    }

    /// Positions from games of random turns that start close together and often hurt.
    pub(crate) fn positions(mut see: impl FnMut(&Engine, &State)) {
        let mut dice = Dice(7);
        for map in victris_engine::shipped::MAP_NAMES {
            let e = Engine::shipped(map);
            for game in 0..24 {
                let mut s = e.new_match(game);
                s.tick = [0, 230, 420][game as usize % 3];
                s.zone_radius = victris_engine::step::zone_radius_at(&e.rules, &e.map, s.tick);
                for i in 0..2 {
                    loop {
                        let p = [e.map.center[0] + dice.next(7) as i32 - 3, e.map.center[1] + dice.next(7) as i32 - 3];
                        if !e.map.is_wall(p) && s.fighters[1 - i].pos != p {
                            s.fighters[i].pos = p;
                            break;
                        }
                    }
                    s.fighters[i].hp = [130, 60, 20, 9][dice.next(4)];
                    s.fighters[i].power_until = if dice.next(4) == 0 { s.tick + dice.next(6) as i32 } else { NO_BUFF };
                }
                for p in s.pads.iter_mut() {
                    p.available = dice.next(2) == 0;
                }
                for _ in 0..30 {
                    if s.result.is_some() {
                        break;
                    }
                    see(&e, &s);
                    let (a, b) = (turns(&e, &s, 0), turns(&e, &s, 1));
                    e.step(&mut s, &[a[dice.next(a.len())], b[dice.next(b.len())]]);
                }
            }
        }
    }

    /// The gains of every pair, played by the engine, frost turns left out.
    fn played(e: &Engine, s: &State, x: usize, ours: &[RawTurn], theirs: &[RawTurn]) -> Vec<i32> {
        let lead = |s: &State| counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp);
        let mut out = Vec::new();
        for a in ours {
            for b in theirs {
                let mut st = *s;
                let mut pair = [RawTurn::IDLE; 2];
                pair[x] = *a;
                pair[1 - x] = *b;
                e.step(&mut st, &pair);
                out.push(lead(&st) - lead(s));
            }
        }
        out
    }

    #[test]
    fn the_table_is_what_the_engine_plays() {
        let mut n = 0;
        positions(|e, s| {
            let (mut ours, mut theirs) = (turns(e, s, 0), turns(e, s, 1));
            let (g, _) = OneTick::new(e).table(s, 0, &mut ours, &mut theirs);
            assert_eq!(g, played(e, s, 0, &ours, &theirs), "tick {} of {}", s.tick, e.map.name);
            let (nr, nc) = (ours.len(), theirs.len());
            let lo = (0..nr).map(|i| *g[i * nc..(i + 1) * nc].iter().min().unwrap()).max().unwrap();
            let hi = (0..nc).map(|j| (0..nr).map(|i| g[i * nc + j]).max().unwrap()).min().unwrap();
            assert_eq!(OneTick::new(e).play(s, 0, &mut ours, &mut theirs).bounds(), (lo, hi));
            n += g.len();
        });
        assert!(n > 100_000, "{n}");
    }

    /// Every turn with a shot at every tile within 3 of the other fighter: a long list.
    #[cfg(feature = "gpu")]
    pub(crate) fn many(e: &Engine, s: &State, seat: usize, out: &mut Vec<RawTurn>) {
        *out = turns(e, s, seat);
        let Some(gun) = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })) else { return };
        let (f, at) = (&s.fighters[seat], s.fighters[1 - seat].pos);
        if f.state != victris_engine::state::FState::Idle || f.cd_attack[gun] > 0 {
            return;
        }
        for i in 0..out.len() {
            if out[i].attack == AttackIn::None {
                for k in 0..49 {
                    out.push(out[i].with_attack(gun as u8, [at[0] + k % 7 - 3, at[1] + k / 7 - 3]));
                }
            }
        }
    }

    /// Needs a GPU: cargo test --features gpu
    #[cfg(feature = "gpu")]
    #[test]
    fn the_gpu_has_the_same_floor_and_ceiling() {
        use victris_gpu::last::{Game, LastGpu};
        let mut gpu = LastGpu::open().unwrap();
        let mut all: Vec<(&'static Engine, State)> = Vec::new();
        positions(|e, s| {
            let e = match all.last() {
                Some(l) if l.0.map.name == e.map.name => l.0,
                _ => Box::leak(Box::new(e.clone())),
            };
            all.push((e, *s));
        });
        let short = |e: &Engine, s: &State, seat: usize, out: &mut Vec<RawTurn>| *out = turns(e, s, seat);
        let (mut open, mut back, mut worth) = (0, 0, 0);
        for list in [&short as &dyn Fn(&Engine, &State, usize, &mut Vec<RawTurn>), &many] {
            // (the lists it keeps are of the other kind)
            gpu.forget_sides();
            for x in 0..2 {
                let games: Vec<Game> = all.iter().map(|(e, s)| Game { e, s, x }).collect();
                let mut out = Vec::new();
                for part in games.chunks(700) {
                    gpu.play(part, list, &mut out).unwrap();
                    for (q, got) in part.iter().zip(&out) {
                        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
                        list(q.e, q.s, x, &mut ours);
                        list(q.e, q.s, 1 - x, &mut theirs);
                        let want = OneTick::new(q.e).play(q.s, x, &mut ours, &mut theirs).bounds();
                        back += got.is_none() as usize;
                        open += (want.0 != want.1) as usize;
                        worth += (want != (0, 0)) as usize;
                        assert!(got.is_none() || *got == Some(want), "{got:?} for {want:?}, seat {x}, tick {} of {}: {:?}", q.s.tick, q.e.map.name, q.s);
                    }
                }
            }
        }
        eprintln!("{} positions, {open} open, {worth} not nothing, {back} sent back, {:?}", all.len() * 4, gpu.trips);
        // (that the test has seen something: games with no plain answer, and with an answer
        // other than nothing)
        assert!(back * 50 < all.len() * 4 && open > 20 && worth > 500, "{back} sent back, {open} open, {worth} not nothing");
    }

    #[test]
    fn frost_thrown_now_hurts_nobody_this_tick() {
        positions(|e, s| {
            let all = turns(e, s, 0);
            let theirs = turns(e, s, 1);
            let g = played(e, s, 0, &all, &theirs);
            for (i, t) in all.iter().enumerate() {
                if matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Area { .. })) {
                    let alone = all.iter().position(|q| *q == RawTurn { attack: RawTurn::IDLE.attack, ..*t }).unwrap();
                    let n = theirs.len();
                    assert_eq!(g[i * n..(i + 1) * n], g[alone * n..(alone + 1) * n]);
                }
            }
        });
    }

    #[test]
    fn one_key_one_floor_and_ceiling() {
        let mut met: HashMap<u128, (i32, i32)> = HashMap::new();
        let (mut again, mut n) = (0, 0);
        positions(|e, s| {
            // the same position with things a tick cannot reach changed too
            let mut far = *s;
            for f in far.fighters.iter_mut() {
                f.cd_shout += 3;
                f.damage_dealt += 5;
                for c in f.cd_attack.iter_mut().filter(|c| **c > 0) {
                    *c += 1;
                }
            }
            for s in [s, &far] {
                let k = crate::window::Window::new(e).key(s, 0, 1).0;
                let (ours, theirs) = (turns(e, s, 0), turns(e, s, 1));
                let (g, w) = (played(e, s, 0, &ours, &theirs), theirs.len());
                let lo = (0..ours.len()).map(|i| *g[i * w..(i + 1) * w].iter().min().unwrap()).max().unwrap();
                let hi = (0..w).map(|j| (0..ours.len()).map(|i| g[i * w + j]).max().unwrap()).min().unwrap();
                n += 1;
                if let Some(old) = met.insert(k, (lo, hi)) {
                    again += 1;
                    assert_eq!(old, (lo, hi), "tick {} of {}: {:?}", s.tick, e.map.name, s.fighters);
                }
            }
        });
        assert!(again * 2 >= n, "{again} of {n}");
    }

    #[test]
    fn a_near_death_fighter_counts_its_hp() {
        let e = Engine::shipped("arena-21");
        let win = crate::window::Window::new(&e);
        let mut s = e.new_match(1);
        s.fighters[0].pos = [12, 9];
        s.fighters[1].pos = [10, 9];
        for p in s.pads.iter_mut() {
            p.available = false;
            p.respawn_tick = s.tick + 100;
        }
        let mut key = |hp: i32| {
            s.fighters[0].hp = hp;
            win.key(&s, 0, 2).0
        };
        assert_ne!(key(6), key(9));
        assert_eq!(key(100), key(90));
    }

    /// Where a last tick is answered without a game, the answer is the game's floor and ceiling.
    #[test]
    fn a_settled_tick_is_what_its_game_gives() {
        let (mut n, mut all) = (0, 0);
        positions(|e, s| {
            let win = crate::window::Window::new(e);
            all += 1;
            if let Some(v) = win.settled(s, 0, &win.look(s, 1)) {
                let (ours, theirs) = (turns(e, s, 0), turns(e, s, 1));
                let (g, w) = (played(e, s, 0, &ours, &theirs), theirs.len());
                let lo = (0..ours.len()).map(|i| *g[i * w..(i + 1) * w].iter().min().unwrap()).max().unwrap();
                let hi = (0..w).map(|j| (0..ours.len()).map(|i| g[i * w + j]).max().unwrap()).min().unwrap();
                n += 1;
                assert_eq!((lo, hi), (v, v), "tick {} of {}: {:?}", s.tick, e.map.name, s);
            }
        });
        assert!(n * 10 > all, "{n} of {all}");
    }

    /// `s` with everything on it turned about the middle of the map.
    fn turned(e: &Engine, s: &State, by: crate::store::Sym) -> State {
        let c = e.map.center;
        let sub = victris_engine::geom::SUB as i32;
        let v = |p: P| {
            let q = by.v([p[0] - c[0], p[1] - c[1]]);
            [q[0] + c[0], q[1] + c[1]]
        };
        let mut t = *s;
        for f in t.fighters.iter_mut() {
            f.pos = v(f.pos);
        }
        let n = t.n_projectiles as usize;
        for p in t.projectiles[..n].iter_mut() {
            (p.origin, p.target, p.pos) = (v(p.origin), v(p.target), v(p.pos));
            let q = by.v([p.exact_pos[0] - c[0] * sub, p.exact_pos[1] - c[1] * sub]);
            p.exact_pos = [q[0] + c[0] * sub, q[1] + c[1] * sub];
        }
        let n = t.n_areas as usize;
        for a in t.areas[..n].iter_mut() {
            (a.pos, a.origin) = (v(a.pos), v(a.origin));
        }
        t
    }

    /// A position turned or mirrored has the same key, and a turn kept in the picture of the
    /// one is, taken out in the picture of the other, the same turn there.
    #[test]
    fn a_turned_position_is_the_same_one() {
        use crate::store::{pack, unpack, SYMS};
        let mut dice = Dice(11);
        let mut n = 0;
        positions(|e, s| {
            if e.map.name != "arena-21" {
                return;
            }
            let mut s = *s;
            for p in s.pads.iter_mut() {
                p.available = false;
                p.respawn_tick = s.tick + 1000;
            }
            let win = crate::window::Window::new(e);
            let t = turned(e, &s, SYMS[dice.next(8)]);
            let x = dice.next(2);
            for d in 1..=4 {
                assert_eq!(win.key(&s, x, d).0, win.key(&t, x, d).0, "tick {} {:?}", s.tick, s.fighters);
            }
            let (from, to) = (win.key(&s, x, 1).1, win.key(&t, x, 1).1);
            let (ours, theirs) = (turns(e, &s, x), turns(e, &s, 1 - x));
            let over = |l: &[RawTurn], i: usize| -> Vec<RawTurn> { l.iter().map(|q| unpack(pack(q, s.fighters[i].pos, from).unwrap(), t.fighters[i].pos, to)).collect() };
            assert_eq!(played(e, &s, x, &ours, &theirs), played(e, &t, x, &over(&ours, x), &over(&theirs, 1 - x)), "tick {} {:?}", s.tick, s.fighters);
            n += 1;
        });
        assert!(n > 200, "{n}");
    }

    #[test]
    fn the_cache_gives_back_what_it_was_given() {
        let c = Cache::new(10);
        let key = |i: u64| (i as u128).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
        let w = |i: u64| Worth { v: i as f64 / 3.0 - 7.0, floor: [-(i as i32), i as i32 % 13] };
        assert!(c.get(key(5)).is_none());
        for i in 1..3000 {
            c.put(key(i), w(i));
            assert_eq!(c.get(key(i)), Some(w(i)));
        }
        // a slot taken by another game gives nothing, never the other's answer
        let held = (1..3000).filter(|i| c.get(key(*i)).map(|g| assert_eq!(g, w(*i))).is_some()).count();
        assert!(held <= 1024 && held > 500, "{held}");
        // one of last ticks
        let c = Cache::new_ones(10);
        for f in [[0, 0], [63, -63], [-1, 1], [5, -40]] {
            c.put(key(7), Worth { v: 0.25, floor: f });
            assert_eq!(c.get(key(7)), Some(Worth { v: 0.25, floor: f }));
        }
        c.put(key(7), Worth { v: 0.25, floor: [64, 0] });
        assert_eq!(c.get(key(7)), None);
    }
}

/// One tick played for every pair of bodies (a move, with the repulsor or nothing), and what
/// each turn's shot takes from each body of the other side.
pub struct Tick {
    /// the body of each of our turns, and of theirs
    pub(crate) rows: Vec<u32>,
    pub(crate) cols: Vec<u32>,
    /// bodies: ours, theirs
    nb: [usize; 2],
    /// hp of both after the tick before this tick's shots, for each of our bodies against each
    /// of theirs
    hp: Vec<[i32; 2]>,
    /// what our turn takes from each of their bodies, and theirs from each of ours
    pub(crate) ta: Vec<i32>,
    pub(crate) tb: Vec<i32>,
    here: i32,
    /// the engine ticks it took
    pub steps: u64,
}

impl Tick {
    /// Every pair's gain, row by row.
    pub fn gains(&self) -> Vec<i32> {
        let [na, nb] = self.nb;
        let mut gains = Vec::with_capacity(self.rows.len() * self.cols.len());
        for (i, a) in self.rows.iter().enumerate() {
            for (j, b) in self.cols.iter().enumerate() {
                let hp = &self.hp[*a as usize * nb + *b as usize];
                gains.push(counts(hp[0] - self.tb[j * na + *a as usize]) - counts(hp[1] - self.ta[i * nb + *b as usize]) - self.here);
            }
        }
        gains
    }

    /// The best of our turns' least gains, and the least of their turns' most: against one
    /// turn, the best answer among the turns of one body is the one that takes the most.
    pub fn bounds(&self) -> (i32, i32) {
        let [na, nb] = self.nb;
        // what the best turn of each body takes from each body of the other side (-1: the
        // body has no turn left)
        let most = |of: &[u32], takes: &[i32], n: usize, m: usize| {
            let mut out = vec![-1i32; n * m];
            for (t, b) in of.iter().enumerate() {
                let to = &mut out[*b as usize * m..(*b as usize + 1) * m];
                for (o, v) in to.iter_mut().zip(&takes[t * m..(t + 1) * m]) {
                    *o = (*o).max(*v);
                }
            }
            out
        };
        let (ma, mb) = (most(&self.rows, &self.ta, na, nb), most(&self.cols, &self.tb, nb, na));
        let mut floor = i32::MIN;
        for (i, a) in self.rows.iter().enumerate() {
            let a = *a as usize;
            let mut least = i32::MAX;
            for b in 0..nb {
                let t = mb[b * na + a];
                if t >= 0 {
                    let hp = &self.hp[a * nb + b];
                    least = least.min(counts(hp[0] - t) - counts(hp[1] - self.ta[i * nb + b]));
                }
            }
            floor = floor.max(least);
        }
        let mut ceiling = i32::MAX;
        for (j, b) in self.cols.iter().enumerate() {
            let b = *b as usize;
            let mut best = i32::MIN;
            for a in 0..na {
                let t = ma[a * nb + b];
                if t >= 0 {
                    let hp = &self.hp[a * nb + b];
                    best = best.max(counts(hp[0] - self.tb[j * na + a]) - counts(hp[1] - t));
                }
            }
            ceiling = ceiling.min(best);
        }
        (floor - self.here, ceiling - self.here)
    }
}
