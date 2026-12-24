//! Maps, ported from `packages/engine/src/map.ts` and `sight.ts`.
//!
//! Walls never change during a match, so everything that depends only on walls is worked
//! out once here: which steps are blocked from each tile, and line of sight between nearby
//! tiles. The tables are filled by the same ray code the engine uses, so they cannot drift
//! from it.

use crate::geom::{add, chebyshev, ray_point, ray_tiles, sub_to_tile, Ray, SightBuf, DIR_VEC, P, SUB};
use serde_json::Value;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

/// Most pickup pads a map may hold (shipped maps have four).
pub const MAX_PADS: usize = 8;

/// Line of sight is remembered for pairs of tiles at most this far apart (Chebyshev),
/// which covers the sight radius and every blast. Farther pairs are traced each time.
pub const LOS_RADIUS: i32 = 8;
/// How far off the shooter the aim points of `MapData::shot_aim` go, a side.
pub const SHOT_REACH: i32 = 30;
/// The shot speed, in tiles a tick, the off-a-wall aims are worked out for (`shot_aim_off_wall`).
pub const SHOT_SPEED: i32 = 2;
const LOS_SPAN: usize = (2 * LOS_RADIUS + 1) as usize;
/// How far out `MapData::walls_near` looks: a 7 x 7 block is 49 tiles, one bit each.
pub const NEAR: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    Health,
    Power,
}

impl PadKind {
    pub fn name(self) -> &'static str {
        match self {
            PadKind::Health => "health",
            PadKind::Power => "power",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PadDef {
    pub pos: P,
    pub kind: PadKind,
}

#[derive(Debug)]
pub struct MapData {
    pub name: String,
    pub w: i32,
    pub h: i32,
    walls: Vec<bool>,
    pub spawns: Vec<P>,
    pub pads: Vec<PadDef>,
    /// per tile, bit `d` set when a step in direction `d` is blocked
    blocked: Vec<u8>,
    /// per tile, a (2R+1)² block for the tiles around it: 0 not yet traced, 1 blocked,
    /// 2 clear. Filled on first use, like the official engine's cache; atomics keep the
    /// map shareable between search threads (a race only repeats a trace).
    los: Vec<AtomicU8>,
    /// per tile, for every tile of the map, the aim (an offset from the shooter) of the ray
    /// from it that reaches that tile before any wall, passing nearest that tile's centre;
    /// [0, 0] where no ray does (`shot_aim`). Filled for a tile on first use, and shared by
    /// every map of the process with the same walls (each tracker builds its own map from the
    /// server's description), so a tile's rays are worked out once a process.
    reach: Arc<Vec<OnceLock<Box<[[i8; 2]]>>>>,
    /// as `reach`, for the rays that get there off one wall (`shot_aim_off_wall`)
    bounce: Arc<Vec<OnceLock<Box<[[i8; 2]]>>>>,
    /// per tile, the walls among the 7 x 7 tiles around it (`walls_near`)
    near: Vec<u64>,
    pub center: P,
}

impl MapData {
    pub fn from_json(raw: &Value) -> Result<MapData, String> {
        let name = raw.get("name").and_then(Value::as_str).ok_or("map: name missing")?;
        let tiles = raw.get("tiles").and_then(Value::as_array).ok_or("map: tiles missing")?;
        let h = tiles.len() as i32;
        let w = tiles.first().and_then(Value::as_str).map(|r| r.len()).unwrap_or(0) as i32;
        if !(11..=41).contains(&w) || !(11..=41).contains(&h) {
            return Err(format!("map: size {w}x{h} outside 11..41"));
        }
        let mut walls = Vec::with_capacity((w * h) as usize);
        for (y, row) in tiles.iter().enumerate() {
            let row = row.as_str().ok_or_else(|| format!("map: row {y} has wrong length"))?;
            if row.len() != w as usize {
                return Err(format!("map: row {y} has wrong length"));
            }
            for c in row.bytes() {
                match c {
                    b'.' => walls.push(false),
                    b'#' => walls.push(true),
                    _ => return Err(format!("map: bad tile '{}' in row {y}", c as char)),
                }
            }
        }
        let tile_of = |v: &Value| -> Option<P> {
            let a = v.as_array()?;
            Some([a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32])
        };
        let spawns: Vec<P> = raw
            .get("spawns")
            .and_then(Value::as_array)
            .ok_or("map: needs at least 2 spawns")?
            .iter()
            .map(|s| tile_of(s).ok_or("map: bad spawn"))
            .collect::<Result<_, _>>()?;
        if spawns.len() < 2 {
            return Err("map: needs at least 2 spawns".into());
        }
        let mut pads = Vec::new();
        if let Some(list) = raw.get("pickups") {
            for p in list.as_array().ok_or("map: pickups must be a list")? {
                let pos = p.get("pos").and_then(tile_of).ok_or("map: bad pickup pos")?;
                let kind = match p.get("kind").and_then(Value::as_str) {
                    Some("health") => PadKind::Health,
                    Some("power") => PadKind::Power,
                    other => return Err(format!("map: unknown pickup kind {other:?}")),
                };
                pads.push(PadDef { pos, kind });
            }
        }
        if pads.len() > MAX_PADS {
            return Err(format!("map: more than {MAX_PADS} pickup pads is not supported by this port"));
        }
        let mut m = MapData {
            name: name.to_string(),
            w,
            h,
            walls,
            spawns,
            pads,
            blocked: Vec::new(),
            los: Vec::new(),
            reach: Arc::new(Vec::new()),
            bounce: Arc::new(Vec::new()),
            near: Vec::new(),
            center: [(w - 1) >> 1, (h - 1) >> 1],
        };
        for s in &m.spawns {
            if m.is_wall(*s) {
                return Err(format!("map: spawn {s:?} must be an in-bounds floor tile"));
            }
        }
        for p in &m.pads {
            if m.is_wall(p.pos) {
                return Err(format!("map: pickup {:?} must be an in-bounds floor tile", p.pos));
            }
        }
        m.build_tables();
        Ok(m)
    }

    /// The same map with different spawns (the ladder's `hello` sends tiles and pads only).
    pub fn with_spawns(mut self, spawns: Vec<P>) -> MapData {
        self.spawns = spawns;
        self
    }

    pub fn floor_tiles(&self) -> impl Iterator<Item = P> + '_ {
        (0..self.h).flat_map(move |y| (0..self.w).map(move |x| [x, y])).filter(move |p| !self.is_wall(*p))
    }

    fn build_tables(&mut self) {
        let n = (self.w * self.h) as usize;
        let mut blocked = vec![0u8; n];
        for y in 0..self.h {
            for x in 0..self.w {
                let mut bits = 0u8;
                for d in 0..8u8 {
                    if self.step_blocked_slow([x, y], d) {
                        bits |= 1 << d;
                    }
                }
                blocked[(y * self.w + x) as usize] = bits;
            }
        }
        self.blocked = blocked;

        self.los = (0..n * LOS_SPAN * LOS_SPAN).map(|_| AtomicU8::new(0)).collect();
        self.reach = reach_tables(self.w, self.h, &self.walls, 0);
        self.bounce = reach_tables(self.w, self.h, &self.walls, 1);

        self.near = (0..n as i32).map(|i| self.walls_near_slow([i % self.w, i / self.w])).collect();
    }

    fn walls_near_slow(&self, p: P) -> u64 {
        let mut bits = 0u64;
        for dy in -NEAR..=NEAR {
            for dx in -NEAR..=NEAR {
                if self.is_wall([p[0] + dx, p[1] + dy]) {
                    bits |= 1 << ((dy + NEAR) * (2 * NEAR + 1) + dx + NEAR);
                }
            }
        }
        bits
    }

    /// The walls among the 7 x 7 tiles around `p`, one bit a tile, row by row from the top
    /// left: bit `(dy + 3) * 7 + dx + 3` is set when the tile `[dx, dy]` from `p` is a wall or
    /// off the board. Worked out once a tile when the map is read.
    #[inline]
    pub fn walls_near(&self, p: P) -> u64 {
        if self.in_bounds(p) {
            self.near[(p[1] * self.w + p[0]) as usize]
        } else {
            self.walls_near_slow(p)
        }
    }

    #[inline]
    pub fn in_bounds(&self, p: P) -> bool {
        p[0] >= 0 && p[1] >= 0 && p[0] < self.w && p[1] < self.h
    }

    /// Out-of-bounds reads as wall, which makes edges behave like walls everywhere.
    #[inline]
    pub fn is_wall(&self, p: P) -> bool {
        !self.in_bounds(p) || self.walls[(p[1] * self.w + p[0]) as usize]
    }

    fn step_blocked_slow(&self, from: P, dir: u8) -> bool {
        let [dx, dy] = DIR_VEC[dir as usize];
        if self.is_wall(add(from, [dx, dy])) {
            return true;
        }
        // A diagonal step is blocked if either orthogonal tile it cuts past is a wall.
        dx != 0 && dy != 0 && (self.is_wall([from[0] + dx, from[1]]) || self.is_wall([from[0], from[1] + dy]))
    }

    /// Can a fighter at `from` not step in `dir`: into a wall or off the map, or diagonally
    /// past a wall corner?
    #[inline]
    pub fn step_blocked(&self, from: P, dir: u8) -> bool {
        if self.in_bounds(from) {
            self.blocked[(from[1] * self.w + from[0]) as usize] & (1 << dir) != 0
        } else {
            self.step_blocked_slow(from, dir)
        }
    }

    /// The segment between two tile centres is blocked by any wall whose interior it
    /// crosses, the end tiles excepted.
    pub fn trace_sight(&self, a: P, b: P, buf: &mut SightBuf) -> bool {
        if a == b {
            return true;
        }
        let ray = Ray::new(a, b);
        ray_tiles(&ray, 0, ray.major * SUB, buf);
        for rt in buf.as_slice() {
            if rt.tile == a || rt.tile == b {
                continue;
            }
            if self.is_wall(rt.tile) {
                return false;
            }
        }
        true
    }

    /// The eight tiles round `to`, row by row, each with how many of `to` and the tiles round it a blast there takes
    /// in; 0 where there is none (a wall, off the board) and where it would not reach `to`.
    pub fn blasts_round(&self, to: P) -> [(P, u8); 8] {
        let near = |k: i32| [to[0] + k % 3 - 1, to[1] + k / 3 - 1];
        std::array::from_fn(|k| {
            let c = near(k as i32 + (k > 3) as i32);
            let reached = |p: P| self.in_bounds(p) && self.in_blast(c, 1, p);
            let hits = self.in_bounds(c) && !self.is_wall(c) && reached(to);
            (c, if hits { (0..9).filter(|k| reached(near(*k))).count() as u8 } else { 0 })
        })
    }

    /// Where a frost burst thrown from `from` goes that is to take in a fighter on `to`, which need not be in sight:
    /// the rules only let it be aimed at a tile in view, up to `far` tiles off. `to` itself when that is one, else the
    /// tile beside it whose blast takes in `to` and the most of the tiles round it, the first of equals row by row.
    pub fn throw_aim(&self, from: P, to: P, far: i32) -> Option<P> {
        let open = |c: P| c != from && chebyshev(from, c) <= far && !self.is_wall(c) && self.has_line_of_sight(from, c);
        if chebyshev(from, to) > far + 1 {
            return None;
        }
        if open(to) {
            return Some(to);
        }
        let mut best = (to, 0);
        for (c, n) in self.blasts_round(to) {
            if n > best.1 && open(c) {
                best = (c, n);
            }
        }
        (best.1 > 0).then_some(best.0)
    }

    /// Where a shooter on `from` must aim for its shot to reach the tile `to` before any wall,
    /// if it can at all. Sight runs between two tiles' centres (`trace_sight`), but a shot is
    /// a ray from the shooter's centre toward any point and hits a fighter whose tile's
    /// interior it passes through. So a ray aimed off the target's centre can pass a wall
    /// corner that blocks the centre line: a fighter out of sight can still be hit. The aim
    /// returned is `to` itself when the centre line is clear, else a point whose ray passes
    /// nearest `to`'s centre among the rays that reach it (aim points up to `SHOT_REACH`
    /// tiles off the shooter are tried; the engine takes an aim off the map).
    pub fn shot_aim(&self, from: P, to: P) -> Option<P> {
        if from == to || !self.in_bounds(from) || !self.in_bounds(to) {
            return None;
        }
        let table = self.reach[(from[1] * self.w + from[0]) as usize].get_or_init(|| self.reach_from(from));
        match table[(to[1] * self.w + to[0]) as usize] {
            [0, 0] => None,
            [dx, dy] => {
                let (dx, dy) = (dx as i32, dy as i32);
                // a ray through the centre: the target's own tile is the aim
                if dx * (to[1] - from[1]) == dy * (to[0] - from[0]) {
                    Some(to)
                } else {
                    Some([from[0] + dx, from[1] + dy])
                }
            }
        }
    }

    /// Where a shooter on `from` must aim for its shot to reach the tile `to` off one wall: the
    /// ray runs into a wall it meets face on, comes back mirrored from the last open tile and
    /// passes through `to` before any other wall. The table flies each shot tick by tick as
    /// `step::advance_projectile` does (a shot whose tick ends on a wall's edge is kept on the
    /// wall's tile and dies there without turning), at `SHOT_SPEED` tiles a tick: for a shot
    /// rule of another `speed` the answer is None. Of the rays that reach `to`, the one that
    /// gets there in the fewest ticks.
    pub fn shot_aim_off_wall(&self, from: P, to: P, speed: i32) -> Option<P> {
        if speed != SHOT_SPEED || from == to || !self.in_bounds(from) || !self.in_bounds(to) {
            return None;
        }
        let table = self.bounce[(from[1] * self.w + from[0]) as usize].get_or_init(|| self.bounce_from(from));
        match table[(to[1] * self.w + to[0]) as usize] {
            [0, 0] => None,
            [dx, dy] => Some([from[0] + dx as i32, from[1] + dy as i32]),
        }
    }

    /// Works out the aims of `shot_aim`, and with `walls` those of `shot_aim_off_wall`, from every
    /// tile now: some 8 ms a tile and kind, 3 to 5 s a map in all, which a search that meets the
    /// tiles for the first time would otherwise pay in the middle of a turn. They are kept for the
    /// process, so once is enough for every match on a map with these walls.
    pub fn work_out_shots(&self, walls: bool) {
        for i in 0..self.w * self.h {
            let from = [i % self.w, i / self.w];
            if self.is_wall(from) {
                continue;
            }
            self.reach[i as usize].get_or_init(|| self.reach_from(from));
            if walls {
                self.bounce[i as usize].get_or_init(|| self.bounce_from(from));
            }
        }
    }

    fn bounce_from(&self, from: P) -> Box<[[i8; 2]]> {
        let n = (self.w * self.h) as usize;
        let mut aim = vec![[0i8; 2]; n];
        // ticks of flight, then the travel on the way back, of the kept ray
        let mut flown = vec![(u32::MAX, i64::MAX); n];
        let (mut leg, mut back) = (SightBuf::new(), SightBuf::new());
        let span = self.w.max(self.h) as i64;
        let per_tick = SHOT_SPEED as i64 * SUB;
        let mut fresh = vec![true; ((2 * SHOT_REACH + 1) * (2 * SHOT_REACH + 1)) as usize];
        for dy in -SHOT_REACH..=SHOT_REACH {
            for dx in -SHOT_REACH..=SHOT_REACH {
                // Aims in one direction fly alike, and the first of equals is kept: the first aim of a direction does for all.
                let k = gcd(dx, dy);
                if k == 0 || !std::mem::take(&mut fresh[((dy / k + SHOT_REACH) * (2 * SHOT_REACH + 1) + dx / k + SHOT_REACH) as usize]) {
                    continue;
                }
                // out to the first wall, a tick's travel at a time: between ticks the shot is
                // kept on the tile its end point rounds to, and a wall turns it only when it is
                // entered from the tile beside it
                let ray = Ray::new(from, [from[0] + dx, from[1] + dy]);
                let (mut last, mut traveled, mut ticks, mut wall) = (from, 0i64, 0u32, None);
                while wall.is_none() && traveled <= 2 * span * SUB {
                    ticks += 1;
                    ray_tiles(&ray, traveled, traveled + per_tick, &mut leg);
                    for rt in leg.as_slice() {
                        if self.is_wall(rt.tile) {
                            wall = Some(rt.tile);
                            break;
                        }
                        last = rt.tile;
                    }
                    if wall.is_none() {
                        traveled += per_tick;
                        let at = sub_to_tile(ray_point(&ray, traveled));
                        last = [at[0] as i32, at[1] as i32];
                    }
                }
                let Some(wall) = wall else { continue };
                let (wx, wy) = (wall[0] - last[0], wall[1] - last[1]);
                if wx.abs() + wy.abs() != 1 || self.is_wall(last) {
                    continue;
                }
                let mirrored = [last[0] + if wx != 0 { -dx } else { dx }, last[1] + if wy != 0 { -dy } else { dy }];
                ray_tiles(&Ray::new(last, mirrored), 0, span * SUB, &mut back);
                for rt in back.as_slice() {
                    if self.is_wall(rt.tile) {
                        break;
                    }
                    if rt.tile == last || rt.tile == from {
                        continue;
                    }
                    let entry = rt.entry.ceil();
                    let took = (ticks + 1 + (entry / per_tick) as u32, entry);
                    let i = (rt.tile[1] * self.w + rt.tile[0]) as usize;
                    if took < flown[i] {
                        flown[i] = took;
                        aim[i] = [dx as i8, dy as i8];
                    }
                }
            }
        }
        aim.into_boxed_slice()
    }

    fn reach_from(&self, from: P) -> Box<[[i8; 2]]> {
        let n = (self.w * self.h) as usize;
        let mut aim = vec![[0i8; 2]; n];
        // how far off the tile's centre the kept ray passes, squared, as a fraction (num, den)
        let mut off = vec![(i64::MAX, 1i64); n];
        let mut buf = SightBuf::new();
        let span = self.w.max(self.h) as i64;
        for dy in -SHOT_REACH..=SHOT_REACH {
            for dx in -SHOT_REACH..=SHOT_REACH {
                // Aims in one direction pass alike, and the shorter of equals is kept: the shortest does for all.
                if gcd(dx, dy) != 1 {
                    continue;
                }
                let ray = Ray::new(from, [from[0] + dx, from[1] + dy]);
                ray_tiles(&ray, 0, span * SUB, &mut buf);
                for rt in buf.as_slice() {
                    if rt.tile == from {
                        continue;
                    }
                    if self.is_wall(rt.tile) {
                        break;
                    }
                    let i = (rt.tile[1] * self.w + rt.tile[0]) as usize;
                    let cross = (dx * (rt.tile[1] - from[1]) - dy * (rt.tile[0] - from[0])) as i64;
                    let (num, den) = (cross * cross, (dx * dx + dy * dy) as i64);
                    // nearer the centre wins; at the same distance the shorter aim
                    let (bn, bd) = off[i];
                    let nearer = bn == i64::MAX || num * bd < bn * den;
                    let same = bn != i64::MAX && num * bd == bn * den;
                    let shorter = (dx.abs() + dy.abs()) < (aim[i][0] as i32).abs() + (aim[i][1] as i32).abs();
                    if nearer || (same && shorter) {
                        off[i] = (num, den);
                        aim[i] = [dx as i8, dy as i8];
                    }
                }
            }
        }
        aim.into_boxed_slice()
    }

    pub fn has_line_of_sight(&self, a: P, b: P) -> bool {
        if a == b {
            return true;
        }
        if self.in_bounds(a) && self.in_bounds(b) && chebyshev(a, b) <= LOS_RADIUS {
            let base = (a[1] * self.w + a[0]) as usize * LOS_SPAN * LOS_SPAN;
            let i = base
                + ((b[1] - a[1] + LOS_RADIUS) as usize) * LOS_SPAN
                + (b[0] - a[0] + LOS_RADIUS) as usize;
            let known = self.los[i].load(Ordering::Relaxed);
            if known != 0 {
                return known == 2;
            }
            let mut buf = SightBuf::new();
            let clear = self.trace_sight(a, b, &mut buf);
            self.los[i].store(if clear { 2 } else { 1 }, Ordering::Relaxed);
            return clear;
        }
        let mut buf = SightBuf::new();
        self.trace_sight(a, b, &mut buf)
    }

    /// Is `p` inside the blast footprint centred on `pos`: within the square, not a wall,
    /// and in line of sight of the centre.
    #[inline]
    pub fn in_blast(&self, pos: P, radius: i32, p: P) -> bool {
        chebyshev(pos, p) <= radius && !self.is_wall(p) && self.has_line_of_sight(pos, p)
    }
}

/// The greatest number that divides both; 0 of two zeros.
fn gcd(a: i32, b: i32) -> i32 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// The `reach` tables of a map with these walls (`kind` 0) or its `bounce` tables (1): one set a
/// process (`MapData::reach`).
fn reach_tables<W: std::hash::Hash>(w: i32, h: i32, walls: &W, kind: u8) -> Arc<Vec<OnceLock<Box<[[i8; 2]]>>>> {
    use std::hash::{Hash, Hasher};
    static KEPT: std::sync::Mutex<Vec<(u64, Arc<Vec<OnceLock<Box<[[i8; 2]]>>>>)>> = std::sync::Mutex::new(Vec::new());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (w, h, kind).hash(&mut hasher);
    walls.hash(&mut hasher);
    let key = hasher.finish();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = kept.iter().find(|t| t.0 == key) {
        return t.1.clone();
    }
    let tables: Arc<Vec<OnceLock<Box<[[i8; 2]]>>>> = Arc::new((0..(w * h).max(0) as usize).map(|_| OnceLock::new()).collect());
    kept.push((key, tables.clone()));
    tables
}

impl Clone for MapData {
    fn clone(&self) -> MapData {
        MapData {
            name: self.name.clone(),
            w: self.w,
            h: self.h,
            walls: self.walls.clone(),
            spawns: self.spawns.clone(),
            pads: self.pads.clone(),
            blocked: self.blocked.clone(),
            los: self.los.iter().map(|x| AtomicU8::new(x.load(Ordering::Relaxed))).collect(),
            reach: self.reach.clone(),
            bounce: self.bounce.clone(),
            near: self.near.clone(),
            center: self.center,
        }
    }
}
