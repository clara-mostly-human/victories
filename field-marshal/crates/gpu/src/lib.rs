//! victris-gpu: one tick of the engine on the GPU (Metal), for every pair of turns a solver asks
//! about at once.
//!
//! The kernel (`step.metal`) is a line-by-line port of `victris_engine::step` (engine 0.24.0)
//! with the solver's fingerprint of the state after the tick (grow3's `parts`) and the change
//! in the hp lead. It is compiled from source when a [`Gpu`] opens, so nothing but macOS is
//! needed. Everything here is integer math: the GPU's answer is the CPU's to the bit, which
//! `gpucheck` proves on millions of positions.
//!
//! A pair the port cannot hold (more than 8 shots or 4 frosts in the air, which no real game
//! has had, or a sweep or sight line outside its tables) comes back flagged, and the caller
//! plays that pair on the CPU.

use std::ffi::{c_char, c_void, CString};
use victris_engine::geom::{chebyshev, ray_point, ray_tiles, sub_to_tile, Ray, RayBuf, DIR_VEC, SUB};
use victris_engine::step::UNLIMITED_TRAVEL;
use victris_engine::map::{PadKind, LOS_RADIUS, MAX_PADS};
use victris_engine::pvnet::turns_full;
use victris_engine::rules::{AttackKind, MAX_ATTACKS};
use victris_engine::state::*;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, State, TickSummary};

pub mod duo;
pub mod ends;
pub mod last;
pub mod lines;
pub mod pool;
pub mod trio;
pub mod twos;
pub mod wave;

pub const SHADER: &str = include_str!("step.metal");

/// Shots in the air the GPU state holds (the engine holds 16).
pub const GP: usize = 16;
/// Frost areas the GPU state holds (the engine holds 6).
pub const GA: usize = 4;

pub const F_PROJ: u32 = 1;
pub const F_AREA: u32 = 2;
pub const F_RAY: u32 = 4;
pub const F_INPUT: u32 = 8;
pub const F_TURN: u32 = 16;
pub const F_SIGHT: u32 = 32;
pub const F_CLAIM: u32 = 64;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GFighter {
    pub px: i32,
    pub py: i32,
    pub hp: i32,
    pub state: i32,
    pub state_end: i32,
    pub cd_move: i32,
    pub cd_dash: i32,
    pub cd_shout: i32,
    pub cd_attack: [i32; 4],
    pub ticks_outside: i32,
    pub invulnerable: i32,
    pub alive: i32,
    pub damage_dealt: i32,
    pub power_until: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GProj {
    pub id: u32,
    pub owner: i32,
    pub attack: i32,
    pub ox: i32,
    pub oy: i32,
    pub tx: i32,
    pub ty: i32,
    pub traveled: i32,
    pub max_travel: i32,
    pub px: i32,
    pub py: i32,
    pub ex: i32,
    pub ey: i32,
    pub speed: i32,
    pub damage: i32,
    pub bounces_left: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GArea {
    pub id: u32,
    pub owner: i32,
    pub attack: i32,
    pub px: i32,
    pub py: i32,
    pub ox: i32,
    pub oy: i32,
    pub launched: i32,
    pub explodes: i32,
    pub radius: i32,
    pub damage: i32,
    pub slow: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GState {
    pub seed: i64,
    pub rng: u64,
    pub tick: i32,
    pub n_proj: i32,
    pub n_areas: i32,
    pub next_id: u32,
    pub zone_radius: i32,
    pub res_set: i32,
    pub res_winner: i32,
    pub res_reason: i32,
    pub res_final: i32,
    pub pad0: i32,
    pub f: [GFighter; 2],
    pub p: [GProj; GP],
    pub a: [GArea; GA],
    pub pad_avail: [i32; MAX_PADS],
    pub pad_respawn: [i32; MAX_PADS],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GRules {
    pub max_ticks: i32,
    pub max_hp: i32,
    pub move_cooldown: i32,
    pub sight_radius: i32,
    pub armor: i32,
    pub n_attacks: i32,
    pub atk_kind: [i32; 4],
    pub atk_damage: [i32; 4],
    pub atk_cooldown: [i32; 4],
    pub atk_range: [i32; 4],
    pub atk_speed: [i32; 4],
    pub atk_bounces: [i32; 4],
    pub atk_fuse: [i32; 4],
    pub atk_radius: [i32; 4],
    pub atk_slow: [i32; 4],
    pub atk_push: [i32; 4],
    pub dash_distance: i32,
    pub dash_cooldown: i32,
    pub dash_recovery: i32,
    pub wall_slam_damage: i32,
    pub wall_slam_stun: i32,
    pub fighter_collision_damage: i32,
    pub z_start: i32,
    pub z_interval: i32,
    pub z_step: i32,
    pub z_min: i32,
    pub z_dbase: i32,
    pub z_dstep: i32,
    pub z_dstep_ticks: i32,
    pub pickups_on: i32,
    pub has_health: i32,
    pub health_amount: i32,
    pub health_respawn: i32,
    pub has_power: i32,
    pub power_duration: i32,
    pub power_num: i32,
    pub power_den: i32,
    pub power_respawn: i32,
    pub legacy_pickups: i32,
    pub w: i32,
    pub h: i32,
    pub cx: i32,
    pub cy: i32,
    pub n_pads: i32,
    pub pad_x: [i32; 8],
    pub pad_y: [i32; 8],
    pub pad_kind: [i32; 8],
    pub walls_off: i32,
    pub los_off: i32,
    /// the attack that shoots (-1: none), for `last`
    pub gun: i32,
    /// how many shots a side can have fired by the end of the longest solve
    pub hits: i32,
    /// what a kill is worth on top of the hp it takes, and dying costs
    pub kill: i32,
    /// where each shot attack's sweep table starts in the shared sweep buffer (-1: none)
    pub sweep_off: [i32; 4],
}

/// How far a new shot's aim may be from the shooter, a side, for its sweep table.
pub const SWD: i32 = 72;
const SWS: i32 = 2 * SWD + 1;
/// Most tiles a sweep in the tables holds.
pub const SWT: usize = 8;

/// The first tick of a new shot's flight from (0, 0) in one direction (see `step.metal`).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GSweep {
    pub n: i32,
    pub sb: i32,
    pub ex: i32,
    pub ey: i32,
    pub etx: i32,
    pub ety: i32,
    pub range: i32,
    pub tx: [i8; SWT],
    pub ty: [i8; SWT],
    pub ceil_e: [i32; SWT],
}

/// A shot in the air at the start of a tick: the open tiles it sweeps before any wall and what
/// it is after the tick when no fighter stops it (see `step.metal`).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GFlight {
    pub n_open: i32,
    pub kept: i32,
    pub tx: [i16; SWT],
    pub ty: [i16; SWT],
    pub after: GProj,
}

const _: () = assert!(std::mem::size_of::<GSweep>() == 28 + 2 * SWT + 4 * SWT);
/// A shot in the air as the GPU's plays need it (`GWay` in step.metal).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GWay {
    n: i8,
    kept: i8,
    owner: i8,
    m: i8,
    damage: i16,
    pad: i16,
    on: [i8; 14],
    then: [i8; 14],
}
const _: () = assert!(std::mem::size_of::<GWay>() == 36);
impl GWay {
    /// For a last tick: what comes after it does not matter.
    pub fn of(f: &GFlight, p: &Projectile) -> GWay {
        let mut w = GWay { n: -1, owner: p.owner as i8, damage: p.damage as i16, ..Default::default() };
        if (0..=7).contains(&f.n_open) {
            w.n = f.n_open as i8;
            for k in 0..f.n_open as usize {
                (w.on[2 * k], w.on[2 * k + 1]) = (f.tx[k] as i8, f.ty[k] as i8);
            }
        }
        w
    }
}

const _: () = assert!(std::mem::size_of::<GFlight>() == 8 + 4 * SWT + 64);

/// One pair of turns to play: the position (index into the batch's states), fighter index 0's
/// and fighter index 1's turn (`RawTurn::pack`), and `meta` (see [`meta`]).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GReq {
    pub pos: u32,
    pub t0: u32,
    pub t1: u32,
    pub meta: u32,
}

/// What a pair gives: the fingerprint of the state after the tick (`k_hi`, `k_lo`: grow3's
/// `parts(state, r)`), the change in our hp lead `g`, both fighters' timers as the fingerprint
/// counts them (`c[0..8]` fighter index 0, `c[8..16]` index 1), and `flags` (0 = good; else
/// play this pair on the CPU).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GOut {
    pub k_hi: u64,
    pub k_lo: u64,
    pub g: i32,
    pub flags: u32,
    pub c: [i16; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GSum {
    pub hp_lost: [i32; 2],
    pub slam: [i32; 2],
}

const _: () = assert!(std::mem::size_of::<GFighter>() == 68);
const _: () = assert!(std::mem::size_of::<GProj>() == 64);
const _: () = assert!(std::mem::size_of::<GArea>() == 48);
const _: () = assert!(std::mem::size_of::<GState>() == 56 + 136 + 64 * GP + 48 * GA + 64);
const _: () = assert!(std::mem::size_of::<GOut>() == 56);
const _: () = assert!(MAX_ATTACKS == 4 && MAX_PADS == 8);

/// `GReq::meta`: `r` ticks still to solve after this one (the fingerprint's horizon), our seat
/// `x` (whose hp lead `g` is), and the world (map and rules) from [`Gpu::world`].
#[inline]
pub fn meta(r: u32, x: usize, world: u32) -> u32 {
    (r.min(255)) | ((x as u32 & 1) << 8) | ((world & 127) << 9)
}

/// A request whose answer is only the gain (`GOut::g`) and flags: no fingerprint is made and
/// the rest of the `GOut` is left as it was. Only in `Mode::Pairs`.
pub const LEAD_ONLY: u32 = 1 << 16;

fn fstate(s: FState) -> i32 {
    s as i32
}

fn fstate_of(v: i32) -> FState {
    match v {
        0 => FState::Idle,
        1 => FState::Dashing,
        2 => FState::Recovering,
        3 => FState::Stunned,
        _ => FState::Dead,
    }
}

/// The GPU's copy of a state, or None when it has more in the air than the GPU holds.
pub fn to_g(s: &State) -> Option<GState> {
    if s.n_projectiles as usize > GP || s.n_areas as usize > GA {
        return None;
    }
    let mut g = GState { seed: s.seed, rng: s.rng, tick: s.tick, n_proj: s.n_projectiles as i32, n_areas: s.n_areas as i32, next_id: s.next_projectile_id, zone_radius: s.zone_radius, ..Default::default() };
    if let Some(r) = s.result {
        g.res_set = 1;
        g.res_winner = r.winner.map(|w| w as i32).unwrap_or(0);
        g.res_reason = r.reason as i32;
        g.res_final = r.final_tick;
    }
    for (i, f) in s.fighters.iter().enumerate() {
        g.f[i] = GFighter {
            px: f.pos[0],
            py: f.pos[1],
            hp: f.hp,
            state: fstate(f.state),
            state_end: f.state_end,
            cd_move: f.cd_move,
            cd_dash: f.cd_dash,
            cd_shout: f.cd_shout,
            cd_attack: f.cd_attack,
            ticks_outside: f.ticks_outside,
            invulnerable: f.invulnerable as i32,
            alive: f.alive as i32,
            damage_dealt: f.damage_dealt,
            power_until: f.power_until,
        };
    }
    for (j, p) in s.projectiles().iter().enumerate() {
        g.p[j] = gproj(p);
    }
    for (j, a) in s.areas().iter().enumerate() {
        g.a[j] = GArea {
            id: a.id,
            owner: a.owner as i32,
            attack: a.attack as i32,
            px: a.pos[0],
            py: a.pos[1],
            ox: a.origin[0],
            oy: a.origin[1],
            launched: a.launched_tick,
            explodes: a.explodes_tick,
            radius: a.radius,
            damage: a.damage,
            slow: a.slow,
        };
    }
    for k in 0..MAX_PADS {
        g.pad_avail[k] = s.pads[k].available as i32;
        g.pad_respawn[k] = s.pads[k].respawn_tick;
    }
    Some(g)
}

/// The engine's state from the GPU's copy (slots past the live shots and frosts empty).
pub fn from_g(g: &GState) -> State {
    let mut s = State {
        tick: g.tick,
        fighters: [Fighter {
            pos: [0, 0],
            hp: 0,
            state: FState::Idle,
            state_end: 0,
            cd_move: 0,
            cd_dash: 0,
            cd_shout: 0,
            cd_attack: [0; 4],
            ticks_outside: 0,
            invulnerable: false,
            alive: false,
            damage_dealt: 0,
            power_until: NO_BUFF,
        }; 2],
        projectiles: [EMPTY_PROJECTILE; MAX_PROJECTILES],
        n_projectiles: g.n_proj as u8,
        areas: [EMPTY_AREA; MAX_AREAS],
        n_areas: g.n_areas as u8,
        pads: [Pad { available: false, respawn_tick: 0 }; MAX_PADS],
        next_projectile_id: g.next_id,
        zone_radius: g.zone_radius,
        result: None,
        seed: g.seed,
        rng: g.rng,
    };
    if g.res_set != 0 {
        s.result = Some(MatchResult {
            winner: if g.res_winner == 0 { None } else { Some(g.res_winner as u8) },
            reason: match g.res_reason {
                0 => EndReason::LastStanding,
                1 => EndReason::AllDead,
                2 => EndReason::TimeoutHp,
                3 => EndReason::TimeoutDamage,
                _ => EndReason::TimeoutDraw,
            },
            final_tick: g.res_final,
        });
    }
    for i in 0..2 {
        let f = &g.f[i];
        s.fighters[i] = Fighter {
            pos: [f.px, f.py],
            hp: f.hp,
            state: fstate_of(f.state),
            state_end: f.state_end,
            cd_move: f.cd_move,
            cd_dash: f.cd_dash,
            cd_shout: f.cd_shout,
            cd_attack: f.cd_attack,
            ticks_outside: f.ticks_outside,
            invulnerable: f.invulnerable != 0,
            alive: f.alive != 0,
            damage_dealt: f.damage_dealt,
            power_until: f.power_until,
        };
    }
    for j in 0..(g.n_proj.max(0) as usize).min(GP) {
        let p = &g.p[j];
        s.projectiles[j] = Projectile {
            id: p.id,
            owner: p.owner as u8,
            attack: p.attack as u8,
            origin: [p.ox, p.oy],
            target: [p.tx, p.ty],
            traveled: p.traveled,
            max_travel: p.max_travel,
            pos: [p.px, p.py],
            exact_pos: [p.ex, p.ey],
            speed: p.speed,
            damage: p.damage,
            bounces_left: p.bounces_left,
        };
    }
    for j in 0..(g.n_areas.max(0) as usize).min(GA) {
        let a = &g.a[j];
        s.areas[j] = Area {
            id: a.id,
            owner: a.owner as u8,
            attack: a.attack as u8,
            pos: [a.px, a.py],
            origin: [a.ox, a.oy],
            launched_tick: a.launched,
            explodes_tick: a.explodes,
            radius: a.radius,
            damage: a.damage,
            slow: a.slow,
        };
    }
    for k in 0..MAX_PADS {
        s.pads[k] = Pad { available: g.pad_avail[k] != 0, respawn_tick: g.pad_respawn[k] };
    }
    s
}

/// Do two states agree on everything that matters (the shot and frost slots past the live ones
/// are not looked at: the engine never reads them)?
pub fn same_state(a: &State, b: &State) -> bool {
    a.tick == b.tick
        && a.fighters == b.fighters
        && a.n_projectiles == b.n_projectiles
        && a.projectiles() == b.projectiles()
        && a.n_areas == b.n_areas
        && a.areas() == b.areas()
        && a.pads == b.pads
        && a.next_projectile_id == b.next_projectile_id
        && a.zone_radius == b.zone_radius
        && a.result == b.result
        && a.seed == b.seed
        && a.rng == b.rng
}

/// The rules and map in the GPU's form; `walls_off` and `los_off` say where this world's
/// tables start in the shared table buffers.
pub fn g_rules(e: &Engine, walls_off: i32, los_off: i32) -> Result<GRules, String> {
    let r = &e.rules;
    let m = &e.map;
    if r.attacks.len() > 4 {
        return Err("more than 4 attacks".into());
    }
    if m.pads.len() > 8 {
        return Err("more than 8 pads".into());
    }
    let mut g = GRules {
        max_ticks: r.max_ticks,
        max_hp: r.max_hp,
        move_cooldown: r.move_cooldown,
        sight_radius: r.sight_radius,
        armor: r.armor,
        n_attacks: r.attacks.len() as i32,
        dash_distance: r.dash_distance,
        dash_cooldown: r.dash_cooldown,
        dash_recovery: r.dash_recovery,
        wall_slam_damage: r.wall_slam_damage,
        wall_slam_stun: r.wall_slam_stun,
        fighter_collision_damage: r.fighter_collision_damage,
        z_start: r.zone.start_tick,
        z_interval: r.zone.interval,
        z_step: r.zone.step,
        z_min: r.zone.min_radius,
        z_dbase: r.zone.damage_base,
        z_dstep: r.zone.damage_step,
        z_dstep_ticks: r.zone.damage_step_ticks,
        legacy_pickups: r.legacy_pickups as i32,
        w: m.w,
        h: m.h,
        cx: m.center[0],
        cy: m.center[1],
        n_pads: m.pads.len() as i32,
        walls_off,
        los_off,
        ..Default::default()
    };
    g.gun = r.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).map_or(-1, |i| i as i32);
    for (i, a) in r.attacks.iter().enumerate() {
        g.atk_damage[i] = a.damage;
        g.atk_cooldown[i] = a.cooldown;
        match a.kind {
            AttackKind::Projectile { range, speed, bounces } => {
                g.atk_kind[i] = 0;
                g.atk_range[i] = range.unwrap_or(-1);
                g.atk_speed[i] = speed;
                g.atk_bounces[i] = bounces;
                if speed > 4 {
                    // the sweep buffer is sized for shots up to 4 tiles a tick
                    return Err(format!("shot speed {speed} is more than this port holds"));
                }
            }
            AttackKind::Area { range, fuse, radius, slow } => {
                g.atk_kind[i] = 1;
                g.atk_range[i] = range;
                g.atk_fuse[i] = fuse;
                g.atk_radius[i] = radius;
                g.atk_slow[i] = slow;
                if radius > LOS_RADIUS {
                    return Err(format!("frost radius {radius} is more than the sight table holds"));
                }
            }
            AttackKind::Burst { push } => {
                g.atk_kind[i] = 2;
                g.atk_push[i] = push;
            }
        }
    }
    if r.sight_radius > LOS_RADIUS {
        return Err(format!("sight radius {} is more than the sight table holds", r.sight_radius));
    }
    if let Some(p) = &r.pickups {
        g.pickups_on = 1;
        if let Some(h) = p.health {
            g.has_health = 1;
            g.health_amount = h.amount;
            g.health_respawn = h.respawn;
        }
        if let Some(pw) = p.power {
            g.has_power = 1;
            g.power_duration = pw.duration;
            g.power_num = pw.mul_num;
            g.power_den = pw.mul_den;
            g.power_respawn = pw.respawn;
        }
    }
    for (k, pd) in m.pads.iter().enumerate() {
        g.pad_x[k] = pd.pos[0];
        g.pad_y[k] = pd.pos[1];
        g.pad_kind[k] = match pd.kind {
            PadKind::Health => 0,
            PadKind::Power => 1,
        };
    }
    Ok(g)
}

const LOSS: i32 = 2 * LOS_RADIUS + 1;

/// The map's tables: walls, blocked steps (bit d: a step in direction d is blocked) and line
/// of sight from every tile to every tile within `LOS_RADIUS` (1 clear).
pub fn map_tables(e: &Engine) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let m = &e.map;
    let n = (m.w * m.h) as usize;
    let mut walls = vec![0u8; n];
    let mut blocked = vec![0u8; n];
    let mut los = vec![0u8; n * (LOSS * LOSS) as usize];
    for y in 0..m.h {
        for x in 0..m.w {
            let i = (y * m.w + x) as usize;
            walls[i] = m.is_wall([x, y]) as u8;
            for d in 0..8u8 {
                if m.step_blocked([x, y], d) {
                    blocked[i] |= 1 << d;
                }
            }
            for dy in -LOS_RADIUS..=LOS_RADIUS {
                for dx in -LOS_RADIUS..=LOS_RADIUS {
                    let b = [x + dx, y + dy];
                    if m.in_bounds(b) && m.has_line_of_sight([x, y], b) {
                        los[i * (LOSS * LOSS) as usize + ((dy + LOS_RADIUS) * LOSS + dx + LOS_RADIUS) as usize] = 1;
                    }
                }
            }
        }
    }
    (walls, blocked, los)
}

/// The sweep table of a shot of `speed` tiles a tick that goes `max_travel` (sub-tile units):
/// for every aim (dx, dy) within `SWD` of the shooter, the first tick of its flight, worked out
/// by the engine's own ray code (`geom::ray_tiles`, `ray_point`, `sub_to_tile`). A sweep is the
/// same wherever the shooter stands, moved along with it.
pub fn sweep_table(speed: i32, max_travel: i32) -> Vec<GSweep> {
    let mut out = vec![GSweep::default(); (SWS * SWS) as usize];
    let mut buf: RayBuf<40> = RayBuf::new();
    let sb = (speed as i64 * SUB).min(max_travel as i64);
    for dy in -SWD..=SWD {
        for dx in -SWD..=SWD {
            let w = &mut out[((dy + SWD) * SWS + dx + SWD) as usize];
            if dx == 0 && dy == 0 {
                w.n = -1;
                continue;
            }
            let ray = Ray::new([0, 0], [dx, dy]);
            ray_tiles(&ray, 0, sb, &mut buf);
            w.sb = sb as i32;
            let e = ray_point(&ray, sb);
            w.ex = e[0] as i32;
            w.ey = e[1] as i32;
            let t = sub_to_tile(e);
            w.etx = t[0] as i32;
            w.ety = t[1] as i32;
            w.range = (sb >= max_travel as i64) as i32;
            if buf.len > SWT || buf.as_slice().iter().any(|rt| rt.tile[0].abs() > 127 || rt.tile[1].abs() > 127) {
                w.n = -1;
                continue;
            }
            w.n = buf.len as i32;
            for (k, rt) in buf.as_slice().iter().enumerate() {
                w.tx[k] = rt.tile[0] as i8;
                w.ty[k] = rt.tile[1] as i8;
                w.ceil_e[k] = rt.entry.ceil() as i32;
            }
        }
    }
    out
}

/// What a shot in the air at the start of a tick does during it when no fighter stops it, as
/// `step::advance_projectile` plays it: the open tiles it sweeps before any wall, and the shot
/// after the tick (turned off a wall, or flown on), or that it ends.
pub fn flight_of(e: &Engine, p: &Projectile) -> GFlight {
    let mut f = GFlight::default();
    let ray = Ray::new(p.origin, p.target);
    let to = (p.traveled as i64 + p.speed as i64 * SUB).min(p.max_travel as i64);
    let mut last_open = p.pos;
    let mut buf: RayBuf<40> = RayBuf::new();
    ray_tiles(&ray, p.traveled as i64, to, &mut buf);
    let mut q = *p;
    for rt in buf.as_slice() {
        let tile = rt.tile;
        if e.map.is_wall(tile) {
            let wx = tile[0] - last_open[0];
            let wy = tile[1] - last_open[1];
            if q.bounces_left > 0 && wx.abs() + wy.abs() == 1 {
                let dx = q.target[0] - q.origin[0];
                let dy = q.target[1] - q.origin[1];
                let remaining = q.max_travel as i64 - rt.entry.ceil();
                if remaining > 0 {
                    q.origin = last_open;
                    q.target = [last_open[0] + if wx != 0 { -dx } else { dx }, last_open[1] + if wy != 0 { -dy } else { dy }];
                    q.pos = last_open;
                    q.exact_pos = [last_open[0] * SUB as i32, last_open[1] * SUB as i32];
                    q.max_travel = remaining as i32;
                    q.traveled = 0;
                    q.bounces_left -= 1;
                    f.kept = 1;
                    f.after = gproj(&q);
                    return f;
                }
            }
            f.kept = 0;
            return f;
        }
        if f.n_open as usize == SWT || tile[0].abs() > 30000 || tile[1].abs() > 30000 {
            f.n_open = -1;
            return f;
        }
        f.tx[f.n_open as usize] = tile[0] as i16;
        f.ty[f.n_open as usize] = tile[1] as i16;
        f.n_open += 1;
        last_open = tile;
    }
    q.traveled = to as i32;
    let pt = ray_point(&ray, to);
    q.exact_pos = [pt[0] as i32, pt[1] as i32];
    let t = sub_to_tile(pt);
    q.pos = [t[0] as i32, t[1] as i32];
    f.kept = (to < q.max_travel as i64) as i32;
    f.after = gproj(&q);
    f
}

/// A position the GPU has written down after a tick, in which the shots that were in the air
/// before it (bit 31 of their number) have yet to fly that tick.
pub fn flown_on(e: &Engine, g: &GState) -> State {
    let (mut g, mut one) = (*g, GState { n_proj: 1, n_areas: 0, ..*g });
    for p in g.p[..g.n_proj as usize].iter_mut().filter(|p| p.id >> 31 != 0) {
        p.id &= !(1 << 31);
        one.p[0] = *p;
        *p = flight_of(e, &from_g(&one).projectiles()[0]).after;
    }
    from_g(&g)
}

fn gproj(p: &Projectile) -> GProj {
    GProj {
        id: p.id,
        owner: p.owner as i32,
        attack: p.attack as i32,
        ox: p.origin[0],
        oy: p.origin[1],
        tx: p.target[0],
        ty: p.target[1],
        traveled: p.traveled,
        max_travel: p.max_travel,
        px: p.pos[0],
        py: p.pos[1],
        ex: p.exact_pos[0],
        ey: p.exact_pos[1],
        speed: p.speed,
        damage: p.damage,
        bounces_left: p.bounces_left,
    }
}

/// The GPU's copy of a position and the flights of its shots in the air (`flights` holds `GP`),
/// or false when it has more in the air than the GPU holds.
pub fn pack(e: &Engine, s: &State, g: &mut GState, flights: &mut [GFlight]) -> bool {
    match to_g(s) {
        None => false,
        Some(x) => {
            *g = x;
            for (j, p) in s.projectiles().iter().enumerate() {
                flights[j] = flight_of(e, p);
            }
            true
        }
    }
}

// ---------------------------------------------------------------- grow3's fingerprint (CPU)

struct Hsh(u64, u64);
impl Hsh {
    #[inline]
    fn add(&mut self, x: i64) {
        let x = x as u64;
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
}

/// grow3's `parts`, as the CPU works it out: the fingerprint of `s` with `r` ticks to go (all
/// but the fighters' timers), and those timers.
pub fn parts(s: &State, r: u32) -> (u128, [[i16; 8]; 2]) {
    let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
    let ri = r as i32;
    h.add(r as i64);
    h.add(s.tick as i64);
    h.add(s.zone_radius as i64);
    h.add(match s.result {
        None => -1,
        Some(m) => m.winner.map(|w| w as i64 + 1).unwrap_or(0),
    });
    let mut cds = [[0i16; 8]; 2];
    for (i, f) in s.fighters.iter().enumerate() {
        let cd = |v: i32| v.clamp(0, ri) as i16;
        let until = |v: i32| (v - s.tick).clamp(-1, ri + 1);
        let power = if f.power_until == NO_BUFF { -2 } else { until(f.power_until) };
        for v in [f.pos[0], f.pos[1], f.hp, f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32, f.alive as i32, power] {
            h.add(v as i64);
        }
        cds[i][0] = cd(f.cd_move);
        cds[i][1] = cd(f.cd_dash);
        cds[i][2] = cd(f.cd_shout);
        for (j, c) in f.cd_attack.iter().enumerate() {
            cds[i][3 + j] = cd(*c);
        }
    }
    h.add(s.n_projectiles as i64);
    for p in s.projectiles() {
        for v in [p.owner as i32, p.attack as i32, p.origin[0], p.origin[1], p.target[0], p.target[1], p.traveled, p.max_travel, p.exact_pos[0], p.exact_pos[1], p.speed, p.damage, p.bounces_left] {
            h.add(v as i64);
        }
    }
    h.add(s.n_areas as i64);
    for a in s.areas() {
        for v in [a.owner as i32, a.attack as i32, a.pos[0], a.pos[1], a.origin[0], a.origin[1], a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow] {
            h.add(v as i64);
        }
    }
    for p in &s.pads {
        h.add(p.available as i64);
        h.add(if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(-1, ri + 2) as i64 });
    }
    (((h.0 as u128) << 64) | h.1 as u128, cds)
}

pub fn lead(s: &State, x: usize) -> i32 {
    s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)
}

/// What the GPU gives for one pair, worked out on the CPU: the state after the tick, its
/// summary, and the `GOut` (fingerprint with `r` ticks to go, lead change for seat `x`).
pub fn cpu_pair(e: &Engine, s: &State, turns: &[RawTurn; 2], r: u32, x: usize) -> (State, TickSummary, GOut) {
    let mut st = *s;
    let sum = e.step(&mut st, turns);
    (st, sum, out_of(s, &st, r, x))
}

/// The `GOut` for a tick from `s` to `st`.
pub fn out_of(s: &State, st: &State, r: u32, x: usize) -> GOut {
    let (k, c) = parts(st, r);
    let mut o = GOut { k_hi: (k >> 64) as u64, k_lo: k as u64, g: lead(st, x) - lead(s, x), flags: 0, c: [0; 16] };
    o.c[..8].copy_from_slice(&c[0]);
    o.c[8..].copy_from_slice(&c[1]);
    o
}

/// grow3's turn list for `seat`: the engine's full list, and its shots led onto every tile the
/// other can step to this tick.
pub fn solver_turns(e: &Engine, s: &State, seat: usize, out: &mut Vec<RawTurn>) {
    turns_full(e, s, seat, &[None; 3], 2, out);
    let o = 1 - seat;
    let at = s.fighters[o].pos;
    let mut reach = Vec::new();
    for d in 0..8u8 {
        let mut s1 = *s;
        let mut alone = [RawTurn::IDLE; 2];
        alone[o] = RawTurn::step(d);
        e.step(&mut s1, &alone);
        let p = s1.fighters[o].pos;
        if p != at && !reach.contains(&p) {
            reach.push(p);
        }
    }
    let n = out.len();
    for i in 0..n {
        let t = out[i];
        if let AttackIn::Named { attack, target: TargetIn::Tile(p) } = t.attack {
            if p == at && matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                for q in &reach {
                    out.push(RawTurn { attack: AttackIn::Named { attack, target: TargetIn::Tile(*q) }, ..t });
                }
            }
        }
    }
}

/// Is `p` within the map and `d` steps of `from`?
pub fn near(e: &Engine, from: [i32; 2], p: [i32; 2], d: i32) -> bool {
    e.map.in_bounds(p) && chebyshev(from, p) <= d
}

pub fn dir_vec(d: u8) -> [i32; 2] {
    DIR_VEC[d as usize]
}

// ---------------------------------------------------------------- Metal

#[cfg(target_os = "macos")]
extern "C" {
    fn vgpu_open(src: *const c_char, entry: *const c_char, tg: u32, err: *mut c_char, errlen: usize) -> *mut c_void;
    fn vgpu_close(g: *mut c_void);
    fn vgpu_info(g: *mut c_void, name: *mut c_char, len: usize, info: *mut u32);
    fn vgpu_buf(g: *mut c_void, slot: i32, which: i32, bytes: usize) -> *mut c_void;
    fn vgpu_commit(g: *mut c_void, slot: i32, n: u32, mode: u32) -> i32;
    fn vgpu_wait(g: *mut c_void, slot: i32, gpu_ms: *mut f64) -> i32;
    fn vgpu_ready(g: *mut c_void, slot: i32) -> i32;
}

/// Elsewhere there is no Metal: `Gpu::open` says so and nothing else is reached.
#[cfg(not(target_os = "macos"))]
mod no_metal {
    use std::ffi::{c_char, c_void};
    pub unsafe fn vgpu_open(_src: *const c_char, _entry: *const c_char, _tg: u32, err: *mut c_char, errlen: usize) -> *mut c_void {
        let msg = b"Metal needs macOS\0";
        if errlen >= msg.len() {
            std::ptr::copy_nonoverlapping(msg.as_ptr() as *const c_char, err, msg.len());
        }
        std::ptr::null_mut()
    }
    pub unsafe fn vgpu_close(_g: *mut c_void) {}
    pub unsafe fn vgpu_info(_g: *mut c_void, _name: *mut c_char, _len: usize, _info: *mut u32) {}
    pub unsafe fn vgpu_buf(_g: *mut c_void, _slot: i32, _which: i32, _bytes: usize) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn vgpu_commit(_g: *mut c_void, _slot: i32, _n: u32, _mode: u32) -> i32 {
        -1
    }
    pub unsafe fn vgpu_wait(_g: *mut c_void, _slot: i32, _gpu_ms: *mut f64) -> i32 {
        -1
    }
    pub unsafe fn vgpu_ready(_g: *mut c_void, _slot: i32) -> i32 {
        1
    }
}
#[cfg(not(target_os = "macos"))]
use no_metal::*;

pub const SLOTS: usize = 8;
const B_RULES: i32 = 0;
const B_WALLS: i32 = 1;
const B_BLOCKED: i32 = 2;
const B_LOS: i32 = 3;
const B_STATES: i32 = 4;
const B_REQS: i32 = 5;
const B_OUTS: i32 = 6;
const B_OSTATES: i32 = 7;
const B_SUMS: i32 = 8;
const B_SWEEPS: i32 = 11;
const B_FLIGHTS: i32 = 12;

/// What a batch asks the GPU to write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// the fingerprint, lead change and timers only
    Pairs = 0,
    /// also the whole state after the tick and its summary
    Full = 1,
}

/// The GPU, with the tables of every world (map and rules) it has been given.
pub struct Gpu {
    h: *mut c_void,
    pub name: String,
    /// threadgroup size in use, the kernel's largest, its SIMD width
    pub info: [u32; 4],
    keys: Vec<String>,
    rules: Vec<GRules>,
    walls: Vec<u8>,
    blocked: Vec<u8>,
    los: Vec<u8>,
    sweeps: Vec<GSweep>,
    busy: [bool; SLOTS],
}

unsafe impl Send for Gpu {}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { vgpu_close(self.h) }
    }
}

impl Gpu {
    /// Compiles the kernel. `tg`: threads per threadgroup (0 = 64).
    pub fn open(tg: u32) -> Result<Gpu, String> {
        let src = CString::new(SHADER).unwrap();
        let entry = CString::new("pairs").unwrap();
        let mut err = vec![0u8; 8192];
        let h = unsafe { vgpu_open(src.as_ptr(), entry.as_ptr(), tg, err.as_mut_ptr() as *mut c_char, err.len()) };
        if h.is_null() {
            let end = err.iter().position(|b| *b == 0).unwrap_or(err.len());
            return Err(String::from_utf8_lossy(&err[..end]).to_string());
        }
        let mut name = vec![0u8; 256];
        let mut info = [0u32; 4];
        unsafe { vgpu_info(h, name.as_mut_ptr() as *mut c_char, name.len(), info.as_mut_ptr()) };
        let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
        Ok(Gpu { h, name: String::from_utf8_lossy(&name[..end]).to_string(), info, keys: Vec::new(), rules: Vec::new(), walls: Vec::new(), blocked: Vec::new(), los: Vec::new(), sweeps: Vec::new(), busy: [false; SLOTS] })
    }

    /// The world number of this engine's map and rules (its tables are sent to the GPU the
    /// first time). Call only while no batch is running.
    pub fn world(&mut self, e: &Engine) -> Result<u32, String> {
        let mut key = format!("{}|{}|{}x{}|{}|", e.rules.hash, e.map.name, e.map.w, e.map.h, e.rules.legacy_pickups);
        for y in 0..e.map.h {
            for x in 0..e.map.w {
                key.push(if e.map.is_wall([x, y]) { '#' } else { '.' });
            }
        }
        for p in &e.map.pads {
            key.push_str(&format!("{:?}{:?}", p.pos, p.kind));
        }
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            return Ok(i as u32);
        }
        if self.keys.len() >= 127 {
            return Err("too many worlds".into());
        }
        assert!(!self.busy.iter().any(|b| *b), "world() while a batch runs");
        let (w, b, l) = map_tables(e);
        let mut g = g_rules(e, self.walls.len() as i32, self.los.len() as i32)?;
        g.sweep_off = [-1; 4];
        for (i, a) in e.rules.attacks.iter().enumerate() {
            if let AttackKind::Projectile { range, speed, .. } = a.kind {
                let max_travel = match range {
                    None => UNLIMITED_TRAVEL as i32,
                    Some(r) => r * SUB as i32,
                };
                g.sweep_off[i] = self.sweeps.len() as i32;
                self.sweeps.extend(sweep_table(speed, max_travel));
            }
        }
        self.walls.extend_from_slice(&w);
        self.blocked.extend_from_slice(&b);
        self.los.extend_from_slice(&l);
        self.rules.push(g);
        self.keys.push(key);
        unsafe {
            let p = vgpu_buf(self.h, 0, B_RULES, self.rules.len() * std::mem::size_of::<GRules>()) as *mut GRules;
            std::ptr::copy_nonoverlapping(self.rules.as_ptr(), p, self.rules.len());
            let p = vgpu_buf(self.h, 0, B_SWEEPS, self.sweeps.len() * std::mem::size_of::<GSweep>()) as *mut GSweep;
            std::ptr::copy_nonoverlapping(self.sweeps.as_ptr(), p, self.sweeps.len());
            for (which, v) in [(B_WALLS, &self.walls), (B_BLOCKED, &self.blocked), (B_LOS, &self.los)] {
                let p = vgpu_buf(self.h, 0, which, v.len()) as *mut u8;
                std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
            }
        }
        Ok((self.keys.len() - 1) as u32)
    }

    fn buf<T>(&mut self, slot: usize, which: i32, n: usize) -> &mut [T] {
        unsafe {
            let p = vgpu_buf(self.h, slot as i32, which, n.max(1) * std::mem::size_of::<T>()) as *mut T;
            assert!(!p.is_null(), "GPU buffer");
            std::slice::from_raw_parts_mut(p, n)
        }
    }

    /// Room in `slot` for `n_states` positions and `n_reqs` pairs, to be filled in place.
    pub fn inputs(&mut self, slot: usize, n_states: usize, n_reqs: usize) -> (&mut [GState], &mut [GFlight], &mut [GReq]) {
        assert!(!self.busy[slot]);
        let s = self.buf::<GState>(slot, B_STATES, n_states) as *mut [GState];
        let f = self.buf::<GFlight>(slot, B_FLIGHTS, n_states * GP) as *mut [GFlight];
        let q = self.buf::<GReq>(slot, B_REQS, n_reqs);
        (unsafe { &mut *s }, unsafe { &mut *f }, q)
    }

    /// Starts the GPU on the first `n` pairs of `slot`; returns at once.
    pub fn commit(&mut self, slot: usize, n: usize, mode: Mode) -> Result<(), String> {
        self.commit_bits(slot, n, mode, 0)
    }

    /// As `commit`, with extra mode bits for timing the kernel's parts (2: no tick, 4: no
    /// fingerprint).
    pub fn commit_bits(&mut self, slot: usize, n: usize, mode: Mode, bits: u32) -> Result<(), String> {
        assert!(!self.busy[slot]);
        self.buf::<GOut>(slot, B_OUTS, n);
        if mode == Mode::Full {
            self.buf::<GState>(slot, B_OSTATES, n);
            self.buf::<GSum>(slot, B_SUMS, n);
        }
        let rc = unsafe { vgpu_commit(self.h, slot as i32, n as u32, mode as u32 | bits) };
        if rc != 0 {
            return Err(format!("commit failed ({rc})"));
        }
        self.busy[slot] = n > 0;
        Ok(())
    }

    /// Waits for `slot`'s batch; the GPU's own time for it, in ms.
    /// True when the slot's batch has ended (or there is none): `wait` then returns at once.
    pub fn ready(&self, slot: usize) -> bool {
        unsafe { vgpu_ready(self.h, slot as i32) != 0 }
    }

    pub fn wait(&mut self, slot: usize) -> Result<f64, String> {
        let mut ms = 0.0;
        let rc = unsafe { vgpu_wait(self.h, slot as i32, &mut ms) };
        self.busy[slot] = false;
        if rc != 0 {
            return Err(format!("GPU batch failed ({rc})"));
        }
        Ok(ms)
    }

    pub fn outs(&mut self, slot: usize, n: usize) -> &[GOut] {
        self.buf::<GOut>(slot, B_OUTS, n)
    }

    pub fn out_states(&mut self, slot: usize, n: usize) -> &[GState] {
        self.buf::<GState>(slot, B_OSTATES, n)
    }

    pub fn sums(&mut self, slot: usize, n: usize) -> &[GSum] {
        self.buf::<GSum>(slot, B_SUMS, n)
    }

    /// One batch, start to end: the outputs (and in `Full` mode the states and summaries).
    /// `flights`: `GP` for each state (see [`pack`]).
    pub fn run(&mut self, slot: usize, states: &[GState], flights: &[GFlight], reqs: &[GReq], mode: Mode) -> Result<(Vec<GOut>, Vec<GState>, Vec<GSum>), String> {
        {
            let (s, f, q) = self.inputs(slot, states.len(), reqs.len());
            s.copy_from_slice(states);
            f.copy_from_slice(flights);
            q.copy_from_slice(reqs);
        }
        self.commit(slot, reqs.len(), mode)?;
        self.wait(slot)?;
        let outs = self.outs(slot, reqs.len()).to_vec();
        let (st, sm) = if mode == Mode::Full { (self.out_states(slot, reqs.len()).to_vec(), self.sums(slot, reqs.len()).to_vec()) } else { (Vec::new(), Vec::new()) };
        Ok((outs, st, sm))
    }
}
