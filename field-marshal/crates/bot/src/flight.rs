//! Shots in flight, tick by tick, off a table.
//!
//! The tiles a shot crosses in a tick depend only on its line and how long it has flown, so
//! they are worked out once for every line a fight can have (by the engine's own `shot_tiles`)
//! and read after that. `Shot::tick` is one tick of the engine's flight with no fighter in the
//! way: the same tiles in the same order, the same bounce, the same end.

use std::sync::OnceLock;
use victris_engine::geom::{ray_point, shot_tiles, sub_to_tile, Ray, ShotBuf, P, SUB};
use victris_engine::map::MapData;
use victris_engine::step::fly_on;
use victris_engine::state::Projectile;

/// Lines go up to this many tiles across and down; a shot is on the table for this many ticks.
const SPAN: i32 = 20;
const LEGS: i32 = 24;
const TILES: usize = 7;

/// One tick of one line: the tile it starts on and those it crosses, from where the line begins.
#[derive(Clone, Copy)]
struct Leg {
    /// how many tiles; 255: not on the table
    n: u8,
    from: [i8; 2],
    to: [[i8; 2]; TILES],
}

/// Every line of the shots of one speed.
pub struct Rays {
    speed: i32,
    /// lines go up to this many tiles across and down
    span: i32,
    legs: Vec<Leg>,
}

impl Rays {
    pub fn new(speed: i32, span: i32) -> Rays {
        let mut legs = Vec::with_capacity(((2 * span + 1) * (2 * span + 1) * LEGS) as usize);
        let mut buf = ShotBuf::new();
        for y in -span..=span {
            for x in -span..=span {
                for k in 0..LEGS {
                    let mut leg = Leg { n: 255, from: [0; 2], to: [[0; 2]; TILES] };
                    if [x, y] != [0, 0] {
                        let ray = Ray::new([0, 0], [x, y]);
                        let at = k as i64 * speed as i64 * SUB;
                        shot_tiles(&ray, at, at + speed as i64 * SUB, &mut buf);
                        let from = sub_to_tile(ray_point(&ray, at));
                        let all = buf.as_slice();
                        if all.len() <= TILES && all.iter().all(|t| t.tile[0].abs() < 127 && t.tile[1].abs() < 127) && from[0].abs() < 127 && from[1].abs() < 127 {
                            leg.n = all.len() as u8;
                            leg.from = [from[0] as i8, from[1] as i8];
                            for (i, t) in all.iter().enumerate() {
                                leg.to[i] = [t.tile[0] as i8, t.tile[1] as i8];
                            }
                        }
                    }
                    legs.push(leg);
                }
            }
        }
        Rays { speed, span, legs }
    }

    /// The lines of shots of this speed (worked out once a process, for the first speed asked).
    pub fn of(speed: i32) -> Option<&'static Rays> {
        static ALL: OnceLock<Rays> = OnceLock::new();
        Some(ALL.get_or_init(|| Rays::new(speed, SPAN))).filter(|r| r.speed == speed)
    }

    /// The table as bytes: for every line (rows of `dir[1]`, then `dir[0]`) and tick, how many
    /// tiles (255: not on it), the one it starts on, and 7 of them.
    pub fn bytes(&self) -> Vec<u8> {
        self.legs.iter().flat_map(|l| [l.n, l.from[0] as u8, l.from[1] as u8].into_iter().chain(l.to.iter().flat_map(|t| [t[0] as u8, t[1] as u8]))).collect()
    }

    #[inline]
    fn leg(&self, dir: P, k: i32) -> Option<&Leg> {
        let span = self.span;
        if dir[0].abs() > span || dir[1].abs() > span || !(0..LEGS).contains(&k) {
            return None;
        }
        let i = ((dir[1] + span) * (2 * span + 1) + dir[0] + span) * LEGS + k;
        Some(&self.legs[i as usize]).filter(|l| l.n != 255)
    }
}

/// A shot in flight.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// where its line begins, and the line
    o: P,
    dir: P,
    /// ticks flown along it
    k: i32,
    bounces: i32,
}

/// What a tick of flight came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Flies,
    Ends,
    /// not on the table: ask the engine
    Unknown,
}

impl Shot {
    /// A shot in the air. None: not one the table knows.
    #[inline]
    pub fn of(p: &Projectile, rays: &Rays) -> Option<Shot> {
        let leg = rays.speed * SUB as i32;
        if p.speed != rays.speed || p.traveled % leg != 0 || p.max_travel < FAR {
            return None;
        }
        Some(Shot { o: p.origin, dir: [p.target[0] - p.origin[0], p.target[1] - p.origin[1]], k: p.traveled / leg, bounces: p.bounces_left })
    }

    /// A shot fired now from `from` along `dir`.
    #[inline]
    pub fn fired(from: P, dir: P, bounces: i32) -> Shot {
        Shot { o: from, dir, k: 0, bounces }
    }

    /// One tick of flight: `see` is told every open tile it crosses, in order.
    #[inline]
    pub fn tick(&mut self, rays: &Rays, map: &MapData, mut see: impl FnMut(P)) -> Tick {
        let Some(leg) = rays.leg(self.dir, self.k) else { return Tick::Unknown };
        let mut last = [self.o[0] + leg.from[0] as i32, self.o[1] + leg.from[1] as i32];
        for t in &leg.to[..leg.n as usize] {
            let p = [self.o[0] + t[0] as i32, self.o[1] + t[1] as i32];
            if map.is_wall(p) {
                let (wx, wy) = (p[0] - last[0], p[1] - last[1]);
                if self.bounces > 0 && wx.abs() + wy.abs() == 1 {
                    self.o = last;
                    self.dir = [if wx != 0 { -self.dir[0] } else { self.dir[0] }, if wy != 0 { -self.dir[1] } else { self.dir[1] }];
                    self.k = 0;
                    self.bounces -= 1;
                    return Tick::Flies;
                }
                return Tick::Ends;
            }
            see(p);
            last = p;
        }
        self.k += 1;
        Tick::Flies
    }
}

/// `p` flies `ticks` ticks with no fighter in the way: `see` is told the tick (0: this one) and
/// each open tile it crosses, in order.
#[inline]
pub fn flown(rays: Option<&Rays>, map: &MapData, p: &Projectile, ticks: i32, mut see: impl FnMut(i32, P)) {
    let mut done = 0;
    if let Some((rays, mut q)) = rays.and_then(|r| Shot::of(p, r).map(|q| (r, q))) {
        loop {
            if done >= ticks {
                return;
            }
            match q.tick(rays, map, |t| see(done, t)) {
                Tick::Flies => done += 1,
                Tick::Ends => return,
                Tick::Unknown => break,
            }
        }
    }
    let mut p = *p;
    let mut tiles = Vec::new();
    for k in 0..ticks {
        let goes = fly_on(map, &mut p, &mut tiles);
        if k >= done {
            tiles.iter().for_each(|t| see(k, *t));
        }
        if !goes {
            return;
        }
    }
}

/// a shot with this much of its way left never reaches the end of its range on a map
const FAR: i32 = 100_000_000;

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::Engine;

    #[test]
    fn a_shot_flies_as_the_engine_has_it() {
        let mut n = 0;
        for name in victris_engine::shipped::MAP_NAMES {
            let e = Engine::shipped(name);
            let (gun, a) = e.rules.attacks.iter().enumerate().find(|(_, a)| matches!(a.kind, victris_engine::rules::AttackKind::Projectile { .. })).unwrap();
            let victris_engine::rules::AttackKind::Projectile { speed, bounces, .. } = a.kind else { unreachable!() };
            let rays = Rays::of(speed).unwrap();
            for at in 0..e.map.w * e.map.h {
                let from = [at % e.map.w, at / e.map.w];
                if e.map.is_wall(from) {
                    continue;
                }
                for aim in (0..e.map.w * e.map.h).step_by(3) {
                    let to = [aim % e.map.w, aim / e.map.w];
                    if to == from {
                        continue;
                    }
                    let mut s = e.new_match(1);
                    s.fighters[0].pos = from;
                    let mut p = victris_engine::step::fired(&e.rules, gun, from, [to[0] - from[0], to[1] - from[1]]).unwrap();
                    let mut q = Shot::of(&p, rays).unwrap();
                    assert_eq!(q.bounces, bounces);
                    let mut there = Vec::new();
                    for _ in 0..9 {
                        let mut here = Vec::new();
                        let on = q.tick(rays, &e.map, |t| here.push(t));
                        assert_ne!(on, Tick::Unknown);
                        let goes = fly_on(&e.map, &mut p, &mut there);
                        assert_eq!((on == Tick::Flies, &here), (goes, &there), "{name} {from:?} {to:?}");
                        n += 1;
                        if !goes {
                            break;
                        }
                        // the shot read off the engine's in mid-flight is the same one
                        let again = Shot::of(&p, rays).unwrap();
                        assert_eq!((again.o, again.dir, again.k, again.bounces), (q.o, q.dir, q.k, q.bounces));
                    }
                }
            }
        }
        assert!(n > 500_000, "{n}");
    }
}
