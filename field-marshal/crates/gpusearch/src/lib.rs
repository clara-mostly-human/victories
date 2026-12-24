//! victris-gpusearch: the learned search (`pvsearch`) with everything but the tree on the GPU.
//!
//! One processor core goes down the tree (`flow`, `flow.h`); the GPU works the new positions out in
//! small batches: the turns played, the network's inputs, the network, the lists of turns. This file
//! has the tables the kernels read and positions in the kernels' form. The kernels' functions are
//! `gs.h`, as Metal (`gpu`, macOS 26) and as C++ (`cpu`, any machine), which the tests hold against
//! the engine.

use victris_engine::geom::{octant, ray_point, ray_tiles, sub_to_tile, Ray, ShotBuf, DIR_VEC, P, SUB};
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::Engine;

pub mod clock;
pub mod corenet;
pub mod cores;
pub mod flow;
pub mod game;
pub mod joint;
pub mod lines;
pub mod many;
pub mod notes;
pub mod rank;
#[cfg(gpusearch)]
pub mod gpu;
#[cfg(gpusearch)]
pub mod ocean;
#[cfg(gpusearch)]
pub mod gather;
pub mod tree;
pub mod share;
pub mod turns;
pub mod tops;
pub mod twin;
pub mod wave;

pub const SHOTS: usize = 8;
pub const AREAS: usize = 2;
pub const PADS: usize = 4;
pub const ATK: usize = 3;
pub const SWT: usize = 6;
/// Directions up to this many tiles off a side are in the tables. `REACHN` in `gs.h`.
pub const REACH: i32 = 31;
pub const DIRW: usize = 64;
pub const DIR_EXTRA: usize = DIRW * DIRW;
/// directions beyond the table's own, for shots already in the air: eight, each in its four mirrored forms
pub const EXTRA: usize = 32;
pub const LISTS: usize = 176;
pub const CAPIN: usize = 192;
/// ticks since a thing was seen that are told apart
const AGES: i32 = 40;
/// numbers of a view: its score, 68 kinds of turn, 3 spare
pub const OUT: usize = 72;
/// Numbers of a board's inputs where all of them are written, the zeros too: 663, and room for whole vectors (`cores.cpp`).
pub const BOARD: usize = 672;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GF { pub px: u8, pub py: u8, pub hp: u8, pub st: u8, pub st_end: i16, pub outside: i16, pub power: i16, pub dealt: u16, pub cd_move: u8, pub cd_dash: u8, pub cd_atk: [u8; ATK], pub pad: u8 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GShot { pub meta: u8, pub k: u8, pub px: u8, pub py: u8, pub ox: u8, pub oy: u8, pub dir: u16 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GArea { pub owner: u8, pub attack: u8, pub px: u8, pub py: u8, pub launched: i16, pub explodes: i16 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GPos { pub tick: i16, pub zone: u8, pub n_shot: u8, pub n_area: u8, pub avail: u8, pub result: u8, pub flags: u8, pub respawn: [i16; PADS], pub f: [GF; 2], pub s: [GShot; SHOTS], pub a: [GArea; AREAS],
    /// whose knowledge it is (2: nobody's) and for how many ticks that one has not seen the other fighter and each pad, 40 at most
    pub who: u8, pub other: u8, pub seen: [u8; PADS], pub spare: [u8; 2] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GSweep { pub a: u32, pub b: u32, pub fx: u16, pub fy: u16 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GDir { pub near: i32, pub far: [i32; 3], pub dx: i16, pub dy: i16, pub octant: i32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GRules {
    pub w: i32, pub h: i32, pub cx: i32, pub cy: i32, pub n_pads: i32, pub max_ticks: i32, pub max_hp: i32, pub move_cd: i32, pub sight: i32, pub armor: i32, pub n_atk: i32,
    pub dash_dist: i32, pub dash_cd: i32, pub dash_rec: i32, pub slam_dmg: i32, pub slam_stun: i32, pub coll_dmg: i32,
    pub z_start: i32, pub z_interval: i32, pub z_step: i32, pub z_min: i32, pub z_dbase: i32, pub z_dstep: i32, pub z_dticks: i32,
    pub health_amount: i32, pub health_respawn: i32, pub power_dur: i32, pub power_respawn: i32, pub power_num: i32, pub power_den: i32,
    pub kmax: i32,
    pub ak: [i32; ATK], pub ad: [i32; ATK], pub acd: [i32; ATK], pub arange: [i32; ATK], pub aspeed: [i32; ATK], pub abounce: [i32; ATK], pub afuse: [i32; ATK], pub aradius: [i32; ATK], pub aslow: [i32; ATK], pub apush: [i32; ATK],
    pub kind_of: [i32; 3],
    pub pad_x: [i32; PADS], pub pad_y: [i32; PADS], pub pad_kind: [i32; PADS],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAims { pub n: [i32; 2], pub x: [[i32; 3]; 2], pub y: [[i32; 3]; 2], pub corner: [i32; 2] }

impl GAims {
    pub fn new(tiles: &[[Option<P>; 3]; 2], corner: [u8; 2]) -> GAims {
        let mut a = GAims { corner: corner.map(|c| c as i32), ..GAims::default() };
        for f in 0..2 {
            for p in tiles[f].iter().flatten() {
                let k = a.n[f] as usize;
                (a.x[f][k], a.y[f][k]) = (p[0], p[1]);
                a.n[f] += 1;
            }
        }
        a
    }
}

/// Everything the kernels read that does not change during a match.
#[derive(Clone)]
pub struct Tables { pub rules: GRules, pub walls: Vec<u8>, pub free: Vec<u32>, pub los: Vec<u8>, pub near: Vec<u64>, pub sweeps: Vec<GSweep>, pub dirs: Vec<GDir>, pub reach: Vec<i8>, pub bounce: Vec<i8>, speed: i32,
    /// whether `encode` lists three groups (`rows`) for the inputs that hang on tiles alone; the graphics chip always does
    pub sums: bool,
    /// whether positions carry how long ago each thing was seen (`State::since`): only for a network that has learned from it, since
    /// positions that differ in that alone are different ones then
    pub told: bool }

impl Tables {
    /// Err: rules or a map the kernels do not cover (they are the shipped ones today), said in words. `corners`: fill the
    /// tables of shots past a corner too (a quarter of a second or so a core).
    pub fn new(e: &Engine, corners: bool) -> Result<Tables, String> {
        let (r, m) = (&e.rules, &e.map);
        let (w, h) = (m.w as usize, m.h as usize);
        let no = |s: &str| Err(format!("the GPU search does not cover these rules: {s}"));
        if r.attacks.len() > ATK { return no("more than three attacks"); }
        if m.pads.len() > PADS { return no("more than four pads"); }
        if r.legacy_pickups { return no("the old pickups"); }
        if r.sight_radius > 8 { return no("sight past eight tiles"); }
        if r.max_hp > 255 { return no("more than 255 hp"); }
        let mut g = GRules { w: m.w, h: m.h, cx: m.center[0], cy: m.center[1], n_pads: m.pads.len() as i32, max_ticks: r.max_ticks, max_hp: r.max_hp, move_cd: r.move_cooldown, sight: r.sight_radius, armor: r.armor, n_atk: r.attacks.len() as i32,
            dash_dist: r.dash_distance, dash_cd: r.dash_cooldown, dash_rec: r.dash_recovery, slam_dmg: r.wall_slam_damage, slam_stun: r.wall_slam_stun, coll_dmg: r.fighter_collision_damage,
            z_start: r.zone.start_tick, z_interval: r.zone.interval, z_step: r.zone.step, z_min: r.zone.min_radius, z_dbase: r.zone.damage_base, z_dstep: r.zone.damage_step, z_dticks: r.zone.damage_step_ticks,
            power_num: 1, power_den: 1, kind_of: [-1; 3], ..GRules::default() };
        if let Some(p) = &r.pickups {
            if let Some(x) = p.health { (g.health_amount, g.health_respawn) = (x.amount, x.respawn); }
            if let Some(x) = p.power { (g.power_dur, g.power_respawn, g.power_num, g.power_den) = (x.duration, x.respawn, x.mul_num, x.mul_den); }
        } else if !m.pads.is_empty() { return no("pads without pickups"); }
        let mut speed = 0;
        for (i, a) in r.attacks.iter().enumerate() {
            (g.ad[i], g.acd[i]) = (a.damage, a.cooldown);
            let k = match a.kind {
                AttackKind::Projectile { range, speed: s, bounces } => {
                    if range.is_some() { return no("a shot with a range"); }
                    if bounces > 3 || s < 1 || speed != 0 { return no("shots of a new kind"); }
                    speed = s;
                    (g.aspeed[i], g.abounce[i]) = (s, bounces);
                    0
                }
                AttackKind::Area { range, fuse, radius, slow } => {
                    if radius > 8 || range > 8 || a.cooldown <= fuse { return no("a blast of a new kind"); }
                    (g.arange[i], g.afuse[i], g.aradius[i], g.aslow[i]) = (range, fuse, radius, slow);
                    1
                }
                AttackKind::Burst { push } => { g.apush[i] = push; 2 }
            };
            g.ak[i] = k;
            if g.kind_of[k as usize] >= 0 { return no("two attacks of one kind"); }
            g.kind_of[k as usize] = i as i32;
        }
        for (i, p) in m.pads.iter().enumerate() { (g.pad_x[i], g.pad_y[i], g.pad_kind[i]) = (p.pos[0], p.pos[1], (p.kind == PadKind::Power) as i32); }
        g.kmax = if speed > 0 { m.w.max(m.h) / speed + 3 } else { 1 };
        let at = |i: usize| [(i % w) as i32, (i / w) as i32];
        let walls = (0..w * h).map(|i| m.is_wall(at(i)) as u8).collect();
        // the steps that can be taken from a tile before one is blocked, for each way of going
        let free = (0..w * h).map(|i| (0..8).fold(0u32, |b, d| {
            let (mut p, mut n) = (at(i), 0);
            while n < 15 && !m.step_blocked(p, d) { (p, n) = ([p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]], n + 1); }
            b | n << (4 * d)
        })).chain((0..w * h).map(|i| m.blasts_round(at(i)).iter().enumerate().fold(0, |b, (k, r)| b | (r.1 as u32) << (4 * k)))).collect();
        let mut los = vec![0u8; w * h * 17 * 17];
        for i in 0..w * h {
            for k in 0..17 * 17 {
                let q = [at(i)[0] + k as i32 % 17 - 8, at(i)[1] + k as i32 / 17 - 8];
                los[i * 289 + k] = (m.in_bounds(q) && m.has_line_of_sight(at(i), q)) as u8;
            }
        }
        let near = (0..w * h).map(|i| m.walls_near(at(i))).collect();
        let mut t = Tables { rules: g, walls, free, los, near, sweeps: vec![], dirs: vec![GDir::default(); DIR_EXTRA + EXTRA], reach: vec![0; 2 * w * h * w * h], bounce: vec![0; 2 * w * h * w * h], speed, told: false, sums: false };
        t.sweeps = vec![GSweep::default(); t.dirs.len() * g.kmax as usize];
        for dy in -REACH..=REACH { for dx in -REACH..=REACH { t.direction((dy + REACH) as usize * DIRW + (dx + REACH) as usize, dx, dy)?; } }
        if corners {
            let from = std::sync::atomic::AtomicUsize::new(0);
            let done = std::sync::Mutex::new(&mut t);
            std::thread::scope(|sc| for _ in 0..std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) {
                sc.spawn(|| loop {
                    let i = from.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if i >= w * h { break; }
                    if m.is_wall(at(i)) { continue; }
                    let mut rows = [vec![0i8; 2 * w * h], vec![0i8; 2 * w * h]];
                    for j in 0..w * h {
                        for (k, aim) in [m.shot_aim(at(i), at(j)), m.shot_aim_off_wall(at(i), at(j), speed)].into_iter().enumerate() {
                            // (a shot at the tile itself is kept as the way to it: the kernel sees that it points there)
                            if let Some(p) = aim { (rows[k][2 * j], rows[k][2 * j + 1]) = ((p[0] - at(i)[0]) as i8, (p[1] - at(i)[1]) as i8); }
                        }
                    }
                    let mut t = done.lock().unwrap();
                    t.reach[2 * i * w * h..2 * (i + 1) * w * h].copy_from_slice(&rows[0]);
                    t.bounce[2 * i * w * h..2 * (i + 1) * w * h].copy_from_slice(&rows[1]);
                });
            });
        }
        Ok(t)
    }

    /// Fills direction `id`: the tiles a shot along (dx, dy) sweeps, tick by tick.
    fn direction(&mut self, id: usize, dx: i32, dy: i32) -> Result<(), String> {
        let (long, thousand) = (dx as i64 * dx as i64 + dy as i64 * dy as i64, self.speed as i64 * 1000);
        self.dirs[id] = GDir { near: (250_000 * long - 1).max(0).isqrt() as i32, far: [1, 2, 3].map(|t| (thousand * thousand * t * t * long).isqrt() as i32), dx: dx as i16, dy: dy as i16, octant: octant([0, 0], [dx, dy]).map_or(-1, |o| o as i32) };
        let kmax = self.rules.kmax as usize;
        if dx == 0 && dy == 0 { return Ok(()); }
        // (a tile up to 2 from the one before, as 6 bits)
        let way = |t: P, from: P| -> Result<u32, String> {
            let (x, y) = (t[0] - from[0] + 3, t[1] - from[1] + 3);
            if (1..6).contains(&x) && (1..6).contains(&y) { Ok((y * 8 + x) as u32) } else { Err("a shot flies more than two tiles in one tick".to_string()) }
        };
        let major = dx.abs().max(dy.abs()) as i64;
        let mut on = [0, 0];
        let (ray, per, mut buf) = (Ray::new([0, 0], [dx, dy]), self.speed as i64 * SUB, ShotBuf::new());
        for k in 0..kmax {
            let g = &mut self.sweeps[id * kmax + k];
            ray_tiles(&ray, k as i64 * per, (k as i64 + 1) * per, &mut buf);
            if buf.len > SWT { return Err(format!("a shot sweeps {} tiles in one tick", buf.len)); }
            (g.a, g.b) = (0, (buf.len as u32) << 6);
            let mut before = on;
            for (i, t) in buf.as_slice().iter().enumerate() {
                let (t, tile) = (t.tile, way(t.tile, on)?);
                if i < 5 { g.a |= tile << (6 * i); } else { g.b |= tile; }
                g.b |= match (t[0] != before[0], t[1] != before[1]) { _ if (t[0] - before[0]).abs() + (t[1] - before[1]).abs() != 1 => 0, (true, _) => 1, _ => 2 } << (15 + 2 * i);
                before = t;
            }
            let end = sub_to_tile(ray_point(&ray, (k as i64 + 1) * per)).map(|v| v as i32);
            g.b |= way(end, on)? << 9;
            on = end;
            let flown = |l: i32| u16::try_from((2 * l.abs() as i64 * k as i64 * thousand + major) / (2 * major)).map_err(|_| "a shot flies too far".to_string());
            (g.fx, g.fy) = (flown(dx)?, flown(dy)?);
        }
        Ok(())
    }

    /// A position in the kernels' form. Err: something in it does not fit (more shots than eight, a shot of a kind that no
    /// turn makes). A shot along a direction with no number of its own takes one of the extra ones, which stay the shots'
    /// of the last position packed.
    pub fn pack(&mut self, s: &State) -> Result<GPos, String> {
        let mut g = GPos { tick: s.tick as i16, zone: s.zone_radius as u8, result: match s.result { None => 0, Some(r) => r.winner.unwrap_or(3) }, ..GPos::default() };
        for i in 0..self.rules.n_pads as usize {
            g.avail |= (s.pads[i].available as u8) << i;
            g.respawn[i] = s.pads[i].respawn_tick as i16;
        }
        for (f, o) in s.fighters.iter().zip(g.f.iter_mut()) {
            *o = GF { px: f.pos[0] as u8, py: f.pos[1] as u8, hp: f.hp.max(0) as u8, st: match f.state { FState::Idle => 0, FState::Dashing => 1, FState::Recovering => 2, FState::Stunned => 3, FState::Dead => 4 },
                st_end: f.state_end as i16, outside: f.ticks_outside as i16, power: if f.power_until == NO_BUFF { -1 } else { f.power_until as i16 }, dealt: f.damage_dealt as u16, cd_move: f.cd_move as u8, cd_dash: f.cd_dash as u8,
                cd_atk: [0, 1, 2].map(|k| f.cd_attack[k] as u8), pad: 0 };
        }
        if s.n_projectiles as usize > SHOTS || s.n_areas as usize > AREAS { return Err("too many shots or blasts".into()); }
        let mut extra = 0;
        for (i, p) in s.projectiles().iter().enumerate() {
            let per = self.speed * SUB as i32;
            if p.speed != self.speed || p.traveled % per != 0 || p.damage != self.rules.ad[p.attack as usize] || p.traveled / per >= self.rules.kmax { return Err("a shot of another kind".into()); }
            let (mut dx, mut dy) = (p.target[0] - p.origin[0], p.target[1] - p.origin[1]);
            if dx.abs() > REACH || dy.abs() > REACH {
                let (mut a, mut b) = (dx.abs(), dy.abs());
                while b != 0 { (a, b) = (b, a % b); }
                (dx, dy) = (dx / a, dy / a);
            }
            let id = if dx.abs() <= REACH && dy.abs() <= REACH { (dy + REACH) as usize * DIRW + (dx + REACH) as usize } else {
                let at = DIR_EXTRA + extra;
                extra += 4;
                for k in 0..4 { self.direction(at + k, if k & 1 != 0 { -dx } else { dx }, if k & 2 != 0 { -dy } else { dy })?; }
                at
            };
            g.s[i] = GShot { meta: p.owner | (p.bounces_left as u8) << 1 | p.attack << 3, k: (p.traveled / per) as u8, px: p.pos[0] as u8, py: p.pos[1] as u8, ox: p.origin[0] as u8, oy: p.origin[1] as u8, dir: id as u16 };
        }
        g.n_shot = s.n_projectiles;
        for (i, a) in s.areas().iter().enumerate() { g.a[i] = GArea { owner: a.owner, attack: a.attack, px: a.pos[0] as u8, py: a.pos[1] as u8, launched: a.launched_tick as i16, explodes: a.explodes_tick as i16 }; }
        g.n_area = s.n_areas;
        let ago = |seen: i16| (s.tick - seen as i32).clamp(0, AGES) as u8;
        (g.who, g.other, g.seen) = if self.told && s.since.who < 2 { (s.since.who, ago(s.since.other), std::array::from_fn(|i| if i < self.rules.n_pads as usize { ago(s.since.pads[i]) } else { 0 })) } else { (2, 0, [0; PADS]) };
        Ok(g)
    }

    /// Whether `g` says what the engine's `s` says: every number the game goes on from. Said in words when not.
    pub fn same(&self, g: &GPos, s: &State) -> Result<(), String> {
        let differ = |what: String| Err(format!("{what}\n  kernel {g:?}\n  engine {:?}", s.fighters));
        if g.flags != 0 { return differ(format!("flags {}", g.flags)); }
        let won = match s.result { None => 0, Some(r) => r.winner.unwrap_or(3) };
        if (g.tick as i32, g.zone as i32, g.result, g.n_shot, g.n_area) != (s.tick, s.zone_radius, won, s.n_projectiles, s.n_areas) { return differ("tick, zone, result, shots or blasts".into()); }
        for i in 0..self.rules.n_pads as usize { if (g.avail >> i & 1 == 1, g.respawn[i] as i32) != (s.pads[i].available, s.pads[i].respawn_tick) { return differ(format!("pad {i}")); } }
        for (i, (f, o)) in s.fighters.iter().zip(&g.f).enumerate() {
            let state = match f.state { FState::Idle => 0, FState::Dashing => 1, FState::Recovering => 2, FState::Stunned => 3, FState::Dead => 4 };
            // (a fighter that stands idle has nothing left of the end of its last stun)
            if ([o.px as i32, o.py as i32], o.hp as i32, o.st) != (f.pos, f.hp, state) || (o.st_end as i32 != f.state_end) { return differ(format!("fighter {i}: tile, hp or state")); }
            if (o.cd_move as i32, o.cd_dash as i32, o.cd_atk.map(|c| c as i32)) != (f.cd_move, f.cd_dash, [f.cd_attack[0], f.cd_attack[1], f.cd_attack[2]]) { return differ(format!("fighter {i}: cooldowns")); }
            if (o.outside as i32, o.dealt as i32, if o.power < 0 { NO_BUFF } else { o.power as i32 }) != (f.ticks_outside, f.damage_dealt, f.power_until) { return differ(format!("fighter {i}: zone ticks, damage or power")); }
        }
        for (i, p) in s.projectiles().iter().enumerate() {
            let q = &g.s[i];
            let d = self.dirs[q.dir as usize];
            let (dx, dy) = (p.target[0] - p.origin[0], p.target[1] - p.origin[1]);
            let along = dx * d.dy as i32 == dy * d.dx as i32 && dx.signum() == (d.dx as i32).signum() && dy.signum() == (d.dy as i32).signum();
            if !along || [q.ox as i32, q.oy as i32] != p.origin || [q.px as i32, q.py as i32] != p.pos || q.k as i32 * self.speed * SUB as i32 != p.traveled || (q.meta & 1, q.meta >> 1 & 3, q.meta >> 3) != (p.owner, p.bounces_left as u8, p.attack) { return differ(format!("shot {i}: {q:?} v {p:?}")); }
        }
        for (i, a) in s.areas().iter().enumerate() {
            let q = &g.a[i];
            if ([q.px as i32, q.py as i32], q.owner, q.attack, q.launched as i32, q.explodes as i32) != (a.pos, a.owner, a.attack, a.launched_tick, a.explodes_tick) { return differ(format!("blast {i}")); }
        }
        Ok(())
    }

    /// `same`, and what is told of how long ago each thing was seen as well.
    pub fn told_same(&mut self, g: &GPos, s: &State) -> Result<(), String> {
        self.same(g, s)?;
        let want = self.pack(s)?;
        // (once it is over nobody reads it)
        if s.result.is_some() || (g.who, g.other, g.seen) == (want.who, want.other, want.seen) { Ok(()) } else { Err(format!("seen how long ago: kernel {:?}, engine {:?}", (g.who, g.other, g.seen), (want.who, want.other, want.seen))) }
    }

    pub fn raw(&self) -> RawTables { RawTables { rules: &self.rules, walls: self.walls.as_ptr(), free: self.free.as_ptr(), los: self.los.as_ptr(), near: self.near.as_ptr(), sweeps: self.sweeps.as_ptr(), dirs: self.dirs.as_ptr(), reach: self.reach.as_ptr(), bounce: self.bounce.as_ptr(), sums: self.sums as i32 } }

    /// Rows of the first layer with the groups of `rows`.
    pub fn n_rows(&self) -> usize { let (w, h) = (self.rules.w as usize, self.rules.h as usize); victris_engine::pvnet::IN + 2 * w * h + (2 * w - 1) * (2 * h - 1) }
    /// The first layer's weights of the inputs past the network's own: for each tile the reader may stand on, for each tile
    /// the other may, and for each way from one to the other, the weights of the inputs that hang on it alone, times their
    /// values, added up. (Which inputs those are: `input_group`. `encode` leaves the same ones out with `sums`, and `cpucheck` compares the two.)
    pub fn rows(&self, net: &victris_engine::pvnet::PvNet) -> Vec<f32> {
        let (w, h, h1) = (self.rules.w, self.rules.h, net.h1);
        let first = &net.w[net.layout().t1..];
        let (own, far, way) = (0usize, (w * h) as usize, 2 * (w * h) as usize);
        let mut rows = vec![0f32; (way + ((2 * w - 1) * (2 * h - 1)) as usize) * h1];
        let listed = |me: [i32; 2], it: [i32; 2]| -> Vec<(usize, f32)> {
            let mut s = GPos { tick: 1, zone: 10, ..GPos::default() };
            ((s.f[0].px, s.f[0].py), (s.f[1].px, s.f[1].py)) = ((me[0] as u8, me[1] as u8), (it[0] as u8, it[1] as u8));
            let raw = RawTables { sums: 0, ..self.raw() };
            let (i, x, n) = cpu::encode_raw(&raw, &[s]);
            (0..n[0] as usize).map(|k| (i[k] as usize, x[k])).collect()
        };
        let mut add = |row: usize, list: &[(usize, f32)], keep: &dyn Fn(usize) -> bool| for (i, x) in list { if keep(*i) { for (r, v) in rows[row * h1..][..h1].iter_mut().zip(&first[i * h1..]) { *r += x * v; } } };
        for t in 0..w * h {
            let at = [t % w, t / w];
            add(own + t as usize, &listed(at, [0, 0]), &|i| input_group(i) == 1);
            add(far + t as usize, &listed([0, 0], at), &|i| input_group(i) == 2);
        }
        for dy in 1 - h..h {
            for dx in 1 - w..w {
                let me = [(-dx).max(0), (-dy).max(0)];
                add(way + ((dy + h - 1) * (2 * w - 1) + dx + w - 1) as usize, &listed(me, [me[0] + dx, me[1] + dy]), &|i| input_group(i) == 3);
            }
        }
        rows
    }
}

/// What an input hangs on alone: 1 the reader's tile, 2 the other's, 3 the way from one to the other; 0 anything else.
fn input_group(i: usize) -> usize {
    use victris_engine::pvnet::IN;
    const FS: usize = 27;
    const THREAT: usize = 2 * (81 + 1 + 4 + 8 + 1 + 7 + 25);
    let opp = 2 * FS;
    let see = opp + 169 + 2 + 13;
    let side = see + 1;
    let (wall, wall_t) = (side + 9, side + 9 + 49);
    let pads = wall_t + 25 + THREAT;
    let ctx = pads + 32;
    assert!(i < IN);
    match i {
        24 => 1,
        51 => 2,
        _ if i >= opp && i < see || i >= side && i < wall => 3,
        _ if i >= wall && i < wall_t => 1,
        _ if i >= wall_t && i < wall_t + 25 => 2,
        _ if i >= pads && i < ctx => match (i - pads) % 8 { 0 | 1 | 3 | 5 => 1, 6 => 2, _ => 0 },
        _ if i == ctx + 2 => 1,
        _ if i >= ctx + 3 && i < ctx + 27 => 2,
        _ => 0,
    }
}

#[repr(C)]
pub struct RawTables { rules: *const GRules, walls: *const u8, free: *const u32, los: *const u8, near: *const u64, sweeps: *const GSweep, dirs: *const GDir, reach: *const i8, bounce: *const i8, sums: i32 }

/// The kernels' functions as C++, one item after another.
pub mod cpu {
    use super::*;
    extern "C" {
        fn gs_sizes(k: i32) -> u32;
        fn gs_step(t: *const RawTables, s: *const GPos, codes: *const u32, out: *mut GPos, n: i32);
        fn gs_encode(t: *const RawTables, s: *const GPos, idx: *mut u16, val: *mut f32, cnt: *mut u16, n: i32);
        fn gs_lists(t: *const RawTables, s: *const GPos, aim: *const GAims, out: *const f32, even: f32, codes: *mut u32, priors: *mut f32, cnt: *mut u16, n: i32);
        fn gs_cores_board(t: *const RawTables, s: *const GPos, out: *mut u16, n: i32) -> u32;
        fn gs_cores_list(t: *const RawTables, s: *const GPos, aim: *const GAims, said: *const u16, even: f32, acts: *mut tree::GAct, cnt: *mut u16, n: i32);
    }
    pub fn sizes_agree() -> bool {
        let z = [std::mem::size_of::<GPos>(), std::mem::size_of::<GF>(), std::mem::size_of::<GShot>(), std::mem::size_of::<GArea>(), std::mem::size_of::<GRules>(), std::mem::size_of::<GAims>()];
        sizes(0..6).eq(z)
    }
    /// Where the search for a child begins in the table (`key_of` in `tree.h`).
    pub(crate) fn key_of(node: u32, pair: u32) -> u32 {
        let mix = |mut h: u32| {
            h ^= h >> 16;
            h = h.wrapping_mul(0x7feb_352d);
            h ^= h >> 15;
            h = h.wrapping_mul(0x846c_a68b);
            h ^ h >> 16
        };
        mix(node.wrapping_mul(0x9e37_79b9) ^ mix(pair))
    }
    /// The sizes of the structs as C++ has them.
    pub(crate) fn sizes(which: std::ops::Range<i32>) -> impl Iterator<Item = usize> {
        which.map(|i| unsafe { gs_sizes(i) } as usize)
    }
    pub fn step(t: &Tables, s: &[GPos], codes: &[[u32; 2]]) -> Vec<GPos> {
        assert!(s.len() == codes.len());
        let mut out = vec![GPos::default(); s.len()];
        unsafe { gs_step(&t.raw(), s.as_ptr(), codes.as_ptr() as *const u32, out.as_mut_ptr(), s.len() as i32) };
        out
    }
    /// (inputs not zero, their values, how many), `CAPIN` a view, two views a position
    pub fn encode(t: &Tables, s: &[GPos]) -> (Vec<u16>, Vec<f32>, Vec<u16>) { encode_raw(&t.raw(), s) }
    pub(crate) fn encode_raw(t: &RawTables, s: &[GPos]) -> (Vec<u16>, Vec<f32>, Vec<u16>) {
        let v = 2 * s.len();
        let (mut i, mut x, mut c) = (vec![0u16; v * CAPIN], vec![0f32; v * CAPIN], vec![0u16; v]);
        unsafe { gs_encode(t, s.as_ptr(), i.as_mut_ptr(), x.as_mut_ptr(), c.as_mut_ptr(), s.len() as i32) };
        (i, x, c)
    }
    /// (turns, shares, how many), `LISTS` a view, from the network's numbers (`OUT` a view)
    pub fn lists(t: &Tables, s: &[GPos], aim: &GAims, out: &[f32], even: f32) -> (Vec<u32>, Vec<f32>, Vec<u16>) {
        let v = 2 * s.len();
        assert!(out.len() == v * OUT);
        let (mut i, mut x, mut c) = (vec![0u32; v * LISTS], vec![0f32; v * LISTS], vec![0u16; v]);
        unsafe { gs_lists(&t.raw(), s.as_ptr(), aim, out.as_ptr(), even, i.as_mut_ptr(), x.as_mut_ptr(), c.as_mut_ptr(), s.len() as i32) };
        (i, x, c)
    }
    /// The inputs as the threads of `cores` write them: `BOARD` half floats a view, the zeros too.
    pub fn boards(t: &Tables, s: &[GPos]) -> Vec<u16> {
        let mut x = vec![0u16; 2 * s.len() * BOARD];
        let row = unsafe { gs_cores_board(&t.raw(), s.as_ptr(), x.as_mut_ptr(), s.len() as i32) };
        assert_eq!(row as usize, BOARD);
        x
    }
    /// `lists` as the threads of `cores` write them, from half floats.
    pub fn lists_by_kind(t: &Tables, s: &[GPos], aim: &GAims, said: &[u16], even: f32) -> (Vec<tree::GAct>, Vec<u16>) {
        let v = 2 * s.len();
        assert!(said.len() == v * OUT);
        let (mut a, mut c) = (vec![tree::GAct::default(); v * LISTS], vec![0u16; v]);
        unsafe { gs_cores_list(&t.raw(), s.as_ptr(), aim, said.as_ptr(), even, a.as_mut_ptr(), c.as_mut_ptr(), s.len() as i32) };
        (a, c)
    }
}
