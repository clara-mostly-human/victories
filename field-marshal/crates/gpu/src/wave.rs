//! Whole games on the GPU, all of a batch of positions together, in waves (`wave.metal`): every
//! position met is kept once with a floor and a ceiling of its worth and a guess of the turns each
//! side needs there; one wave asks from the top down to the last tick and brings the answers up.
//! The CPU puts the positions there, starts waves and reads what they are worth.

use crate::last::{at_place, as_told, kernel, LastGpu};
use crate::trio::places;
use crate::*;

mod carry;
pub use carry::Carry;

const V_STATES: i32 = 96;
const V_NODES: i32 = 97;
const V_BOUNDS: i32 = 98;
const V_ASKS: i32 = 99;
const V_KEYS: i32 = 100;
const V_TABLE: i32 = 101;
const V_STRIPS: i32 = 102;
const V_CELLS: i32 = 103;
const V_TURNS: i32 = 104;
const V_MISSES: i32 = 105;
const V_BORN: i32 = 106;
const V_ASKED: i32 = 107;
const V_ACT: i32 = 108;
/// what a position is likely to be worth
const V_ESTS: i32 = 109;
/// the mixes of a wave
const V_MIXES: i32 = 110;
/// a layer's number, one buffer each
const V_LAYER: i32 = 112;
/// Cells to play in this wave.
const V_TODO: i32 = 111;
const V_AIMS: i32 = 80;
const V_FIELDS: i32 = 81;
const V_EXTRAS: i32 = 84;
/// groups for the shots of the positions worked on, and what was found for each shot; and room for them, for each position asked for
const V_JOBS: i32 = 89;
const V_FOUND: i32 = 38;
const JOBS: usize = 4;
/// `lists.metal`: the table of lists of turns, positions that wait for one, and what a solve with a tick less came to (with two ticks
/// to go and more, last ticks, and the table of both)
const V_LISTS: i32 = 172;
const V_LACK: i32 = 173;
const V_HINTS: i32 = 174;
const V_HINT_LASTS: i32 = 175;
const V_HINT_TABLE: i32 = 176;
const LIST_SLOTS: usize = 1 << 19;
const LACKS: usize = 1 << 18;
/// A side's chances for one tick, 2 bytes each (field.metal).
const TILES: usize = 228;
/// What is told of the plan of one that has none better than to stand still, in words of 4 bytes (`WvPlan`), and a last tick's
/// chances for a side (`fl_last`), 11 x 11 tiles, how far off it can be, and flags.
const PLAN: usize = 8;
const LAST: usize = 124;
/// (`WvTold`, in numbers of 2 bytes)
const TOLD: usize = 14;
const HEAD: i32 = 26;
/// shots in the air a position has room for (TP in that build of the programs)
pub const SHOTS: usize = 8;
const GUESS: usize = 32;
/// turns kept of the mix behind a floor or a ceiling
const BEST: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct WvF {
    hp: i16,
    state_end: i16,
    outside: i16,
    power: i16,
    pos: [i8; 2],
    state: i8,
    alive: i8,
    step: u8,
    dash: u8,
    cd: [u8; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct WvP {
    d: [i16; 2],
    o: [i8; 2],
    p: [i8; 2],
    k: u8,
    bounces: u8,
    owner: u8,
    attack: u8,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct WvA {
    launched: i16,
    explodes: i16,
    p: [i8; 2],
    o: [i8; 2],
    owner: u8,
    attack: u8,
}
/// A position as the waves keep it.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct WvState {
    tick: i16,
    zone: i16,
    n_proj: u8,
    n_areas: u8,
    pub world: u8,
    pub x: u8,
    pads: u8,
    over: u8,
    pub pic: u8,
    none: u8,
    f: [WvF; 2],
    p: [WvP; SHOTS],
    a: [WvA; GA],
    respawn: [i16; MAX_PADS],
}
const _: () = assert!(std::mem::size_of::<WvState>() == 104 + 12 * SHOTS);

/// The table of lines goes up to this many tiles across and down (`SPAN` in cells.metal), and a shot is on it for this many ticks.
const SPAN: i32 = 72;
const LEGS: i64 = 24;

/// A line that is on the table and crosses the same tiles in the same ticks as `d`, which may be aimed much farther (some bots aim
/// hundreds of tiles away). None: there is none.
fn near_line(d: [i32; 2], speed: i32) -> Option<[i32; 2]> {
    use victris_engine::geom::{ray_point, shot_tiles, sub_to_tile, Ray, ShotBuf};
    if d[0].abs() <= SPAN && d[1].abs() <= SPAN {
        return Some(d);
    }
    static MET: std::sync::Mutex<Option<std::collections::HashMap<([i32; 2], i32), Option<[i32; 2]>>>> = std::sync::Mutex::new(None);
    let mut met = MET.lock().unwrap();
    let met = met.get_or_insert_with(Default::default);
    *met.entry((d, speed)).or_insert_with(|| {
        // (turned round by a wall it goes on along the same line mirrored: all four are to be the same)
        let way = |d: [i32; 2]| -> Vec<[i64; 2]> {
            let mut buf = ShotBuf::new();
            let mut all = Vec::new();
            for m in [[1, 1], [-1, 1], [1, -1], [-1, -1]] {
                let ray = Ray::new([0, 0], [d[0] * m[0], d[1] * m[1]]);
                for k in 0..LEGS {
                    let at = k * speed as i64 * SUB;
                    shot_tiles(&ray, at, at + speed as i64 * SUB, &mut buf);
                    all.push(sub_to_tile(ray_point(&ray, at)));
                    all.extend(buf.as_slice().iter().map(|t| t.tile.map(|v| v as i64)));
                    all.push([i64::MAX; 2]);
                }
            }
            all
        };
        let is = way(d);
        let (x, y) = (d[0].abs() as f64, d[1].abs() as f64);
        let mut near: Vec<(f64, [i32; 2])> = Vec::new();
        for n in 1..=SPAN {
            let o = if x >= y { [n, (n as f64 * y / x).round() as i32] } else { [(n as f64 * x / y).round() as i32, n] };
            for by in [0, -1, 1] {
                let o = if x >= y { [o[0], o[1] + by] } else { [o[0] + by, o[1]] };
                if o[0] < 0 || o[1] < 0 || o[0] > SPAN || o[1] > SPAN {
                    continue;
                }
                near.push(((o[0] as f64 * y - o[1] as f64 * x).abs() / (o[0] as f64).hypot(o[1] as f64), [o[0] * d[0].signum(), o[1] * d[1].signum()]));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.iter().map(|n| n.1).find(|o| way(*o) == is)
    })
}

impl WvState {
    /// None: it does not fit.
    pub fn of(e: &Engine, s: &State, world: u32, x: usize) -> Option<WvState> {
        if s.n_projectiles as usize > SHOTS || s.n_areas as usize > GA || e.rules.max_ticks > 30000 || s.fighters.iter().any(|f| f.invulnerable) {
            return None;
        }
        let small = |v: i32| i8::try_from(v).ok();
        let short = |v: i32| i16::try_from(v).ok();
        let mut w = WvState { tick: short(s.tick)?, zone: short(s.zone_radius)?, n_proj: s.n_projectiles, n_areas: s.n_areas, world: world as u8, x: x as u8, ..Default::default() };
        for (f, o) in s.fighters.iter().zip(&mut w.f) {
            *o = WvF {
                hp: short(f.hp)?,
                state_end: short(f.state_end)?,
                outside: short(f.ticks_outside)?,
                power: if f.power_until == NO_BUFF { i16::MIN } else { short(f.power_until)? },
                pos: [small(f.pos[0])?, small(f.pos[1])?],
                state: fstate(f.state) as i8,
                alive: f.alive as i8,
                step: u8::try_from(f.cd_move).ok()?,
                dash: u8::try_from(f.cd_dash).ok()?,
                cd: [u8::try_from(f.cd_attack[0]).ok()?, u8::try_from(f.cd_attack[1]).ok()?, u8::try_from(f.cd_attack[2]).ok()?, u8::try_from(f.cd_attack[3]).ok()?],
            };
        }
        for (p, o) in s.projectiles().iter().zip(&mut w.p) {
            let leg = p.speed * SUB as i32;
            if leg <= 0 || p.traveled % leg != 0 || p.max_travel < 100_000_000 {
                return None;
            }
            let d = near_line([p.target[0] - p.origin[0], p.target[1] - p.origin[1]], p.speed)?;
            *o = WvP { d: [short(d[0])?, short(d[1])?], o: [small(p.origin[0])?, small(p.origin[1])?], p: [small(p.pos[0])?, small(p.pos[1])?], k: u8::try_from(p.traveled / leg).ok()?, bounces: u8::try_from(p.bounces_left).ok()?, owner: p.owner, attack: p.attack };
        }
        for (a, o) in s.areas().iter().zip(&mut w.a) {
            *o = WvA { launched: short(a.launched_tick)?, explodes: short(a.explodes_tick)?, p: [small(a.pos[0])?, small(a.pos[1])?], o: [small(a.origin[0])?, small(a.origin[1])?], owner: a.owner, attack: a.attack };
        }
        for k in 0..MAX_PADS {
            w.pads |= (s.pads[k].available as u8) << k;
            // (one that comes back long after any game's end, never, for all that can be told here)
            w.respawn[k] = short(s.pads[k].respawn_tick.min(32000))?;
        }
        Some(w)
    }
    /// The position again. `base`: any with the same map and rules.
    pub fn state(&self, e: &Engine, base: &State) -> State {
        let mut s = *base;
        s.tick = self.tick as i32;
        s.zone_radius = self.zone as i32;
        (s.n_projectiles, s.n_areas) = (self.n_proj, self.n_areas);
        for (o, f) in self.f.iter().zip(&mut s.fighters) {
            f.hp = o.hp as i32;
            f.state_end = o.state_end as i32;
            f.ticks_outside = o.outside as i32;
            f.power_until = if o.power == i16::MIN { NO_BUFF } else { o.power as i32 };
            f.pos = o.pos.map(|v| v as i32);
            f.state = fstate_of(o.state as i32);
            f.alive = o.alive != 0;
            f.invulnerable = false;
            f.cd_move = o.step as i32;
            f.cd_dash = o.dash as i32;
            for (to, v) in f.cd_attack.iter_mut().zip(o.cd) {
                *to = v as i32;
            }
        }
        for (k, o) in self.p[..self.n_proj as usize].iter().enumerate() {
            let AttackKind::Projectile { speed, .. } = e.rules.attacks[o.attack as usize].kind else { unreachable!() };
            let (origin, d) = (o.o.map(|v| v as i32), o.d.map(|v| v as i32));
            s.projectiles[k] = victris_engine::state::Projectile {
                id: k as u32,
                owner: o.owner,
                attack: o.attack,
                origin,
                target: [origin[0] + d[0], origin[1] + d[1]],
                traveled: o.k as i32 * speed * SUB as i32,
                max_travel: UNLIMITED_TRAVEL as i32,
                pos: o.p.map(|v| v as i32),
                exact_pos: o.p.map(|v| v as i32 * SUB as i32),
                speed,
                damage: e.rules.attacks[o.attack as usize].damage,
                bounces_left: o.bounces as i32,
            };
        }
        for (k, o) in self.a[..self.n_areas as usize].iter().enumerate() {
            let AttackKind::Area { radius, slow, .. } = e.rules.attacks[o.attack as usize].kind else { unreachable!() };
            s.areas[k] = victris_engine::state::Area { id: k as u32, owner: o.owner, attack: o.attack, pos: o.p.map(|v| v as i32), origin: o.o.map(|v| v as i32), launched_tick: o.launched as i32, explodes_tick: o.explodes as i32, radius, damage: e.rules.attacks[o.attack as usize].damage, slow };
        }
        for k in 0..MAX_PADS {
            s.pads[k].available = self.pads >> k & 1 == 1;
            s.pads[k].respawn_tick = self.respawn[k] as i32;
        }
        s
    }
    /// Is it the same position? (`other` made by the GPU: what stands where nothing is does not matter,
    /// and of a shot that is on the line between two tiles either can be the one it is on: only used to leave out those
    /// far away.)
    pub fn same(&self, other: &WvState) -> bool {
        (self.tick, self.zone, self.n_proj, self.n_areas, self.world, self.x, self.pads, self.over) == (other.tick, other.zone, other.n_proj, other.n_areas, other.world, other.x, other.pads, other.over)
            && self.f == other.f
            && self.p[..self.n_proj as usize].iter().zip(&other.p).all(|(a, b)| WvP { p: b.p, ..*a } == *b && (0..2).all(|k| (a.p[k] - b.p[k]).abs() <= 1))
            && self.a[..self.n_areas as usize] == other.a[..self.n_areas as usize]
            && self.respawn == other.respawn
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Count {
    n: u32,
    groups: u32,
    one: u32,
    two: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Layer {
    asked: Count,
    act: Count,
    cells: Count,
    miss: Count,
    born: Count,
    from: u32,
    part: u32,
    all_miss: u32,
    all_born: u32,
    each: [u32; 3],
    act_from: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Head {
    l: [Layer; 17],
    nodes: u32,
    lasts: u32,
    strips: u32,
    bad: u32,
    full: u32,
    wave: u32,
    nmax: u32,
    mask: u32,
    lmax: u32,
    cmax: u32,
    smax: u32,
    mmax: u32,
    nmid: u32,
    roots: u32,
    depth: u32,
    eps: f32,
    slow: u32,
    steps: u32,
    games: u32,
    now_from: u32,
    now_n: u32,
    now_groups: [u32; 3],
    cused: u32,
    tmax: u32,
    lasts_at: u32,
    tries: u32,
    xgiven: u32,
    xmax: u32,
    rosy: u32,
    tell: u32,
    shots: u32,
    cols: u32,
    jobs: [u32; 3],
    plans: [u32; 3],
    jmax: u32,
    turn: u32,
    lazy: u32,
    stamp: [u32; 17],
    veils: u32,
    n_lack: u32,
    lack_max: u32,
    lists_mask: u32,
    hints_mask: u32,
    hints_n: u32,
    hinted: u32,
    played: u32,
    waves: u32,
    sum: [[u32; 3]; 17],
    lifts: [u32; 3],
    opens: [u32; 3],
    heap: u32,
    heap_max: u32,
    odd: u32,
    fresh: u32,
    only: u32,
    goal: f32,
    window: u32,
    patience: u32,
    guesses: u32,
    gmax: u32,
    eager: u32,
}
/// A list of turns the GPU can look up: by `Lack::key`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct ListAt {
    key: u64,
    at: u32,
    nt: u16,
    few: u16,
}
/// A position that waits for a list of turns (`side`: bit 0 ours, 1 theirs) with `r` ticks to go.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Lack {
    pub node: u32,
    pub r: u32,
    pub side: u32,
    none: u32,
    pub key: [u64; 2],
}
const _: () = assert!(std::mem::size_of::<Layer>() == 112);
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Node {
    ab: [f32; 2],
    list: [u32; 2],
    nt: [u16; 2],
    few: [u16; 2],
    n: [u16; 2],
    nx: [u16; 2],
    xcap: [u16; 2],
    ccap: [u16; 2],
    xdone: [u16; 2],
    fresh: [u32; 2],
    xat: [u32; 2],
    full: [u32; 2],
    made: u32,
    hope: [f32; 2],
    now: u32,
    firm: [u8; 4],
    /// the same position without the shots in the air (u32::MAX: there is none)
    base: u32,
    veil: u32,
    opened: u32,
    next: u32,
    /// those that are the same but for the timers (u32::MAX: it is on no list)
    kin_key: [u32; 4],
    timers: [u32; 2],
    kin: u32,
    kin_next: u32,
    kin_first: u32,
    kin_pic: u32,
    wide: f32,
    calls: u32,
    many: u32,
    first: f32,
    news: [u32; 8],
    best: [[u16; BEST]; 2],
    odds: [[u16; BEST]; 2],
}
const _: () = assert!(std::mem::size_of::<Node>() == 192 + 8 * BEST);
/// What a position's sides are held to play, behind all positions in the same buffer (`WvGuess`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Guess {
    strip: [[u32; GUESS]; 2],
    on: [[u16; GUESS]; 2],
    mix: [[f32; GUESS]; 2],
    used: [[u8; GUESS]; 2],
}
const _: () = assert!(std::mem::size_of::<Guess>() == 22 * GUESS);
impl Default for Node {
    fn default() -> Node {
        // (all of it numbers)
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Cell {
    child: u32,
    gain: i16,
    turn: u16,
    to: u32,
    moved: u32,
}

/// A new position of the layer that was last played: its number, the one it comes from, the turns
/// that lead to it (`code`s, ours and theirs), its key and the gain of that tick.
#[derive(Clone, Copy, Debug)]
pub struct Born {
    pub node: u32,
    pub from: u32,
    pub turns: [u32; 2],
    pub key: u128,
    pub gain: i16,
    /// without the shots in the air
    pub bare: bool,
}

/// What is known of a position when the waves are done.
#[derive(Clone, Default, Debug)]
pub struct Known {
    /// it is worth so much at least and at most, and likely
    pub v: [f32; 2],
    /// what each side could hope for (20000 and more either way: nobody has tried)
    pub ests: [f32; 2],
    /// What stands behind the floor (ours) and the ceiling (theirs). None: nothing was found that does better than what holds for
    /// every plan.
    pub plans: [Option<Plan>; 2],
    /// the turns that were thought of last (`code`s)
    pub guess: [Vec<u32>; 2],
}
#[derive(Clone, Default, Debug)]
pub struct Plan {
    /// (`code`s, and how likely of 65535; none: they are not known, the plan is that of a position that is the same but for the timers)
    pub turns: Vec<(u32, u16)>,
    /// How likely at most it stands on a tile when the shots of each tick fly: for each tick how far off it can be, and tiles of 15 x 15
    /// around where it stands now, as the picture of the position's key shows them, with their chance: 170 is for sure, more if the
    /// other hits with power then. (226: how likely it dashes in that tick.)
    pub on: Vec<(u8, Vec<(u8, u8)>)>,
}

/// What so many waves came to, in all.
#[derive(Clone, Copy, Default, Debug)]
pub struct Told {
    pub waves: u32,
    /// positions with two ticks to go and more, and last ticks
    pub nodes: u32,
    pub lasts: u32,
    pub strips: u32,
    /// plays the port cannot do, and what there was no room for (a bit each)
    pub bad: u32,
    pub full: u32,
    pub slow: u32,
    pub steps: u32,
    pub games: u32,
}

/// The room for a batch.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// positions with two ticks to go and more; last ticks
    pub nodes: usize,
    pub lasts: usize,
    /// guessed turns, and their cells, one for every turn of the other side
    pub strips: usize,
    pub cells: usize,
    /// what the plans better than standing still take in all, in numbers of 2 bytes (`WvTold` in field.metal; about 90 for a position)
    pub plans: usize,
    /// positions asked for in a layer of a wave; cells played at once
    pub asked: usize,
    pub misses: usize,
    /// turns in all lists
    pub turns: usize,
    /// cells played in a wave
    pub todo: usize,
    /// ticks to go in the deepest solve (its room is made at once)
    pub deep: u32,
}
impl Room {
    /// Positions that can be worked on (WAVE_GUESSES: of all).
    fn guesses(&self) -> usize {
        (self.nodes as f64 * std::env::var("WAVE_GUESSES").map_or(0.55, |v| v.parse().unwrap())) as usize
    }
    /// Numbers of 2 bytes for the chances: of `plans` ticks of plans, what is told of those that have none, and last ticks.
    fn fields(&self, _depth: u32) -> usize {
        4 * PLAN * self.nodes + LAST * self.lasts + 2 * TOLD + self.plans
    }
    pub fn bytes(&self, depth: u32) -> usize {
        let all = self.nodes + self.lasts;
        all * (std::mem::size_of::<WvState>() + 8 + 8 + 16) + self.nodes * (std::mem::size_of::<Node>() + 16) + self.guesses() * std::mem::size_of::<Guess>() + 4 * (2 * all).next_power_of_two() + self.strips * 16 + self.asked * (18 * 4 + 16 * GUESS + 64 + 160 * JOBS) + self.cells * 17 + self.misses * 36 + self.turns * 4 + self.todo * 8 + 2 * self.fields(depth)
    }
}

/// A turn as the lists have it: the body (0 none, 1-8 a step, 9-16 a dash), what is done (0 nothing, 1 a shot,
/// 2 the repulsor, 3 frost, 4 `unaimed`) and the tile aimed at, plus 64. None: there is no number for it.
pub fn code(e: &Engine, t: &RawTurn) -> Option<u32> {
    let body = match (t.mv, t.dash) {
        (DirIn::None, DirIn::None) => 0,
        (DirIn::Dir(d), DirIn::None) => 1 + d as u32,
        (DirIn::None, DirIn::Dir(d)) => 9 + d as u32,
        _ => return None,
    };
    let (kind, at) = match t.attack {
        AttackIn::None => (0, [0, 0]),
        AttackIn::Named { attack, target } => match (&e.rules.attacks[attack as usize].kind, target) {
            (AttackKind::Projectile { .. }, TargetIn::Tile(p)) => (1, p),
            (AttackKind::Burst { .. }, _) => (2, [0, 0]),
            (AttackKind::Area { .. }, TargetIn::Tile(p)) => (3, p),
            _ => return None,
        },
        _ => return None,
    };
    // (a shot can be aimed past the edge of the map)
    Some(body | kind << 5 | (u8::try_from(at[0] + 64).ok()? as u32) << 8 | (u8::try_from(at[1] + 64).ok()? as u32) << 16)
}
/// The turn `t` (a body and a shot) as one that uses the gun but has no shot in the air.
pub fn unaimed(t: u32) -> u32 {
    t & 31 | 4 << 5
}
pub fn is_shot(t: u32) -> bool {
    t >> 5 & 7 == 1
}
/// What `turn` cannot say of such a one: after the tick the gun has been used.
pub fn used_gun(e: &Engine, s: &mut State, seat: usize, t: u32) {
    if t >> 5 & 7 == 4 {
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        s.fighters[seat].cd_attack[gun] = (e.rules.attacks[gun].cooldown - 1).max(0);
    }
}
/// And back.
pub fn turn(e: &Engine, t: u32) -> RawTurn {
    let b = (t & 31) as u8;
    let find = |f: &dyn Fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap() as u8;
    let target = TargetIn::Tile([(t >> 8 & 255) as i32 - 64, (t >> 16 & 255) as i32 - 64]);
    let attack = match t >> 5 & 7 {
        1 => AttackIn::Named { attack: find(&|k| matches!(k, AttackKind::Projectile { .. })), target },
        2 => AttackIn::Named { attack: find(&|k| matches!(k, AttackKind::Burst { .. })), target: TargetIn::Missing },
        3 => AttackIn::Named { attack: find(&|k| matches!(k, AttackKind::Area { .. })), target },
        _ => AttackIn::None,
    };
    RawTurn { mv: if (1..=8).contains(&b) { DirIn::Dir(b - 1) } else { DirIn::None }, dash: if b >= 9 { DirIn::Dir(b - 9) } else { DirIn::None }, attack, ..RawTurn::IDLE }
}

/// (of what a position is likely to be worth: nobody has tried)
const UNTRIED: f32 = 20000.0;

impl LastGpu {
    /// Makes room and puts the positions there, all with `depth` ticks to go.
    pub fn wave_open(&mut self, room: Room, all: &[(WvState, u128)], depth: u32, eps: f32, tries: u32) {
        let n = room.nodes + room.lasts;
        self.buf_of::<WvState>(0, V_STATES, n);
        self.buf_of::<u8>(0, V_NODES, room.nodes * std::mem::size_of::<Node>() + room.guesses() * std::mem::size_of::<Guess>());
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, n);
        self.buf_of::<[u32; 4]>(0, V_ASKS, room.nodes);
        self.buf_of::<[f32; 2]>(0, V_ESTS, n);
        self.buf_of::<[u64; 2]>(0, V_KEYS, n);
        let slots = (2 * n).next_power_of_two();
        let table = self.buf_of::<u32>(0, V_TABLE, slots);
        table.fill(0);
        self.buf_of::<[u32; 4]>(0, V_STRIPS, room.strips);
        self.buf_of::<Cell>(0, V_CELLS, room.cells);
        self.buf_of::<u32>(0, V_EXTRAS, room.cells / 4);
        self.buf_of::<[u32; 2]>(0, V_TODO, room.todo);
        self.buf_of::<[u32; 8]>(0, V_AIMS, room.asked * 2);
        self.buf_of::<[u32; 8]>(0, V_JOBS, room.asked * JOBS);
        self.buf_of::<[f32; 32]>(0, V_FOUND, room.asked * JOBS);
        self.buf_of::<u16>(0, V_FIELDS, room.fields(depth));
        self.buf_of::<u32>(0, V_TURNS, room.turns);
        self.buf_of::<[u64; 4]>(0, V_MISSES, room.misses);
        self.buf_of::<u32>(0, V_BORN, room.misses);
        self.buf_of::<u32>(0, V_ASKED, room.asked * 17);
        self.buf_of::<u32>(0, V_ACT, room.asked);
        self.buf_of::<[f32; 2 * GUESS]>(0, V_MIXES, room.asked * 2);
        for r in 0..16 {
            self.buf_of::<u32>(0, V_LAYER + r, 4)[0] = r as u32;
        }
        if std::env::var("WAVE_TOUCH").is_ok() {
            let t0 = std::time::Instant::now();
            for (b, n) in [(V_FIELDS, 2 * room.fields(depth)), (V_STATES, n * std::mem::size_of::<WvState>()), (V_NODES, room.nodes * std::mem::size_of::<Node>() + room.guesses() * std::mem::size_of::<Guess>()), (V_CELLS, 16 * room.cells), (V_KEYS, 16 * n), (V_BOUNDS, 8 * n), (V_ESTS, 8 * n), (V_ASKS, 16 * room.nodes), (V_STRIPS, 16 * room.strips)] {
                let to = self.buf_of::<u8>(0, b, n);
                for at in (0..n).step_by(16384) {
                    unsafe { std::ptr::write_volatile(&mut to[at], std::ptr::read_volatile(&to[at])) };
                }
            }
            eprintln!("touched in {:.3} s", t0.elapsed().as_secs_f64());
        }
        for (i, (s, k)) in all.iter().enumerate() {
            self.buf_of::<WvState>(0, V_STATES, n)[i] = *s;
            self.buf_of::<Node>(0, V_NODES, room.nodes)[i] = Node { base: u32::MAX, kin: u32::MAX, ..Default::default() };
            self.buf_of::<[f32; 2]>(0, V_BOUNDS, n)[i] = [-1000.0, 1000.0];
            self.buf_of::<[f32; 2]>(0, V_ESTS, n)[i] = [-UNTRIED, UNTRIED];
            self.buf_of::<[u32; 4]>(0, V_ASKS, room.nodes)[i] = [i32::MAX as u32, i32::MIN as u32, 0, 0];
            // (two of them can be the same: each is worked out by itself, and nothing leads to them)
            self.buf_of::<[u64; 2]>(0, V_KEYS, n)[i] = [(k >> 64) as u64, *k as u64];
        }
        self.buf_of::<Head>(0, HEAD, 1)[0] = Head {
            nodes: all.len() as u32,
            nmax: n as u32,
            nmid: room.nodes as u32,
            mask: slots as u32 - 1,
            lmax: room.asked as u32,
            cmax: room.cells as u32,
            tmax: room.todo as u32,
            lasts_at: (4 * PLAN * room.nodes) as u32,
            heap: (4 * PLAN * room.nodes + LAST * room.lasts + 2 * TOLD) as u32,
            heap_max: room.fields(depth) as u32,
            smax: room.strips as u32,
            mmax: room.misses as u32,
            roots: all.len() as u32,
            depth,
            eps,
            tries,
            xmax: room.cells as u32 / 4,
            jmax: room.asked as u32 * JOBS as u32,
            rosy: std::env::var("WAVE_ROSY").map_or(1, |v| v.parse().unwrap()),
            shots: std::env::var("WAVE_SHOTS").map_or(2, |v| v.parse().unwrap()),
            veils: std::env::var("WAVE_VEILS").map_or(239, |v| v.parse().unwrap()),
            lazy: std::env::var("WAVE_LAZY").map_or(2, |v| v.parse().unwrap()),
            cols: std::env::var("WAVE_COLS").map_or(1000, |v| v.parse().unwrap()),
            tell: std::env::var("WAVE_TELL").map_or(8, |v| v.parse().unwrap()),
            lack_max: LACKS as u32,
            gmax: room.guesses() as u32,
            eager: std::env::var("WAVE_EAGER").map_or(0, |v| v.parse().unwrap()),
            lists_mask: LIST_SLOTS as u32 - 1,
            ..Default::default()
        };
    }

    /// What is where for the kernels of layer `r`.
    pub fn wave_places(&self, r: u32) -> Vec<u32> {
        places(&[(4, V_STATES), (6, V_NODES), (7, V_BOUNDS), (8, V_ASKS), (9, V_KEYS), (10, V_TABLE), (11, V_STRIPS), (12, V_CELLS), (13, V_TURNS), (14, V_MISSES), (15, V_BORN), (16, V_ASKED), (17, V_ACT), (18, V_ESTS), (19, V_MIXES), (20, V_TODO), (27, V_AIMS), (28, V_FIELDS), (29, V_EXTRAS), (25, V_LAYER + r as i32)])
    }
    /// The kernels of a wave, by part: a new wave begins; down through layer `r` up to its new
    /// positions; what they ask of the layer after; and up through it.
    pub fn wave_reset(&self) -> Vec<u32> {
        let mut l = self.wave_places(0);
        l.extend([kernel("wave_reset%"), 1]);
        l
    }
    pub fn wave_begin(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        // (a `Layer`'s counts: asked, act, cells, miss, born; the groups are the second word of each)
        l.extend([kernel("wave_clear%"), 1, kernel("wave_look%"), as_told(112 * r + 4), kernel("wave_lift%"), as_told(std::mem::offset_of!(Head, lifts) as u32), kernel("wave_veil%"), as_told(112 * r + 4), kernel("wave_begin%"), as_told(112 * r + 4), kernel("wave_open%"), as_told(std::mem::offset_of!(Head, opens) as u32), kernel("wave_part%"), 1]);
        l
    }
    /// A part of the layer's cells (`wave_left`), and what the next one is.
    pub fn wave_part(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        let told = |k: u32| as_told(112 * r + 16 * k + 4);
        let now = as_told(std::mem::offset_of!(Head, now_groups) as u32);
        l.extend([kernel("wave_play%"), now, kernel("wave_same%"), told(3), kernel("wave_born%"), told(4)]);
        if r > 2 {
            l.extend([kernel("wave_base%"), told(4), kernel("wave_kin%"), told(4), kernel("wave_kin2%"), told(4)]);
        }
        l
    }
    /// And puts the new positions where they lead to (after `wave_born`: until then a cell holds its strip).
    pub fn wave_link(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([kernel("wave_link%"), as_told(112 * r + 16 * 3 + 4)]);
        l
    }
    pub fn wave_next(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([kernel("wave_part%"), 1]);
        l
    }
    /// How many cells the next part has.
    pub fn wave_left(&self) -> u32 {
        self.buf_of::<Head>(0, HEAD, 1)[0].now_n
    }
    pub fn wave_ask(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([kernel("wave_hits%"), as_told(112 * r + 96), kernel("wave_ask%"), as_told(112 * r + 96)]);
        l
    }
    pub fn wave_up(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([at_place(8), V_JOBS as u32, at_place(9), V_FOUND as u32]);
        let each = as_told(112 * r + 96);
        let told = |at: usize| as_told(at as u32);
        l.extend([kernel("wave_zero%"), 1, kernel("wave_row%"), each, kernel("wave_shots%"), told(std::mem::offset_of!(Head, jobs)), kernel("wave_tell%"), each, kernel("wave_worth%"), each]);
        l.extend([kernel("wave_plan%"), told(std::mem::offset_of!(Head, plans)), kernel("wave_look%"), as_told(112 * r + 4), kernel("wave_lift%"), told(std::mem::offset_of!(Head, lifts))]);
        l
    }
    /// Has the GPU run these, and waits: its time in ms.
    pub fn wave_run(&mut self, l: &[u32]) -> Result<f64, String> {
        self.commit(0, l)?;
        self.wait(0)
    }
    /// The same in two parts.
    pub fn wave_start(&mut self, l: &[u32]) -> Result<(), String> {
        self.commit(0, l)
    }
    pub fn wave_wait(&mut self) -> Result<f64, String> {
        self.wait(0)
    }
    pub fn wave_told(&self) -> Told {
        let h = &self.buf_of::<Head>(0, HEAD, 1)[0];
        Told { waves: h.wave, nodes: h.nodes, lasts: h.lasts, strips: h.strips, bad: h.bad, full: h.full, slow: h.slow, steps: h.steps, games: h.games }
    }
    /// Of layer `r` in the last wave: positions asked for, those that were worked on, cells played,
    /// cells that led to a position not known before, and those positions.
    pub fn wave_layer(&self, r: u32) -> [u32; 5] {
        let l = &self.buf_of::<Head>(0, HEAD, 1)[0].l[r as usize];
        [l.asked.n, l.act.n, l.cells.n, l.all_miss, l.all_born]
    }
    pub fn wave_bounds(&self, i: u32) -> [f32; 2] {
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, i as usize + 1)[i as usize]
    }
    pub fn wave_set(&mut self, i: u32, v: [f32; 2]) {
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, i as usize + 1)[i as usize] = v;
        self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = [(v[0] + v[1]) * 0.5; 2];
    }
    /// How likely each side's plan for a last tick is on a tile when shots fly, 11 x 11 of them around where it stands.
    /// `power`: the other may hit with power then.
    pub fn wave_on(&mut self, i: u32, on: [[u16; 121]; 2], power: [bool; 2]) {
        const SYMS: [[i32; 4]; 8] = [[1, 0, 0, 1], [-1, 0, 0, 1], [1, 0, 0, -1], [-1, 0, 0, -1], [0, 1, 1, 0], [0, -1, 1, 0], [0, 1, -1, 0], [0, -1, -1, 0]];
        let m = SYMS[self.wave_state(i).pic as usize];
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let at = 2 * h.lasts_at as usize + 2 * (h.nmax - 1 - i) as usize * LAST;
        let to = &mut self.buf_of::<u8>(0, V_FIELDS, at + 2 * LAST)[at..];
        for ((to, on), power) in to.chunks_mut(LAST).zip(on).zip(power) {
            // (`LFLAGS` in field.metal: nothing it does matters, so it stays)
            let flags = to[122];
            to.fill(0);
            to[122] = flags;
            if flags & 1 != 0 {
                to[60] = 170;
                continue;
            }
            for (b, p) in on.iter().enumerate().filter(|p| *p.1 > 0) {
                let (x, y) = (b as i32 % 11 - 5, b as i32 / 11 - 5);
                to[((m[2] * x + m[3] * y + 5) * 11 + m[0] * x + m[1] * y + 5) as usize] = if power { *p as u32 } else { (*p as u32 * 2).div_ceil(3) }.div_ceil(257) as u8;
                to[121] = to[121].max(x.abs().max(y.abs()) as u8);
            }
        }
    }
    /// Is frost in the air left out too in the positions without what is in the air (`Born::bare`)?
    pub fn wave_frost(&self) -> bool {
        std::env::var("WAVE_VEILS").map_or(239, |v| v.parse::<u32>().unwrap()) & 32 != 0
    }
    /// Every last tick met: its world, its key and what it is worth.
    pub fn wave_lasts(&self) -> impl Iterator<Item = (u8, u128, f32)> + '_ {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let n = h.nmax as usize;
        let (states, keys, bounds) = (self.buf_of::<WvState>(0, V_STATES, n), self.buf_of::<[u64; 2]>(0, V_KEYS, n), self.buf_of::<[f32; 2]>(0, V_BOUNDS, n));
        (n - h.lasts as usize..n).map(|i| (states[i].world, (keys[i][0] as u128) << 64 | keys[i][1] as u128, (bounds[i][0] + bounds[i][1]) * 0.5))
    }
    /// The chances of a last tick, as they lie there.
    pub fn wave_chances(&self, i: u32) -> [Vec<u16>; 2] {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let at = 2 * h.lasts_at as usize + 2 * (h.nmax - 1 - i) as usize * LAST;
        [0, LAST].map(|k| self.buf_of::<u8>(0, V_FIELDS, at + 2 * LAST)[at + k..at + k + 121].iter().map(|p| *p as u16 * 257).collect())
    }
    /// How many ticks a position (not one of the first) has to go.
    pub fn wave_ticks(&self, i: u32) -> u32 {
        self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize].news[5]
    }
    /// Of the first positions no more is asked than whether each is worth that. After `wave_open`.
    pub fn wave_goals(&mut self, goals: &[f32]) {
        self.buf_of::<Head>(0, HEAD, 1)[0].only = 1;
        for (a, g) in self.buf_of::<[u32; 4]>(0, V_ASKS, goals.len()).iter_mut().zip(goals) {
            a[3] = g.to_bits();
        }
    }
    /// No more than `window` of the first positions at a time, and each for `patience` waves. After `wave_open`.
    pub fn wave_window(&mut self, window: u32, patience: u32) {
        let h = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
        (h.window, h.patience) = (window, patience);
        for a in &mut self.buf_of::<[u32; 4]>(0, V_ASKS, h.roots as usize)[..h.roots as usize] {
            a[2] = 0;
        }
    }
    /// Nothing comes of those asked for: on with the others.
    pub fn wave_give_up(&mut self) {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let from = h.depth as usize * h.lmax as usize;
        let n = h.l[h.depth as usize].asked.n as usize;
        for i in self.buf_of::<u32>(0, V_ASKED, from + n)[from..from + n].to_vec() {
            self.buf_of::<[u32; 4]>(0, V_ASKS, h.roots as usize)[i as usize][2] = h.patience;
        }
    }
    pub fn wave_there(&self) -> u32 {
        self.buf_of::<Head>(0, HEAD, 1)[0].nodes
    }
    pub fn wave_state(&self, i: u32) -> WvState {
        self.buf_of::<WvState>(0, V_STATES, i as usize + 1)[i as usize]
    }
    /// The new positions of the part of layer `r` that was last played.
    pub fn wave_born(&self, r: u32) -> Vec<Born> {
        self.wave_these(0..self.wave_births(r))
    }
    pub fn wave_births(&self, r: u32) -> u32 {
        self.buf_of::<Head>(0, HEAD, 1)[0].l[r as usize].born.n
    }
    /// Some of them.
    pub fn wave_these(&self, which: impl Iterator<Item = u32>) -> Vec<Born> {
        which
            .map(|k| self.buf_of::<u32>(0, V_BORN, k as usize + 1)[k as usize])
            .map(|m| {
                let m = self.buf_of::<[u64; 4]>(0, V_MISSES, m as usize + 1)[m as usize];
                let (cell, node) = (m[2] as usize & 0x7FFF_FFFF, m[3] as u32);
                let c = self.buf_of::<Cell>(0, V_CELLS, cell + 1)[cell];
                let of = self.buf_of::<[u32; 4]>(0, V_STRIPS, c.child as usize + 1)[c.child as usize];
                let q = &self.buf_of::<Node>(0, V_NODES, of[0] as usize + 1)[of[0] as usize];
                let (mine, t) = (of[1] & 0x7FFF_FFFF, c.turn as u32);
                let two = if of[1] >> 31 == 0 { [mine, t] } else { [t, mine] };
                let turns = [0, 1].map(|z| self.buf_of::<u32>(0, V_TURNS, (q.list[z] + two[z]) as usize + 1)[(q.list[z] + two[z]) as usize]);
                Born { node, from: of[0], turns, key: (m[0] as u128) << 64 | m[1] as u128, gain: c.gain, bare: m[2] >> 31 & 1 == 1 }
            })
            .collect()
    }
    /// The worlds' rules, walls and tables, a file each (b00.bin is what is at place 0), for a program that runs without the rest.
    pub fn wave_worlds(&self, to: &str) -> std::io::Result<()> {
        let b = self.bytes();
        for k in [0usize, 1, 2, 3, 5, 21, 22, 23, 24] {
            std::fs::write(format!("{to}/b{k:02}.bin"), &self.buf_of::<u8>(0, k as i32, b[k] as usize)[..])?;
        }
        Ok(())
    }
    /// Everything the waves know, a file each as it lies there, for programs that study a solved game: n.txt has how many of
    /// each. Last ticks are from the end of the room on, in lasts_*.bin the other way round (number `nmax - 1 - i`).
    pub fn wave_tree(&self, to: &str) -> std::io::Result<()> {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let cells = h.cused as usize;
        let (n, m, all, turns) = (h.nodes as usize, h.lasts as usize, h.nmax as usize, self.bytes()[V_TURNS as usize] as usize / 4);
        fn bytes<T>(v: &[T]) -> &[u8] {
            unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
        }
        let put = |name: &str, v: &[u8]| std::fs::write(format!("{to}/{name}.bin"), v);
        put("nodes", bytes(&self.buf_of::<Node>(0, V_NODES, n)[..n]))?;
        put("states", bytes(&self.buf_of::<WvState>(0, V_STATES, all)[..n]))?;
        put("bounds", bytes(&self.buf_of::<[f32; 2]>(0, V_BOUNDS, all)[..n]))?;
        put("ests", bytes(&self.buf_of::<[f32; 2]>(0, V_ESTS, all)[..n]))?;
        put("lasts_states", bytes(&self.buf_of::<WvState>(0, V_STATES, all).iter().rev().take(m).copied().collect::<Vec<_>>()))?;
        put("lasts_bounds", bytes(&self.buf_of::<[f32; 2]>(0, V_BOUNDS, all).iter().rev().take(m).copied().collect::<Vec<_>>()))?;
        put("cells", bytes(&self.buf_of::<Cell>(0, V_CELLS, cells)[..cells]))?;
        put("strips", bytes(&self.buf_of::<[u32; 4]>(0, V_STRIPS, h.strips as usize)[..h.strips as usize]))?;
        put("turns", bytes(&self.buf_of::<u32>(0, V_TURNS, turns)[..turns]))?;
        std::fs::write(format!("{to}/n.txt"), format!("nodes {n} lasts {m} nmax {all} cells {cells} turns {turns} depth {} state {} node {}\n", h.depth, std::mem::size_of::<WvState>(), std::mem::size_of::<Node>()))?;
        self.wave_worlds(to)
    }
    /// A position's lists of turns, ours and theirs: where they begin and how many there are.
    /// `few`: so many of them, the first ones, are no shot.
    pub fn wave_lists(&mut self, i: u32, list: [u32; 2], nt: [u16; 2], few: [u16; 2]) {
        let q = &mut self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        (q.list, q.nt, q.few) = (list, nt, few);
    }
    /// What a position is likely to be worth, and each side's guess (places in its list).
    pub fn wave_hint(&mut self, i: u32, est: f32, guess: &[Vec<u16>; 2]) {
        let v = self.wave_bounds(i);
        self.buf_of::<[u32; 4]>(0, V_ASKS, i as usize + 1)[i as usize][3] = est.clamp(v[0], v[1]).to_bits();
        self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = [est.clamp(v[0], v[1]); 2];
        if guess.iter().any(|g| g.is_empty()) {
            return;
        }
        let Some(at) = self.new_guess(i) else { return };
        let q = &mut self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        for (z, g) in guess.iter().enumerate() {
            let n = g.len().min(GUESS);
            at.on[z][..n].copy_from_slice(&g[..n]);
            at.used[z] = [0; GUESS];
            q.n[z] = n as u16;
            q.fresh[z] = ((1u64 << n) - 1) as u32;
            at.mix[z] = [0.0; GUESS];
            at.strip[z] = [u32::MAX; GUESS];
            (q.nx[z], q.xcap[z], q.ccap[z], q.xdone[z]) = (0, 0, 0, 0);
        }
        q.made = 1;
        q.hope = [1000.0, -1000.0];
        q.firm = [0; 4];
        q.now = 0;
    }

    // ---- whole waves without the CPU in between (`lists.metal`)

    /// Before `wave_open`: the lists of turns stay from solve to solve as long as there is room. `keep`: false when the CPU puts lists there itself.
    pub fn wave_lists_ready(&mut self, room: usize, keep: bool) {
        self.buf_of::<ListAt>(0, V_LISTS, LIST_SLOTS);
        self.buf_of::<Lack>(0, V_LACK, LACKS);
        if !keep || (self.bytes()[V_TURNS as usize] as usize) < 4 * room || self.held_turns > room / 4 * 3 || self.held_lists > LIST_SLOTS / 2 {
            self.buf_of::<ListAt>(0, V_LISTS, LIST_SLOTS).fill(ListAt::default());
            (self.held_turns, self.held_lists) = (0, 0);
        }
    }
    /// After `wave_open`: what solve number `of` has left is what this one begins with (0: nothing).
    pub fn wave_begin_from(&mut self, of: u64) {
        let there = of != 0 && of == self.hints_of;
        let slots = self.bytes()[V_HINT_TABLE as usize] as usize / 4;
        self.buf_of::<Head>(0, HEAD, 1)[0].hints_mask = if there { slots as u32 - 1 } else { 0 };
    }
    /// Which lists the first positions have.
    pub fn wave_first(&self) -> Vec<u32> {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let mut l = self.wave_places(h.depth);
        l.extend([at_place(10), V_LISTS as u32, at_place(11), V_LACK as u32, kernel("wave_first%"), h.roots]);
        l
    }
    /// The positions that wait for lists; none does after.
    pub fn wave_lacks(&self) -> Vec<Lack> {
        let h = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
        let n = (h.n_lack as usize).min(LACKS);
        h.n_lack = 0;
        self.buf_of::<Lack>(0, V_LACK, LACKS)[..n].to_vec()
    }
    fn wave_list_of(&self, key: u64) -> Result<ListAt, usize> {
        let t = self.buf_of::<ListAt>(0, V_LISTS, LIST_SLOTS);
        let mut at = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize;
        loop {
            let e = t[at & (LIST_SLOTS - 1)];
            if e.nt == 0 {
                return Err(at & (LIST_SLOTS - 1));
            }
            if e.key == key {
                return Ok(e);
            }
            at += 1;
        }
    }
    /// Is that list there?
    pub fn wave_has(&self, key: u64) -> bool {
        self.wave_list_of(key).is_ok()
    }
    /// A new one: turns, the first `few` of them those that aim no shot. False: there is no room.
    pub fn wave_new_list(&mut self, key: u64, l: &[u32], few: usize, room: usize) -> bool {
        if self.held_turns + l.len() > room || l.is_empty() || l.len() > 65535 || self.held_lists > LIST_SLOTS / 8 * 7 {
            return false;
        }
        let Err(slot) = self.wave_list_of(key) else { return true };
        self.wave_turns(self.held_turns as u32, l);
        self.buf_of::<ListAt>(0, V_LISTS, LIST_SLOTS)[slot] = ListAt { key, at: self.held_turns as u32, nt: l.len() as u16, few: few as u16 };
        self.held_turns += l.len();
        self.held_lists += 1;
        true
    }
    pub fn wave_held(&self) -> (usize, usize) {
        (self.held_lists, self.held_turns)
    }
    /// Positions whose lists are there now: they get them, and at the start of the next commit what is known of them (`first`: all of the first
    /// positions too). How many: for `wave_whole`.
    pub fn wave_arrived(&self, l: &[Lack], first: bool) -> u32 {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        for k in l {
            for z in (0..2).filter(|z| k.side >> z & 1 == 1) {
                let e = self.wave_list_of(k.key[z]).expect("a list");
                let q = &mut self.buf_of::<Node>(0, V_NODES, k.node as usize + 1)[k.node as usize];
                (q.list[z], q.nt[z], q.few[z]) = (e.at, e.nt, e.few);
            }
        }
        let roots = if first { h.roots } else { 0 };
        let all: Vec<Lack> = (0..roots).map(|i| Lack { node: i, r: h.depth, ..Default::default() }).chain(l.iter().filter(|k| k.node >= roots).copied()).collect();
        self.buf_of::<Lack>(0, V_LACK, LACKS.max(all.len()))[..all.len()].copy_from_slice(&all);
        all.len() as u32
    }
    /// Is the list of side `z` at position `i` this one? (To check.)
    pub fn wave_list_at(&self, i: u32, z: usize) -> (Vec<u32>, u16) {
        let q = &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        (if q.nt[z] == 0 { Vec::new() } else { self.wave_list(q.list[z], q.nt[z]) }, q.few[z])
    }
    fn wave_hint_places(&self, l: &mut Vec<u32>) {
        l.extend(places(&[(10, V_HINT_TABLE), (11, V_HINTS), (12, V_HINT_LASTS)]));
    }
    /// `n` waves in one go, each down through all layers and back up; `rounds`: how often what is asked of a layer is gone through before the one
    /// above goes on (with two ticks to go, with more). First what has arrived.
    pub fn wave_whole(&self, arrived: u32, n: u32, rounds: [u32; 2]) -> Vec<u32> {
        let depth = self.buf_of::<Head>(0, HEAD, 1)[0].depth;
        let mut l = Vec::new();
        if arrived > 0 {
            l.extend(self.wave_places(depth));
            self.wave_hint_places(&mut l);
            l.extend([at_place(14), V_LACK as u32, kernel("wave_late%"), arrived]);
        }
        let mut one = self.wave_reset();
        self.wave_layers(depth, 1, rounds, &mut one);
        for _ in 0..n {
            l.extend(&one);
        }
        l
    }
    fn wave_layers(&self, r: u32, times: u32, rounds: [u32; 2], l: &mut Vec<u32>) {
        for _ in 0..times {
            let mut down = self.wave_begin(r);
            if r < self.buf_of::<Head>(0, HEAD, 1)[0].depth {
                let begin = down.iter().position(|k| *k == kernel("wave_begin%")).unwrap();
                let mut want = Vec::new();
                self.wave_hint_places(&mut want);
                want.extend([at_place(14), V_LISTS as u32, at_place(15), V_LACK as u32, kernel("wave_want%"), as_told(112 * r + 4)]);
                want.extend(self.wave_places(r));
                down.splice(begin..begin, want);
            }
            l.extend(down);
            l.extend(self.wave_part(r));
            if r > 2 {
                let born = as_told(112 * r + 16 * 4 + 4);
                l.extend([at_place(10), V_LISTS as u32, at_place(11), V_LACK as u32, kernel("wave_lists%"), born]);
                self.wave_hint_places(l);
                l.extend([kernel("wave_hint%"), born]);
                l.extend(self.wave_places(r));
            } else {
                self.ends_part(l);
            }
            l.extend([kernel("wave_link%"), as_told(112 * r + 16 * 3 + 4)]);
            l.extend([kernel("wave_hits%"), as_told(112 * r + 96), kernel("wave_ask%"), as_told(112 * r + 96), kernel("wave_sum%"), 1]);
            if r > 2 {
                self.wave_layers(r - 1, if r == 3 { rounds[0] } else { rounds[1] }, rounds, l);
            }
            l.extend(self.wave_up(r));
        }
    }
    /// Waves in a row in which nothing was played, and are all the first positions solved?
    pub fn wave_idle(&self) -> (u32, bool) {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        (h.wave - h.played, h.l[h.depth as usize].asked.n == 0)
    }
    /// By ticks to go: positions worked on, cells played and new positions, in all waves so far; the waves; and those that began with something known.
    pub fn wave_sums(&self) -> ([[u32; 3]; 17], u32, u32) {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        (h.sum, h.waves, h.hinted)
    }
    /// What this solve came to, for the next one: `solve` is its number.
    pub fn wave_keep(&mut self, solve: u64) -> Vec<u32> {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        let slots = (2 * (h.nodes + h.lasts) as usize).next_power_of_two().max(self.bytes()[V_HINT_TABLE as usize] as usize / 4).max(1024).next_power_of_two();
        self.buf_of::<u32>(0, V_HINT_TABLE, slots).fill(0);
        self.buf_of::<[u32; 54]>(0, V_HINTS, h.nodes as usize);
        self.buf_of::<[u32; 6]>(0, V_HINT_LASTS, h.lasts as usize);
        let head = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
        (head.hints_mask, head.hints_n) = (slots as u32 - 1, 0);
        self.hints_of = solve;
        let mut l = self.wave_places(h.depth);
        self.wave_hint_places(&mut l);
        l.extend([kernel("wave_keep%"), h.nodes, kernel("wave_keep_last%"), h.lasts]);
        l
    }
    /// Before a solve in whole waves: room for its last ticks. And before each commit: are they to be forgotten?
    pub fn wave_ends_ready(&mut self, first: bool) {
        self.ends_ready(first);
    }
    pub fn wave_ends_part(&self, l: &mut Vec<u32>) {
        self.ends_part(l);
    }
    /// After a commit: the last ticks the CPU has to work out, and why; and are there some nobody has looked at yet?
    pub fn wave_ends_back(&mut self) -> (Vec<[u32; 2]>, bool) {
        let v = self.ends_back();
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        (v, self.ends_open_yet(h.lasts))
    }
    /// (positions with two ticks to go and more, and last ticks; those are numbered from the end of the room on)
    pub fn wave_counts(&self) -> [u32; 2] {
        let h = self.buf_of::<Head>(0, HEAD, 1)[0];
        [h.nodes, h.lasts]
    }
    fn est(&self, i: u32) -> f32 {
        let e = self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize];
        let aim = f32::from_bits(self.buf_of::<[u32; 4]>(0, V_ASKS, i as usize + 1)[i as usize][3]);
        match (e[0] > -0.5 * UNTRIED, e[1] < 0.5 * UNTRIED) {
            (true, true) => (e[0] + e[1]) * 0.5,
            (true, false) => e[0],
            (false, true) => e[1],
            _ => aim,
        }
    }
    /// The guess of a position that has one.
    fn guess(&self, i: u32) -> &mut Guess {
        let at = (4 * i as usize + self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize].news[7] as usize) * 64;
        let g = &mut self.buf_of::<u8>(0, V_NODES, at + std::mem::size_of::<Guess>())[at..];
        unsafe { &mut *(g.as_mut_ptr() as *mut Guess) }
    }
    fn new_guess(&self, i: u32) -> Option<&mut Guess> {
        let h = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
        let q = &mut self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        if q.news[7] == 0 {
            if h.guesses >= h.gmax {
                h.full |= 32768;
                return None;
            }
            q.news[7] = (h.nmid - i) * 4 + h.guesses * 11;
            h.guesses += 1;
        }
        Some(self.guess(i))
    }
    /// What the waves came to at a position: what it is likely to be worth, and the turns of each side's last mix.
    pub fn wave_plan(&self, i: u32) -> Option<(f32, [Vec<u32>; 2])> {
        let q = &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        if q.made == 0 {
            return None;
        }
        let l = [0, 1].map(|z| {
            let g = self.guess(i);
            let last = g.used[z][..q.n[z] as usize].iter().max().copied().unwrap_or(0);
            (0..q.n[z] as usize).filter(|k| g.used[z][*k] == last).map(|k| q.list[z] + g.on[z][k] as u32).map(|at| self.buf_of::<u32>(0, V_TURNS, at as usize + 1)[at as usize]).collect()
        });
        Some((self.est(i), l))
    }
    fn plan(&self, i: u32, z: usize) -> &mut [u32] {
        let at = (2 * i as usize + z) * PLAN;
        &mut self.buf_of::<u32>(0, V_FIELDS, at + PLAN)[at..]
    }
    /// The chances of side `z` at position `i` with `r` ticks to go, tick by tick: 15 x 15 tiles, how far off it can be, how likely it dashes.
    fn field(&self, i: u32, z: usize, r: u32) -> Vec<Vec<u16>> {
        let p = self.plan(i, z);
        let (at, power, far) = (p[0] as usize, p[1] >> 16, p[6]);
        let byte = |k: usize| p[k / 4] >> (8 * (k % 4)) & 255;
        (0..r as usize)
            .map(|k| {
                let mut l = vec![0; TILES];
                if at != 0 {
                    let (far, off) = self.told(at);
                    let (far, off) = ((far >> (4 * k) & 15) as usize, at + off[k] as usize);
                    let b = far.min(7);
                    let on = &self.buf_of::<u16>(0, V_FIELDS, off + (2 * b + 1) * (2 * b + 1))[off - 1..];
                    (l[225], l[226]) = (far as u16, on[0]);
                    for (t, v) in on[1..].iter().enumerate() {
                        l[(t / (2 * b + 1) + 7 - b) * 15 + t % (2 * b + 1) + 7 - b] = *v;
                    }
                    return l;
                }
                let hit = if power >> k & 1 != 0 { 65535 } else { 43690 };
                l[112] = hit;
                for d in (0..8).filter(|d| byte(8 + d) != 255 && byte(16 + d) <= k as u32) {
                    l[byte(8 + d) as usize] = hit;
                }
                l[225] = (far >> (4 * k) & 15) as u16;
                l
            })
            .collect()
    }
    /// (`WvTold`: how far off by tick, 4 bits each, and where the tiles of each tick begin)
    fn told(&self, at: usize) -> (u32, [u16; 8]) {
        let w = &self.buf_of::<u16>(0, V_FIELDS, at + TOLD)[at..];
        (w[2] as u32 | (w[3] as u32) << 16, w[4..12].try_into().unwrap())
    }
    /// What is in use, by ticks to go: positions, worked on, resting on one without shots, with kin; sides whose chances are but for one tile
    /// all nought; tiles that are not, in all; and in all cells and shots with cells of their own.
    pub fn wave_count(&self) -> String {
        let h = &self.buf_of::<Head>(0, HEAD, 1)[0];
        let nodes = self.buf_of::<Node>(0, V_NODES, h.nodes as usize);
        let from = h.lasts_at as usize + LAST * (h.nmax - h.nmid) as usize + 2 * TOLD;
        let mut sizes: Vec<_> = self.bytes().iter().copied().enumerate().filter(|b| b.1 > 20 << 20).map(|b| (b.1 >> 20, b.0)).collect();
        sizes.sort_by(|a, b| b.cmp(a));
        let (sides, mut l) = (h.nodes as usize * 2, [0usize; 4]);
        for (i, n) in nodes.iter().enumerate() {
            l[0] += (n.made != 0) as usize;
            for z in 0..2 {
                let p = self.plan(i as u32, z);
                l[1] += (p[0] != 0) as usize;
                l[2] += (p[1] & 1) as usize;
                l[3] += (n.made != 0 && p[0] != 0) as usize;
            }
        }
        format!("MB by buffer {} in all: {sizes:?}; nodes {} lasts {} cells {} strips {} extras {}; worked on {}, of {sides} sides {} have a plan ({} of those worked on), {} are to stay; MB for plans {} of {}; {} mixes of no numbers", self.bytes().iter().sum::<u64>() >> 20, h.nodes, h.lasts, h.cused, h.strips, h.xgiven, l[0], l[1], l[3], l[2], (h.heap as usize - from) >> 19, (h.heap_max as usize - from) >> 19, h.odd)
    }
    /// How much of what was worked out the answers rest on: from the bounds of the positions the waves began with down, the floors (and
    /// ceilings) that are needed, each no better than it has to be. By ticks to go: positions needed, of those by a mix of their own, by one
    /// that is the same without shots or but for the timers, and by nothing that was found; positions there are, and worked on.
    pub fn wave_proof(&self) -> String {
        let h = &self.buf_of::<Head>(0, HEAD, 1)[0];
        let n = h.nodes as usize;
        let nodes = self.buf_of::<Node>(0, V_NODES, n);
        let states = self.buf_of::<WvState>(0, V_STATES, n);
        let depth = h.depth as usize;
        let floor = |i: usize, z: usize| { let b = self.wave_bounds(i as u32); if z == 0 { b[0] } else { -b[1] } };
        // (ticks to go: from the tick of the one that led there)
        let mut r_of = vec![0u8; n];
        let mut need: Vec<[f32; 2]> = vec![[f32::NEG_INFINITY; 2]; n];
        let mut layers: Vec<Vec<(usize, usize)>> = vec![Vec::new(); depth + 1];
        for i in 0..h.roots as usize {
            r_of[i] = depth as u8;
            for z in 0..2 {
                need[i][z] = floor(i, z);
                layers[depth].push((i, z));
            }
        }
        let mut out = vec![[0usize; 5]; depth + 1];
        let mut both = vec![false; n];
        let mut made = 0;
        for r in (2..=depth).rev() {
            let mut at = 0;
            while at < layers[r].len() {
                let (i, z) = layers[r][at];
                at += 1;
                let (q, want) = (&nodes[i], need[i][z]);
                let first = if i < h.roots as usize { f32::NEG_INFINITY } else if z == 0 { q.first } else { -(q.first + q.wide) };
                if !both[i] {
                    both[i] = true;
                    out[r][0] += 1;
                }
                let own = self.guess(if q.made == 0 { 0 } else { i as u32 });
                if first >= want - 1e-3 {
                    out[r][3] += 1;
                    continue;
                }
                // its own mix
                let few = q.few[1 - z] as usize;
                let mut on: Vec<(f32, usize)> = Vec::new();
                for k in 0..BEST {
                    if q.odds[z][k] > 0 {
                        if let Some(g) = own.on[z][..q.n[z] as usize].iter().position(|t| *t == q.best[z][k]) {
                            on.push((q.odds[z][k] as f32 / 65535.0, self.buf_of::<[u32; 4]>(0, V_STRIPS, own.strip[z][g] as usize + 1)[own.strip[z][g] as usize][2] as usize));
                        }
                    }
                }
                let all: f32 = on.iter().map(|o| o.0).sum();
                let cells = self.buf_of::<Cell>(0, V_CELLS, h.cused as usize);
                let of = |c: &Cell| if c.child == u32::MAX { Some(if z == 0 { c.gain as f32 } else { -(c.gain as f32) }) } else if c.child >= 0xFFFF_FFFC { None } else { Some(floor(c.child as usize, z) + if z == 0 { c.gain as f32 } else { -(c.gain as f32) }) };
                let sums: Vec<f32> = (0..few).map(|k| on.iter().map(|(p, s)| of(&cells[s + k]).map_or(-1e6, |v| p * v)).sum::<f32>() / all.max(1e-6)).collect();
                if all > 0.97 && sums.iter().all(|v| *v >= want - 0.05) {
                    out[r][1] += 1;
                    let mut ask = |c: &Cell, slack: f32| {
                        let j = c.child as usize;
                        if c.child >= 0xFFFF_FFFC || j >= n {
                            return;
                        }
                        let v = floor(j, z) - slack;
                        r_of[j] = r as u8 - 1;
                        if need[j][z] == f32::NEG_INFINITY {
                            layers[r - 1].push((j, z));
                        }
                        need[j][z] = need[j][z].max(v);
                    };
                    for k in 0..few {
                        on.iter().for_each(|(_, s)| ask(&cells[s + k], (sums[k] - want).max(0.0)));
                    }
                    for k in 0..q.nx[1 - z] as usize {
                        if self.extra(q, 1 - z, k) >> 26 & 1 != 0 {
                            on.iter().for_each(|(_, s)| ask(&cells[s + few + k], 0.0));
                        }
                    }
                    continue;
                }
                // or what is known of another
                let mut by = None;
                if q.base != u32::MAX && floor(q.base as usize, z) >= want - 1e-3 {
                    by = Some(q.base as usize);
                }
                if by.is_none() && q.kin != u32::MAX {
                    let mut p = nodes[q.kin as usize].kin_first;
                    while p != 0 {
                        let o = p as usize - 1;
                        if o != i && floor(o, z) >= want - 1e-3 && need[o][z] != f32::NEG_INFINITY {
                            by = Some(o);
                            break;
                        }
                        if o != i && floor(o, z) >= want - 1e-3 {
                            by = Some(o);
                        }
                        p = nodes[o].kin_next;
                    }
                }
                let Some(o) = by else {
                    made += 1;
                    continue;
                };
                out[r][2] += 1;
                r_of[o] = r as u8;
                if need[o][z] == f32::NEG_INFINITY {
                    layers[r].push((o, z));
                }
                need[o][z] = need[o][z].max(want);
            }
        }
        // (all there are, by ticks to go: from the tick they are in)
        let begin = (0..h.roots as usize).map(|i| states[i].tick).collect::<Vec<_>>();
        let one = begin.iter().all(|t| *t == begin[0]);
        for (i, q) in nodes.iter().enumerate() {
            let r = if one { (depth as i32 - (states[i].tick - begin[0]) as i32) as usize } else { 0 };
            if r <= depth {
                out[r][4] += 1;
            }
            let _ = q;
        }
        format!("needed, by its own mix, by another, as it was, there are: {:?}; no way found for {made}; all {n}, worked on {}", out.iter().enumerate().skip(2).rev().collect::<Vec<_>>(), nodes.iter().filter(|q| q.made != 0).count())
    }
    /// Where what is known of a position can come from, to look at.
    pub fn wave_about(&self, i: u32) -> String {
        let q = |i: u32| &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        let n = q(i);
        let timers = |t: [u32; 2]| t.map(|t| [0, 5, 10, 15, 20].map(|b| t >> b & 31));
        let mut kin = Vec::new();
        if n.kin != u32::MAX {
            let mut p = q(n.kin).kin_first;
            while p != 0 {
                let o = q(p - 1);
                kin.push(format!("{} {:?} {:?} {:?}", p - 1, timers(o.timers), self.wave_bounds(p - 1), self.wave_state(p - 1).n_areas));
                p = o.kin_next;
            }
        }
        let on = [0, 1].map(|z| {
            self.field(i, z, 2).iter().map(|t| t.iter().enumerate().filter(|c| *c.1 > 0).map(|c| if c.0 < 225 { format!("{},{}:{:.4}", c.0 as i32 % 15 - 7, c.0 as i32 / 15 - 7, *c.1 as f32 / 43690.0) } else { format!("#{}:{}", c.0, c.1) }).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
        });
        let s = self.wave_state(i);
        let base = if n.base == u32::MAX { String::new() } else { self.wave_about(n.base) };
        format!("[{i} {:?} state {:?} pic {} made {} opened {} base {} timers {:?} odds {:?} fields {on:?} kin {kin:?}\n BASE {base}]", self.wave_bounds(i), s.f, s.pic, n.made, n.opened, n.base as i32, timers(n.timers), n.odds)
    }
    pub fn wave_key(&self, i: u32) -> u128 {
        let k = self.buf_of::<[u64; 2]>(0, V_KEYS, i as usize + 1)[i as usize];
        (k[0] as u128) << 64 | k[1] as u128
    }
    /// What is known of a position with `r` ticks to go (not of those the waves began with), if it is more than what holds for every plan.
    pub fn wave_known(&self, i: u32, r: u32) -> Option<Known> {
        let q = &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        let v = self.wave_bounds(i);
        let root = i < self.buf_of::<Head>(0, HEAD, 1)[0].roots;
        let first = if root { [-1000.0, 1000.0] } else { [q.first, q.first + q.wide] };
        let more = [v[0] > first[0] + 1e-3, v[1] < first[1] - 1e-3];
        if more == [false; 2] {
            return None;
        }
        let plans = [0, 1].map(|z| {
            more[z].then(|| Plan {
                turns: (0..BEST).filter(|k| q.odds[z][*k] > 0).map(|k| (self.buf_of::<u32>(0, V_TURNS, (q.list[z] + q.best[z][k] as u32) as usize + 1)[(q.list[z] + q.best[z][k] as u32) as usize], q.odds[z][k])).collect(),
                on: if root { Vec::new() } else {
                    self.field(i, z, r).iter().map(|t| (t[225].min(255) as u8, t[..227].iter().enumerate().filter(|c| c.0 != 225 && *c.1 > 0).map(|c| (c.0 as u8, (*c.1 as u32).div_ceil(257) as u8)).collect())).collect()
                },
            })
        });
        Some(Known { v, ests: self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize], plans, guess: self.wave_plan(i).map_or(Default::default(), |p| p.1) })
    }
    /// Puts what was found before to a new position with `r` ticks to go (its lists are there): what is better than what it has.
    pub fn wave_know(&mut self, i: u32, r: u32, k: &Known, places: &[Vec<(u16, u16)>; 2]) {
        let mut v = self.wave_bounds(i);
        for z in 0..2 {
            let Some(p) = &k.plans[z] else { continue };
            let root = i < self.buf_of::<Head>(0, HEAD, 1)[0].roots;
            if (p.on.len() != r as usize && !root) || (if z == 0 { k.v[0] <= v[0] } else { k.v[1] >= v[1] }) {
                continue;
            }
            if !root && self.plan(i, z)[1] & 1 == 0 {
                // (a new record: `fl_room`)
                let (mut far, mut off, mut n) = (0u32, [0u16; 8], TOLD);
                for (k, on) in p.on.iter().enumerate() {
                    let f = on.0.min(15) as u32;
                    far |= f << (4 * k);
                    off[k] = n as u16 + 1;
                    n += (2 * f.min(7) as usize + 1).pow(2) + 1;
                }
                n = (n + 1) & !1;
                let h = &mut self.buf_of::<Head>(0, HEAD, 1)[0];
                if h.heap as usize + n > h.heap_max as usize {
                    continue;
                }
                let at = h.heap as usize;
                h.heap += n as u32;
                let to = &mut self.buf_of::<u16>(0, V_FIELDS, at + n)[at..];
                to.fill(0);
                let floor = if z == 0 { k.v[0] } else { -k.v[1] }.to_bits();
                to[..4].copy_from_slice(&[floor as u16, (floor >> 16) as u16, far as u16, (far >> 16) as u16]);
                to[4..12].copy_from_slice(&off);
                to[12] = n as u16;
                for ((f, on), off) in p.on.iter().zip(&off) {
                    let b = (*f).min(7) as usize;
                    for (t, c) in on {
                        let (x, y) = (*t as usize % 15 + b, *t as usize / 15 + b);
                        match *t {
                            226 => to[*off as usize - 1] = *c as u16 * 257,
                            _ if x >= 7 && y >= 7 && x - 7 < 2 * b + 1 && y - 7 < 2 * b + 1 => to[*off as usize + (y - 7) * (2 * b + 1) + x - 7] = *c as u16 * 257,
                            _ => {}
                        }
                    }
                }
                self.plan(i, z)[0] = at as u32;
            }
            v[z] = k.v[z];
            let q = &mut self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
            q.odds[z] = [0; BEST];
            for (n, (t, p)) in places[z].iter().take(BEST).enumerate() {
                (q.best[z][n], q.odds[z][n]) = (*t, *p);
            }
        }
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, i as usize + 1)[i as usize] = v;
        self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = k.ests.map(|e| if e.abs() > 0.5 * UNTRIED { e } else { e.clamp(v[0], v[1]) });
    }
    /// The turns each side is to begin with at a position nobody has worked on.
    pub fn wave_guess(&mut self, i: u32, guess: &[Vec<u16>; 2]) {
        let was = (self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize], self.buf_of::<[u32; 4]>(0, V_ASKS, i as usize + 1)[i as usize][3]);
        self.wave_hint(i, 0.0, guess);
        self.buf_of::<[f32; 2]>(0, V_ESTS, i as usize + 1)[i as usize] = was.0;
        self.buf_of::<[u32; 4]>(0, V_ASKS, i as usize + 1)[i as usize][3] = was.1;
        // (and the mix known for it: those with something in the air begin with that)
        let q = &mut self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        if q.made == 0 {
            return;
        }
        let own = self.guess(i);
        for z in 0..2 {
            for (t, p) in q.best[z].iter().zip(q.odds[z]).filter(|b| b.1 > 0) {
                if let Some(k) = own.on[z][..q.n[z] as usize].iter().position(|o| o == t) {
                    own.mix[z][k] = p as f32 / 65535.0;
                }
            }
        }
    }
    pub fn wave_list(&self, at: u32, n: u16) -> Vec<u32> {
        self.buf_of::<u32>(0, V_TURNS, at as usize + n as usize)[at as usize..].to_vec()
    }
    /// For a look: what it is likely to be worth, turns in each guess, those new, those in the last mix, and turns there are.
    pub fn wave_look(&self, i: u32) -> (f32, [[usize; 4]; 2]) {
        let q = &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        let l = [0, 1].map(|z| {
            let own = self.guess(i);
            let n = q.n[z] as usize;
            let last = own.used[z][..n].iter().max().copied().unwrap_or(0);
            [n, q.fresh[z].count_ones() as usize, (0..n).filter(|k| own.used[z][*k] == last).count(), q.nt[z] as usize]
        });
        (self.est(i), l)
    }
    /// For a look: of the first position worked on in the last wave (a root), what the other side's shots do to each side's mix: the
    /// least it has against them, how many are under what it is to hold, and by less than 0.5 hp.
    pub fn wave_bites(&self) -> [(f32, u32, u32); 2] {
        let a = self.buf_of::<[u32; 8]>(0, V_AIMS, 2);
        [0, 1].map(|z| (f32::from_bits(a[z][0]), a[z][4], a[z][5]))
    }
    /// For a look: the first positions worked on in layer `r` in the last wave: number, bounds, what was asked, the guesses, the shots.
    pub fn wave_worked(&self, r: u32, most: usize) -> Vec<String> {
        let l = &self.buf_of::<Head>(0, HEAD, 1)[0].l[r as usize];
        let (from, n) = (l.act_from as usize, l.act.n as usize);
        let act = self.buf_of::<u32>(0, V_ACT, from + n);
        let a = self.buf_of::<[u32; 8]>(0, V_AIMS, 2 * (from + n));
        (from..from + n.min(most)).map(|k| {
            let q = &self.buf_of::<Node>(0, V_NODES, act[k] as usize + 1)[act[k] as usize];
            let bites = [0, 1].map(|z| (f32::from_bits(a[2 * k + z][0]), f32::from_bits(a[2 * k + z][1]), a[2 * k + z][4], a[2 * k + z][5]));
            format!("{r}: node {} {:?} asked {:?} made {} {:?} shots {:?} {:?} told {:?} in use {:?} duals {:?}", act[k], self.wave_bounds(act[k]), q.ab, q.made, self.wave_look(act[k]), q.nx, bites, [0, 1].map(|z| a[2 * k + z][3]), [0, 1].map(|z| { let w = q.now; let mut n = [0; 4]; for i in 0..q.nx[z] as usize { n[((w.wrapping_sub(self.extra(q, z, i) >> 16) & 255) as usize).min(3)] += 1; } n }), [0, 1].map(|z| (a[2 * k + z][6] & 0xFFFF, a[2 * k + z][6] >> 16, a[2 * k + z][7])))
        }).collect()
    }
    fn extra(&self, q: &Node, z: usize, i: usize) -> u32 {
        self.buf_of::<u32>(0, V_EXTRAS, q.xat[z] as usize + i + 1)[q.xat[z] as usize + i]
    }
    /// For a look: a position's mixes and extra shots, as turns.
    pub fn wave_node(&self, id: u32) -> String {
        let q = &self.buf_of::<Node>(0, V_NODES, id as usize + 1)[id as usize];
        let own = self.guess(id);
        let say = |t: u32| format!("{}{}{}", t & 31, ["-", "s", "b", "f", "g"][(t >> 5 & 7) as usize], if t >> 5 & 7 == 1 || t >> 5 & 7 == 3 { format!("({},{})", (t >> 8 & 255) as i32 - 64, (t >> 16 & 255) as i32 - 64) } else { String::new() });
        let turn = |z: usize, at: u32| self.buf_of::<u32>(0, V_TURNS, (q.list[z] + at) as usize + 1)[(q.list[z] + at) as usize];
        [0, 1].map(|z| format!("side {z}: mix {} | extra {}", (0..q.n[z] as usize).filter(|i| own.mix[z][*i] > 0.0).map(|i| format!("{:.3} {}", own.mix[z][i], say(turn(z, own.on[z][i] as u32)))).collect::<Vec<_>>().join(", "), (0..q.nx[z] as usize).map(|i| {
            let few = q.few[z] as u32;
            let on: Vec<String> = (0..q.n[1 - z] as usize).filter(|j| own.mix[1 - z][*j] > 0.0).map(|j| {
                let at = self.buf_of::<[u32; 4]>(0, V_STRIPS, own.strip[1 - z][j] as usize + 1)[own.strip[1 - z][j] as usize][2] + few + i as u32;
                let c = self.buf_of::<Cell>(0, V_CELLS, at as usize + 1)[at as usize];
                if c.child < 0xFFFF_FFF0 { format!("{} {:?} {:.3}", c.gain, self.wave_bounds(c.child), self.est(c.child)) } else { format!("{:x} {}", c.child, c.gain) }
            }).collect();
            format!("{} [{}] need {} full {}", say(turn(z, self.extra(q, z, i) & 0xFFFF)), on.join("; "), self.extra(q, z, i) >> 24 & 1, self.extra(q, z, i) >> 25 & 1)
        }).collect::<Vec<_>>().join("\n     "))).join("\n")
    }
    /// And every guessed turn against each of the other side's: what a cell is worth, to us.
    pub fn wave_table(&self, id: u32) -> String {
        let q = &self.buf_of::<Node>(0, V_NODES, id as usize + 1)[id as usize];
        let own = self.guess(id);
        let say = |t: u32| format!("{}{}{}", t & 31, ["-", "s", "b", "f", "g"][(t >> 5 & 7) as usize], if t >> 5 & 7 == 1 || t >> 5 & 7 == 3 { format!("({},{})", (t >> 8 & 255) as i32 - 64, (t >> 16 & 255) as i32 - 64) } else { String::new() });
        let turn = |z: usize, at: u32| self.buf_of::<u32>(0, V_TURNS, (q.list[z] + at) as usize + 1)[(q.list[z] + at) as usize];
        let mut out = format!("made {} asked [{}, {}] hope {:?}\n", q.made, q.ab[0], q.ab[1], q.hope);
        for z in 0..2 {
            for i in 0..q.n[z] as usize {
                out += &format!("side {z} {} mix {:.3} fresh {}:", say(turn(z, own.on[z][i] as u32)), own.mix[z][i], q.fresh[z] >> i & 1);
                if own.strip[z][i] < 0xFFFF_FFF0 && q.fresh[z] >> i & 1 == 0 {
                    let at = self.buf_of::<[u32; 4]>(0, V_STRIPS, own.strip[z][i] as usize + 1)[own.strip[z][i] as usize][2];
                    for k in 0..(q.few[1 - z] + q.xdone[1 - z]) as u32 {
                        let c = self.buf_of::<Cell>(0, V_CELLS, (at + k) as usize + 1)[(at + k) as usize];
                        out += &format!(" {}", say(turn(1 - z, c.turn as u32)));
                        if c.child < 0xFFFF_FFF0 {
                            let v = self.wave_bounds(c.child);
                            let g = c.gain as f32;
                            let e = self.buf_of::<[f32; 2]>(0, V_ESTS, c.child as usize + 1)[c.child as usize];
                            out += &format!("=#{}[{:.3},{:.3},{:.3},{:.3}]", c.child, v[0] + g, e[0].clamp(v[0], v[1]) + g, e[1].clamp(v[0], v[1]) + g, v[1] + g);
                        } else if c.child == u32::MAX {
                            out += &format!("={}", c.gain);
                        } else {
                            out += "=?";
                        }
                    }
                }
                out += "\n";
            }
        }
        out
    }
    /// Turns from place `at` on.
    pub fn wave_turns(&mut self, at: u32, l: &[u32]) {
        let to = at as usize + l.len();
        self.buf_of::<u32>(0, V_TURNS, to)[at as usize..].copy_from_slice(l);
    }
}
