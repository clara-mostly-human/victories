//! A plain solver, written from the engine and nothing else, to check `grow3` with.
//!
//! The worth of a position over `r` ticks: the change in fighter 0's hp lead when both choose at
//! once each tick. `solve` lists every turn the rules allow both fighters, plays pairs of turns
//! with the engine, and solves the game between the two lists. An answer is only taken when it
//! is proved on the whole lists: what our mix holds against EVERY turn of theirs, and what
//! theirs gives EVERY turn of ours, agree to 1e-7.
//!
//! What is put together, and why that changes nothing:
//!   - two shots of one move are one turn when, from every tile the shooter can end on and
//!     every tile a push can put it on (found by playing every answer of the other), they
//!     cross the same tiles in the same ticks, as the engine flies them, among the tiles near
//!     enough for the other to be on. A target tile gives a different line from each of those
//!     tiles, so the shot is a target, not a direction.
//!   - a position met twice is solved once: all of it is compared but the ids, the damage
//!     tally, timers past the last tick, and shots by the same tiles as above.
//!   - frost thrown with 3 ticks or fewer left is left out (`frost` checks that it does nothing);
//!     with 4 to 6 it only slows, and two targets are one turn when they cover the same tiles of
//!     those the other can step from in time to feel it, and are refused from the same tiles.
//!     From 7 ticks it also goes off, so the tiles the other can be on then count too.
//! Up to 8 ticks: a second dash or repulsor (12 ticks to load) is not reckoned with.

use std::collections::{HashMap, HashSet};
use victris_engine::geom::{ray_point, sub_to_tile, Ray, P};
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::{fired, fly_on};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};

pub fn cheb(a: P, b: P) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// Fighter 0's hp lead. With `WIN` a kill counts for that much more than the hp it takes, and a death against the one
/// that dies the same way. Both in one tick is a draw by the rules: neither counts.
pub fn lead(s: &State) -> i32 {
    let [a, b] = [0, 1].map(|i| s.fighters[i].hp.max(0) + if s.fighters[i].alive { WIN.load(std::sync::atomic::Ordering::Relaxed) } else { 0 });
    a - b
}

/// --win W: what a kill counts for on top of the hp the other had left.
pub static WIN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// More than any worth.
const MOST: i32 = 1_000_000;

fn mix(h: u64, x: u64) -> u64 {
    let h = (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h ^ (h >> 31)).wrapping_mul(0xD6E8_FEB8_6659_FD93).rotate_left(23)
}

/// A quick hasher for keys made of whole numbers.
#[derive(Default, Clone, Copy)]
pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut x = [0u8; 8];
            x[..c.len()].copy_from_slice(c);
            self.write_u64(u64::from_le_bytes(x));
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = mix(self.0, v);
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_i32(&mut self, v: i32) {
        self.write_u64(v as u32 as u64);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}
type Fast<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Quick>>;

/// Every flight from one tile: which path each offset flies, and the paths (tick and tile).
struct Tile {
    of: Vec<u16>,
    paths: Vec<Vec<(u8, P)>>,
}

/// The weapons by kind.
#[derive(Clone, Copy)]
pub struct Arms {
    pub gun: usize,
    pub burst: usize,
    pub frost: usize,
    pub push: i32,
}

pub struct Plain<'a> {
    pub e: &'a Engine,
    pub arms: Arms,
    /// target tiles tried: this far around the tile a move ends on
    pub wide: i32,
    /// false: shots are told apart by every tile they cross, wherever the other is
    pub near_only: bool,
    /// how many ticks of a flight are looked at (the most a position is solved for)
    pub ticks: usize,
    /// tiles crossed from a tile along an offset, over `ticks`
    flown: Fast<P, std::rc::Rc<Tile>>,
    lists: Fast<(Vec<(P, P)>, P, [i32; 8], u32), std::rc::Rc<Vec<P>>>,
    memo: Fast<(u32, Vec<i32>), f64>,
    /// the offsets of the targets tried, nearest first
    round: Vec<P>,
    pub nodes: u64,
    pub steps: u64,
    /// turns played in which one died, and in which both did
    pub deaths: [u64; 2],
    pub unproved: u64,
    /// the widest gap among those
    pub worst: f64,
    /// give up once this many games have been solved for one position
    pub cap: u64,
    pub over: bool,
}

pub struct Answer {
    pub v: f64,
    pub rows: Vec<RawTurn>,
    pub cols: Vec<RawTurn>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

impl<'a> Plain<'a> {
    pub fn new(e: &'a Engine, wide: i32) -> Plain<'a> {
        let find = |f: &dyn Fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap();
        let burst = find(&|k| matches!(k, AttackKind::Burst { .. }));
        let push = match e.rules.attacks[burst].kind {
            AttackKind::Burst { push } => push,
            _ => 0,
        };
        let arms = Arms { gun: find(&|k| matches!(k, AttackKind::Projectile { .. })), burst, frost: find(&|k| matches!(k, AttackKind::Area { .. })), push };
        let mut round: Vec<P> = (-wide..=wide).flat_map(|y| (-wide..=wide).map(move |x| [x, y])).collect();
        round.sort_by_key(|t| (cheb(*t, [0, 0]), *t));
        Plain { e, arms, wide, ticks: 4, near_only: true, flown: Default::default(), lists: Default::default(), memo: Default::default(), round, nodes: 0, steps: 0, deaths: [0; 2], unproved: 0, worst: 0.0, cap: u64::MAX, over: false }
    }

    /// Forget the positions solved (the tables of flights and lists stay).
    pub fn clear(&mut self) {
        self.memo.clear();
        self.nodes = 0;
        self.steps = 0;
        self.unproved = 0;
        self.worst = 0.0;
        self.over = false;
        if self.lists.len() > 200_000 {
            self.lists.clear();
        }
    }

    pub fn step(&mut self, s: &State, a: RawTurn, b: RawTurn) -> State {
        let mut t = *s;
        self.e.step(&mut t, &[a, b]);
        self.steps += 1;
        match t.fighters[..2].iter().filter(|f| !f.alive).count() {
            0 => {}
            n => self.deaths[n - 1] += 1,
        }
        t
    }

    /// Each move the rules allow, without an attack: staying, every step not blocked by a wall
    /// (also onto the other fighter's tile), every dash.
    pub fn moves(&self, s: &State, i: usize) -> Vec<RawTurn> {
        let f = &s.fighters[i];
        let mut v = vec![RawTurn::IDLE];
        if f.state != FState::Idle || !f.alive {
            return v;
        }
        if f.cd_move == 0 {
            v.extend((0..8).filter(|d| !self.e.map.step_blocked(f.pos, *d)).map(RawTurn::step));
        }
        if f.cd_dash == 0 {
            v.extend((0..8).map(RawTurn::dash));
        }
        v
    }

    pub fn ready(&self, s: &State, i: usize, attack: usize) -> bool {
        s.fighters[i].state == FState::Idle && s.fighters[i].alive && s.fighters[i].cd_attack[attack] == 0
    }

    /// Farther than this from where it is now, fighter `o` cannot be hit by a shot of the other's
    /// in tick `k` (0: the one about to be played). `firing`: the other fires that shot in
    /// tick 0, so its repulsor cannot go off in it.
    fn reach(&self, s: &State, o: usize, k: i32, firing: bool) -> i32 {
        let f = &s.fighters[o];
        let steps = if f.cd_move > k { 0 } else { 1 + (k - f.cd_move) / self.e.rules.move_cooldown };
        // a dashing fighter cannot be hit, so the dash was in an earlier tick
        let dash = if f.cd_dash < k { self.e.rules.dash_distance } else { 0 };
        let cd = s.fighters[1 - o].cd_attack[self.arms.burst];
        let push = if cd <= k && !(firing && k == 0) { self.arms.push } else { 0 };
        steps + dash + push
    }

    /// The open tiles a shot from `from` along `dir` crosses in each of `ticks`.
    fn fly(&self, from: P, dir: P) -> Vec<(u8, P)> {
        let mut p = fired(&self.e.rules, self.arms.gun, from, dir).unwrap();
        let (mut v, mut on) = (Vec::new(), Vec::new());
        for k in 0..self.ticks {
            let flies = fly_on(&self.e.map, &mut p, &mut on);
            v.extend(on.iter().map(|t| (k as u8, *t)));
            if !flies {
                break;
            }
        }
        v
    }

    /// How far the offsets of `Tile::of` go: the targets tried, from any tile a dash away.
    fn span(&self) -> i32 {
        self.wide + 8
    }

    fn tile(&mut self, from: P) -> std::rc::Rc<Tile> {
        if let Some(t) = self.flown.get(&from) {
            return t.clone();
        }
        let w = self.span();
        let mut ids: HashMap<Vec<(u8, P)>, u16> = HashMap::new();
        let (mut of, mut paths) = (Vec::new(), Vec::new());
        for y in -w..=w {
            for x in -w..=w {
                if [x, y] == [0, 0] {
                    of.push(u16::MAX);
                    continue;
                }
                let path = self.fly(from, [x, y]);
                let id = *ids.entry(path.clone()).or_insert_with(|| {
                    paths.push(path);
                    paths.len() as u16 - 1
                });
                of.push(id);
            }
        }
        let t = std::rc::Rc::new(Tile { of, paths });
        self.flown.insert(from, t.clone());
        t
    }

    /// What one path can hit, in one number: 0 nothing.
    fn sign_one(&self, path: &[(u8, P)], you: P, reach: &[i32]) -> u64 {
        // (a start no tile can cancel: from 7 the tile [0, 7] in tick 0 came out as 0, "nothing")
        let (mut h, mut any) = (0x5D3A_91C7_E24B_6F19u64, false);
        for (k, t) in path {
            if (*k as usize) < reach.len() && (!self.near_only || cheb(*t, you) <= reach[*k as usize]) {
                h = mix(h, (*k as u64) << 40 | (t[0] as u64) << 20 | t[1] as u64);
                any = true;
            }
        }
        if any { h | 1 } else { 0 }
    }

    /// Where the shooter `i` can be after its move `m` (what the aim is counted from) and after
    /// any push (where the shot leaves): every answer of the other is played.
    pub fn launches(&mut self, s: &State, i: usize, m: RawTurn) -> Vec<(P, P)> {
        let o = 1 - i;
        let burst = self.ready(s, o, self.arms.burst);
        let mut v = Vec::new();
        for n in self.moves(s, o) {
            let put = |t: RawTurn| if i == 0 { [m, t] } else { [t, m] };
            let [a, b] = put(n);
            let from = self.step(s, a, b).fighters[i].pos;
            let mut add = |q: (P, P)| if !v.contains(&q) { v.push(q) };
            add((from, from));
            if burst {
                let [a, b] = put(n.with_burst(self.arms.burst as u8));
                let at = self.step(s, a, b).fighters[i].pos;
                add((from, at));
            }
        }
        v.sort();
        v
    }

    /// What the shot at `target` after a move that can launch from `sites` can hit in `r` ticks,
    /// in one number: 0 it can hit nothing.
    pub fn sign(&mut self, s: &State, i: usize, sites: &[(P, P)], target: P, r: u32) -> u64 {
        let you = s.fighters[1 - i].pos;
        let reach: Vec<i32> = (0..r as i32).map(|k| self.reach(s, 1 - i, k, true)).collect();
        let one: Vec<Option<u64>> = sites
            .iter()
            .map(|&(from, at)| {
                let dir = [target[0] - from[0], target[1] - from[1]];
                (dir != [0, 0]).then(|| self.sign_one(&self.fly(at, dir), you, &reach))
            })
            .collect();
        Self::sign_all(one.into_iter())
    }

    /// The signs from every tile it can leave in one. `None`: from there it is no shot at all
    /// and the gun stays ready, which it does not after another shot.
    fn sign_all(one: impl Iterator<Item = Option<u64>>) -> u64 {
        let (mut h, mut any) = (0x71B5_0E8D_43F6_2AC3u64, false);
        for g in one {
            h = mix(h, g.unwrap_or(99));
            any |= g.is_some_and(|g| g != 0);
        }
        if any { h | 1 } else { 0 }
    }

    /// The tiles near the other that the shot of `sign` crosses, by launch tile and tick.
    pub fn hits(&mut self, s: &State, i: usize, sites: &[(P, P)], target: P, r: u32) -> HashSet<(usize, u8, P)> {
        let you = s.fighters[1 - i].pos;
        let mut v = HashSet::new();
        for (z, &(from, at)) in sites.iter().enumerate() {
            let dir = [target[0] - from[0], target[1] - from[1]];
            if dir != [0, 0] {
                for (k, t) in self.fly(at, dir).iter().filter(|q| (q.0 as u32) < r) {
                    if cheb(*t, you) <= self.reach(s, 1 - i, *k as i32, true) {
                        v.insert((z, *k, *t));
                    }
                }
            }
        }
        v
    }

    /// `t` fires the repulsor and it touches nobody whatever the other does.
    pub fn idle_burst(&mut self, s: &State, i: usize, t: RawTurn) -> bool {
        self.moves(s, 1 - i).into_iter().all(|o| {
            let st = if i == 0 { self.step(s, t, o) } else { self.step(s, o, t) };
            let bare = RawTurn { attack: AttackIn::None, ..t };
            let sb = if i == 0 { self.step(s, bare, o) } else { self.step(s, o, bare) };
            st.fighters[1 - i] == sb.fighters[1 - i]
        })
    }

    /// The targets worth telling apart after move `m`: one for each different `sign`.
    fn targets(&mut self, s: &State, i: usize, m: RawTurn, r: u32) -> std::rc::Rc<Vec<P>> {
        let sites = self.launches(s, i, m);
        let you = s.fighters[1 - i].pos;
        let mut reach = [0; 8];
        for (k, q) in reach.iter_mut().enumerate().take(r as usize) {
            *q = self.reach(s, 1 - i, k as i32, true);
        }
        let key = (sites.clone(), you, reach, r);
        if let Some(l) = self.lists.get(&key) {
            return l.clone();
        }
        // each path's sign once for every tile the shot can leave
        let (w, side) = (self.span(), 2 * self.span() + 1);
        let from: Vec<(P, std::rc::Rc<Tile>, Vec<u64>)> = sites
            .iter()
            .map(|&(from, at)| {
                let t = self.tile(at);
                let g = t.paths.iter().map(|p| self.sign_one(p, you, &reach[..r as usize])).collect();
                (from, t, g)
            })
            .collect();
        // around the first tile it can end on; nearest first, so a class is named by its plainest
        let c = sites[0].0;
        let mut seen: HashSet<u64, std::hash::BuildHasherDefault<Quick>> = Default::default();
        let mut l = Vec::new();
        for d in &self.round {
            let t = [c[0] + d[0], c[1] + d[1]];
            let g = Self::sign_all(from.iter().map(|(from, tile, sign)| {
                let q = [t[0] - from[0], t[1] - from[1]];
                (q != [0, 0]).then(|| sign[tile.of[((q[1] + w) * side + q[0] + w) as usize] as usize])
            }));
            if g != 0 && seen.insert(g) {
                l.push(t);
            }
        }
        let l = std::rc::Rc::new(l);
        self.lists.insert(key, l.clone());
        l
    }

    /// How far from where the other is now frost thrown by `i` can still matter in `r` ticks.
    pub fn ice_far(&self, s: &State, i: usize, r: u32) -> i32 {
        let AttackKind::Area { fuse, .. } = self.e.rules.attacks[self.arms.frost].kind else { unreachable!() };
        // the farthest it can stand from where it is when it begins that step: what it did up to
        // the tick before (a dash of that very tick counts here)
        let k = r as i32 - 4;
        let dash = if s.fighters[1 - i].cd_dash == k { self.e.rules.dash_distance } else { 0 };
        let mut far = self.reach(s, 1 - i, k, true) + dash;
        if r as i32 > fuse {
            // (the blast, in the tick `fuse` after this one)
            far = far.max(self.reach(s, 1 - i, fuse, true));
        }
        far
    }

    /// The targets for frost worth telling apart after move `m` with 4 to 8 ticks left. It makes
    /// a step begun inside it (from the tick after the throw) cost 2 ticks more, which shows when
    /// another step could still come after: a step in tick k, the next in k + 2 at the soonest.
    pub fn frosts(&mut self, s: &State, i: usize, m: RawTurn, r: u32) -> Vec<P> {
        assert!((4..=8).contains(&r));
        let AttackKind::Area { range, radius, .. } = self.e.rules.attacks[self.arms.frost].kind else { unreachable!() };
        let mut from: Vec<P> = self.launches(s, i, m).iter().map(|q| q.0).collect();
        from.sort();
        from.dedup();
        let (map, you) = (&self.e.map, s.fighters[1 - i].pos);
        let far = self.ice_far(s, i, r);
        let mut seen = HashSet::new();
        let mut l = Vec::new();
        for y in 0..map.h {
            for x in 0..map.w {
                let t = [x, y];
                if map.is_wall(t) {
                    continue;
                }
                let sees: Vec<bool> = from.iter().map(|f| *f != t && cheb(*f, t) <= range.min(self.e.rules.sight_radius) && map.has_line_of_sight(*f, t)).collect();
                let on: Vec<P> = (-radius..=radius).flat_map(|b| (-radius..=radius).map(move |a| [x + a, y + b])).filter(|q| cheb(*q, you) <= far && map.in_blast(t, radius, *q)).collect();
                if sees.contains(&true) && !on.is_empty() && seen.insert((sees, on)) {
                    l.push(t);
                }
            }
        }
        l
    }

    /// Every turn fighter `i` has that can change anything within `r` ticks.
    pub fn turns(&mut self, s: &State, i: usize, r: u32) -> Vec<RawTurn> {
        let mut v = Vec::new();
        if !s.fighters[1 - i].alive {
            return vec![RawTurn::IDLE];
        }
        let (gun, burst) = (self.ready(s, i, self.arms.gun), self.ready(s, i, self.arms.burst));
        let frost = r > 3 && self.ready(s, i, self.arms.frost);
        for m in self.moves(s, i) {
            v.push(m);
            if burst {
                v.push(m.with_burst(self.arms.burst as u8));
            }
            if gun {
                for t in self.targets(s, i, m, r).iter() {
                    v.push(m.with_attack(self.arms.gun as u8, *t));
                }
            }
            if frost {
                for t in self.frosts(s, i, m, r) {
                    v.push(m.with_attack(self.arms.frost as u8, t));
                }
            }
        }
        v
    }

    /// The most fighter `i` can be sure of over `r` ticks when the other knows its turn each tick:
    /// for each of its turns the worst answer, played by the engine. Between `a` and `b` only.
    pub fn sure(&mut self, s: &State, i: usize, r: u32, a: i32, b: i32, seen: &mut HashMap<(u32, Vec<i32>), (i32, i32)>) -> i32 {
        if r == 0 || s.result.is_some() {
            return 0;
        }
        let k = (r, self.whole(s, r));
        let (lo, hi) = seen.get(&k).copied().unwrap_or((-MOST, MOST));
        if lo >= b || lo == hi {
            return lo;
        }
        if hi <= a {
            return hi;
        }
        let (mine, theirs) = (self.turns(s, i, r), self.turns(s, 1 - i, r));
        let here = lead(s);
        let mut best = -MOST;
        let mut first = 0;
        let mut order: Vec<usize> = (0..theirs.len()).collect();
        for t in mine {
            let mut v = MOST;
            // the answer that was worst last time first
            order.swap(0, first);
            for q in 0..order.len() {
                let o = theirs[order[q]];
                let st = if i == 0 { self.step(s, t, o) } else { self.step(s, o, t) };
                let d = if i == 0 { lead(&st) - here } else { here - lead(&st) };
                let w = d + self.sure(&st, i, r - 1, a.max(best) - d, b.min(v) - d, seen);
                if w < v {
                    v = w;
                    first = q;
                }
                if v <= a.max(best) {
                    break;
                }
            }
            best = best.max(v);
            if best >= b {
                break;
            }
        }
        let e = seen.entry(k).or_insert((-MOST, MOST));
        if best > a {
            e.0 = e.0.max(best);
        }
        if best < b {
            e.1 = e.1.min(best);
        }
        best
    }

    /// All of a position that the next `r` ticks can depend on.
    pub fn whole(&mut self, s: &State, r: u32) -> Vec<i32> {
        let d = r as i32;
        let mut k = vec![s.tick, s.zone_radius];
        for f in &s.fighters {
            k.extend([f.pos[0], f.pos[1], f.hp, f.state as i32, if f.state == FState::Idle { 0 } else { f.state_end - s.tick }, f.cd_move.min(d), f.cd_dash.min(d), f.ticks_outside, if f.power_until == NO_BUFF { -1 } else { (f.power_until - s.tick).min(d) }]);
            k.extend(f.cd_attack.iter().map(|c| (*c).min(d)));
        }
        for p in &s.pads[..self.e.map.pads.len()] {
            k.extend([p.available as i32, if p.available { 0 } else { p.respawn_tick }]);
        }
        for a in s.areas() {
            k.extend([-7, a.owner as i32, a.pos[0], a.pos[1], a.launched_tick, a.explodes_tick]);
        }
        let mut shots: Vec<u64> = Vec::new();
        let mut on = Vec::new();
        for p in s.projectiles() {
            let o = 1 - p.owner as usize;
            let you = s.fighters[o].pos;
            let mut p = *p;
            let (mut h, mut any) = (mix(0x2C68_F1D5_9A07_BE43, p.owner as u64), false);
            for t in 0..d {
                let flies = fly_on(&self.e.map, &mut p, &mut on);
                let reach = self.reach(s, o, t, false);
                for q in &on {
                    if !self.near_only || cheb(*q, you) <= reach {
                        h = mix(h, (t as u64) << 40 | (q[0] as u64) << 20 | q[1] as u64);
                        any = true;
                    }
                }
                if !flies {
                    break;
                }
            }
            if any {
                shots.push(h);
            }
        }
        shots.sort();
        k.push(-9);
        for h in shots {
            k.extend([h as i32, (h >> 32) as i32]);
        }
        k
    }

    pub fn worth(&mut self, s: &State, r: u32) -> f64 {
        if r == 0 || s.result.is_some() || self.over {
            return 0.0;
        }
        let k = (r, self.whole(s, r));
        if let Some(v) = self.memo.get(&k) {
            return *v;
        }
        let v = self.solve(s, r, [&[], &[]]).v;
        self.memo.insert(k, v);
        v
    }

    /// The game at `s`, with `more` turns added to each list.
    pub fn solve(&mut self, s: &State, r: u32, more: [&[RawTurn]; 2]) -> Answer {
        self.nodes += 1;
        if self.nodes > self.cap {
            self.over = true;
        }
        let mut rows = self.turns(s, 0, r);
        let mut cols = self.turns(s, 1, r);
        rows.extend(more[0]);
        cols.extend(more[1]);
        let (nr, nc) = (rows.len(), cols.len());
        let here = lead(s);
        let mut m: Vec<f64> = vec![f64::NAN; nr * nc];
        let mut cell = |me: &mut Self, i: usize, j: usize| -> f64 {
            let v = m[i * nc + j];
            if !v.is_nan() {
                return v;
            }
            let st = me.step(s, rows[i], cols[j]);
            let v = (lead(&st) - here) as f64 + me.worth(&st, r - 1);
            m[i * nc + j] = v;
            v
        };
        let (mut a, mut b) = (vec![0usize], vec![0usize]);
        let mut how = 0;
        loop {
            let sub: Vec<f64> = a.iter().flat_map(|i| b.iter().map(move |j| (*i, *j))).map(|(i, j)| cell(self, i, j)).collect();
            let (x, y) = game(&sub, a.len(), b.len(), how);
            // what our mix holds against each of their turns, and theirs against each of ours
            let col: Vec<f64> = (0..nc).map(|j| a.iter().zip(&x).filter(|q| *q.1 > 0.0).map(|(i, p)| p * cell(self, *i, j)).sum()).collect();
            let row: Vec<f64> = (0..nr).map(|i| b.iter().zip(&y).filter(|q| *q.1 > 0.0).map(|(j, p)| p * cell(self, i, *j)).sum()).collect();
            let lo = col.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = row.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if hi - lo < 1e-7 || self.over {
                return Answer { v: (lo + hi) / 2.0, x: spread(nr, &a, &x), y: spread(nc, &b, &y), rows, cols };
            }
            let mut grew = false;
            for (l, set, best) in [(&row, &mut a, hi), (&col, &mut b, lo)] {
                // the best answers not in the game yet, a few at a time
                let mut o: Vec<usize> = (0..l.len()).filter(|i| !set.contains(i)).collect();
                o.sort_by(|p, q| if best == hi { l[*q].total_cmp(&l[*p]) } else { l[*p].total_cmp(&l[*q]) });
                let mid = (lo + hi) / 2.0;
                for i in o.into_iter().take(4) {
                    if (best == hi && l[i] > mid) || (best == lo && l[i] < mid) {
                        set.push(i);
                        grew = true;
                    }
                }
            }
            if !grew && how < 4 {
                // nothing left to add and still a gap: the small game was not solved well, so
                // solve it another way
                how += 1;
                continue;
            }
            if !grew {
                self.unproved += 1;
                self.worst = self.worst.max(hi - lo);
                return Answer { v: (lo + hi) / 2.0, x: spread(nr, &a, &x), y: spread(nc, &b, &y), rows, cols };
            }
        }
    }
}

fn spread(n: usize, at: &[usize], x: &[f64]) -> Vec<f64> {
    let mut v = vec![0.0; n];
    for (i, p) in at.iter().zip(x) {
        v[*i] += p;
    }
    v
}

/// The two mixes of a small game (`m` by rows, what the row side wins). A plain simplex on
/// "most of sum y with M y <= 1", its answer checked by the caller on the whole lists.
pub fn game(m: &[f64], nr: usize, nc: usize, how: usize) -> (Vec<f64>, Vec<f64>) {
    // a plain answer first: a cell that is the least of its row and the most of its column
    for i in 0..nr {
        let least = (0..nc).map(|j| m[i * nc + j]).fold(f64::INFINITY, f64::min);
        for j in 0..nc {
            if m[i * nc + j] == least && (0..nr).all(|k| m[k * nc + j] <= least) {
                let mut x = vec![0.0; nr];
                let mut y = vec![0.0; nc];
                x[i] = 1.0;
                y[j] = 1.0;
                return (x, y);
            }
        }
    }
    let up = 1.0 - m.iter().copied().fold(f64::INFINITY, f64::min);
    let w = nc + nr + 1;
    let mut t = vec![0.0; (nr + 1) * w];
    for i in 0..nr {
        for j in 0..nc {
            t[i * w + j] = m[i * nc + j] + up;
        }
        t[i * w + nc + i] = 1.0;
        // a hair apart, so that ties cannot go round for ever
        t[i * w + w - 1] = 1.0 + [1e-10, 0.0, 1e-9, 0.0, 1e-8][how] * (i as f64 + 1.0);
    }
    for j in 0..nc {
        t[nr * w + j] = -1.0;
    }
    let mut on: Vec<usize> = (nc..nc + nr).collect();
    for turn in 0..20_000 {
        let c = if turn < [2_000, 2_000, 0, 0, 0][how] {
            (0..w - 1).min_by(|a, b| t[nr * w + a].total_cmp(&t[nr * w + b])).filter(|c| t[nr * w + c] < -1e-11)
        } else {
            (0..w - 1).find(|c| t[nr * w + c] < -1e-11)
        };
        let Some(c) = c else { break };
        let mut out: Option<(usize, f64)> = None;
        for i in 0..nr {
            let p = t[i * w + c];
            if p > 1e-9 {
                let q = t[i * w + w - 1] / p;
                if out.is_none_or(|(k, best)| q < best - 1e-14 || (q <= best + 1e-14 && on[i] < on[k])) {
                    out = Some((i, q));
                }
            }
        }
        let Some((i, _)) = out else { break };
        let p = t[i * w + c];
        for q in &mut t[i * w..(i + 1) * w] {
            *q /= p;
        }
        for k in 0..=nr {
            if k != i {
                let f = t[k * w + c];
                if f != 0.0 {
                    for q in 0..w {
                        t[k * w + q] -= f * t[i * w + q];
                    }
                }
            }
        }
        on[i] = c;
    }
    let mut y = vec![0.0; nc];
    for i in 0..nr {
        if on[i] < nc {
            y[on[i]] = t[i * w + w - 1].max(0.0);
        }
    }
    let mut x: Vec<f64> = (0..nr).map(|i| t[nr * w + nc + i].max(0.0)).collect();
    for l in [&mut x, &mut y] {
        let sum: f64 = l.iter().sum();
        l.iter_mut().for_each(|p| *p /= sum);
    }
    (x, y)
}

/// The map's 8 pictures: a position mirrored or turned, on a map that is itself so.
pub fn turned(e: &Engine, s: &State, t: usize) -> Option<State> {
    let (w, h) = (e.map.w, e.map.h);
    let q = |p: P| -> P {
        let p = if t & 1 != 0 { [w - 1 - p[0], p[1]] } else { p };
        let p = if t & 2 != 0 { [p[0], h - 1 - p[1]] } else { p };
        if t & 4 != 0 { [p[1], p[0]] } else { p }
    };
    if t & 4 != 0 && w != h {
        return None;
    }
    if (0..h).any(|y| (0..w).any(|x| e.map.is_wall([x, y]) != e.map.is_wall(q([x, y])))) {
        return None;
    }
    let mut n = *s;
    for (i, p) in e.map.pads.iter().enumerate() {
        let j = e.map.pads.iter().position(|o| o.pos == q(p.pos) && o.kind == p.kind)?;
        n.pads[j] = s.pads[i];
    }
    for f in &mut n.fighters {
        f.pos = q(f.pos);
    }
    let k = s.n_projectiles as usize;
    for p in &mut n.projectiles[..k] {
        p.origin = q(p.origin);
        p.target = q(p.target);
        // where it rests is not a mirror image: on the line between two tiles the engine takes
        // the higher one, so it is worked out again
        let x = ray_point(&Ray::new(p.origin, p.target), p.traveled as i64);
        p.exact_pos = [x[0] as i32, x[1] as i32];
        let t = sub_to_tile(x);
        p.pos = [t[0] as i32, t[1] as i32];
    }
    let k = s.n_areas as usize;
    for a in &mut n.areas[..k] {
        a.pos = q(a.pos);
        a.origin = q(a.origin);
    }
    Some(n)
}

pub fn show(e: &Engine, t: &RawTurn) -> String {
    const N: [&str; 8] = victris_engine::geom::DIR_NAMES;
    let mv = match (t.mv, t.dash) {
        (_, DirIn::Dir(d)) => format!("dash {}", N[d as usize]),
        (DirIn::Dir(d), _) => format!("step {}", N[d as usize]),
        _ => "stay".into(),
    };
    match t.attack {
        AttackIn::Named { attack, target } => {
            let n = &e.rules.attacks[attack as usize].name;
            match target {
                TargetIn::Tile(p) => format!("{mv} + {n} at {},{}", p[0], p[1]),
                _ => format!("{mv} + {n}"),
            }
        }
        _ => mv,
    }
}

/// `Plain::turns` for the solver to play with (`MINE=1 tools/audit/build.sh`).
#[allow(dead_code)]
pub fn list(e: &'static Engine, s: &State, i: usize, r: u32, out: &mut Vec<RawTurn>) {
    thread_local!(static AT: std::cell::RefCell<HashMap<usize, Plain<'static>>> = Default::default());
    AT.with(|at| {
        let mut at = at.borrow_mut();
        let p = at.entry(e as *const Engine as usize).or_insert_with(|| Plain::new(e, 30));
        p.clear();
        *out = p.turns(s, i, r);
    })
}
