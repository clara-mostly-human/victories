//! The learned search on the graphics chip: the tables its kernels read, positions in the kernels' form, and the kernels
//! themselves (`gs.h`), here as C++ (`cpu`) and on a Mac as Metal (`gpu`).

use victris_engine::geom::{ray_point, ray_tiles, sub_to_tile, Ray, ShotBuf, P, SUB};
use victris_engine::map::PadKind;
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, State, NO_BUFF};
use victris_engine::Engine;

pub mod flow;
pub mod waves;

pub const SHOTS: usize = 8;
pub const AREAS: usize = 2;
pub const PADS: usize = 4;
pub const ATK: usize = 3;
pub const SWT: usize = 6;
pub const REACH: i32 = 30;
pub const DIRW: usize = 61;
pub const DIR_EXTRA: usize = DIRW * DIRW;
/// directions beyond the table's own, for shots already in the air: eight, each in its four mirrored forms
pub const EXTRA: usize = 32;
pub const LISTS: usize = 160;
pub const CAPIN: usize = 192;
/// numbers of a view: its score, 68 kinds of turn, 3 spare
pub const OUT: usize = 72;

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
pub struct GPos { pub tick: i16, pub zone: u8, pub n_shot: u8, pub n_area: u8, pub avail: u8, pub result: u8, pub flags: u8, pub respawn: [i16; PADS], pub f: [GF; 2], pub s: [GShot; SHOTS], pub a: [GArea; AREAS] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GSweep { pub n: i8, pub t: [i8; 2 * SWT], pub ex: i8, pub ey: i8, pub pad: i8 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GDir { pub dx: i16, pub dy: i16 }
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
pub struct Tables { pub rules: GRules, pub walls: Vec<u8>, pub blocked: Vec<u8>, pub los: Vec<u8>, pub near: Vec<u64>, pub sweeps: Vec<GSweep>, pub dirs: Vec<GDir>, pub reach: Vec<i8>, pub bounce: Vec<i8>, speed: i32,
    /// whether `encode` lists three groups (`rows`) for the inputs that hang on tiles alone; the graphics chip always does
    pub sums: bool }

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
        let blocked = (0..w * h).map(|i| (0..8).fold(0u8, |b, d| b | (m.step_blocked(at(i), d) as u8) << d)).collect();
        let mut los = vec![0u8; w * h * 17 * 17];
        for i in 0..w * h {
            for k in 0..17 * 17 {
                let q = [at(i)[0] + k as i32 % 17 - 8, at(i)[1] + k as i32 / 17 - 8];
                los[i * 289 + k] = (m.in_bounds(q) && m.has_line_of_sight(at(i), q)) as u8;
            }
        }
        let near = (0..w * h).map(|i| m.walls_near(at(i))).collect();
        let mut t = Tables { rules: g, walls, blocked, los, near, sweeps: vec![], dirs: vec![GDir::default(); DIR_EXTRA + EXTRA], reach: vec![0; 2 * w * h * w * h], bounce: vec![0; 2 * w * h * w * h], speed, sums: false };
        t.sweeps = vec![GSweep::default(); t.dirs.len() * g.kmax as usize];
        for id in 0..DIR_EXTRA { t.direction(id, (id % DIRW) as i32 - REACH, (id / DIRW) as i32 - REACH)?; }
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
        self.dirs[id] = GDir { dx: dx as i16, dy: dy as i16 };
        let kmax = self.rules.kmax as usize;
        if dx == 0 && dy == 0 { return Ok(()); }
        let (ray, per, mut buf) = (Ray::new([0, 0], [dx, dy]), self.speed as i64 * SUB, ShotBuf::new());
        for k in 0..kmax {
            let g = &mut self.sweeps[id * kmax + k];
            ray_tiles(&ray, k as i64 * per, (k as i64 + 1) * per, &mut buf);
            if buf.len > SWT { return Err(format!("a shot sweeps {} tiles in one tick", buf.len)); }
            g.n = buf.len as i8;
            for (i, t) in buf.as_slice().iter().enumerate() { (g.t[2 * i], g.t[2 * i + 1]) = (t.tile[0] as i8, t.tile[1] as i8); }
            let end = sub_to_tile(ray_point(&ray, (k as i64 + 1) * per));
            (g.ex, g.ey) = (end[0] as i8, end[1] as i8);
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

    pub fn raw(&self) -> RawTables { RawTables { rules: &self.rules, walls: self.walls.as_ptr(), blocked: self.blocked.as_ptr(), los: self.los.as_ptr(), near: self.near.as_ptr(), sweeps: self.sweeps.as_ptr(), dirs: self.dirs.as_ptr(), reach: self.reach.as_ptr(), bounce: self.bounce.as_ptr(), sums: self.sums as i32 } }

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
pub struct RawTables { rules: *const GRules, walls: *const u8, blocked: *const u8, los: *const u8, near: *const u64, sweeps: *const GSweep, dirs: *const GDir, reach: *const i8, bounce: *const i8, sums: i32 }

/// The kernels' functions as C++, one item after another.
pub mod cpu {
    use super::*;
    extern "C" {
        fn gs_sizes(k: i32) -> u32;
        fn gs_step(t: *const RawTables, s: *const GPos, codes: *const u32, out: *mut GPos, n: i32);
        fn gs_encode(t: *const RawTables, s: *const GPos, idx: *mut u16, val: *mut f32, cnt: *mut u16, n: i32);
        fn gs_lists(t: *const RawTables, s: *const GPos, aim: *const GAims, out: *const f32, even: f32, codes: *mut u32, priors: *mut f32, cnt: *mut u16, n: i32);
    }
    pub fn sizes_agree() -> bool {
        let z = [std::mem::size_of::<GPos>(), std::mem::size_of::<GF>(), std::mem::size_of::<GShot>(), std::mem::size_of::<GArea>(), std::mem::size_of::<GRules>(), std::mem::size_of::<GAims>()];
        z.iter().enumerate().all(|(i, z)| unsafe { gs_sizes(i as i32) } as usize == *z)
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
}


/// The kernels on the graphics chip of a Mac.
#[cfg(gpu)]
pub mod gpu {
    use super::*;
    use std::ffi::{c_char, c_void, CStr, CString};
    use victris_engine::pvnet::PvNet;
    extern "C" {
        fn gm_open(src: *const c_char, names: *const *const c_char, n: i32) -> *mut c_void;
        fn gm_name(g: *mut c_void) -> *const c_char;
        fn gm_threads(g: *mut c_void, k: i32) -> i32;
        fn gm_buffer(g: *mut c_void, len: usize, hidden: i32) -> i32;
        fn gm_ptr(g: *mut c_void, b: i32) -> *mut c_void;
        fn gm_bind(g: *mut c_void, slot: i32, b: i32);
        fn gm_go(g: *mut c_void, c: *const Cmd, n: i32, times: i32);
        fn gm_wait(g: *mut c_void, t: *mut f64) -> i32;
        fn gm_close(g: *mut c_void);
        fn gm_poll(g: *mut c_void, wait: i32) -> i32;
        fn gm_worked(g: *mut c_void) -> f64;
    }
    /// One step of a hand-over: a kernel over `groups` groups of `threads` threads.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct Cmd { pub ps: i32, pub indirect: i32, pub groups: [u32; 3], pub threads: [u32; 3], pub at: u32, pub value: u32 }
    impl Cmd {
        /// a step whose groups the GPU has written in buffer `b`, at byte `at`; the kernel sees `value` in slot 30
        pub fn from(ps: usize, b: i32, at: usize, threads: [u32; 3], value: u32) -> Cmd { Cmd { ps: ps as i32, indirect: b + 1, groups: [0; 3], threads, at: at as u32, value } }
        pub fn new(ps: usize, groups: [u32; 3], threads: [u32; 3]) -> Cmd { Cmd { ps: ps as i32, indirect: 0, groups, threads, at: 0, value: 0 } }
    }
    pub const HEAD: &str = include_str!("head.metal");
    pub const GS: &str = include_str!("gs.h");
    pub const NET: &str = include_str!("net.metal");
    pub const LEAF: &str = concat!(include_str!("lists.metal"), "\n", include_str!("leaf.metal"));
    pub const TREE: &str = concat!(include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("tree.metal"));
    pub const FLOW: &str = concat!(include_str!("tree.h"), "\n", include_str!("lists.metal"), "\n", include_str!("flow.h"), "\n", include_str!("flow.metal"));

    pub struct Gpu { g: *mut c_void, names: Vec<String> }
    unsafe impl Send for Gpu {}
    /// (its buffers go with it: a `Buf` must not outlive the `Gpu` that made it)
    impl Drop for Gpu { fn drop(&mut self) { unsafe { gm_close(self.g) } } }
    /// A buffer the processor sees too.
    pub struct Buf<T> { p: *mut T, pub len: usize, pub id: i32 }
    impl<T: Copy> std::ops::Deref for Buf<T> { type Target = [T]; fn deref(&self) -> &[T] { unsafe { std::slice::from_raw_parts(self.p, self.len) } } }
    impl<T: Copy> std::ops::DerefMut for Buf<T> { fn deref_mut(&mut self) -> &mut [T] { unsafe { std::slice::from_raw_parts_mut(self.p, self.len) } } }

    impl Gpu {
        /// None (and the compiler's words on stderr) when the kernels do not compile.
        pub fn open(parts: &[&str], defs: &[(&str, usize)], names: &[&str]) -> Option<Gpu> {
            let mut src = String::new();
            for (k, v) in defs { src.push_str(&format!("#define {k} {v}\n")); }
            for p in parts { src.push_str(p); src.push('\n'); }
            let c: Vec<CString> = names.iter().map(|n| CString::new(*n).unwrap()).collect();
            let p: Vec<*const c_char> = c.iter().map(|n| n.as_ptr()).collect();
            let s = CString::new(src).unwrap();
            let g = unsafe { gm_open(s.as_ptr(), p.as_ptr(), p.len() as i32) };
            if g.is_null() { None } else { Some(Gpu { g, names: names.iter().map(|n| n.to_string()).collect() }) }
        }
        pub fn name(&self) -> String { unsafe { CStr::from_ptr(gm_name(self.g)) }.to_string_lossy().into_owned() }
        /// the number of a kernel, by name
        pub fn k(&self, name: &str) -> usize { self.names.iter().position(|n| n == name).unwrap() }
        /// the most threads a group of this kernel may have (fewer than 1,024: it needs much memory a thread)
        pub fn threads(&self, k: usize) -> i32 { unsafe { gm_threads(self.g, k as i32) } }
        /// a buffer both sides see, bound to `slot`
        pub fn shared<T: Copy>(&self, slot: i32, len: usize) -> Buf<T> {
            let id = unsafe { gm_buffer(self.g, len * std::mem::size_of::<T>(), 0) };
            assert!(id >= 0, "no room for a buffer of {len}");
            unsafe { gm_bind(self.g, slot, id) };
            Buf { p: unsafe { gm_ptr(self.g, id) } as *mut T, len, id }
        }
        pub fn hold<T: Copy>(&self, slot: i32, from: &[T]) -> Buf<T> {
            let mut b = self.shared(slot, from.len());
            b.copy_from_slice(from);
            b
        }
        /// a buffer only the GPU sees, bound to `slot`
        pub fn hidden(&self, slot: i32, bytes: usize) {
            let id = unsafe { gm_buffer(self.g, bytes, 1) };
            assert!(id >= 0, "no room for a buffer of {bytes} bytes");
            unsafe { gm_bind(self.g, slot, id) };
        }
        pub fn go(&self, c: &[Cmd], times: usize) { unsafe { gm_go(self.g, c.as_ptr(), c.len() as i32, times as i32) } }
        /// Waits for the oldest hand-over still out: when the GPU began it and when it was done, in seconds.
        pub fn done(&self) -> (f64, f64) {
            let mut t = [0.0; 2];
            assert!(unsafe { gm_wait(self.g, t.as_mut_ptr()) } >= 0, "the GPU gave a hand-over up");
            (t[0], t[1])
        }
        /// Whether the oldest hand-over still out is done, and then it is out no longer; `wait`: spins until it is.
        pub fn poll(&self, wait: bool) -> bool {
            let r = unsafe { gm_poll(self.g, wait as i32) };
            assert!(r >= 0, "the GPU gave a hand-over up");
            r == 1
        }
        /// Seconds the GPU worked on what `poll` found done since the last call.
        pub fn worked(&self) -> f64 { unsafe { gm_worked(self.g) } }
        /// The GPU's own seconds for it.
        pub fn wait(&self) -> f64 { let t = self.done(); t.1 - t.0 }
        /// The tables in slots 0 to 8. The two that come back hold the extra directions too, which change with `Tables::pack`: see `Extra`.
        pub fn tables(&self, t: &Tables) -> Extra {
            self.hold(0, &[t.rules]);
            self.hold(1, &t.walls); self.hold(2, &t.blocked); self.hold(3, &t.los); self.hold(4, &t.near); self.hold(7, &t.reach); self.hold(8, &t.bounce);
            Extra { sweeps: self.hold(5, &t.sweeps), dirs: self.hold(6, &t.dirs) }
        }
        /// The network in slots 25 and 26, and its workspace for `views` views in 22 to 24 and 27 to 29. Returns the inputs,
        /// their values, how many, and the numbers that come out. (The kernels want `ROWS` = `t.n_rows()`.)
        pub fn net(&self, net: &PvNet, t: &Tables, views: usize) -> (Buf<u16>, Buf<f32>, Buf<u16>, Buf<f32>) {
            let net = net.widened();
            let (l, h1, h2) = (net.layout(), net.h1, net.h2);
            let k = victris_engine::pvnet::CLASSES;
            // the score and the 68 numbers side by side, padded to 72
            let mut w3 = vec![0.0f32; h2 * OUT];
            for i in 0..h2 { w3[i * OUT] = net.w[l.vw + i]; w3[i * OUT + 1..i * OUT + 1 + k].copy_from_slice(&net.w[l.tp + i * k..l.tp + (i + 1) * k]); }
            let mut b3 = vec![0.0f32; OUT];
            b3[0] = net.w[l.vb];
            b3[1..1 + k].copy_from_slice(&net.w[l.pb..l.pb + k]);
            let halves: Vec<u16> = net.w[l.t1..l.b1].iter().chain(&t.rows(&net)).chain(&net.w[l.t2..l.b2]).chain(&w3).map(|v| half(*v)).collect();
            self.hold(25, &halves);
            let bias: Vec<f32> = net.w[l.b1..l.b1 + h1].iter().chain(&net.w[l.b2..l.b2 + h2]).chain(&b3).copied().collect();
            self.hold(26, &bias);
            let got = (self.shared(22, views * CAPIN), self.shared(23, views * CAPIN), self.shared(24, views), self.shared(29, views * OUT));
            self.hidden(27, views * h1 * 2);
            self.hidden(28, views * h2 * 2);
            got
        }
    }
    /// The chip's copy of the directions that `Tables::pack` gives to shots along none of the table's own.
    pub struct Extra { sweeps: Buf<GSweep>, dirs: Buf<GDir> }
    impl Extra {
        /// after `pack`, with no hand-over out
        pub fn renew(&mut self, t: &Tables) {
            let k = t.rules.kmax as usize;
            self.dirs[DIR_EXTRA..].copy_from_slice(&t.dirs[DIR_EXTRA..]);
            self.sweeps[DIR_EXTRA * k..].copy_from_slice(&t.sweeps[DIR_EXTRA * k..]);
        }
    }
    /// f32 to the nearest half float
    fn half(v: f32) -> u16 {
        let b = v.to_bits();
        let (sign, a) = ((b >> 16) as u16 & 0x8000, v.abs());
        if a >= 65520.0 { return sign | 0x7c00; }
        if a < 6.103_515_6e-5 { return sign | (a * 16_777_216.0).round_ties_even() as u16; }
        let e = ((b >> 23) & 255) as i32 - 127;
        let m = (a / (2.0f32).powi(e) * 1024.0).round_ties_even() as i32;
        sign | (((e + 15) << 10) + m - 1024) as u16
    }
}
