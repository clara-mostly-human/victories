//! What the zone takes at the least from a fighter, exactly: by its place and wait after its turn on a tick, on that tick and all after it, each tick later
//! counting `FADE` as much, as in the settled tables. Worked out from the last tick back once a map. (That the hp it takes can grow with the ticks in a row
//! outside is left out.)

use super::super::{kind, Crossing, FADE};
use crate::geom::chebyshev;
use crate::movemap::GOS;
use crate::step::zone_radius_at;
use crate::Engine;

/// The parts of an hp a number counts.
const PER_HP: f32 = 256.0;
/// The ticks a step takes.
const STEP: i32 = 2;
/// The ticks after the one it was slammed on that a fighter can't do anything.
const STUN: i32 = 3;

pub struct Ring {
    /// the first tick a fighter can be late at
    first: i32,
    /// by tick from then on, place and wait of the map
    takes: Vec<Vec<u16>>,
    waits: usize,
    /// the wait of one that may do anything
    pub(super) ready: usize,
    /// what a tick outside costs, by tick from `first` on how far the zone reaches, and how far off its middle each place is
    burns: f32,
    radius: Vec<i32>,
    far: Vec<i32>,
}

impl Ring {
    pub fn of(e: &Engine, c: &Crossing) -> Ring {
        let (n, w, full, burns) = (c.m.tiles.len(), c.m.n_waits(), zone_radius_at(&e.rules, &e.map, 0), e.rules.zone.damage_base as f32);
        let far: Vec<i32> = c.m.tiles.iter().map(|t| chebyshev(c.m.tile(*t), e.map.center)).collect();
        let (mut takes, mut reaches): (Vec<Vec<u16>>, Vec<i32>) = (Vec::new(), Vec::new());
        let mut then = vec![0.0f32; n * w];
        for tick in (0..e.rules.max_ticks).rev() {
            // (the zone of a tick is the one the tick before left)
            let radius = zone_radius_at(&e.rules, &e.map, tick - 1);
            let now: Vec<f32> = (0..n * w).map(|k| {
                let (a, next) = (k / w, c.next[k % w]);
                let least = (0..GOS).filter(|g| next[kind(*g)] != usize::MAX).map(|g| then[c.to[g][a] as usize * w + next[kind(g)]]).fold(f32::MAX, f32::min);
                FADE * least + if far[a] > radius { burns } else { 0.0 }
            }).collect();
            if radius == full && now.iter().all(|x| *x < 1.0 / PER_HP) {
                break;
            }
            takes.push(now.iter().map(|x| (x * PER_HP).round().min(u16::MAX as f32) as u16).collect());
            reaches.push(radius);
            then = now;
        }
        takes.reverse();
        reaches.reverse();
        let ready = (0..w).find(|k| { let x = c.m.waits[*k]; x.step <= 0 && x.dash <= 0 && x.held <= 0 }).unwrap();
        Ring { ready, first: e.rules.max_ticks - takes.len() as i32, takes, waits: w, burns, radius: reaches, far }
    }

    /// Whether it takes anything of anybody by `tick` or later.
    pub fn on(&self, tick: i32) -> bool {
        tick >= self.first
    }

    /// What it takes from who stands there after its turn on `tick`, on that tick and later.
    pub fn from(&self, tick: i32, place: usize, wait: usize) -> f32 {
        self.row(tick).map_or(0.0, |k| self.takes[k][place * self.waits + wait] as f32 / PER_HP)
    }

    /// The same without what it takes on the tick itself.
    pub fn after(&self, tick: i32, place: usize, wait: usize) -> f32 {
        self.from(tick, place, wait) - self.now(tick, place)
    }

    /// What it takes from one that a setup throws there with its turn on `tick`: the wall stuns it for `STUN` ticks more, then it goes.
    pub fn held(&self, tick: i32, place: usize) -> f32 {
        if !self.on(tick + STUN + 1) {
            return 0.0;
        }
        (0..STUN).rev().fold(self.from(tick + STUN, place, self.ready), |later, t| self.now(tick + t, place) + FADE * later)
    }

    /// What it takes on the tick itself.
    pub fn now(&self, tick: i32, place: usize) -> f32 {
        self.row(tick).map_or(0.0, |k| if self.far[place] > self.radius[k] { self.burns } else { 0.0 })
    }

    /// What going to `pad` costs one that stands at `place` after its turn on `tick`, both ways by steps, beside what it pays from where it stands anyway.
    pub fn visit(&self, c: &Crossing, tick: i32, place: usize, pad: usize) -> f32 {
        let apart = chebyshev(c.m.tile(c.m.tiles[place]), c.m.tile(c.m.tiles[pad]));
        let there = tick + STEP * apart;
        let out = self.row(there).map_or(0, |k| (self.far[pad] - self.radius[k]).max(0)).min(apart);
        let on_the_way = self.burns * (STEP * out - 1).max(0) as f32;
        (on_the_way + self.from(there, pad, self.ready) - self.from(tick, place, self.ready)).max(0.0)
    }

    fn row(&self, tick: i32) -> Option<usize> {
        (tick >= self.first && !self.takes.is_empty()).then(|| ((tick - self.first) as usize).min(self.takes.len() - 1))
    }
}
