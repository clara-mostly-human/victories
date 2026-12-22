//! Whole games on the GPU, all of a batch of positions together, in waves (`wave.metal`): every
//! position met is kept once with a floor and a ceiling of its worth and a guess of the turns each
//! side needs there; one wave asks from the top down to the last tick and brings the answers up.
//! The CPU puts the positions there, starts waves and reads what they are worth.

use crate::last::{as_told, kernel, LastGpu};
use crate::trio::places;
use crate::*;

const V_STATES: i32 = 96;
const V_NODES: i32 = 97;
const V_BOUNDS: i32 = 98;
const V_ASKS: i32 = 99;
const V_KEYS: i32 = 100;
const V_TABLE: i32 = 101;
const V_STRIPS: i32 = 102;
const V_CELLS: i32 = 103;
const V_WORK: i32 = 104;
const V_MISSES: i32 = 105;
const V_BORN: i32 = 106;
const V_ASKED: i32 = 107;
const V_ACT: i32 = 108;
/// a layer's number, one buffer each
const V_LAYER: i32 = 112;
const HEAD: i32 = 26;
/// shots in the air a position has room for (TP in that build of the programs), turns there are
pub const SHOTS: usize = 8;
pub const TURNS: usize = 68;
const GUESS: usize = 16;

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
    f: [WvF; 2],
    p: [WvP; SHOTS],
    a: [WvA; GA],
    respawn: [i16; MAX_PADS],
}
const _: () = assert!(std::mem::size_of::<WvState>() == 102 + 12 * SHOTS);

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
            *o = WvP { d: [short(p.target[0] - p.origin[0])?, short(p.target[1] - p.origin[1])?], o: [small(p.origin[0])?, small(p.origin[1])?], p: [small(p.pos[0])?, small(p.pos[1])?], k: u8::try_from(p.traveled / leg).ok()?, bounces: u8::try_from(p.bounces_left).ok()?, owner: p.owner, attack: p.attack };
        }
        for (a, o) in s.areas().iter().zip(&mut w.a) {
            *o = WvA { launched: short(a.launched_tick)?, explodes: short(a.explodes_tick)?, p: [small(a.pos[0])?, small(a.pos[1])?], o: [small(a.origin[0])?, small(a.origin[1])?], owner: a.owner, attack: a.attack };
        }
        for k in 0..MAX_PADS {
            w.pads |= (s.pads[k].available as u8) << k;
            w.respawn[k] = short(s.pads[k].respawn_tick)?;
        }
        Some(w)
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
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct Node {
    ab: [f32; 2],
    strip: [[u32; GUESS]; 2],
    legal: [[u32; 3]; 2],
    n: [u16; 2],
    fresh: [u16; 2],
    on: [[u8; GUESS]; 2],
    used: [[u8; GUESS]; 2],
    made: u32,
}
const _: () = assert!(std::mem::size_of::<Node>() == 236);

/// A new position of the layer that was last played: its number, the one it comes from, the turns
/// that lead to it (as this file numbers them: `turn`), its key and the gain of that tick.
#[derive(Clone, Copy, Debug)]
pub struct Born {
    pub node: u32,
    pub from: u32,
    pub turns: [u8; 2],
    pub key: u128,
    pub gain: i16,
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
    /// guessed turns, each with a cell for every turn of the other side
    pub strips: usize,
    /// positions asked for in a layer of a wave; cells played in one; new positions met in one
    pub asked: usize,
    pub cells: usize,
    pub misses: usize,
}
impl Room {
    pub fn bytes(&self) -> usize {
        let all = self.nodes + self.lasts;
        all * (std::mem::size_of::<WvState>() + 8 + 16) + self.nodes * (236 + 16) + 4 * (2 * all).next_power_of_two() + self.strips * (8 + 8 * TURNS) + self.asked * 17 * 8 + self.cells * 4 + self.misses * 36
    }
}

/// Turn `t` as this file numbers them, of a fighter at whose other one stands at `at`.
pub fn turn(e: &Engine, t: u8, at: [i32; 2]) -> RawTurn {
    let (b, k) = (t >> 2, t & 3);
    let find = |f: &dyn Fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).map(|a| a as u8);
    let attack = match k {
        1 => find(&|k| matches!(k, AttackKind::Projectile { .. })).map(|attack| AttackIn::Named { attack, target: TargetIn::Tile(at) }),
        2 => find(&|k| matches!(k, AttackKind::Burst { .. })).map(|attack| AttackIn::Named { attack, target: TargetIn::Missing }),
        3 => find(&|k| matches!(k, AttackKind::Area { .. })).map(|attack| AttackIn::Named { attack, target: TargetIn::Tile(at) }),
        _ => None,
    };
    RawTurn { mv: if (1..=8).contains(&b) { DirIn::Dir(b - 1) } else { DirIn::None }, dash: if b >= 9 { DirIn::Dir(b - 9) } else { DirIn::None }, attack: attack.unwrap_or(AttackIn::None), ..RawTurn::IDLE }
}

impl LastGpu {
    /// Makes room and puts the positions there, all with `depth` ticks to go.
    pub fn wave_open(&mut self, room: Room, all: &[(WvState, u128)], depth: u32, eps: f32) {
        let n = room.nodes + room.lasts;
        self.buf_of::<WvState>(0, V_STATES, n);
        self.buf_of::<Node>(0, V_NODES, room.nodes);
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, n);
        self.buf_of::<[u32; 4]>(0, V_ASKS, room.nodes);
        self.buf_of::<[u64; 2]>(0, V_KEYS, n);
        let slots = (2 * n).next_power_of_two();
        let table = self.buf_of::<u32>(0, V_TABLE, slots);
        table.fill(0);
        self.buf_of::<[u32; 2]>(0, V_STRIPS, room.strips);
        self.buf_of::<[u32; 2]>(0, V_CELLS, room.strips * TURNS);
        self.buf_of::<u32>(0, V_WORK, room.cells);
        self.buf_of::<[u64; 4]>(0, V_MISSES, room.misses);
        self.buf_of::<u32>(0, V_BORN, room.misses);
        self.buf_of::<u32>(0, V_ASKED, room.asked * 17);
        self.buf_of::<u32>(0, V_ACT, room.asked * 17);
        for r in 0..16 {
            self.buf_of::<u32>(0, V_LAYER + r, 4)[0] = r as u32;
        }
        for (i, (s, k)) in all.iter().enumerate() {
            self.buf_of::<WvState>(0, V_STATES, n)[i] = *s;
            self.buf_of::<Node>(0, V_NODES, room.nodes)[i] = Node::default();
            self.buf_of::<[f32; 2]>(0, V_BOUNDS, n)[i] = [-1000.0, 1000.0];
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
            smax: room.strips as u32,
            mmax: room.misses as u32,
            roots: all.len() as u32,
            depth,
            eps,
            ..Default::default()
        };
    }

    fn wave_places(&self, r: u32) -> Vec<u32> {
        places(&[(4, V_STATES), (6, V_NODES), (7, V_BOUNDS), (8, V_ASKS), (9, V_KEYS), (10, V_TABLE), (11, V_STRIPS), (12, V_CELLS), (13, V_WORK), (14, V_MISSES), (15, V_BORN), (16, V_ASKED), (17, V_ACT), (25, V_LAYER + r as i32)])
    }
    /// The kernels of a wave, by part: a new wave begins; down through layer `r` up to its new
    /// positions; what they ask of the layer after; and up through it.
    pub fn wave_reset(&self) -> Vec<u32> {
        let mut l = self.wave_places(0);
        l.extend([kernel("wave_reset%"), 1]);
        l
    }
    pub fn wave_down(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        // (a `Layer`'s counts: asked, act, cells, miss, born; the groups are the second word of each)
        let told = |k: u32| as_told(80 * r + 16 * k + 4);
        l.extend([kernel("wave_begin%"), told(0), kernel("wave_play%"), told(2), kernel("wave_same%"), told(3), kernel("wave_born%"), told(4), kernel("wave_link%"), told(3)]);
        l
    }
    pub fn wave_ask(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([kernel("wave_ask%"), as_told(80 * r + 16 + 4)]);
        l
    }
    pub fn wave_up(&self, r: u32) -> Vec<u32> {
        let mut l = self.wave_places(r);
        l.extend([kernel("wave_worth%"), as_told(80 * r + 16 + 4)]);
        l
    }
    /// Has the GPU run these, and waits: its time in ms.
    pub fn wave_run(&mut self, l: &[u32]) -> Result<f64, String> {
        self.commit(0, l)?;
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
        [l.asked.n, l.act.n, l.cells.n, l.miss.n, l.born.n]
    }
    pub fn wave_bounds(&self, i: u32) -> [f32; 2] {
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, i as usize + 1)[i as usize]
    }
    pub fn wave_set(&mut self, i: u32, v: [f32; 2]) {
        self.buf_of::<[f32; 2]>(0, V_BOUNDS, i as usize + 1)[i as usize] = v;
    }
    pub fn wave_state(&self, i: u32) -> WvState {
        self.buf_of::<WvState>(0, V_STATES, i as usize + 1)[i as usize]
    }
    /// The new positions of layer `r`, when it is the last that was played.
    pub fn wave_born(&self, r: u32) -> Vec<Born> {
        let n = self.wave_layer(r)[4] as usize;
        let born = self.buf_of::<u32>(0, V_BORN, n);
        born.iter()
            .map(|m| {
                let m = self.buf_of::<[u64; 4]>(0, V_MISSES, *m as usize + 1)[*m as usize];
                let (cell, node) = (m[2] as u32, m[3] as u32);
                let (strip, t) = (cell as usize / TURNS, (cell as usize % TURNS) as u8);
                let of = self.buf_of::<[u32; 2]>(0, V_STRIPS, strip + 1)[strip];
                let gain = self.buf_of::<[u32; 2]>(0, V_CELLS, cell as usize + 1)[cell as usize][1] as i16;
                let mine = (of[1] & 255) as u8;
                Born { node, from: of[0], turns: if of[1] >> 8 == 0 { [mine, t] } else { [t, mine] }, key: (m[0] as u128) << 64 | m[1] as u128, gain }
            })
            .collect()
    }
    /// The turns each side can make at a position that was worked on (`turn`s).
    pub fn wave_legal(&self, i: u32) -> Option<[Vec<u8>; 2]> {
        let q = &self.buf_of::<Node>(0, V_NODES, i as usize + 1)[i as usize];
        (q.made != 0).then(|| q.legal.map(|m| (0..TURNS as u8).filter(|t| m[*t as usize / 32] >> (t % 32) & 1 == 1).collect()))
    }
}
