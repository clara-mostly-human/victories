//! The end of the game with the closing zone in it: what a position near the middle is worth from tick 434 on, in the place of the settled tables and of what
//! the zone takes later (MAP-late-8e.json says how the tables lie). For nobody powered; read from both sides, so one number a position does for both.

use crate::crossing::Crossing;
use serde_json::Value;
use std::borrow::Cow;

const NOT: u16 = u16::MAX;

pub struct Late {
    /// little-endian u16: by table, our place (one of the homes in it), our wait, theirs, their place in the same mirror image
    all: Cow<'static, [u8]>,
    per_hp: f32,
    /// the tick each table is for
    ticks: Vec<i32>,
    /// by home and by place of the map: its number here; `NOT`: too far out
    homes: Vec<u16>,
    places: Vec<u16>,
    n: usize,
    waits: usize,
}

impl Late {
    pub fn read(c: &Crossing, all: Cow<'static, [u8]>, about: &Value) -> Result<Late, String> {
        let m = c.m;
        let list = |k: &str| -> Result<Vec<[i32; 2]>, String> { serde_json::from_value(about[k].clone()).map_err(|e| format!("late: {k}: {e}")) };
        let (homes, tiles) = (list("homes")?, list("tiles")?);
        let ticks: Vec<i32> = serde_json::from_value(about["ticks"].clone()).map_err(|e| format!("late: ticks: {e}"))?;
        let waits: Vec<[i32; 3]> = serde_json::from_value(about["waits"].clone()).map_err(|e| format!("late: waits: {e}"))?;
        if waits.len() != m.n_waits() || waits.iter().zip(&m.waits).any(|(a, b)| *a != [b.step, b.dash, b.held]) {
            return Err("late: other waits than the map's".into());
        }
        let per_hp = about["per_hp"].as_f64().ok_or("late: per_hp")? as f32;
        if all.len() != 2 * ticks.len() * homes.len() * waits.len() * waits.len() * tiles.len() {
            return Err(format!("late: {} bytes", all.len()));
        }
        let number = |of: &[[i32; 2]], t: u16| of.iter().position(|x| *x == m.tile(t)).map_or(NOT, |k| k as u16);
        let (n, w) = (tiles.len(), waits.len());
        Ok(Late { all, per_hp, homes: m.homes.iter().map(|t| number(&homes, *t)).collect(), places: m.tiles.iter().map(|t| number(&tiles, *t)).collect(), ticks, n, waits: w })
    }

    /// Whether positions of `tick` are in it.
    pub fn on(&self, tick: i32) -> bool {
        tick >= self.ticks[0]
    }

    /// What we get in a position that begins at `tick`, by our place and wait and theirs; none if one of the two is too far out, or it is too soon.
    pub fn at(&self, c: &Crossing, tick: i32, (a, wa): (usize, usize), (b, wb): (usize, usize)) -> Option<f32> {
        let (home, b) = c.in_its_home(a, b);
        let (h, b) = (self.homes[home], self.places[b]);
        if !self.on(tick) || h == NOT || b == NOT {
            return None;
        }
        let k = self.ticks.partition_point(|t| *t <= tick) - 1;
        let one = |k: usize| {
            let at = 2 * ((((k * (self.homes_in()) + h as usize) * self.waits + wa) * self.waits + wb) * self.n + b as usize);
            u16::from_le_bytes([self.all[at], self.all[at + 1]]) as f32 / self.per_hp
        };
        Some(match self.ticks.get(k + 1) {
            Some(next) if *next > self.ticks[k] + 1 => {
                let x = (tick - self.ticks[k]) as f32 / (next - self.ticks[k]) as f32;
                (1.0 - x) * one(k) + x * one(k + 1)
            }
            _ => one(k),
        })
    }

    fn homes_in(&self) -> usize {
        self.all.len() / (2 * self.ticks.len() * self.waits * self.waits * self.n)
    }
}
