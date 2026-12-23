//! Lessons from games in which each fighter saw only its own view (`ownplay`).
//!
//! A record is one fighter's side of one tick: the position AS THAT FIGHTER BELIEVED IT, whole
//! (the state its tracker held, with the unseen opponent set down on the fighter's likeliest
//! guess), its own search's shares and value, and later the result. Nothing is taken from the
//! true game but the result, so nothing a fighter did not know can reach the network: the inputs
//! and the list of turns are both made from the believed position alone.
//!
//! File: games one after another. All whole numbers are LEB128, signed ones zigzag; f32 little
//! endian. It reads the same on every machine.
//!   game:   "OWN1", map name (length, bytes), id, seed, result (1 fighter 0 won, -1, 0), records
//!   record: see `Rec::write`

use crate::pvnet::{Sample, CLASSES};
use crate::state::*;

/// The search decided with the opponent in sight.
pub const SEEN: u8 = 1;
/// The search decided over guesses at the opponent out of sight.
pub const UNSEEN: u8 = 2;
/// A stored exact answer was played (teaches no shares).
pub const STORED: u8 = 3;
/// The fighter could not act: nothing decided (teaches the score only).
pub const NO_TURN: u8 = 0;
/// Before the board a game began on (`ownplay`, starts): no lesson, only for `Game::with_since`.
pub const BEFORE: u8 = 4;

#[derive(Clone)]
pub struct Rec {
    pub tick: i32,
    /// the fighter whose knowledge this is (0 or 1)
    pub me: u8,
    pub kind: u8,
    /// when and where this fighter last saw the other; None: not yet
    pub last_seen: Option<(i32, [i32; 2])>,
    /// its own search's value of the position for fighter 0
    pub q: Option<f32>,
    /// its own search's earned shares by kind of turn, out of 255
    pub pol: [u8; CLASSES],
    /// the kinds of turn its search had on offer, over all its guesses
    pub offer: [bool; CLASSES],
    /// the position as this fighter believed it
    pub s: State,
}

#[derive(Clone)]
pub struct Game {
    pub map: String,
    pub id: u64,
    pub seed: i64,
    pub z: i8,
    pub recs: Vec<Rec>,
}

fn pu(o: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        o.push(v as u8 | 128);
        v >>= 7;
    }
    o.push(v as u8);
}
fn pi(o: &mut Vec<u8>, v: i32) {
    let v = v as i64;
    pu(o, ((v << 1) ^ (v >> 63)) as u64);
}

struct In<'a>(&'a [u8]);
impl In<'_> {
    fn b(&mut self) -> Option<u8> {
        let (a, r) = self.0.split_first()?;
        self.0 = r;
        Some(*a)
    }
    fn u(&mut self) -> Option<u64> {
        let (mut v, mut k) = (0u64, 0);
        loop {
            let b = self.b()?;
            v |= ((b & 127) as u64) << k;
            if b < 128 {
                return Some(v);
            }
            k += 7;
            if k > 63 {
                return None;
            }
        }
    }
    fn i(&mut self) -> Option<i32> {
        let v = self.u()?;
        Some(((v >> 1) as i64 ^ -((v & 1) as i64)) as i32)
    }
    fn many<const N: usize>(&mut self) -> Option<[i32; N]> {
        let mut v = [0; N];
        for x in v.iter_mut() {
            *x = self.i()?;
        }
        Some(v)
    }
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, r) = self.0.split_at(n);
        self.0 = r;
        Some(a)
    }
}

const FSTATES: [FState; 5] = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead];

fn put_state(o: &mut Vec<u8>, s: &State) {
    pi(o, s.tick);
    for f in &s.fighters {
        o.push(FSTATES.iter().position(|x| *x == f.state).unwrap() as u8 | (f.invulnerable as u8) << 3 | (f.alive as u8) << 4 | ((f.power_until != NO_BUFF) as u8) << 5);
        for v in [f.pos[0], f.pos[1], f.hp, f.state_end, f.cd_move, f.cd_dash, f.cd_shout, f.ticks_outside, f.damage_dealt] {
            pi(o, v);
        }
        for v in f.cd_attack {
            pi(o, v);
        }
        if f.power_until != NO_BUFF {
            pi(o, f.power_until);
        }
    }
    o.push(s.n_projectiles);
    for p in s.projectiles() {
        pu(o, p.id as u64);
        o.push(p.owner);
        o.push(p.attack);
        for v in [p.origin[0], p.origin[1], p.target[0], p.target[1], p.traveled, p.max_travel, p.pos[0], p.pos[1], p.exact_pos[0], p.exact_pos[1], p.speed, p.damage, p.bounces_left] {
            pi(o, v);
        }
    }
    o.push(s.n_areas);
    for a in s.areas() {
        pu(o, a.id as u64);
        o.push(a.owner);
        o.push(a.attack);
        for v in [a.pos[0], a.pos[1], a.origin[0], a.origin[1], a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow] {
            pi(o, v);
        }
    }
    for p in &s.pads {
        o.push(p.available as u8);
        pi(o, p.respawn_tick);
    }
    pu(o, s.next_projectile_id as u64);
    pi(o, s.zone_radius);
}

fn get_state(r: &mut In, seed: i64) -> Option<State> {
    let fighter = Fighter { pos: [0, 0], hp: 0, state: FState::Idle, state_end: 0, cd_move: 0, cd_dash: 0, cd_shout: 0, cd_attack: [0; crate::rules::MAX_ATTACKS], ticks_outside: 0, invulnerable: false, alive: true, damage_dealt: 0, power_until: NO_BUFF };
    let mut s = State {
        tick: r.i()?,
        fighters: [fighter; 2],
        projectiles: [EMPTY_PROJECTILE; MAX_PROJECTILES],
        n_projectiles: 0,
        areas: [EMPTY_AREA; MAX_AREAS],
        n_areas: 0,
        pads: [Pad { available: false, respawn_tick: 0 }; crate::map::MAX_PADS],
        next_projectile_id: 0,
        zone_radius: 0,
        result: None,
        seed,
        rng: 0,
        since: Since::NOBODY,
    };
    for f in s.fighters.iter_mut() {
        let b = r.b()?;
        f.state = *FSTATES.get((b & 7) as usize)?;
        (f.invulnerable, f.alive) = (b & 8 != 0, b & 16 != 0);
        let v: [i32; 9] = r.many()?;
        f.pos = [v[0], v[1]];
        [f.hp, f.state_end, f.cd_move, f.cd_dash, f.cd_shout, f.ticks_outside, f.damage_dealt] = [v[2], v[3], v[4], v[5], v[6], v[7], v[8]];
        f.cd_attack = r.many()?;
        if b & 32 != 0 {
            f.power_until = r.i()?;
        }
    }
    s.n_projectiles = r.b()?;
    for k in 0..s.n_projectiles as usize {
        let p = s.projectiles.get_mut(k)?;
        (p.id, p.owner, p.attack) = (r.u()? as u32, r.b()?, r.b()?);
        let v: [i32; 13] = r.many()?;
        (p.origin, p.target, p.traveled, p.max_travel) = ([v[0], v[1]], [v[2], v[3]], v[4], v[5]);
        (p.pos, p.exact_pos, p.speed, p.damage, p.bounces_left) = ([v[6], v[7]], [v[8], v[9]], v[10], v[11], v[12]);
    }
    s.n_areas = r.b()?;
    for k in 0..s.n_areas as usize {
        let a = s.areas.get_mut(k)?;
        (a.id, a.owner, a.attack) = (r.u()? as u32, r.b()?, r.b()?);
        let v: [i32; 9] = r.many()?;
        (a.pos, a.origin) = ([v[0], v[1]], [v[2], v[3]]);
        [a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow] = [v[4], v[5], v[6], v[7], v[8]];
    }
    for p in s.pads.iter_mut() {
        (p.available, p.respawn_tick) = (r.b()? != 0, r.i()?);
    }
    s.next_projectile_id = r.u()? as u32;
    s.zone_radius = r.i()?;
    Some(s)
}

/// The position as a file holds it: the seed and the two counters no input reads are blank.
pub fn plain(s: &State) -> State {
    let mut o = Vec::new();
    put_state(&mut o, s);
    State { since: s.since, ..get_state(&mut In(&o), 0).expect("a position that does not read back") }
}

impl Rec {
    /// me + kind * 4 + (q there) * 32 + (seen before) * 64; q; last seen tick, x, y; the kinds on
    /// offer (9 bytes, bit c % 8 of byte c / 8); the kinds with a share (9 bytes) and each one's
    /// share; the position.
    fn write(&self, o: &mut Vec<u8>) {
        o.push(self.me | self.kind << 2 | (self.q.is_some() as u8) << 5 | (self.last_seen.is_some() as u8) << 6);
        if let Some(q) = self.q {
            o.extend(q.to_le_bytes());
        }
        if let Some((t, p)) = self.last_seen {
            pi(o, t);
            pi(o, p[0]);
            pi(o, p[1]);
        }
        let bits = |on: &dyn Fn(usize) -> bool| {
            let mut b = [0u8; CLASSES.div_ceil(8)];
            (0..CLASSES).filter(|c| on(*c)).for_each(|c| b[c / 8] |= 1 << (c % 8));
            b
        };
        o.extend(bits(&|c| self.offer[c]));
        o.extend(bits(&|c| self.pol[c] > 0));
        o.extend(self.pol.iter().filter(|v| **v > 0));
        put_state(o, &self.s);
    }
    fn read(r: &mut In, seed: i64) -> Option<Rec> {
        let b = r.b()?;
        let q = if b & 32 != 0 { Some(f32::from_le_bytes(r.take(4)?.try_into().ok()?)) } else { None };
        let last_seen = if b & 64 != 0 { Some((r.i()?, [r.i()?, r.i()?])) } else { None };
        let n = CLASSES.div_ceil(8);
        let on: Vec<u8> = r.take(n)?.to_vec();
        let has: Vec<u8> = r.take(n)?.to_vec();
        let (mut pol, mut offer) = ([0u8; CLASSES], [false; CLASSES]);
        for c in 0..CLASSES {
            offer[c] = on[c / 8] >> (c % 8) & 1 == 1;
            if has[c / 8] >> (c % 8) & 1 == 1 {
                pol[c] = r.b()?;
            }
        }
        let s = get_state(r, seed)?;
        Some(Rec { tick: s.tick, me: b & 3, kind: b >> 2 & 7, last_seen, q, pol, offer, s })
    }

    /// The lesson: the believed position, this fighter's shares (the other's are empty: it did
    /// not decide from here), this fighter's own value, the result.
    pub fn sample(&self, z: i8) -> Sample {
        let mut pol = [[0u8; CLASSES]; 2];
        pol[self.me as usize] = self.pol;
        Sample { s: self.s, pol, q: self.q.unwrap_or(0.0), has_q: self.q.is_some(), z, known: None }
    }
}

impl Game {
    pub fn write(&self, o: &mut Vec<u8>) {
        o.extend(b"OWN1");
        pu(o, self.map.len() as u64);
        o.extend(self.map.as_bytes());
        pu(o, self.id);
        pu(o, self.seed as u64);
        pi(o, self.z as i32);
        pu(o, self.recs.len() as u64);
        self.recs.iter().for_each(|r| r.write(o));
    }
    /// Gives every lesson what its side had not looked at for how long (`State::since`). No file holds it: it follows from
    /// where the side stood, tick by tick, and from when it saw the other.
    pub fn with_since(&mut self, e: &crate::Engine) {
        let mut k = [Since::new(0), Since::new(1)];
        for r in &mut self.recs {
            let k = &mut k[r.me as usize];
            k.look(&e.rules, &e.map, r.tick, r.s.fighters[r.me as usize].pos, None);
            k.other = r.last_seen.map_or(-1, |s| s.0 as i16);
            r.s.since = *k;
        }
    }
    /// Every whole game of a file (a game cut off at the end is left out).
    pub fn read_all(b: &[u8]) -> Vec<Game> {
        let mut r = In(b);
        let mut out = Vec::new();
        while let Some(g) = Game::read(&mut r) {
            out.push(g);
        }
        out
    }
    fn read(r: &mut In) -> Option<Game> {
        if r.take(4)? != b"OWN1" {
            return None;
        }
        let n = r.u()? as usize;
        let map = String::from_utf8(r.take(n)?.to_vec()).ok()?;
        let (id, seed, z, n) = (r.u()?, r.u()? as i64, r.i()? as i8, r.u()? as usize);
        let recs = (0..n).map(|_| Rec::read(r, 0)).collect::<Option<Vec<_>>>()?;
        Some(Game { map, id, seed, z, recs })
    }
}
