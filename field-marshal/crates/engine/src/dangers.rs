//! Shots and frost on the movement map: from which positions one of them can hit whatever the
//! fighter does, and in which it can always get out of the way.
//!
//! A shot or a blast is a [`Threat`] once it is in the air: which tiles it hits in which of the
//! next ticks, and where a step is slowed. Whether a fighter gets out of its way depends on its
//! tile and its waits alone (the other's body in the way is left out), so [`Dodge::outs`] gives
//! the answer for the whole map at once and [`Dodge::gets_out`] for one fighter in any state,
//! slowed or stunned as well.
//!
//! What can be aimed at a position is laid on the movement map for every aim there is: any
//! direction for a shot, with its bounce, any tile in range and sight for frost. Both fighters
//! choose at once, so a position is
//! - lost: the other has a move and an aim that hit whatever we do,
//! - safe: we have a move after which nothing it may have fired in that turn hits us any more,
//! - a guess: neither.
//!
//! One shot or blast at a time: what the first one drives us into is not in it.

use super::{bit, kind, parallel, put, Board, Layer, MoveMap, Wait, EMPTY, GOS, WORDS};
use crate::geom::{chebyshev, P};
use crate::rules::AttackKind;
use crate::state::{Area, FState, Fighter, Projectile, State};
use crate::step::{fired, fly_on};
use crate::Engine;

/// Something in the air, by tick from the next one on.
#[derive(Clone, Debug, Default)]
pub struct Threat {
    /// the tiles it hits, tested after both have moved
    pub hits: Vec<Board>,
    /// the tiles a step from which is slowed
    pub slows: Vec<Board>,
}

impl Threat {
    /// Everything of both.
    pub fn with(mut self, o: &Threat) -> Threat {
        for (mine, theirs) in [(&mut self.hits, &o.hits), (&mut self.slows, &o.slows)] {
            for (k, b) in theirs.iter().enumerate() {
                if k == mine.len() {
                    mine.push(EMPTY);
                }
                (0..WORDS).for_each(|i| mine[k][i] |= b[i]);
            }
        }
        self
    }
    fn hit(&self, k: usize) -> &Board {
        self.hits.get(k).unwrap_or(&EMPTY)
    }
    fn slow(&self, k: usize) -> &Board {
        self.slows.get(k).unwrap_or(&EMPTY)
    }
}

/// A shot can be aimed at any point, on the map or far outside it, so in any direction. Up to this many tiles
/// along and across there is one for every way a shot can fly that was seen in games (tested on songbird's).
const FINEST: i32 = 60;

/// A fighter's waits, slowed ones too: the step's, the dash's and how long it can do nothing.
type Waits = (i32, i32, i32);

/// Every way to use a weapon, by the floor tile it is used from, and then for each of the map's waits
/// the tiles on which a fighter that ends the turn there is hit, now or whatever it does then.
pub type Ways = Vec<Vec<Option<Vec<Board>>>>;

/// What a shot that is not seen coming hits in one tick of its flight, 0 being the turn it is fired in: whoever ends that
/// tick on this tile (its place in `MoveMap::tiles`) with one of these waits, at once or whatever it does from then on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Late {
    pub tick: u8,
    pub tile: u16,
    /// one bit a wait of the map
    pub waits: u32,
}

pub struct Dodge<'a> {
    pub e: &'a Engine,
    pub m: &'a MoveMap,
    pub gun: usize,
    pub frost: usize,
    slow: i32,
    /// by the shooter's floor tile: every way a shot can fly from there, from the tick on in which it is
    /// fired, with the shortest direction to aim in for it
    aims: Vec<Vec<(P, Threat)>>,
    /// by the shooter's floor tile and another: which of these cross it
    across: Vec<Vec<Vec<u16>>>,
}

impl<'a> Dodge<'a> {
    pub fn new(e: &'a Engine, m: &'a MoveMap) -> Dodge<'a> {
        let mut d = Dodge::without_aims(e, m);
        d.aims = parallel(m.tiles.len(), |i| d.aims_from(m.tile(m.tiles[i])));
        d.across = parallel(m.tiles.len(), |i| {
            let crosses = |t: &Threat, a: u16| t.hits.iter().any(|b| bit(b, a as usize));
            m.tiles.iter().map(|a| (0..d.aims[i].len() as u16).filter(|k| crosses(&d.aims[i][*k as usize].1, *a)).collect()).collect()
        });
        d
    }

    /// Without the table of every aim there is: `turn`, `open`, `shots` and `labels` are not to be asked for.
    pub fn without_aims(e: &'a Engine, m: &'a MoveMap) -> Dodge<'a> {
        let find = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap();
        let frost = find(|k| matches!(k, AttackKind::Area { .. }));
        let AttackKind::Area { slow, .. } = e.rules.attacks[frost].kind else { unreachable!() };
        Dodge { e, m, gun: find(|k| matches!(k, AttackKind::Projectile { .. })), frost, slow, aims: Vec::new(), across: Vec::new() }
    }

    pub(crate) fn aims_from(&self, from: P) -> Vec<(P, Threat)> {
        let gcd = |mut a: i32, mut b: i32| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a.abs()
        };
        let mut dirs: Vec<P> = (-FINEST..=FINEST).flat_map(|y| (-FINEST..=FINEST).map(move |x| [x, y])).filter(|d| gcd(d[0], d[1]) == 1).collect();
        dirs.sort_by_key(|d| d[0] * d[0] + d[1] * d[1]);
        let (mut known, mut aims) = (std::collections::HashSet::new(), Vec::new());
        for dir in &dirs {
            let t = self.aimed(from, *dir);
            if known.insert(t.hits.clone()) {
                aims.push((*dir, t));
            }
        }
        aims
    }

    /// By the shooter's floor tile and the wait of the one who is hit: the tiles on which some shot fired in the turn
    /// just over hits a fighter that then stands there, at once or whatever it does as soon as the shot comes into
    /// its sight. `sees`: by floor tile, `seen_from`.
    pub fn blind_hits(&self, sees: &[Board]) -> Vec<Board> {
        let (m, n) = (self.m, self.m.waits.len());
        let homes = parallel(m.homes.len(), |hi| {
            let (from, mut all) = (m.tile(m.homes[hi]), vec![EMPTY; n]);
            for (dir, t) in self.aims_from(from) {
                for (a, b) in all.iter_mut().zip(self.late_hits(from, dir, &t, sees)) {
                    (0..WORDS).for_each(|k| a[k] |= b[k]);
                }
            }
            all
        });
        m.home_of.iter().flat_map(|(home, mi)| homes[m.home_nr[*home as usize] as usize].iter().map(|b| m.flipped(b, *mi))).collect()
    }

    /// The shot fired from `from` in direction `dir` with nobody in its way, from that tick on.
    pub fn aimed(&self, from: P, dir: P) -> Threat {
        self.shot(&fired(&self.e.rules, self.gun, from, dir).unwrap())
    }

    /// Every way a shot can fly from floor tile `from` with nobody in its way, from the tick on in which it
    /// is fired, with the shortest direction to aim in for it.
    pub fn all_shots(&self, from: P) -> &[(P, Threat)] {
        &self.aims[self.m.place[self.m.tile_at(from) as usize] as usize]
    }

    /// Is `p` one of the tiles hit in tick `k`?
    pub fn hits(&self, t: &Threat, k: usize, p: P) -> bool {
        bit(t.hit(k), self.m.tile_at(p) as usize)
    }

    /// These tiles.
    pub fn board(&self, tiles: impl IntoIterator<Item = P>) -> Board {
        let mut b = EMPTY;
        tiles.into_iter().for_each(|p| put(&mut b, self.m.tile_at(p) as usize, true));
        b
    }

    /// A shot in the air, from the next tick on.
    pub fn shot(&self, p: &Projectile) -> Threat {
        let (mut p, mut tiles, mut t) = (*p, Vec::new(), Threat::default());
        loop {
            let on = fly_on(&self.e.map, &mut p, &mut tiles);
            t.hits.push(self.board(tiles.iter().copied()));
            if !on {
                return t;
            }
        }
    }

    /// A blast to come, seen as tick `now` begins.
    pub fn blast(&self, a: &Area, now: i32) -> Threat {
        let tiles = self.board(crate::observe::blast_tiles(&self.e.map, a.pos, a.radius));
        let n = (a.explodes_tick - now + 1).max(0) as usize;
        let mut t = Threat { hits: vec![EMPTY; n], slows: vec![tiles; n] };
        if let Some(last) = t.hits.last_mut() {
            *last = tiles;
        }
        t
    }

    /// All that is in the air against fighter `i` of `s`, shots and blasts.
    pub fn in_the_air(&self, s: &State, i: usize) -> Threat {
        let shots = s.projectiles().iter().filter(|p| p.owner as usize != i).map(|p| self.shot(p));
        let blasts = s.areas().iter().filter(|a| a.owner as usize != i).map(|a| self.blast(a, s.tick));
        shots.chain(blasts).fold(Threat::default(), |t, x| t.with(&x))
    }

    /// Only what slows fighter `i` in the next ticks.
    pub fn slowing(&self, s: &State, i: usize) -> Threat {
        let blasts = s.areas().iter().filter(|a| a.owner as usize != i).map(|a| self.blast(a, s.tick));
        Threat { hits: Vec::new(), slows: blasts.fold(Threat::default(), |t, x| t.with(&x)).slows }
    }

    /// The waits after a tick with this kind of go (0 stand still, 1 step, 2 dash). None: it may not.
    pub(crate) fn waited(&self, (step, dash, held): Waits, kind: usize, slowed: bool) -> Option<Waits> {
        let r = &self.e.rules;
        let (mut step, mut dash, mut then) = (step, dash, (held - 1).max(0));
        match kind {
            1 if held > 0 || step > 0 => return None,
            2 if held > 0 || dash > 0 => return None,
            1 => step = r.move_cooldown + if slowed { self.slow } else { 0 },
            2 => (dash, then) = (r.dash_cooldown, r.dash_recovery),
            _ => {}
        }
        Some(((step - 1).max(0), (dash - 1).max(0), then))
    }

    /// Can fighter `f`, before the turn of tick `now`, get out of the way of all of `t`?
    pub fn gets_out(&self, f: &Fighter, now: i32, t: &Threat) -> bool {
        let held = if f.state == FState::Idle { 0 } else { f.state_end - now + 1 };
        self.out_of_way(self.m.tile_at(f.pos), (f.cd_move, f.cd_dash, held), &t.hits, &t.slows)
    }

    fn out_of_way(&self, a: u16, w: Waits, hits: &[Board], slows: &[Board]) -> bool {
        // what is still to be hit from each tick on: on any other tile it can just stay
        let mut left = [EMPTY; 64];
        assert!(hits.len() < left.len());
        for (k, h) in hits.iter().enumerate().rev() {
            left[k] = std::array::from_fn(|i| left[k + 1][i] | h[i]);
        }
        let mut at = vec![(a, w)];
        let mut next = Vec::new();
        for (k, hit) in hits.iter().enumerate() {
            if at.iter().any(|(a, _)| !bit(&left[k], *a as usize)) {
                return true;
            }
            for (a, w) in at.drain(..) {
                let slowed = slows.get(k).is_some_and(|b| bit(b, a as usize));
                for go in 0..GOS {
                    let Some(a2) = self.m.solo[self.m.place[a as usize] as usize][go] else { continue };
                    let Some(w2) = self.waited(w, kind(go), slowed) else { continue };
                    if kind(go) == 2 || !bit(hit, a2 as usize) {
                        next.push((a2, w2));
                    }
                }
            }
            next.sort_unstable();
            next.dedup();
            std::mem::swap(&mut at, &mut next);
            if at.is_empty() {
                return false;
            }
        }
        true
    }

    /// For each of the map's waits, the tiles from which all of `t` can be avoided.
    pub fn outs(&self, t: &Threat) -> Vec<Board> {
        let m = self.m;
        // (step wait up to that of a slowed step, dash wait; the one after a dash is the held one)
        let slowed = t.slows.iter().any(|b| *b != EMPTY);
        let steps = (self.e.rules.move_cooldown + if slowed { self.slow } else { 0 }) as usize;
        let dashes = self.e.rules.dash_cooldown as usize;
        let of = |(s, d, _): Waits| s as usize * dashes + d as usize;
        let mut then = vec![m.floor; steps * dashes];
        for k in (0..t.hits.len()).rev() {
            let (hit, slow) = (t.hit(k), t.slow(k));
            let mut now = vec![EMPTY; steps * dashes];
            for s in 0..steps {
                for d in 0..dashes {
                    let w = (s as i32, d as i32, (d + 1 == dashes) as i32 * self.e.rules.dash_recovery);
                    let out = &mut now[of(w)];
                    let clear = |b: &Board| -> Board { std::array::from_fn(|i| b[i] & !hit[i]) };
                    let stay = clear(&then[of(self.waited(w, 0, false).unwrap())]);
                    (0..WORDS).for_each(|i| out[i] |= stay[i]);
                    for slowed in [false, true].into_iter().take(1 + slowed as usize) {
                        let Some(w2) = self.waited(w, 1, slowed) else { continue };
                        let b = clear(&then[of(w2)]);
                        for go in 1..9 {
                            let (from, can) = (m.before(&b, go), &m.steps[go - 1]);
                            (0..WORDS).for_each(|i| out[i] |= from[i] & can[i] & if slowed { slow[i] } else { !slow[i] });
                        }
                    }
                    if let Some(w2) = self.waited(w, 2, false) {
                        for go in 9..GOS {
                            let from = m.before(&then[of(w2)], go);
                            (0..WORDS).for_each(|i| out[i] |= from[i]);
                        }
                    }
                }
            }
            then = now;
        }
        m.waits.iter().map(|w| then[of((w.step, w.dash, w.held))]).collect()
    }

    /// For each of the map's waits, the tiles on which a fighter that ends the turn there is hit by
    /// this shot, fired in that turn: at once or whatever it does then.
    fn shot_hits(&self, t: &Threat) -> Vec<Board> {
        let outs = self.outs(&Threat { hits: t.hits[1..].to_vec(), slows: Vec::new() });
        self.missing(&outs, |w| if w.held > 0 { EMPTY } else { t.hits[0] })
    }

    /// As `shot_hits`, a blast thrown at `at`.
    fn blast_hits(&self, at: P) -> Vec<Board> {
        let AttackKind::Area { fuse, radius, slow, .. } = self.e.rules.attacks[self.frost].kind else { unreachable!() };
        let a = Area { pos: at, radius, slow, launched_tick: 0, explodes_tick: fuse, ..crate::state::EMPTY_AREA };
        self.missing(&self.outs(&self.blast(&a, 1)), |_| EMPTY)
    }

    fn missing(&self, outs: &[Board], hit: impl Fn(&Wait) -> Board) -> Vec<Board> {
        self.m.waits.iter().zip(outs).map(|(w, o)| {
            let h = hit(w);
            std::array::from_fn(|i| self.m.floor[i] & (!o[i] | h[i]))
        }).collect()
    }

    /// Every way to use the gun: by the place in `all_shots` and then by the shooter's floor tile, what
    /// `shot_hits` says.
    pub fn shots(&self) -> Ways {
        let most = self.aims.iter().map(Vec::len).max().unwrap_or(0);
        parallel(most, |i| self.aims.iter().map(|a| a.get(i).map(|(_, t)| self.shot_hits(t))).collect())
    }

    /// As `shots`, for a fighter that does not see the shooter: it stands where the turn left it until the shot
    /// comes into its sight, and only then gets out of the way if it still can.
    pub fn late_shots(&self) -> Ways {
        let m = self.m;
        let sees: Vec<Board> = parallel(m.tiles.len(), |i| self.seen_from(m.tile(m.tiles[i])));
        let most = self.aims.iter().map(Vec::len).max().unwrap_or(0);
        parallel(most, |i| self.aims.iter().enumerate().map(|(from, a)| a.get(i).map(|(dir, t)| self.late_hits(m.tile(m.tiles[from]), *dir, t, &sees))).collect())
    }

    /// The tiles something on `p` is seen from.
    pub fn seen_from(&self, p: P) -> Board {
        self.board(self.m.tiles.iter().map(|t| self.m.tile(*t)).filter(|t| crate::observe::can_see(&self.e.rules, &self.e.map, *t, p)))
    }

    fn late_hits(&self, from: P, dir: P, t: &Threat, sees: &[Board]) -> Vec<Board> {
        let m = self.m;
        let mut out = vec![EMPTY; m.waits.len()];
        // each wait after the ticks it stood still
        let mut waits: Vec<usize> = (0..m.waits.len()).collect();
        let (mut p, mut tiles) = (fired(&self.e.rules, self.gun, from, dir).unwrap(), Vec::new());
        // not in sight yet, and hit before it was
        let (mut dark, mut struck) = (m.floor, EMPTY);
        for k in 0..t.hits.len() {
            let on = fly_on(&self.e.map, &mut p, &mut tiles);
            (0..WORDS).for_each(|i| struck[i] |= t.hits[k][i] & dark[i]);
            // (off a wall it can stand on no floor tile for a moment)
            let seen: Board = if !on { EMPTY } else if m.is_floor(p.pos) { sees[m.place[m.tile_at(p.pos) as usize] as usize] } else { self.seen_from(p.pos) };
            let now: Board = std::array::from_fn(|i| dark[i] & seen[i]);
            if now != EMPTY {
                let outs = self.outs(&Threat { hits: t.hits[k + 1..].to_vec(), slows: Vec::new() });
                for (o, w) in out.iter_mut().zip(&waits) {
                    (0..WORDS).for_each(|i| o[i] |= now[i] & !outs[*w][i]);
                }
            }
            (0..WORDS).for_each(|i| dark[i] &= !now[i]);
            waits.iter_mut().for_each(|w| *w = m.next[*w][0].unwrap() as usize);
        }
        // (a dash is over before the shot of its tick flies)
        for (o, w) in out.iter_mut().zip(&m.waits) {
            let safe = if w.held > 0 { t.hits[0] } else { EMPTY };
            (0..WORDS).for_each(|i| o[i] = (o[i] | struck[i] & !safe[i]) & m.floor[i]);
        }
        out
    }

    /// The shot fired from `from` in direction `dir` (its flight: `t`) at someone who gets out of its way only once it is in
    /// sight: where it is too late then, tick by tick of the first `ticks`. (On a tile where the shot was in sight a tick
    /// earlier it has been seen.) And by tick, the tiles from which it is in sight then for the first time.
    pub fn late_by_tick(&self, from: P, dir: P, t: &Threat, sees: &[Board], ticks: usize) -> (Vec<Late>, Vec<Board>) {
        let m = self.m;
        let (mut p, mut tiles) = (fired(&self.e.rules, self.gun, from, dir).unwrap(), Vec::new());
        let (mut dark, mut out, mut first) = (m.floor, Vec::new(), Vec::new());
        // (a dash is over before the shot of its tick flies)
        let waits_of = |f: fn(&Wait) -> bool| m.waits.iter().enumerate().filter(|w| f(w.1)).fold(0u32, |a, w| a | 1 << w.0);
        let (free, stepped, dashed) = (waits_of(|w| w.held == 0), waits_of(|w| w.held == 0 && w.step > 0), waits_of(|w| w.held > 0));
        for k in 0..t.hits.len().min(ticks) {
            let on = fly_on(&self.e.map, &mut p, &mut tiles);
            // where one that has not seen it can have come to with a step or a dash of this tick
            let (mut by_step, mut by_dash) = (EMPTY, EMPTY);
            if k > 0 {
                for (place, _) in m.tiles.iter().enumerate().filter(|x| bit(&dark, *x.1 as usize)) {
                    for go in 1..GOS {
                        if let Some(to) = m.solo[place][go] {
                            put(if go < 9 { &mut by_step } else { &mut by_dash }, to as usize, true);
                        }
                    }
                }
            } else {
                (by_step, by_dash) = (m.floor, m.floor);
            }
            let hit: Board = std::array::from_fn(|i| t.hits[k][i] & m.floor[i]);
            let seen: Board = if !on { EMPTY } else if m.is_floor(p.pos) { sees[m.place[m.tile_at(p.pos) as usize] as usize] } else { self.seen_from(p.pos) };
            let outs = (seen != EMPTY).then(|| self.outs(&Threat { hits: t.hits[k + 1..].to_vec(), slows: Vec::new() }));
            for (place, tile) in m.tiles.iter().enumerate() {
                let tile = *tile as usize;
                // the waits with which one can be here and not have seen it before this tick
                let new = if bit(&dark, tile) { !0 } else { 0 } | if bit(&by_step, tile) { stepped } else { 0 } | if bit(&by_dash, tile) { dashed } else { 0 };
                let mut waits = if bit(&hit, tile) { free & new } else { 0 };
                if let Some(outs) = outs.as_ref().filter(|_| new != 0 && bit(&seen, tile)) {
                    waits |= new & outs.iter().enumerate().filter(|o| !bit(o.1, tile)).fold(0, |a, o| a | 1 << o.0);
                }
                if waits != 0 {
                    out.push(Late { tick: k as u8, tile: place as u16, waits });
                }
            }
            first.push(std::array::from_fn(|i| dark[i] & seen[i]));
            (0..WORDS).for_each(|i| dark[i] &= !seen[i]);
        }
        (out, first)
    }

    /// The floor tile this shot is on after each of its first `ticks` ticks, by place. None: it is over, or not above the floor.
    pub fn flight(&self, from: P, dir: P, ticks: usize) -> Vec<Option<usize>> {
        let m = self.m;
        let (mut p, mut tiles) = (fired(&self.e.rules, self.gun, from, dir).unwrap(), Vec::new());
        let mut on = true;
        (0..ticks).map(|_| {
            on = on && fly_on(&self.e.map, &mut p, &mut tiles);
            (on && m.is_floor(p.pos)).then(|| m.place(m.tile_at(p.pos)))
        }).collect()
    }

    /// Every way to throw frost: for each tile of the floor, by the thrower's floor tile.
    pub fn blasts(&self) -> Ways {
        let (r, map) = (&self.e.rules, &self.e.map);
        let AttackKind::Area { range, .. } = r.attacks[self.frost].kind else { unreachable!() };
        parallel(self.m.tiles.len(), |i| {
            let at = self.m.tile(self.m.tiles[i]);
            let hits = self.blast_hits(at);
            let can = |t: &u16| {
                let p = self.m.tile(*t);
                p != at && chebyshev(p, at) <= range.min(r.sight_radius) && map.has_line_of_sight(p, at)
            };
            self.m.tiles.iter().map(|t| can(t).then(|| hits.clone())).collect()
        })
    }

    /// What the weapon with these ways to use it makes of the map.
    pub fn labels(&self, ways: &Ways, cooldown: i32, ahead: usize) -> Labels {
        let (m, n) = (self.m, self.m.waits.len());
        // (a turn in which it could do nothing, having just dashed, is over: it has fired nothing)
        let idle: Vec<usize> = (0..n).filter(|w| m.waits[*w].held > 0).map(|w| m.next[w][0].unwrap() as usize).collect();
        // after the turn, the shooter first: what one way hits
        let after = |way: &Vec<Option<Vec<Board>>>| {
            let mut l = m.none();
            for (i, hits) in way.iter().enumerate() {
                for (wb, hit) in hits.iter().flatten().enumerate() {
                    for wa in (0..n).filter(|w| !idle.contains(w)) {
                        l.boards[(i * n + wa) * n + wb] = *hit;
                    }
                }
            }
            l
        };
        let (mut any, mut now) = (m.none(), m.none());
        for way in ways.iter().filter(|w| w.iter().flatten().any(|h| h.iter().any(|b| *b != EMPTY))) {
            let l = after(way);
            any.join(&l);
            now.join(&m.back(None, None, &l));
        }
        let clear = m.outside(&m.swapped(&any));
        let mut force = now.clone();
        for _ in 1..ahead {
            force = m.back(Some(&now), None, &force);
        }
        let mut lost = vec![force];
        for p in 0..cooldown as usize {
            lost.push(m.back(None, None, &lost[p]));
        }
        // by ticks ahead, then by the wait: with as many ticks to wait as ahead there is no danger
        let (mut safe, mut ends) = (vec![Vec::new()], vec![clear.clone()]);
        for n in 1..=ahead {
            let mut by = vec![m.back(None, None, &ends[n - 1])];
            for p in 1..n.min(cooldown as usize + 1) {
                by.push(m.back(None, None, &safe[n - 1][p - 1]));
            }
            let mut end = clear.clone();
            end.meet(&by[0]);
            ends.push(end);
            safe.push(by);
        }
        Labels { lost, safe, ends }
    }

    /// Every shot the other can fire in the turn of `s` that hits fighter `v`, at once or whatever it does
    /// then: `hit(our go, the other's go, which shot)`. Blasts in the air slow `v`, their hits and other shots
    /// are left out. Returns the goes of both, `v`'s first; none for the other when it cannot fire.
    fn each_hit(&self, shots: &Ways, s: &State, v: usize, mut hit: impl FnMut(usize, usize, usize)) -> [Vec<usize>; 2] {
        let m = self.m;
        let ((a, wa), (b, wb)) = (self.at(s, v), self.at(s, 1 - v));
        let ours = self.goes(s, v, wa);
        let list = |l: &[(usize, Waits)]| l.iter().map(|g| g.0).collect();
        if s.fighters[1 - v].cd_attack[self.gun] > 0 || wb.2 > 0 {
            return [list(&ours), Vec::new()];
        }
        let theirs = self.goes(s, 1 - v, wb);
        // what slows it from the next tick on
        let slows = s.areas().iter().filter(|x| x.owner as usize != v).map(|x| self.blast(x, s.tick + 1)).fold(Threat::default(), |t, x| t.with(&x)).slows;
        let ends: Vec<(usize, Waits, Option<usize>)> =
            ours.iter().map(|(g, w)| (*g, *w, m.waits.iter().position(|x| (x.step, x.dash, x.held) == *w).filter(|_| slows.is_empty()))).collect();
        for (gb, _) in &theirs {
            for (ga, w, known) in &ends {
                let (a2, b2) = m.after(a, b, *ga, *gb);
                let from = m.place[b2 as usize] as usize;
                for shot in &self.across[from][m.place[a2 as usize] as usize] {
                    let shot = *shot as usize;
                    let hits = match known {
                        Some(w) => bit(&shots[shot][from].as_ref().unwrap()[*w], a2 as usize),
                        None => {
                            let t = &self.aims[from][shot].1.hits;
                            kind(*ga) != 2 && bit(&t[0], a2 as usize) || !self.out_of_way(a2, *w, &t[1..], &slows)
                        }
                    };
                    if hits {
                        hit(*ga, *gb, shot);
                    }
                }
            }
        }
        [list(&ours), list(&theirs)]
    }

    fn at(&self, s: &State, i: usize) -> (u16, Waits) {
        let f = &s.fighters[i];
        (self.m.tile_at(f.pos), (f.cd_move, f.cd_dash, if f.state == FState::Idle { 0 } else { f.state_end - s.tick + 1 }))
    }

    /// What fighter `i` with these waits can do with its feet, and its waits after it.
    fn goes(&self, s: &State, i: usize, w: Waits) -> Vec<(usize, Waits)> {
        let slowed = crate::step::slow_penalty(&self.e.map, s, i, s.tick) > 0;
        let t = self.m.tile_at(s.fighters[i].pos);
        (0..GOS).filter(|g| self.m.solo[self.m.place[t as usize] as usize][*g].is_some()).filter_map(|g| Some((g, self.waited(w, kind(g), slowed)?))).collect()
    }

    /// The turn of `s` with the gun of the other ready, for fighter `v` in any state: L it is hit by a shot of
    /// this turn whatever it does, S it has a go after which none hits, G neither; and which goes are sure.
    /// Blasts in the air slow it, their hits and other shots are left out. `shots` is `shots()`.
    pub fn turn(&self, shots: &Ways, s: &State, v: usize) -> (u8, [bool; GOS]) {
        let (mut sure, mut open) = ([false; GOS], [false; GOS]);
        // how many of our goes a shot hits, by the other's go and the shot
        let mut hits = vec![0; GOS * shots.len()];
        let [ours, _] = self.each_hit(shots, s, v, |ga, gb, shot| {
            hits[gb * shots.len() + shot] += 1;
            open[ga] = true;
        });
        ours.iter().for_each(|g| sure[*g] = !open[*g]);
        (if hits.contains(&ours.len()) { b'L' } else if sure.contains(&true) { b'S' } else { b'G' }, sure)
    }

    /// How open each go of fighter `v` in the turn of `s` leaves it to a shot fired in this turn, 0 to 1: of
    /// the other's goes, the share after which some shot hits it, each counted by how many of `v`'s goes
    /// the best such shot hits. 0: no shot can hit it (the sure ones of `turn`). None: it may not go there.
    pub fn open(&self, shots: &Ways, s: &State, v: usize) -> [Option<f32>; GOS] {
        let n = shots.len();
        let mut hits = vec![0u32; GOS * n];
        let mut by = Vec::new();
        let [ours, theirs] = self.each_hit(shots, s, v, |ga, gb, shot| {
            hits[gb * n + shot] |= 1 << ga;
            by.push((ga, gb, shot));
        });
        let mut best = [[0u32; GOS]; GOS];
        for (ga, gb, shot) in by {
            best[ga][gb] = best[ga][gb].max(hits[gb * n + shot].count_ones());
        }
        let mut out = [None; GOS];
        for g in &ours {
            out[*g] = Some(best[*g].iter().sum::<u32>() as f32 / (ours.len() * theirs.len().max(1)) as f32);
        }
        out
    }

    /// Of the goes fighter `v` has in the turn of `s`, those after which it can still get out of the way
    /// of all of `t` (from this tick on). None: it may not go there.
    pub fn gets_out_after(&self, s: &State, v: usize, t: &Threat) -> [Option<bool>; GOS] {
        let mut out = [None; GOS];
        let (a, w) = self.at(s, v);
        for (g, w2) in self.goes(s, v, w) {
            let a2 = self.m.solo[self.m.place[a as usize] as usize][g].unwrap();
            let clear = kind(g) == 2 || !bit(t.hit(0), a2 as usize);
            out[g] = Some(clear && self.out_of_way(a2, w2, t.hits.get(1..).unwrap_or(&[]), t.slows.get(1..).unwrap_or(&[])));
        }
        out
    }
}

/// Positions by the wait of the other's weapon, before the turn.
pub struct Labels {
    /// it can force a hit within the ticks looked ahead (the one with the weapon first)
    lost: Vec<Layer>,
    /// by ticks ahead and its wait: it can surely be kept from hitting for so long (the other first)
    safe: Vec<Vec<Layer>>,
    /// where a turn that starts with the weapon ready has to end to stay safe for so many ticks more
    ends: Vec<Layer>,
}

impl Labels {
    pub fn lost(&self, p: usize) -> &Layer {
        &self.lost[p]
    }
    /// None: everywhere, it can't be ready by then.
    pub fn safe(&self, ahead: usize, p: usize) -> Option<&Layer> {
        self.safe[ahead].get(p)
    }
    /// Where the turn has to end to stay safe for `ahead` ticks, this one with them.
    pub fn ends(&self, ahead: usize, p: usize) -> Option<&Layer> {
        if p == 0 {
            Some(&self.ends[ahead - 1])
        } else {
            self.safe(ahead - 1, p - 1)
        }
    }
}

impl Layer {
    /// Adds the positions of `o`.
    pub fn join(&mut self, o: &Layer) {
        for (a, b) in self.boards.iter_mut().zip(&o.boards) {
            (0..WORDS).for_each(|i| a[i] |= b[i]);
        }
    }
    /// Keeps only the positions that are in `o` as well.
    pub fn meet(&mut self, o: &Layer) {
        for (a, b) in self.boards.iter_mut().zip(&o.boards) {
            (0..WORDS).for_each(|i| a[i] &= b[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{position, turn_of};
    use super::*;
    use crate::geom::add;
    use crate::turn::{AttackIn, TargetIn};
    use crate::RawTurn;

    struct Dice(u64);
    impl Dice {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) % n as u64) as usize
        }
    }

    /// Two fighters at most `apart` tiles from each other; the first may be slowed, stunned or in a blast to come.
    fn some(d: &Dodge, dice: &mut Dice, apart: i32, odd: bool) -> State {
        let tiles = &d.m.tiles;
        loop {
            let (a, b) = (d.m.tile(tiles[dice.below(tiles.len())]), d.m.tile(tiles[dice.below(tiles.len())]));
            if a == b || chebyshev(a, b) > apart {
                continue;
            }
            let w = [0, 1].map(|_| d.m.waits[if dice.below(3) == 0 { 0 } else { dice.below(d.m.waits.len()) }]);
            let mut s = position(d.e, [a, b], w);
            s.tick = 20;
            for i in 0..2 {
                if w[i].held > 0 {
                    s.fighters[i].state_end = s.tick + w[i].held - 1;
                }
            }
            if odd {
                let f = &mut s.fighters[0];
                match dice.below(3) {
                    0 => (f.state, f.state_end, f.cd_dash) = (FState::Stunned, s.tick + dice.below(3) as i32, dice.below(9) as i32),
                    1 if f.state == FState::Idle => f.cd_move = 2 + dice.below(2) as i32,
                    _ => {}
                }
                if dice.below(2) == 0 {
                    let AttackKind::Area { fuse, radius, slow, .. } = d.e.rules.attacks[d.frost].kind else { unreachable!() };
                    let k = dice.below(fuse as usize) as i32;
                    s.areas[0] = Area { id: 9, owner: 1, attack: d.frost as u8, pos: s.fighters[0].pos, origin: b, damage: 14, radius, slow, launched_tick: s.tick - 1 - k, explodes_tick: s.tick - 1 - k + fuse };
                    s.n_areas = 1;
                }
            }
            return s;
        }
    }

    /// Whether fighter 0 can come out with all its hp, by playing every turn in the engine.
    fn unhurt(e: &Engine, s: &State) -> bool {
        let mut at = vec![*s];
        while at.iter().any(|s| s.n_projectiles > 0 || s.n_areas > 0) {
            let mut next: Vec<State> = Vec::new();
            for s in &at {
                for go in 0..GOS {
                    let mut t = *s;
                    e.step(&mut t, &[turn_of(go), RawTurn::IDLE]);
                    let key = |s: &State| (s.fighters[0].pos, s.fighters[0].cd_move, s.fighters[0].cd_dash, s.fighters[0].state == FState::Idle);
                    if t.fighters[0].hp == s.fighters[0].hp && !next.iter().any(|o| key(o) == key(&t)) {
                        next.push(t);
                    }
                }
            }
            if next.is_empty() {
                return false;
            }
            at = next;
        }
        true
    }

    #[test]
    fn a_fighter_gets_out_of_the_way_when_the_engine_says_so() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |_| true);
        let d = Dodge::new(&e, &m);
        let (mut dice, mut seen) = (Dice(5), [0; 2]);
        for n in 0..600 {
            let mut s = some(&d, &mut dice, 6, n % 2 == 0);
            // the other out of the way, its shot aimed near us, a tick or none under way
            let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
            let aim = [a[0] - b[0] + dice.below(3) as i32 - 1, a[1] - b[1] + dice.below(3) as i32 - 1];
            if aim != [0, 0] {
                let mut p = Projectile { id: 8, owner: 1, attack: d.gun as u8, damage: 12, ..fired(&e.rules, d.gun, b, aim).unwrap() };
                if dice.below(2) == 0 || fly_on(&e.map, &mut p, &mut Vec::new()) {
                    (s.projectiles[0], s.n_projectiles) = (p, 1);
                }
            }
            s.fighters[1].pos = *[[0, 0], [20, 20]].iter().max_by_key(|p| chebyshev(**p, a)).unwrap();
            let want = unhurt(&e, &s);
            let t = d.in_the_air(&s, 0);
            assert_eq!(d.gets_out(&s.fighters[0], s.tick, &t), want, "{s:?}");
            if let Some(w) = m.waits.iter().position(|w| *w == super::super::wait_of(&s, 0)) {
                assert_eq!(bit(&d.outs(&t)[w], m.tile_at(a) as usize), want, "{s:?}");
            }
            seen[want as usize] += 1;
        }
        assert!(seen.iter().all(|n| *n > 60), "{seen:?}");
    }

    /// `turn` by trying every go of both and every way to aim in the engine, and some points far away.
    fn tried(d: &Dodge, s: &State, dice: &mut Dice) -> (u8, [bool; GOS]) {
        let e = d.e;
        let may = |i: usize, g: usize| {
            let f = &s.fighters[i];
            g == 0 || f.state == FState::Idle && if g < 9 { f.cd_move == 0 && !e.map.step_blocked(f.pos, g as u8 - 1) } else { f.cd_dash == 0 }
        };
        let ours: Vec<usize> = (0..GOS).filter(|g| may(0, *g)).collect();
        let (mut sure, mut lost) = ([false; GOS], false);
        ours.iter().for_each(|g| sure[*g] = true);
        for gb in (0..GOS).filter(|g| may(1, *g)) {
            let mut t = *s;
            e.step(&mut t, &[RawTurn::default(), turn_of(gb)]);
            let from = t.fighters[1].pos;
            let mut aims: Vec<P> = d.all_shots(from).iter().map(|(dir, _)| add(from, *dir)).collect();
            aims.extend((0..100).map(|_| [0, 1].map(|_| dice.below(1001) as i32 - 500)));
            for aim in aims {
                let mut all = true;
                for ga in &ours {
                    let theirs = RawTurn { attack: AttackIn::Named { attack: d.gun as u8, target: TargetIn::Tile(aim) }, ..turn_of(gb) };
                    let mut t = *s;
                    t.fighters[0].hp = 100;
                    // (only its slowing counts of a blast)
                    t.areas[0].damage = 0;
                    e.step(&mut t, &[turn_of(*ga), theirs]);
                    let shot = Threat { hits: Vec::new(), slows: d.in_the_air(&t, 0).slows }.with(&t.projectiles().iter().fold(Threat::default(), |a, p| a.with(&d.shot(p))));
                    // (a blast of no damage takes one hp)
                    let hit = t.fighters[0].hp < 99 || !d.gets_out(&t.fighters[0], t.tick, &shot);
                    all &= hit;
                    sure[*ga] &= !hit;
                }
                lost |= all;
            }
        }
        (if lost { b'L' } else if sure.contains(&true) { b'S' } else { b'G' }, sure)
    }

    #[test]
    fn a_turn_is_what_trying_every_shot_gives() {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |_| true);
        let d = Dodge::new(&e, &m);
        let (shots, mut dice, mut seen) = (d.shots(), Dice(11), std::collections::BTreeMap::new());
        let l = d.labels(&shots, e.rules.attacks[d.gun].cooldown, 3);
        for n in 0..120 {
            let s = some(&d, &mut dice, 5, n % 2 == 0);
            let got = d.turn(&shots, &s, 0);
            assert_eq!(got, tried(&d, &s, &mut dice), "{s:?}");
            *seen.entry(got.0).or_insert(0) += 1;
            let w = [0, 1].map(|i| m.waits.iter().position(|w| *w == super::super::wait_of(&s, i)));
            if let ([Some(wa), Some(wb)], 0) = (w, s.n_areas) {
                let (a, b) = (m.tile_at(s.fighters[0].pos), m.tile_at(s.fighters[1].pos));
                assert_eq!(m.has(l.safe(1, 0).unwrap(), a, b, wa, wb), got.0 == b'S', "{s:?}");
                assert!(got.0 != b'L' || m.has(l.lost(0), b, a, wb, wa), "{s:?}");
                for (ahead, p) in [(1, 0), (2, 0), (2, 1), (3, 0), (3, 1), (3, 2)] {
                    let sure = |c: super::super::Choice| c.escapes == 0;
                    let want = l.ends(ahead, p).is_none_or(|l| m.choices(l, a, b, wa, wb).any(sure));
                    assert_eq!(m.has(l.safe(ahead, p).unwrap(), a, b, wa, wb), want, "{ahead} {p} {s:?}");
                }
            }
        }
        assert!(seen.len() == 3 && seen.values().all(|n| *n > 10), "{seen:?}");
    }
}
