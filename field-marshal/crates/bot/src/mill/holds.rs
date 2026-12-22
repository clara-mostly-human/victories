//! What is known of one position, used in others.
//!
//! "One side gets no more than so much" is shown by a way for the other to play. The same way shows it in every
//! position where both stand on the same tiles and the side held down is no better off: its weapons, steps and dashes
//! ready no sooner, the other's no later, no more of its own in the air on the tiles that way leads over, and no less
//! of the other's. (`Hold` in grow3.rs is the same for the CPU solver, and there it leaves 2.6 times fewer games at
//! six ticks.)
//!
//! The tiles are those of `whys.rs`: they hold as long as the side has only moves. A side that can still fire in the
//! time must have nothing in the air that the other can meet and that was not there.

use super::deep::Seen;
use super::whys::On;
use super::*;
use crate::window::Window;
use victris_engine::state::FState;

type P = [i32; 2];

/// A shot in the air: what it takes, and the ticks and tiles it crosses.
struct Fly {
    hurts: i32,
    on: Vec<(u8, P)>,
}

/// A position as `Hold`s are held against it. All by side: 0 is the seat its worth is for.
pub(super) struct Stand {
    /// where both are, and all else that has to be the same
    id: u128,
    /// how long it need not wait for each thing, and how long the other has to: no number may be larger than the
    /// `Hold`'s
    wait: [[u8; 16]; 2],
    air: [Vec<Fly>; 2],
    /// all it has in the air, and what of it can meet the other
    all: [Vec<u64>; 2],
    meets: [Vec<u64>; 2],
    /// can it lose all it has, can it get to a health pad, can it still fire
    dies: [bool; 2],
    heals: [bool; 2],
    fires: [bool; 2],
}

/// This side gets no more than `v`.
struct Hold {
    v: f64,
    wait: [u8; 16],
    on: On,
    /// what it has in the air on the tiles, and all of it that can meet the other
    against: Vec<u64>,
    meets: Vec<u64>,
    /// what the other has in the air that can meet it
    with: Vec<u64>,
    /// can the other die of it
    dies: bool,
}

#[derive(Default)]
pub(super) struct Holds {
    of: HashMap<u128, Vec<Hold>>,
    n: usize,
}

/// As many are kept; then all go.
const KEPT: usize = 1 << 20;

fn stir(h: &mut u128, v: u64) {
    *h = (*h ^ v as u128).wrapping_mul(0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645);
    *h ^= *h >> 67;
}
fn add(h: u64, k: u8, t: P) -> u64 {
    (h ^ ((t[1] as u64) << 8 | t[0] as u64 | (k as u64 + 1) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)
}
fn done(h: u64, hurts: i32) -> u64 {
    (h ^ hurts as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ h >> 31
}
/// How many of `a` are not in `b` (both in order).
fn beyond(a: &[u64], b: &[u64]) -> usize {
    let mut at = 0;
    a.iter()
        .filter(|x| {
            while at < b.len() && b[at] < **x {
                at += 1;
            }
            let there = at < b.len() && b[at] == **x;
            at += there as usize;
            !there
        })
        .count()
}

impl Fly {
    /// A number for all it does, and for what it does on the tiles (0: nothing).
    fn all(&self) -> u64 {
        done(self.on.iter().fold(0, |h, (k, t)| add(h, *k, *t)), self.hurts)
    }
    fn on(&self, on: &On) -> u64 {
        let h = self.on.iter().filter(|(k, t)| on[*k as usize] >> ((t[1] & 7) << 3 | (t[0] & 7)) & 1 != 0).fold(0, |h, (k, t)| add(h, *k, *t));
        if h == 0 { 0 } else { done(h, self.hurts) | 1 }
    }
}

impl Stand {
    fn against(&self, z: usize, on: &On) -> Vec<u64> {
        let mut all: Vec<u64> = self.air[z].iter().map(|f| f.on(on)).filter(|h| *h != 0).collect();
        all.sort_unstable();
        all
    }
    fn key(&self, z: usize) -> u128 {
        self.id ^ (z as u128 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835)
    }
}

impl Mill<'_> {
    pub(super) fn stand(&self, (e, w, x, s): &Seen, r: u32) -> Stand {
        let (d, seats) = (r as i32, [*x, 1 - *x]);
        let win: &Window = &self.worlds.iter().find(|p| p.w == Some(*w)).unwrap().win;
        let look = win.look(s, r);
        let mut h = 0x243F_6A88_85A3_08D3_1319_8A2E_0370_7344;
        stir(&mut h, r as u64 | (*w as u64) << 8 | (*x as u64) << 40 | (s.tick as u64) << 41);
        stir(&mut h, s.zone_radius as u64);
        let mut wait = [[0u8; 16]; 2];
        let pads = seats.map(|i| (self.h.pads)(e, s, i, r));
        let dies = [0, 1].map(|z| (self.h.hit)(e, s, seats[1 - z], r).is_none());
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        for z in 0..2 {
            let f = &s.fighters[seats[z]];
            let hp = if dies[z] || pads[z] > 0 && f.hp + pads[z] * heal > e.rules.max_hp { f.hp + 1 } else { 0 };
            let power = if f.power_until == victris_engine::state::NO_BUFF { 0 } else { (f.power_until - s.tick).clamp(-1, d) + 2 };
            let busy = if f.state == FState::Idle { 0 } else { (f.state as u64 + 1) << 32 | (f.state_end - s.tick + 1) as u32 as u64 };
            stir(&mut h, f.pos[0] as u64 | (f.pos[1] as u64) << 8 | (hp as u64) << 16 | (power as u64) << 32 | (f.alive as u64) << 48 | (f.invulnerable as u64) << 49);
            stir(&mut h, busy);
            stir(&mut h, f.ticks_outside as u64);
            for (n, v) in [f.cd_move, f.cd_dash].iter().chain(&f.cd_attack[..e.rules.attacks.len()]).enumerate() {
                let v = (*v).clamp(0, d);
                wait[z][n] = (d - v) as u8;
                wait[1 - z][n + 8] = v as u8;
            }
        }
        for p in &s.pads {
            stir(&mut h, if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(0, d + 1) as u64 + 1 });
        }
        // (frost has to be the same)
        for a in s.areas() {
            stir(&mut h, a.owner as u64 | (a.pos[0] as u64) << 8 | (a.pos[1] as u64) << 16 | (a.radius as u64) << 24 | (a.slow as u64) << 32 | (a.damage as u64) << 40);
            stir(&mut h, (a.explodes_tick - s.tick).clamp(0, d) as u64);
        }
        let fires = [0, 1].map(|z| e.rules.attacks.iter().zip(&s.fighters[seats[z]].cd_attack).any(|(a, v)| matches!(a.kind, AttackKind::Projectile { .. }) && *v < d));
        let air = [0, 1].map(|z| {
            let of = |p: &victris_engine::state::Projectile| {
                let mut on = Vec::with_capacity(16);
                win.flight(p, d, |k, t| on.push((k as u8, t)));
                Fly { hurts: p.damage, on }
            };
            s.projectiles().iter().filter(|p| p.owner as usize == seats[z]).map(of).collect::<Vec<_>>()
        });
        let list = |z: usize, near: bool| {
            let you = s.fighters[seats[1 - z]].pos;
            let meets = |f: &&Fly| !near || f.on.iter().any(|(k, t)| (t[0] - you[0]).abs().max((t[1] - you[1]).abs()) <= Window::reach(&look, seats[1 - z], *k as usize + 1));
            let mut l: Vec<u64> = air[z].iter().filter(meets).map(|f| f.all()).collect();
            l.sort_unstable();
            l
        };
        let (all, meets) = ([0, 1].map(|z| list(z, false)), [0, 1].map(|z| list(z, true)));
        Stand { id: h, wait, air, all, meets, dies, heals: pads.map(|n| n > 0), fires }
    }

    /// The least that side `z` is known to be held to, and the tiles that rests on. (`more`: as many shots as it can
    /// have fired in the solve: the room left where tiles are left out is for no more hits than that.)
    fn held_to(&self, q: &Stand, z: usize, more: usize) -> Option<(f64, On)> {
        let o = 1 - z;
        let mut best: Option<&Hold> = None;
        for l in self.holds.of.get(&q.key(z))? {
            if best.is_some_and(|b| b.v <= l.v) || !q.wait[z].iter().zip(&l.wait).fold(true, |y, (n, h)| y & (n <= h)) {
                continue;
            }
            // (more in the air against `z` can end the game sooner, and with it what the other would still have got
            // from a pad)
            if beyond(&l.with, &q.all[o]) > 0 || q.dies[z] && q.heals[o] && beyond(&q.meets[o], &l.with) > 0 {
                continue;
            }
            let new = beyond(&q.meets[z], &l.meets);
            if new > if q.fires[z] { 0 } else { more } {
                continue;
            }
            let now = q.against(z, &l.on);
            if now == l.against || beyond(&now, &l.against) == 0 && !(l.dies && q.heals[z]) {
                best = Some(l);
            }
        }
        best.map(|l| (l.v, l.on))
    }

    /// Position `k` is asked for the first time, or again: is it known from another that is no better for a side?
    /// True: nobody asks for more.
    pub(super) fn by_hold(&mut self, k: u32, s: &Seen) -> bool {
        if !self.p.holds {
            return false;
        }
        let r = self.kids[k as usize].d;
        let q = self.stand(s, r);
        // (as many shots as a side can have fired in the solve)
        let wait = s.0.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Projectile { .. })).map_or(1, |a| a.cooldown.max(1));
        let more = 1 + (self.p.depth as usize).saturating_sub(1) / wait as usize;
        let mut any = false;
        for z in 0..2 {
            let Some((v, on)) = self.held_to(&q, z, more) else { continue };
            let w = &self.known[k as usize];
            if v >= [w.hi, -w.lo][z] {
                continue;
            }
            if self.p.prove {
                if let Some(proof) = self.h.proof {
                    let v0 = proof(s.0, &s.3, s.2, r);
                    if [v0, -v0][z] > v + 1e-5 {
                        eprintln!("HOLD d {r} side {z}: at most {v:.6}, it is {:.6}; {:?}", [v0, -v0][z], s.3);
                    }
                }
            }
            any = true;
            let w = &mut self.known[k as usize];
            if z == 0 { w.hi = v } else { w.lo = -v }
            if w.lo > w.hi {
                // (the last digits)
                let v = (w.lo + w.hi) * 0.5;
                (w.lo, w.hi) = (v, v);
            }
            w.near = w.near.clamp(w.lo, w.hi);
            let key = self.kids[k as usize].keys[0];
            self.tiles_of(key, z, s.1, &s.3, s.2, r, v, &on);
        }
        self.n.holds[r.min(7) as usize][any as usize] += 1;
        any && !self.tell_all(k)
    }

    /// Side `z` gets no more than `v` in that position, resting on those tiles (as they are on the map).
    pub(super) fn hold_put(&mut self, q: &Stand, z: usize, v: f64, on: &On) {
        if self.holds.n >= KEPT {
            self.holds.of.clear();
            self.holds.n = 0;
        }
        let new = Hold { v, wait: q.wait[z], on: *on, against: q.against(z, on), meets: q.meets[z].clone(), with: q.meets[1 - z].clone(), dies: q.dies[1 - z] };
        let l = self.holds.of.entry(q.key(z)).or_default();
        // (the same once more, for a lower number)
        if let Some(had) = l.iter_mut().find(|h| h.wait == new.wait && h.meets == new.meets && h.with == new.with) {
            if new.v < had.v {
                *had = new;
            }
            return;
        }
        l.push(new);
        self.holds.n += 1;
    }
}
