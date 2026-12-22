//! The last tick of a solve, as a lookup.
//!
//! Almost all the work of a solve is its last tick: a game of one tick at every situation the
//! ticks before can lead to. In one tick very little can matter (who stands where, what is
//! ready, what can hit right now), so the same small game comes back again and again under
//! situations that differ in things a tick cannot reach: a timer, a shot far off, the clock.
//!
//! - `OneTick::key`: everything that can change what one tick is worth, and nothing else. Two
//!   situations with one key have the same gains for the same turns.
//! - `OneTick::table`: the gains of every pair of turns from far fewer engine ticks. The engine
//!   plays each pair of moves (with and without the repulsor); a gun only adds its hit.
//! - `Cache`: the games already worked out, shared by every thread, of a fixed size.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::{first_flight, swept};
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
        OneTick { e, rules, map: h.0 ^ h.1, shot, burst, fly, push }
    }

    /// Everything that can change what the next tick alone is worth, seen from fighter `x`.
    pub fn key(&self, s: &State, x: usize) -> u128 {
        let (e, map) = (self.e, &self.e.map);
        let ready = |i: usize, burst: bool| {
            let f = &s.fighters[i];
            f.state == FState::Idle
                && e.rules.attacks.iter().enumerate().any(|(j, a)| {
                    f.cd_attack[j] <= 0
                        && match a.kind {
                            AttackKind::Projectile { .. } => !burst,
                            AttackKind::Burst { .. } => burst,
                            _ => false,
                        }
                })
        };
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
        let burst = [ready(0, true) && meet, ready(1, true) && meet];
        let far = [own[0] + if burst[1] { self.push } else { 0 }, own[1] + if burst[0] { self.push } else { 0 }];
        // a shot fired now covers `fly` tiles this tick
        let near = apart <= far[0] + far[1] + self.fly + 1;
        let gun = [ready(0, false) && near, ready(1, false) && near];
        let mut h = Mix(0x5BD1_E995_9D1C_A3E5 ^ self.rules, 0x27D4_EB2F_1656_67C5);
        h.add(x as i64);
        if meet || gun[0] || gun[1] {
            let (a, b) = (s.fighters[x].pos, s.fighters[1 - x].pos);
            h.add((b[0] - a[0]) as i64);
            h.add((b[1] - a[1]) as i64);
            // out of sight the shots on offer depend on the walls between: this very place only
            if (gun[0] || gun[1]) && !can_see(&e.rules, map, s.fighters[0].pos, s.fighters[1].pos) {
                h.add(self.map as i64);
                h.add(a[0] as i64);
                h.add(a[1] as i64);
            }
        } else {
            h.add(i64::MIN);
        }
        let mut tiles: Vec<P> = Vec::new();
        let mut shots: Vec<Vec<i64>> = Vec::new();
        for i in [x, 1 - x] {
            let (f, o) = (&s.fighters[i], 1 - i);
            let idle = f.state == FState::Idle;
            h.add((idle && f.cd_move <= 0) as i64 | ((idle && f.cd_dash <= 0) as i64) << 1 | (burst[i] as i64) << 2 | (gun[i] as i64) << 3 | (f.invulnerable as i64) << 4);
            let r = far[i];
            let mut most = 0;
            // shots in the air: the tiles they cross this tick that it can stand on
            shots.clear();
            for p in s.projectiles().iter().filter(|p| p.owner as usize == o) {
                swept(map, p, &mut tiles);
                let mut on: Vec<i64> = tiles.iter().filter(|t| cheb(**t, f.pos) <= r).map(|t| ((t[0] - f.pos[0]) * 64 + t[1] - f.pos[1]) as i64).collect();
                if on.is_empty() {
                    continue;
                }
                on.sort_unstable();
                on.push(p.damage as i64);
                most += powered(e, dealt(e, p.damage));
                shots.push(on);
            }
            shots.sort_unstable();
            h.add(shots.len() as i64);
            for l in &shots {
                h.add(l.len() as i64);
                for v in l {
                    h.add(*v);
                }
            }
            // the tiles it can stand on (and, for its gun, the walls a little farther off)
            let blasts: Vec<_> = s.areas().iter().filter(|a| a.owner as usize == o && a.explodes_tick == s.tick && cheb(a.pos, f.pos) <= r + a.radius).collect();
            let wide = r + if gun[i] { self.fly } else { 0 };
            h.add((r * 64 + wide) as i64);
            let (mut pads, mut outside) = (0, false);
            for dy in -wide..=wide {
                for dx in -wide..=wide {
                    let p = [f.pos[0] + dx, f.pos[1] + dy];
                    let mut code = map.is_wall(p) as i64;
                    if code == 0 && dx.abs().max(dy.abs()) <= r {
                        if cheb(p, map.center) > s.zone_radius {
                            code |= 2;
                            outside = true;
                        }
                        for (k, pad) in map.pads.iter().enumerate() {
                            if pad.pos == p && s.pads[k].available {
                                code |= if matches!(pad.kind, PadKind::Health) {
                                    pads += 1;
                                    4
                                } else {
                                    8
                                };
                            }
                        }
                        for (n, a) in blasts.iter().enumerate() {
                            if map.in_blast(a.pos, a.radius, p) {
                                code |= (a.damage as i64) << (8 + 8 * n);
                            }
                        }
                    }
                    if code != 0 {
                        h.add(((dy + 32) * 64 + dx + 32) as i64);
                        h.add(code);
                    }
                }
            }
            most += blasts.iter().map(|a| powered(e, dealt(e, a.damage))).sum::<i32>();
            if outside {
                let zone = e.rules.zone.damage_base + e.rules.zone.damage_step * f.ticks_outside.div_euclid(e.rules.zone.damage_step_ticks);
                h.add(zone as i64);
                most += zone;
            }
            if gun[o] {
                most += self.shot;
            }
            if burst[o] {
                most += self.burst;
            }
            // whether the other's hits are powered, when it can hit at all
            let hit = !shots.is_empty() || !blasts.is_empty() || gun[o] || burst[o];
            h.add((hit && s.fighters[o].power_until != NO_BUFF) as i64);
            // its hp, when it can die or be healed to the full
            let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map(|k| k.amount).unwrap_or(0);
            h.add(if f.hp <= most || (pads > 0 && f.hp + heal * pads > e.rules.max_hp) { f.hp as i64 } else { -1 });
        }
        ((h.0 as u128) << 64) | h.1 as u128
    }

    /// The change in fighter `x`'s hp lead over one tick for every pair of turns, row by row
    /// (`ours[a]` against `theirs[b]` is at `a * theirs.len() + b`), and the engine ticks it
    /// took. Frost thrown now hurts nobody this tick: those turns are the same as their move
    /// alone and are taken out of the lists first.
    pub fn table(&self, s: &State, x: usize, ours: &mut Vec<RawTurn>, theirs: &mut Vec<RawTurn>) -> (Vec<i32>, u64) {
        let e = self.e;
        let is = |t: &RawTurn, want: fn(&AttackKind) -> bool| matches!(t.attack, AttackIn::Named { attack, .. } if want(&e.rules.attacks[attack as usize].kind));
        let area = |k: &AttackKind| matches!(k, AttackKind::Area { fuse, .. } if *fuse > 0);
        let gun = |k: &AttackKind| matches!(k, AttackKind::Projectile { .. });
        ours.retain(|t| !is(t, area));
        theirs.retain(|t| !is(t, area));
        // each turn: a body (the move, with the repulsor or nothing) and maybe a shot
        type Shot = Option<(usize, P)>;
        let split = |l: &[RawTurn]| {
            let mut bodies: Vec<RawTurn> = Vec::with_capacity(40);
            let mut of: Vec<(usize, Shot)> = Vec::with_capacity(l.len());
            for t in l {
                let (body, shot) = match t.attack {
                    AttackIn::Named { attack, target: TargetIn::Tile(p) } if is(t, gun) => (RawTurn { attack: RawTurn::IDLE.attack, ..*t }, Some((attack as usize, p))),
                    _ => (*t, None),
                };
                let at = bodies.iter().rposition(|b| *b == body).unwrap_or_else(|| {
                    bodies.push(body);
                    bodies.len() - 1
                });
                of.push((at, shot));
            }
            // the body's move alone, which is always on the list too
            let bare: Vec<usize> = bodies.iter().map(|b| bodies.iter().position(|q| *q == RawTurn { attack: RawTurn::IDLE.attack, ..*b }).unwrap_or(usize::MAX)).collect();
            (bodies, of, bare)
        };
        let (ba, oa, na) = split(ours);
        let (bb, ob, nb) = split(theirs);
        /// after the tick: hp and tile of each, and whether its shot of this tick was powered
        #[derive(Clone, Copy)]
        struct End {
            hp: [i32; 2],
            at: [P; 2],
            powered: [bool; 2],
        }
        let (us, them) = (x, 1 - x);
        let mut ends: Vec<End> = Vec::with_capacity(ba.len() * bb.len());
        for a in &ba {
            for b in &bb {
                let mut st = *s;
                let mut pair = [RawTurn::IDLE; 2];
                pair[us] = *a;
                pair[them] = *b;
                e.step(&mut st, &pair);
                // a buff that ran this tick shows before it or after it
                let power = |i: usize| s.fighters[i].power_until != NO_BUFF || st.fighters[i].power_until != NO_BUFF;
                ends.push(End { hp: [st.fighters[us].hp, st.fighters[them].hp], at: [st.fighters[us].pos, st.fighters[them].pos], powered: [power(us), power(them)] });
            }
        }
        let steps = ends.len() as u64;
        let here = s.fighters[us].hp.max(0) - s.fighters[them].hp.max(0);
        let dashes = |t: &RawTurn| matches!(t.dash, DirIn::Dir(_));
        // the hp side `z`'s shot takes: aimed from `from` (where its move ended), fired from
        // where a push left it; a dashing fighter cannot be hit
        let takes = |shot: Shot, end: &End, from: P, z: usize, dashing: bool| -> i32 {
            let Some((k, aim)) = shot else { return 0 };
            if dashing || aim == from || cheb(end.at[z], end.at[1 - z]) > self.fly + 1 {
                return 0;
            }
            if !first_flight(&e.rules, &e.map, k, end.at[z], [aim[0] - from[0], aim[1] - from[1]], end.at[1 - z]) {
                return 0;
            }
            let d = dealt(e, e.rules.attacks[k].damage);
            if end.powered[z] {
                powered(e, d)
            } else {
                d
            }
        };
        let mut gains = Vec::with_capacity(ours.len() * theirs.len());
        for (i, sa) in &oa {
            for (j, sb) in &ob {
                let end = &ends[i * bb.len() + j];
                let mut hp = end.hp;
                if sa.is_some() || sb.is_some() {
                    let from = &ends[na[*i] * bb.len() + nb[*j]].at;
                    hp[1] -= takes(*sa, end, from[0], 0, dashes(&bb[*j]));
                    hp[0] -= takes(*sb, end, from[1], 1, dashes(&ba[*i]));
                }
                gains.push(hp[0].max(0) - hp[1].max(0) - here);
            }
        }
        (gains, steps)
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
