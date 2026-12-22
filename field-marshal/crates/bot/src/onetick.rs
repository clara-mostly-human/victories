//! The last tick of a solve, as a lookup.
//!
//! Almost all the work of a solve is its last tick: a game of one tick at every situation the
//! ticks before can lead to. In one tick very little can matter (who stands where, what is
//! ready, what can hit right now), so the same small game comes back again and again under
//! situations that differ in things a tick cannot reach: a timer, a shot far off, the clock.
//!
//! - `OneTick::key`: everything that can change what one tick is worth, and nothing else. Two
//!   situations with one key have the same gains for the same turns.
//! - `OneTick::table`: the gains of every pair of turns from far fewer engine ticks: only the
//!   pairs of moves where a repulsor hits or a pad is taken are played by the engine.
//! - `Cache`: the games already worked out, shared by every thread, of a fixed size.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::{first_tiles, swept, walked, Go};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};

/// What one tick is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worth {
    /// to the fighter the key was made for, neither seeing the other's turn
    pub v: f64,
    /// what each fighter can guarantee itself when the other answers knowing its turn
    pub floor: [i32; 2],
}

struct Mix(u64, u64);
impl Mix {
    #[inline]
    fn add(&mut self, x: i64) {
        let x = x as u64;
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
    fn text(&mut self, t: &str) {
        for b in t.bytes() {
            self.add(b as i64);
        }
    }
}

#[inline]
fn cheb(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// The one-tick rules of one map and rule set.
pub struct OneTick<'a> {
    e: &'a Engine,
    /// the rules, and the rules with the map
    rules: u64,
    map: u64,
    /// the most a powered hit takes: a shot, and a repulsor with all a push can add
    shot: i32,
    burst: i32,
    /// tiles a shot covers in a tick, and the repulsor's push
    fly: i32,
    push: i32,
    /// the walls within 0 to `wide` tiles of every tile
    wide: i32,
    walls: Vec<Sum>,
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

/// Can fighter `i`'s exact hp change what the next `d` ticks are worth? Only when it can lose
/// all of it in them (a kill counts the hp that was left), or when a heal in them can be cut
/// short at full hp. `reach`: how far each fighter can be moved in that time.
pub fn hp_matters(e: &Engine, s: &State, i: usize, d: i32, reach: [i32; 2]) -> bool {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let apart = cheb(f.pos, o.pos);
    let mut most = 0;
    for p in s.projectiles() {
        if p.owner as usize != i && cheb(p.pos, f.pos) <= p.speed.max(1) * d + reach[i] + 1 {
            most += powered(e, dealt(e, p.damage));
        }
    }
    for a in s.areas() {
        if a.owner as usize != i && a.explodes_tick - s.tick < d && cheb(a.pos, f.pos) <= a.radius + reach[i] {
            most += powered(e, dealt(e, a.damage));
        }
    }
    for (k, a) in e.rules.attacks.iter().enumerate() {
        // how often it can go off (or land) in the time
        let first = o.cd_attack[k].max(0);
        let left = match a.kind {
            AttackKind::Area { fuse, .. } => d - first - fuse,
            _ => d - first,
        };
        if left <= 0 {
            continue;
        }
        let times = 1 + (left - 1) / a.cooldown.max(1);
        let one = match a.kind {
            AttackKind::Projectile { speed, .. } if apart <= reach[0] + reach[1] + speed.max(1) * d + 1 => powered(e, dealt(e, a.damage)),
            AttackKind::Area { range, radius, .. } if apart <= reach[0] + reach[1] + range + radius => powered(e, dealt(e, a.damage)),
            AttackKind::Burst { .. } if apart <= reach[0] + reach[1] + 1 => powered(e, dealt(e, a.damage)) + powered(e, e.rules.wall_slam_damage) + powered(e, e.rules.fighter_collision_damage),
            _ => 0,
        };
        most += times * one;
    }
    let radius = victris_engine::step::zone_radius_at(&e.rules, &e.map, s.tick + d).min(s.zone_radius);
    if cheb(f.pos, e.map.center) + reach[i] > radius {
        let z = &e.rules.zone;
        most += (0..d).map(|k| z.damage_base + z.damage_step * (f.ticks_outside + k).div_euclid(z.damage_step_ticks)).sum::<i32>();
    }
    if f.hp <= most {
        return true;
    }
    let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|h| h.amount).unwrap_or(0);
    let pads = e.map.pads.iter().enumerate().filter(|(k, p)| matches!(p.kind, PadKind::Health) && cheb(p.pos, f.pos) <= reach[i] && (s.pads[*k].available || s.pads[*k].respawn_tick - s.tick <= d)).count() as i32;
    f.hp + heal * pads > e.rules.max_hp
}

impl<'a> OneTick<'a> {
    pub fn new(e: &'a Engine) -> OneTick<'a> {
        let mut h = Mix(0x4528_21E6_38D0_1377, 0xBE54_66CF_34E9_0C6C);
        h.text(&e.rules.hash);
        h.add(e.rules.legacy_pickups as i64);
        let rules = h.0 ^ h.1;
        h.text(&e.map.name);
        let (mut shot, mut burst, mut fly, mut push) = (0, 0, 0, 0);
        for a in &e.rules.attacks {
            match a.kind {
                AttackKind::Projectile { speed, .. } => {
                    shot = shot.max(powered(e, dealt(e, a.damage)));
                    fly = fly.max(speed.max(1));
                }
                AttackKind::Burst { push: p } => {
                    burst = burst.max(powered(e, dealt(e, a.damage)) + powered(e, e.rules.wall_slam_damage) + powered(e, e.rules.fighter_collision_damage));
                    push = push.max(p);
                }
                AttackKind::Area { .. } => {}
            }
        }
        let wide = e.rules.dash_distance.max(1) + push + fly;
        let map = &e.map;
        let mut walls = Vec::with_capacity((map.w * map.h * (wide + 1)) as usize);
        for y in 0..map.h {
            for x in 0..map.w {
                for r in 0..=wide {
                    let mut sum = Sum::default();
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if map.is_wall([x + dx, y + dy]) {
                                sum.add(WALL, [dx, dy], 0);
                            }
                        }
                    }
                    walls.push(sum);
                }
            }
        }
        OneTick { e, rules, map: h.0 ^ h.1, shot, burst, fly, push, wide, walls }
    }

    /// Everything that can change what the next tick alone is worth, seen from fighter `x`.
    pub fn key(&self, s: &State, x: usize) -> u128 {
        let (e, map) = (self.e, &self.e.map);
        let mut has = [[false; 2]; 2];
        for i in 0..2 {
            let f = &s.fighters[i];
            if f.state == FState::Idle {
                for (j, a) in e.rules.attacks.iter().enumerate() {
                    if f.cd_attack[j] <= 0 {
                        match a.kind {
                            AttackKind::Projectile { .. } => has[i][0] = true,
                            AttackKind::Burst { .. } => has[i][1] = true,
                            AttackKind::Area { .. } => {}
                        }
                    }
                }
            }
        }
        // how far each can go by itself; whether they can come to touch; how far a push adds
        let own = |i: usize| {
            let f = &s.fighters[i];
            if f.state != FState::Idle {
                0
            } else if f.cd_dash <= 0 {
                e.rules.dash_distance.max(1)
            } else {
                (f.cd_move <= 0) as i32
            }
        };
        let own = [own(0), own(1)];
        let apart = cheb(s.fighters[0].pos, s.fighters[1].pos);
        let meet = apart <= own[0] + own[1] + 1;
        let burst = [has[0][1] && meet, has[1][1] && meet];
        let far = [own[0] + if burst[1] { self.push } else { 0 }, own[1] + if burst[0] { self.push } else { 0 }];
        // a shot fired now covers `fly` tiles this tick
        let near = apart <= far[0] + far[1] + self.fly + 1;
        let gun = [has[0][0] && near, has[1][0] && near];
        let mut h = Mix(0x5BD1_E995_9D1C_A3E5 ^ self.rules, 0x27D4_EB2F_1656_67C5);
        if meet || gun[0] || gun[1] {
            let (a, b) = (s.fighters[x].pos, s.fighters[1 - x].pos);
            h.add((x as i64) << 40 | ((b[0] - a[0] + 512) as i64) << 20 | (b[1] - a[1] + 512) as i64);
            // out of sight the shots on offer depend on the walls between: this very place only
            if (gun[0] || gun[1]) && !can_see(&e.rules, map, s.fighters[0].pos, s.fighters[1].pos) {
                h.add(self.map as i64);
                h.add((a[0] as i64) << 20 | a[1] as i64);
            }
        } else {
            h.add((x as i64) << 40 | 1 << 41);
        }
        let mut tiles: Vec<P> = Vec::new();
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|k| k.amount).unwrap_or(0);
        for i in [x, 1 - x] {
            let (f, o) = (&s.fighters[i], 1 - i);
            let idle = f.state == FState::Idle;
            let r = far[i];
            // what can hurt it where: shots in the air (the tiles they cross this tick) and
            // frost going off now, tile by tile that it can stand on
            let mut sum = Sum::default();
            let (mut most, mut hurt) = (0, false);
            let harm = |sum: &mut Sum, p: P, damage: i32| {
                let to = [p[0] - f.pos[0], p[1] - f.pos[1]];
                if to[0].abs().max(to[1].abs()) > r {
                    return false;
                }
                sum.add(HARM, to, damage);
                true
            };
            for p in s.projectiles().iter().filter(|p| p.owner as usize == o) {
                // too far to come near this tick
                if cheb(p.pos, f.pos) > r + p.speed.max(1) + 1 {
                    continue;
                }
                swept(map, p, &mut tiles);
                let mut on = false;
                for t in &tiles {
                    on |= harm(&mut sum, *t, p.damage);
                }
                if on {
                    hurt = true;
                    most += powered(e, dealt(e, p.damage));
                }
            }
            for a in s.areas().iter().filter(|a| a.owner as usize == o && a.explodes_tick == s.tick && cheb(a.pos, f.pos) <= r + a.radius) {
                for dy in -a.radius..=a.radius {
                    for dx in -a.radius..=a.radius {
                        let p = [a.pos[0] + dx, a.pos[1] + dy];
                        if cheb(p, f.pos) <= r && map.in_blast(a.pos, a.radius, p) {
                            harm(&mut sum, p, a.damage);
                        }
                    }
                }
                hurt = true;
                most += powered(e, dealt(e, a.damage));
            }
            // the walls around it (for its gun, a little farther off)
            let wide = r + if gun[i] { self.fly } else { 0 };
            debug_assert!(wide <= self.wide && map.in_bounds(f.pos));
            sum.join(&self.walls[((f.pos[1] * map.w + f.pos[0]) * (self.wide + 1) + wide) as usize]);
            let mut pads = 0;
            for (k, pad) in map.pads.iter().enumerate() {
                if s.pads[k].available && cheb(pad.pos, f.pos) <= r {
                    let health = matches!(pad.kind, PadKind::Health);
                    pads += health as i32;
                    sum.add(PAD, [pad.pos[0] - f.pos[0], pad.pos[1] - f.pos[1]], health as i32);
                }
            }
            // how far off the zone's four edges are, where it can get past one
            let edge = [f.pos[0] - map.center[0] + s.zone_radius, map.center[0] + s.zone_radius - f.pos[0], f.pos[1] - map.center[1] + s.zone_radius, map.center[1] + s.zone_radius - f.pos[1]];
            let mut zone = 0;
            if edge.iter().any(|v| *v < r) {
                zone = e.rules.zone.damage_base + e.rules.zone.damage_step * f.ticks_outside.div_euclid(e.rules.zone.damage_step_ticks);
                h.add(edge.iter().fold(zone as i64, |a, v| a << 8 | ((*v).clamp(-r - 1, r) + 64) as i64));
                most += zone;
            }
            if gun[o] {
                most += self.shot;
            }
            if burst[o] {
                most += self.burst;
            }
            // whether the other's hits are powered, when it can hit at all; its hp, when it can
            // die or be healed to the full
            let hit = hurt || gun[o] || burst[o];
            let hp = if f.hp <= most || (pads > 0 && f.hp + heal * pads > e.rules.max_hp) { f.hp as i64 + 1 } else { 0 };
            h.add(
                (idle && f.cd_move <= 0) as i64
                    | ((idle && f.cd_dash <= 0) as i64) << 1
                    | (burst[i] as i64) << 2
                    | (gun[i] as i64) << 3
                    | (f.invulnerable as i64) << 4
                    | ((hit && s.fighters[o].power_until != NO_BUFF) as i64) << 5
                    | ((zone != 0) as i64) << 6
                    | (r as i64) << 8
                    | (wide as i64) << 16
                    | hp << 24,
            );
            h.add(sum.0 as i64);
            h.add(sum.1 as i64);
        }
        ((h.0 as u128) << 64) | h.1 as u128
    }

    /// The change in fighter `x`'s hp lead over one tick for every pair of turns, row by row
    /// (`ours[a]` against `theirs[b]` is at `a * theirs.len() + b`), and the engine ticks it
    /// took. Turns that are the same as their move alone are taken out of the lists first:
    /// frost thrown now hurts nobody this tick, nor does a shot that meets nobody.
    ///
    /// Most pairs of moves only bring both to a tile, and what a tile costs is worked out once.
    /// The engine plays the pairs where more happens: a repulsor that hits, a pad taken.
    pub fn table(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> (Vec<i32>, u64) {
        let t = self.play(s, x, ours, theirs);
        (t.gains(), t.steps)
    }

    /// `table` before every pair's gain is written out: enough for the floor and the ceiling.
    pub fn play(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> Tick {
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
        /// after the tick: hp (before this tick's shots) and tile of each, and whether its shot
        /// of this tick was powered
        #[derive(Clone, Copy)]
        struct End {
            hp: [i32; 2],
            at: [P; 2],
            powered: [bool; 2],
        }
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
                swept(map, p, &mut tiles);
                harm[z].push((tiles.clone(), p.damage));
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
        let mut steps = 0;
        let mut ends: Vec<End> = Vec::with_capacity(ba.len() * bb.len());
        // where a pair of moves alone brings both, and whether a pad is taken on the way
        let mut feet: Vec<([P; 2], bool)> = Vec::with_capacity(ba.len() * bb.len());
        for (i, a) in ba.iter().enumerate() {
            for (j, b) in bb.iter().enumerate() {
                let (at, pad) = if plain && (a.bare != i || b.bare != j) {
                    feet[a.bare * bb.len() + b.bare]
                } else if plain {
                    let mut go = [Go::Stay; 2];
                    let mut from = [start[0]; 2];
                    (go[us], go[them], from[us], from[them]) = (a.go, b.go, start[0], start[1]);
                    let mut pad = false;
                    let at = walked(&e.rules, map, from, &go, |_, p| pad |= pads.contains(&p));
                    ([at[us], at[them]], pad || pads.contains(&at[0]) || pads.contains(&at[1]))
                } else {
                    (start, true)
                };
                feet.push((at, pad));
                let touch = cheb(at[0], at[1]) == 1 && ((a.burst && !dashes(b)) || (b.burst && !dashes(a)));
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
                    ends.push(End { hp: [hp[0] - standing(0, at[0], dashes(a)), hp[1] - standing(1, at[1], dashes(b))], at, powered: runs });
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
                            first_tiles(&e.rules, map, k, me, dir, &mut tiles);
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
        let of = |l: &[(usize, Shot)]| l.iter().map(|k| k.0 as u32).collect();
        Tick { rows: of(&oa), cols: of(&ob), nb: [ba.len(), bb.len()], hp: ends.iter().map(|k| k.hp).collect(), ta, tb, here: hp[0].max(0) - hp[1].max(0), steps }
    }
}

/// One tick played for every pair of bodies (a move, with the repulsor or nothing), and what
/// each turn's shot takes from each body of the other side.
pub struct Tick {
    /// the body of each of our turns, and of theirs
    rows: Vec<u32>,
    cols: Vec<u32>,
    /// bodies: ours, theirs
    nb: [usize; 2],
    /// hp of both after the tick before this tick's shots, for each of our bodies against each
    /// of theirs
    hp: Vec<[i32; 2]>,
    /// what our turn takes from each of their bodies, and theirs from each of ours
    ta: Vec<i32>,
    tb: Vec<i32>,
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
                gains.push((hp[0] - self.tb[j * na + *a as usize]).max(0) - (hp[1] - self.ta[i * nb + *b as usize]).max(0) - self.here);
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
                    least = least.min((hp[0] - t).max(0) - (hp[1] - self.ta[i * nb + b]).max(0));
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
                    best = best.max((hp[0] - self.tb[j * na + a]).max(0) - (hp[1] - t).max(0));
                }
            }
            ceiling = ceiling.min(best);
        }
        (floor - self.here, ceiling - self.here)
    }
}

/// what an item in a `Sum` is
const WALL: u64 = 1;
const HARM: u64 = 2;
const PAD: u64 = 3;
/// the farthest a fighter can go by itself in a tick that `table` has room for
const NEAR: i32 = 6;

/// Things at tiles, in 128 bits: the same things in any order give the same sum.
#[derive(Clone, Copy, Default)]
struct Sum(u64, u64);
impl Sum {
    #[inline]
    fn add(&mut self, what: u64, at: P, v: i32) {
        let x = what << 56 | ((at[0] + 512) as u64) << 44 | ((at[1] + 512) as u64) << 32 | v as u32 as u64;
        let a = (x ^ 0x2545_F491_4F6C_DD1D).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let a = (a ^ a >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let b = (x ^ 0xA076_1D64_78BD_642F).wrapping_mul(0xE703_7ED1_A0B4_28DB);
        let b = (b ^ b >> 29).wrapping_mul(0x8EBC_6AF0_9C88_C6E3);
        self.0 = self.0.wrapping_add(a ^ a >> 32);
        self.1 = self.1.wrapping_add(b ^ b >> 32);
    }
    #[inline]
    fn join(&mut self, o: &Sum) {
        self.0 = self.0.wrapping_add(o.0);
        self.1 = self.1.wrapping_add(o.1);
    }
}

/// One-tick games already worked out: a table of fixed size every thread reads and writes
/// without a lock. A slot holds one game; a new game takes the slot of the old one. The key is
/// stored mixed with the answer, so a slot half written by two threads matches no key.
pub struct Cache {
    slots: Vec<[AtomicU64; 4]>,
    mask: usize,
}

impl Cache {
    /// `1 << bits` slots of 32 bytes.
    pub fn new(bits: u32) -> Cache {
        let n = 1usize << bits;
        Cache { slots: (0..n).map(|_| [const { AtomicU64::new(0) }; 4]).collect(), mask: n - 1 }
    }

    pub fn get(&self, k: u128) -> Option<Worth> {
        let s = &self.slots[(k >> 64) as usize & self.mask];
        let (a, b, v, l) = (s[0].load(Relaxed), s[1].load(Relaxed), s[2].load(Relaxed), s[3].load(Relaxed));
        // (an empty slot is all zeros, and no key is)
        if a ^ v != (k >> 64) as u64 || b ^ l.rotate_left(17) ^ v != k as u64 {
            return None;
        }
        Some(Worth { v: f64::from_bits(v), floor: [(l >> 32) as i32, l as i32] })
    }

    pub fn put(&self, k: u128, w: Worth) {
        let s = &self.slots[(k >> 64) as usize & self.mask];
        let (v, l) = (w.v.to_bits(), (w.floor[0] as u32 as u64) << 32 | w.floor[1] as u32 as u64);
        s[0].store((k >> 64) as u64 ^ v, Relaxed);
        s[1].store(k as u64 ^ l.rotate_left(17) ^ v, Relaxed);
        s[2].store(v, Relaxed);
        s[3].store(l, Relaxed);
    }
}

#[cfg(test)]
mod tests {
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

    /// `turns_full`, and every shot also led onto the tiles around the other fighter
    fn turns(e: &Engine, s: &State, seat: usize) -> Vec<RawTurn> {
        let mut out = Vec::new();
        turns_full(e, s, seat, &[None; 3], 2, &mut out);
        let at = s.fighters[1 - seat].pos;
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
    fn positions(mut see: impl FnMut(&Engine, &State)) {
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
        let lead = |s: &State| s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0);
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
                let k = OneTick::new(e).key(s, 0);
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
        let mut s = e.new_match(1);
        s.fighters[0].pos = [12, 9];
        s.fighters[1].pos = [10, 9];
        let reach = [6, 6];
        s.fighters[0].hp = 6;
        assert!(hp_matters(&e, &s, 0, 2, reach));
        s.fighters[0].hp = 100;
        for p in s.pads.iter_mut() {
            p.available = false;
            p.respawn_tick = s.tick + 100;
        }
        assert!(!hp_matters(&e, &s, 0, 2, reach));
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
    }
}
