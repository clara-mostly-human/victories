//! The movement map: every position two fighters can be in when nobody attacks, and what every
//! step, dash and standing still leads to.
//!
//! A position is both fighters' tiles and both fighters' waits (how long until each may step and
//! dash again). Weapons, hp, the zone and the pads are left out: none of them changes where a
//! move leads, so they are laid beside the position (a zone stage is one board of tiles, a pad
//! is one tile).
//!
//! The map is kept in a form made for working backwards with both fighters moving at once. A
//! [`Layer`] holds one bit a position: a board of the other fighter's tiles for each of our
//! tiles and each pair of waits. [`MoveMap::back`] answers "from where can we make sure of being
//! in this set one tick later, whatever they do" for 64 positions at a time, and
//! [`MoveMap::choices`] says for one position how many of their replies get out of each of our
//! moves.
//!
//! What runs on its own clock needs no place in the position either: a goal that needs a weapon
//! ready in k ticks, a pad that restocks in k ticks or a zone that closes in k ticks is a goal
//! that is only given to `back` for the ticks from k on.
//!
//! Where a move leads comes from the engine itself (`step`), and [`MoveMap::check`] plays every
//! move of every position through the engine again and compares.

#[path = "dangers.rs"]
pub mod dangers;
#[path = "chances.rs"]
pub mod chances;
#[path = "deep.rs"]
pub mod deep;
#[path = "facts.rs"]
pub mod facts;
#[path = "races.rs"]
pub mod races;

use crate::geom::{add, chebyshev, DIR_VEC, P};
use crate::state::{FState, State};
use crate::{Engine, RawTurn};

/// What a fighter does with its feet in a tick: 0 stands still, 1 to 8 step, 9 to 16 dash
/// (directions as `DIR_VEC`).
pub const GOS: usize = 17;
const WORDS: usize = 7;

/// One bit a tile of the map, row by row.
pub type Board = [u64; WORDS];
const EMPTY: Board = [0; WORDS];

#[inline]
fn bit(b: &Board, t: usize) -> bool {
    b[t >> 6] >> (t & 63) & 1 != 0
}
#[inline]
fn put(b: &mut Board, t: usize, on: bool) {
    let m = 1u64 << (t & 63);
    if on {
        b[t >> 6] |= m
    } else {
        b[t >> 6] &= !m
    }
}
/// The board whose bit `t` is bit `t + by` of `b`.
#[inline]
fn slid(b: &Board, by: i32) -> Board {
    let mut out = EMPTY;
    let n = by.unsigned_abs() as usize;
    let (w, s) = (n >> 6, (n & 63) as u32);
    if by >= 0 {
        for i in 0..WORDS - w {
            out[i] = b[i + w] >> s;
            if s > 0 && i + w + 1 < WORDS {
                out[i] |= b[i + w + 1] << (64 - s);
            }
        }
    } else {
        for i in w..WORDS {
            out[i] = b[i - w] << s;
            if s > 0 && i > w {
                out[i] |= b[i - w - 1] >> (64 - s);
            }
        }
    }
    out
}

#[inline]
pub fn turn_of(go: usize) -> RawTurn {
    match go {
        0 => RawTurn::IDLE,
        1..=8 => RawTurn::step(go as u8 - 1),
        _ => RawTurn::dash(go as u8 - 9),
    }
}
/// 0 stand still, 1 step, 2 dash
#[inline]
fn kind(go: usize) -> usize {
    match go {
        0 => 0,
        1..=8 => 1,
        _ => 2,
    }
}

/// How long a fighter still waits, in ticks: 0 = now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wait {
    pub step: i32,
    pub dash: i32,
    /// ticks in which it can do nothing at all (just dashed)
    pub held: i32,
}

/// A symmetry of the map: left-right and / or top-bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mirror {
    pub x: bool,
    pub y: bool,
}

/// One move of theirs that our move changes (or the other way round): they stand on `b`, we end
/// on `a2` and they on `b2`.
#[derive(Clone, Copy, Debug)]
struct Clash {
    b: u16,
    a2: u16,
    b2: u16,
}

#[derive(Clone)]
pub struct MoveMap {
    w: usize,
    h: usize,
    pub waits: Vec<Wait>,
    /// per wait, the wait after standing still, a step, a dash (None: it may not)
    next: Vec<[Option<u8>; 3]>,
    pub floor: Board,
    /// floor tiles in order, and each tile's place in that list
    pub tiles: Vec<u16>,
    place: Vec<u16>,
    /// the symmetries in use, "no change" first
    pub mirrors: Vec<Mirror>,
    /// the floor tiles we are looked at from: one of each set of mirror images
    pub homes: Vec<u16>,
    /// by tile, the place of a home in `homes`
    home_nr: Vec<u16>,
    /// per floor tile, its home and the mirror that takes it there
    home_of: Vec<(u16, Mirror)>,
    /// where a move leads with nobody in the way, by tile and go; a blocked step is no move
    solo: Vec<[Option<u16>; GOS]>,
    /// for their dash in a direction: the tiles it runs 0, 1, 2, ... tiles from
    runs: Vec<Vec<Board>>,
    /// for their step in a direction: the tiles it can be made from
    steps: Vec<Board>,
    /// per home, our go and their go: the tiles of theirs where the two get in each other's way
    clashes: Vec<Vec<Clash>>,
}

/// One of our moves from a position, and what their replies make of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub go: usize,
    /// the moves they can make
    pub replies: u32,
    /// how many of those lead out of the set asked about
    pub escapes: u32,
}

/// A set of positions, one bit each: for our tile, our wait and their wait, the board of their
/// tiles.
#[derive(Clone, PartialEq, Eq)]
pub struct Layer {
    boards: Vec<Board>,
}

/// What a program needs to make the step back by itself, the GPU's for one (crates/movegpu).
pub struct Parts<'a> {
    pub w: usize,
    pub h: usize,
    pub next: &'a [[Option<u8>; 3]],
    /// by tile, its place in `tiles` (MAX: a wall)
    pub place: &'a [u16],
    /// by tile, the place of a home in `homes`
    pub home_nr: &'a [u16],
    /// by the tile's place: its home and the mirror that takes it there
    pub home_of: &'a [(u16, Mirror)],
    /// by the tile's place and go: where it leads with nobody in the way
    pub solo: &'a [[Option<u16>; GOS]],
    pub runs: &'a [Vec<Board>],
    pub steps: &'a [Board],
    /// by home, our go and theirs: (their tile, where we end, where they end) if the two get in each other's way
    pub clashes: Vec<Vec<(u16, u16, u16)>>,
}

impl Layer {
    /// By our tile's place, our wait and theirs.
    pub fn boards(&self) -> &[Board] {
        &self.boards
    }
    pub fn of(boards: Vec<Board>) -> Layer {
        Layer { boards }
    }
    /// The positions in this set or in the other.
    pub fn or(&self, other: &Layer) -> Layer {
        let mut out = self.clone();
        for (b, c) in out.boards.iter_mut().zip(&other.boards) {
            for (x, y) in b.iter_mut().zip(c) {
                *x |= y;
            }
        }
        out
    }
}

impl MoveMap {
    /// Reads the map of `e` off the engine. `keep` says which mirrors may be used (a set of
    /// positions that names one pad of two alike is not the same after a top-bottom mirror).
    pub fn new(e: &Engine, keep: impl Fn(Mirror) -> bool) -> MoveMap {
        let (w, h) = (e.map.w as usize, e.map.h as usize);
        assert!(w * h <= WORDS * 64, "map too large for a board");
        let tiles: Vec<u16> = e.map.floor_tiles().map(|p| (p[1] as usize * w + p[0] as usize) as u16).collect();
        let mut place = vec![u16::MAX; w * h];
        let mut floor = EMPTY;
        for (i, t) in tiles.iter().enumerate() {
            place[*t as usize] = i as u16;
            put(&mut floor, *t as usize, true);
        }
        let mut mirrors = vec![Mirror { x: false, y: false }];
        for m in [Mirror { x: true, y: false }, Mirror { x: false, y: true }, Mirror { x: true, y: true }] {
            if keep(m) && tiles.iter().all(|t| place[flip(w, h, *t as usize, m)] != u16::MAX) {
                mirrors.push(m);
            }
        }
        let home_of: Vec<(u16, Mirror)> =
            tiles.iter().map(|t| mirrors.iter().map(|m| (flip(w, h, *t as usize, *m) as u16, *m)).min_by_key(|x| x.0).unwrap()).collect();
        let homes: Vec<u16> = tiles.iter().zip(&home_of).filter(|(t, h)| **t == h.0).map(|(t, _)| *t).collect();
        let mut home_nr = vec![u16::MAX; w * h];
        homes.iter().enumerate().for_each(|(i, t)| home_nr[*t as usize] = i as u16);
        let (waits, next) = learn_waits(e);
        let mut m = MoveMap { w, h, waits, next, floor, tiles, place, mirrors, homes, home_nr, home_of, solo: Vec::new(), runs: Vec::new(), steps: Vec::new(), clashes: Vec::new() };
        m.learn_moves(e);
        m
    }

    pub fn parts(&self) -> Parts<'_> {
        Parts {
            w: self.w,
            h: self.h,
            next: &self.next,
            place: &self.place,
            home_nr: &self.home_nr,
            home_of: &self.home_of,
            solo: &self.solo,
            runs: &self.runs,
            steps: &self.steps,
            clashes: self.clashes.iter().map(|c| c.iter().map(|c| (c.b, c.a2, c.b2)).collect()).collect(),
        }
    }
    pub fn image(&self, t: u16, m: Mirror) -> u16 {
        flip(self.w, self.h, t as usize, m) as u16
    }

    pub fn tile(&self, t: u16) -> P {
        [t as i32 % self.w as i32, t as i32 / self.w as i32]
    }
    pub fn tile_at(&self, p: P) -> u16 {
        (p[1] * self.w as i32 + p[0]) as u16
    }
    pub fn is_floor(&self, p: P) -> bool {
        (0..self.w as i32).contains(&p[0]) && (0..self.h as i32).contains(&p[1]) && bit(&self.floor, self.tile_at(p) as usize)
    }
    pub fn n_waits(&self) -> usize {
        self.waits.len()
    }

    fn learn_moves(&mut self, e: &Engine) {
        let ready = Wait { step: 0, dash: 0, held: 0 };
        let play = |a: u16, b: u16, ga: usize, gb: usize| {
            let mut s = position(e, [self.tile(a), self.tile(b)], [ready, ready]);
            e.step(&mut s, &[turn_of(ga), turn_of(gb)]);
            (self.tile_at(s.fighters[0].pos), self.tile_at(s.fighters[1].pos))
        };
        let far = |a: u16| *self.tiles.iter().max_by_key(|b| chebyshev(self.tile(a), self.tile(**b))).unwrap();
        let blocked = |t: u16, go: usize| kind(go) == 1 && e.map.step_blocked(self.tile(t), go as u8 - 1);
        let solo: Vec<[Option<u16>; GOS]> = self
            .tiles
            .iter()
            .map(|a| std::array::from_fn(|go| if blocked(*a, go) { None } else { Some(play(*a, far(*a), go, 0).0) }))
            .collect();
        let reach = e.rules.dash_distance as usize;
        let mut runs = vec![vec![EMPTY; reach + 1]; 8];
        let mut steps = vec![EMPTY; 8];
        for (t, to) in self.tiles.iter().zip(&solo) {
            for d in 0..8 {
                let n = chebyshev(self.tile(*t), self.tile(to[9 + d].unwrap())) as usize;
                put(&mut runs[d][n], *t as usize, true);
                put(&mut steps[d], *t as usize, to[1 + d].is_some());
            }
        }
        // two fighters can only meet when both dashes together span the gap between them
        let near = 2 * e.rules.dash_distance;
        let clashes = parallel(self.homes.len(), |hi| {
            let a = self.homes[hi];
            let mut out = vec![Vec::new(); GOS * GOS];
            for b in self.tiles.iter().filter(|b| **b != a && chebyshev(self.tile(a), self.tile(**b)) <= near) {
                for ga in (0..GOS).filter(|g| !blocked(a, *g)) {
                    for gb in (0..GOS).filter(|g| !blocked(*b, *g)) {
                        let (a2, b2) = play(a, *b, ga, gb);
                        let alone = (solo[self.place[a as usize] as usize][ga].unwrap(), solo[self.place[*b as usize] as usize][gb].unwrap());
                        if (a2, b2) != alone {
                            out[ga * GOS + gb].push(Clash { b: *b, a2, b2 });
                        }
                    }
                }
            }
            out
        });
        self.clashes = clashes.into_iter().flatten().collect();
        (self.solo, self.runs, self.steps) = (solo, runs, steps);
    }

    /// May a fighter on tile `t` with wait `x` make this go, and what does it wait after?
    #[inline]
    pub fn may(&self, t: u16, x: usize, go: usize) -> Option<usize> {
        self.solo[self.place[t as usize] as usize][go]?;
        self.next[x][kind(go)].map(|n| n as usize)
    }

    /// Where both stand after a tick, from any two floor tiles, whatever their waits allow.
    pub fn after(&self, a: u16, b: u16, ga: usize, gb: usize) -> (u16, u16) {
        let (home, m) = self.home_of[self.place[a as usize] as usize];
        let f = |t: u16| flip(self.w, self.h, t as usize, m) as u16;
        let (hb, hga, hgb) = (f(b), flip_go(ga, m), flip_go(gb, m));
        let hi = self.home_nr[home as usize] as usize;
        match self.clashes[(hi * GOS + hga) * GOS + hgb].iter().find(|c| c.b == hb) {
            Some(c) => (f(c.a2), f(c.b2)),
            None => {
                let to = |t: u16, go: usize| self.solo[self.place[t as usize] as usize][go].unwrap_or(t);
                (to(a, ga), to(b, gb))
            }
        }
    }

    /// The tiles a move can end on, whoever is in its way: where it leads alone, and every tile it can be stopped on.
    pub fn stops(&self, t: u16, go: usize) -> impl Iterator<Item = u16> + '_ {
        let end = self.solo[self.place[t as usize] as usize][go].unwrap_or(t);
        let (a, b) = (self.tile(t), self.tile(end));
        let (dx, dy) = ((b[0] - a[0]).signum(), (b[1] - a[1]).signum());
        (0..=chebyshev(a, b)).map(move |k| self.tile_at([a[0] + dx * k, a[1] + dy * k]))
    }

    /// Where a move leads with nobody in the way.
    pub fn alone(&self, t: u16, go: usize) -> u16 {
        self.solo[self.place[t as usize] as usize][go].unwrap_or(t)
    }

    /// The home of a floor tile, and the mirror that takes it there.
    pub fn home_of(&self, t: u16) -> (u16, Mirror) {
        self.home_of[self.place(t)]
    }

    /// A move in a mirror.
    pub fn flip_go(&self, go: usize, m: Mirror) -> usize {
        flip_go(go, m)
    }

    /// A tile in a mirror.
    pub fn image(&self, t: u16, m: Mirror) -> u16 {
        flip(self.w, self.h, t as usize, m) as u16
    }

    /// How far a dash goes.
    pub fn dash(&self) -> i32 {
        self.runs[0].len() as i32 - 1
    }

    /// The place of a floor tile in `tiles`.
    pub fn place(&self, t: u16) -> usize {
        self.place[t as usize] as usize
    }

    // ---------------------------------------------------------------- how many

    /// Placements of the two fighters on two different tiles: all, mirror images once, and with
    /// the two fighters changing places counted once as well.
    pub fn placements(&self) -> [u64; 3] {
        let n = self.tiles.len() as u64;
        let (mut once, mut pairs) = (n * (n - 1), n * (n - 1));
        for m in &self.mirrors[1..] {
            let on_it = self.tiles.iter().filter(|t| flip(self.w, self.h, **t as usize, *m) == **t as usize).count() as u64;
            once += on_it * on_it.saturating_sub(1);
            pairs += on_it * on_it.saturating_sub(1) + (n - on_it);
        }
        let k = self.mirrors.len() as u64;
        [n * (n - 1), once / k, pairs / (2 * k)]
    }

    /// As `placements`, each with every pair of `per` states of a fighter.
    pub fn with_states(&self, per: u64) -> [u64; 3] {
        let [all, once, pairs] = self.placements();
        // swapping the fighters leaves a position as it was only when both are in the same state
        let same = 2 * pairs - once;
        [all * per * per, once * per * per, (once * per * per + same * per) / 2]
    }

    /// Bytes of the whole map: every move of every position.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.solo[..]) + self.clashes.iter().map(|c| c.len() * std::mem::size_of::<Clash>()).sum::<usize>()
            + (self.runs.iter().map(Vec::len).sum::<usize>() + self.steps.len()) * std::mem::size_of::<Board>()
    }

    /// Joint moves over all positions, mirror images once (by homes: a placement with one fighter
    /// on a mirror line may be counted twice).
    pub fn moves(&self) -> u64 {
        let per_tile = |t: u16, x: usize| (0..GOS).filter(|g| self.may(t, x, *g).is_some()).count() as u64;
        let all = |t: u16| (0..self.n_waits()).map(|x| per_tile(t, x)).sum::<u64>();
        let theirs: u64 = self.tiles.iter().map(|t| all(*t)).sum();
        self.homes.iter().map(|a| all(*a) * (theirs - all(*a))).sum()
    }

    // ---------------------------------------------------------------- sets of positions

    #[inline]
    fn at(&self, a: u16, wa: usize, wb: usize) -> usize {
        (self.place[a as usize] as usize * self.waits.len() + wa) * self.waits.len() + wb
    }

    pub fn has(&self, l: &Layer, a: u16, b: u16, wa: usize, wb: usize) -> bool {
        bit(&l.boards[self.at(a, wa, wb)], b as usize)
    }

    /// The mirror image a position is counted by: our tile is a home (on a map with both mirrors
    /// the top left quarter, x and y up to the middle), and with our tile on a mirror line theirs
    /// is the first of the two in row order.
    pub fn home(&self, a: u16, b: u16) -> (u16, u16, Mirror) {
        let image = |t: u16, m: &Mirror| flip(self.w, self.h, t as usize, *m) as u16;
        self.mirrors.iter().map(|m| (image(a, m), image(b, m), *m)).min_by_key(|x| (x.0, x.1)).unwrap()
    }

    /// The place of a wait in `waits`: 0 = may step / dash this turn. None: no fighter that only
    /// moves waits like that. (A dash wait of 11, the turn after a dash, is also the turn in which
    /// it can do nothing.)
    pub fn wait(&self, step: i32, dash: i32) -> Option<usize> {
        self.waits.iter().position(|w| w.step == step && w.dash == dash)
    }

    /// The number of a position, the same for its mirror images: below homes x waits x waits x
    /// tiles of the board.
    pub fn number(&self, a: u16, b: u16, wa: usize, wb: usize) -> u32 {
        let (a, b, _) = self.home(a, b);
        let (hi, n) = (self.homes.binary_search(&a).unwrap(), self.waits.len());
        (((hi * n + wa) * n + wb) * self.w * self.h + b as usize) as u32
    }

    /// The empty set.
    pub fn none(&self) -> Layer {
        Layer { boards: vec![EMPTY; self.tiles.len() * self.waits.len() * self.waits.len()] }
    }

    /// Puts the positions with us on `a`, them on `b` and waits that pass `ours` and `theirs`
    /// into the set, with their mirror images.
    pub fn mark(&self, l: &mut Layer, a: P, b: P, ours: impl Fn(Wait) -> bool, theirs: impl Fn(Wait) -> bool) {
        let (a, b) = (self.tile_at(a), self.tile_at(b));
        for m in &self.mirrors {
            let (a, b) = (flip(self.w, self.h, a as usize, *m) as u16, flip(self.w, self.h, b as usize, *m));
            for wa in (0..self.n_waits()).filter(|w| ours(self.waits[*w])) {
                for wb in (0..self.n_waits()).filter(|w| theirs(self.waits[*w])) {
                    let at = self.at(a, wa, wb);
                    put(&mut l.boards[at], b, true);
                }
            }
        }
    }

    /// The set of all positions for which `f(our tile, their tile, our wait, their wait)`. `f`
    /// has to give mirror images the same answer.
    pub fn layer(&self, f: impl Fn(P, P, Wait, Wait) -> bool + Sync) -> Layer {
        let n = self.waits.len();
        self.spread(parallel(self.homes.len(), |hi| {
            let a = self.homes[hi];
            let mut out = vec![EMPTY; n * n];
            for b in self.tiles.iter().filter(|b| **b != a) {
                for wa in 0..n {
                    for wb in 0..n {
                        if f(self.tile(a), self.tile(*b), self.waits[wa], self.waits[wb]) {
                            put(&mut out[wa * n + wb], *b as usize, true);
                        }
                    }
                }
            }
            out
        }))
    }

    /// Fills in the mirror images of what was worked out for our home tiles.
    fn spread(&self, homes: Vec<Vec<Board>>) -> Layer {
        let n = self.waits.len() * self.waits.len();
        let per = parallel(self.tiles.len(), |i| {
            let (home, m) = self.home_of[i];
            let from = &homes[self.homes.binary_search(&home).unwrap()];
            if m == self.mirrors[0] {
                from.clone()
            } else {
                from.iter().map(|b| self.flipped(b, m)).collect()
            }
        });
        let mut boards = Vec::with_capacity(self.tiles.len() * n);
        per.into_iter().for_each(|p| boards.extend(p));
        Layer { boards }
    }

    fn flipped(&self, b: &Board, m: Mirror) -> Board {
        let mut out = EMPTY;
        let row_mask = (1u64 << self.w) - 1;
        for y in 0..self.h {
            let at = y * self.w;
            let mut row = b[at >> 6] >> (at & 63);
            if (at & 63) + self.w > 64 {
                row |= b[(at >> 6) + 1] << (64 - (at & 63));
            }
            row &= row_mask;
            if row == 0 {
                continue;
            }
            if m.x {
                row = row.reverse_bits() >> (64 - self.w);
            }
            let to = if m.y { self.h - 1 - y } else { y } * self.w;
            out[to >> 6] |= row << (to & 63);
            if (to & 63) + self.w > 64 {
                out[(to >> 6) + 1] |= row >> (64 - (to & 63));
            }
        }
        out
    }

    /// Their tiles that make different positions with us on this home. A mirror that leaves our
    /// tile where it is makes two of their tiles the same position.
    fn first(&self, home: u16) -> Board {
        let image = |t: u16, m: &Mirror| flip(self.w, self.h, t as usize, *m) as u16;
        let mut out = EMPTY;
        for b in &self.tiles {
            let first = self.mirrors.iter().filter(|m| image(home, m) == home).all(|m| image(*b, m) >= *b);
            put(&mut out, *b as usize, first && *b != home);
        }
        out
    }

    /// Positions in the set, mirror images once.
    pub fn count(&self, l: &Layer) -> u64 {
        let n = self.waits.len() * self.waits.len();
        let on = |a: &u16| {
            let (at, first) = (self.at(*a, 0, 0), self.first(*a));
            l.boards[at..at + n].iter().map(|b| (0..WORDS).map(|i| (b[i] & first[i]).count_ones() as u64).sum::<u64>()).sum::<u64>()
        };
        self.homes.iter().map(on).sum()
    }

    /// Positions outside `then`, mirror images once, by how many of their replies get out of our
    /// best move into it: at 0 none does, at `GOS` no move of ours can lead there at all.
    pub fn by_escapes(&self, then: &Layer) -> [u64; GOS + 1] {
        let n = self.waits.len();
        let per = parallel(self.homes.len(), |hi| {
            let a = self.homes[hi];
            let first = self.first(a);
            let mut out = [0; GOS + 1];
            for b in self.tiles.iter().filter(|b| bit(&first, **b as usize)) {
                for wa in 0..n {
                    for wb in (0..n).filter(|wb| !self.has(then, a, *b, wa, *wb)) {
                        let best = self.choices(then, a, *b, wa, wb).filter(|c| c.escapes < c.replies).map(|c| c.escapes).min();
                        out[best.map_or(GOS, |x| x as usize)] += 1;
                    }
                }
            }
            out
        });
        per.iter().fold([0; GOS + 1], |x, y| std::array::from_fn(|i| x[i] + y[i]))
    }

    /// Their tiles from which their `go` leads into `b`; a step that is blocked is no move, and
    /// its tiles are all in.
    #[inline]
    fn before(&self, b: &Board, go: usize) -> Board {
        let off = |d: usize| DIR_VEC[d][1] * self.w as i32 + DIR_VEC[d][0];
        match kind(go) {
            0 => *b,
            1 => {
                let (s, can) = (slid(b, off(go - 1)), &self.steps[go - 1]);
                std::array::from_fn(|i| s[i] & can[i] | !can[i])
            }
            _ => {
                let mut out = EMPTY;
                for (n, from) in self.runs[go - 9].iter().enumerate() {
                    let s = slid(b, off(go - 9) * n as i32);
                    for i in 0..WORDS {
                        out[i] |= s[i] & from[i];
                    }
                }
                out
            }
        }
    }

    /// One tick back, both moving at once: the positions in `now`, and those in `within` where
    /// we have a move after which the position is in `then`, whatever they do.
    ///
    /// - "we can force it": `now` = the goal, `within` = None, `then` = the tick before's answer.
    /// - "we can make sure of staying out": `now` = None, `within` = everywhere outside.
    pub fn back(&self, now: Option<&Layer>, within: Option<&Layer>, then: &Layer) -> Layer {
        self.back_by(now, within, |_, _, _| None, then)
    }

    /// As `back`, where a turn can decide it: `done` says for one of our homes (by its place in `homes`), our
    /// go and theirs from which of their tiles it is ours as the turn is over, whatever `then` says, and from which it
    /// is not.
    fn back_by<'a>(&self, now: Option<&Layer>, within: Option<&Layer>, done: impl Fn(usize, usize, usize) -> Option<&'a [Board; 2]> + Sync, then: &Layer) -> Layer {
        let n = self.waits.len();
        self.spread(parallel(self.homes.len(), |hi| {
            let a = self.homes[hi];
            let mut out = vec![EMPTY; n * n];
            let mut others = self.floor;
            put(&mut others, a as usize, false);
            for wa in 0..n {
                for wb in 0..n {
                    let at = self.at(a, wa, wb);
                    let mut sure = EMPTY;
                    for ga in 0..GOS {
                        let Some(wa2) = self.may(a, wa, ga) else { continue };
                        let a2 = self.solo[self.place[a as usize] as usize][ga].unwrap();
                        let mut all = others;
                        for gb in 0..GOS {
                            let Some(wb2) = self.next[wb][kind(gb)] else { continue };
                            let wb2 = wb2 as usize;
                            let mut p = self.before(&then.boards[self.at(a2, wa2, wb2)], gb);
                            for c in &self.clashes[(hi * GOS + ga) * GOS + gb] {
                                put(&mut p, c.b as usize, bit(&then.boards[self.at(c.a2, wa2, wb2)], c.b2 as usize));
                            }
                            if let Some([ours, not]) = done(hi, ga, gb) {
                                (0..WORDS).for_each(|i| p[i] = p[i] & !not[i] | ours[i]);
                            }
                            for i in 0..WORDS {
                                all[i] &= p[i];
                            }
                            if all == EMPTY {
                                break;
                            }
                        }
                        for i in 0..WORDS {
                            sure[i] |= all[i];
                        }
                    }
                    for i in 0..WORDS {
                        out[wa * n + wb][i] = sure[i] & within.map_or(!0, |l| l.boards[at][i]) | now.map_or(0, |l| l.boards[at][i]);
                    }
                }
            }
            out
        }))
    }

    /// Our moves from this position, each with the number of their replies after which the
    /// position is not in `then`.
    pub fn choices(&self, then: &Layer, a: u16, b: u16, wa: usize, wb: usize) -> impl Iterator<Item = Choice> {
        let mut out = [None; GOS];
        for (ga, slot) in out.iter_mut().enumerate() {
            let Some(wa2) = self.may(a, wa, ga) else { continue };
            let (mut replies, mut escapes) = (0, 0);
            for gb in 0..GOS {
                let Some(wb2) = self.may(b, wb, gb) else { continue };
                let (a2, b2) = self.after(a, b, ga, gb);
                replies += 1;
                escapes += !self.has(then, a2, b2, wa2, wb2) as u32;
            }
            *slot = Some(Choice { go: ga, replies, escapes });
        }
        out.into_iter().flatten()
    }

    /// The positions not in `l`.
    pub fn outside(&self, l: &Layer) -> Layer {
        let n = self.waits.len() * self.waits.len();
        let mut out = l.clone();
        for (i, b) in out.boards.iter_mut().enumerate() {
            let a = self.tiles[i / n] as usize;
            for w in 0..WORDS {
                b[w] = !b[w] & self.floor[w];
            }
            put(b, a, false);
        }
        out
    }

    /// The same set seen from the other side: their tile and wait in place of ours.
    pub fn swapped(&self, l: &Layer) -> Layer {
        let n = self.waits.len();
        self.spread(parallel(self.homes.len(), |hi| {
            let a = self.homes[hi];
            let mut out = vec![EMPTY; n * n];
            for wa in 0..n {
                for wb in 0..n {
                    for b in self.tiles.iter().filter(|b| **b != a) {
                        if self.has(l, *b, a, wb, wa) {
                            put(&mut out[wa * n + wb], *b as usize, true);
                        }
                    }
                }
            }
            out
        }))
    }

    /// Everything that can come up from the position `from` (tiles, both ready).
    pub fn reached(&self, from: [P; 2]) -> Layer {
        let n = self.waits.len();
        let mut seen = vec![EMPTY; self.tiles.len() * n * n];
        let ready = self.waits.iter().position(|w| *w == Wait { step: 0, dash: 0, held: 0 }).unwrap();
        let mut todo = vec![(self.tile_at(from[0]), self.tile_at(from[1]), ready as u8, ready as u8)];
        while let Some((a, b, wa, wb)) = todo.pop() {
            // held once, from our home tile
            let (home, m) = self.home_of[self.place[a as usize] as usize];
            let b = flip(self.w, self.h, b as usize, m) as u16;
            let at = self.at(home, wa as usize, wb as usize);
            if bit(&seen[at], b as usize) {
                continue;
            }
            put(&mut seen[at], b as usize, true);
            for ga in 0..GOS {
                let Some(wa2) = self.may(home, wa as usize, ga) else { continue };
                for gb in 0..GOS {
                    let Some(wb2) = self.may(b, wb as usize, gb) else { continue };
                    let (a2, b2) = self.after(home, b, ga, gb);
                    todo.push((a2, b2, wa2 as u8, wb2 as u8));
                }
            }
        }
        let homes = self.homes.iter().map(|a| seen[self.at(*a, 0, 0)..self.at(*a, 0, 0) + n * n].to_vec()).collect();
        self.spread(homes)
    }

    /// Plays every move of every position with us on one of these tiles through the engine and
    /// compares; with `homes` that is every position, mirror images once. Returns how many were
    /// played and how many differ.
    pub fn check(&self, e: &Engine, ours: &[u16]) -> (u64, u64) {
        let n = self.waits.len();
        let per = parallel(ours.len(), |i| {
            let a = ours[i];
            let (mut played, mut wrong) = (0u64, 0u64);
            for b in self.tiles.iter().filter(|b| **b != a) {
                for wa in 0..n {
                    for wb in 0..n {
                        let start = position(e, [self.tile(a), self.tile(*b)], [self.waits[wa], self.waits[wb]]);
                        for ga in 0..GOS {
                            let Some(wa2) = self.may(a, wa, ga) else { continue };
                            for gb in 0..GOS {
                                let Some(wb2) = self.may(*b, wb, gb) else { continue };
                                let mut s = start;
                                e.step(&mut s, &[turn_of(ga), turn_of(gb)]);
                                let (a2, b2) = self.after(a, *b, ga, gb);
                                let same = s.fighters[0].pos == self.tile(a2)
                                    && s.fighters[1].pos == self.tile(b2)
                                    && wait_of(&s, 0) == self.waits[wa2]
                                    && wait_of(&s, 1) == self.waits[wb2];
                                played += 1;
                                wrong += !same as u64;
                            }
                        }
                    }
                }
            }
            (played, wrong)
        });
        per.into_iter().fold((0, 0), |x, y| (x.0 + y.0, x.1 + y.1))
    }
}

fn flip(w: usize, h: usize, t: usize, m: Mirror) -> usize {
    let (x, y) = (t % w, t / w);
    (if m.y { h - 1 - y } else { y }) * w + if m.x { w - 1 - x } else { x }
}

fn flip_go(go: usize, m: Mirror) -> usize {
    if go == 0 {
        return 0;
    }
    let (first, d) = if go < 9 { (1, go - 1) } else { (9, go - 9) };
    let v = DIR_VEC[d];
    let to = [if m.x { -v[0] } else { v[0] }, if m.y { -v[1] } else { v[1] }];
    first + DIR_VEC.iter().position(|x| *x == to).unwrap()
}

/// The engine's state with the fighters on these tiles with these waits, no shot in the air and
/// no pad stocked.
pub fn position(e: &Engine, at: [P; 2], waits: [Wait; 2]) -> State {
    let mut s = e.new_match(0);
    s.tick = 1;
    for i in 0..2 {
        let f = &mut s.fighters[i];
        f.pos = at[i];
        f.cd_move = waits[i].step;
        f.cd_dash = waits[i].dash;
        if waits[i].held > 0 {
            f.state = FState::Recovering;
            f.state_end = s.tick + waits[i].held - 1;
        }
    }
    s
}

/// How long fighter `i` waits, as `position` sets it.
pub fn wait_of(s: &State, i: usize) -> Wait {
    let f = &s.fighters[i];
    Wait { step: f.cd_move, dash: f.cd_dash, held: if f.state == FState::Idle { 0 } else { f.state_end - s.tick + 1 } }
}

/// Every wait a fighter that only moves can be in, from the engine: what follows standing still,
/// a step and a dash, starting with both ready.
fn learn_waits(e: &Engine) -> (Vec<Wait>, Vec<[Option<u8>; 3]>) {
    let open = e.map.floor_tiles().find(|p| !e.map.step_blocked(*p, 2)).expect("a tile with room to its right");
    let far = e.map.floor_tiles().max_by_key(|p| chebyshev(*p, open)).unwrap();
    assert!(chebyshev(add(open, DIR_VEC[2]), far) > 2 * e.rules.dash_distance);
    let mut waits = vec![Wait { step: 0, dash: 0, held: 0 }];
    let mut next = Vec::new();
    while next.len() < waits.len() {
        let from = waits[next.len()];
        let mut row = [None; 3];
        for (k, go) in [0, 3, 11].into_iter().enumerate() {
            if go != 0 && from.held > 0 || k == 1 && from.step > 0 || k == 2 && from.dash > 0 {
                continue;
            }
            let mut s = position(e, [open, far], [from, waits[0]]);
            e.step(&mut s, &[turn_of(go), RawTurn::IDLE]);
            let to = wait_of(&s, 0);
            let i = waits.iter().position(|w| *w == to).unwrap_or_else(|| {
                waits.push(to);
                waits.len() - 1
            });
            row[k] = Some(i as u8);
        }
        next.push(row);
    }
    (waits, next)
}

/// `f(0), f(1), ...` worked out on every core.
pub(crate) fn parallel<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |x| x.get()).min(n.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    let done = std::thread::scope(|sc| {
        let work = || {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= n {
                    return mine;
                }
                mine.push((i, f(i)));
            }
        };
        let hands: Vec<_> = (0..threads).map(|_| sc.spawn(work)).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect::<Vec<_>>()
    });
    for (i, x) in done {
        out[i] = Some(x);
    }
    out.into_iter().map(|x| x.unwrap()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns() -> (Engine, MoveMap) {
        let e = Engine::shipped("columns-21");
        let m = MoveMap::new(&e, |_| true);
        (e, m)
    }

    /// Every `by`-th position with us on any tile, not only a home.
    fn some(m: &MoveMap, by: usize) -> impl Iterator<Item = (u16, u16, usize, usize)> + '_ {
        let (t, n) = (m.tiles.len(), m.n_waits());
        (0..t * t * n * n).step_by(by).map(move |i| (m.tiles[i / (t * n * n)], m.tiles[i / (n * n) % t], i / n % n, i % n)).filter(|x| x.0 != x.1)
    }

    fn beside(m: &MoveMap) -> Layer {
        m.layer(|a, b, _, wb| chebyshev(a, b) == 1 && wb.held == 0)
    }

    #[test]
    fn columns_has_as_many_positions_as_counted_by_hand() {
        let (_, m) = columns();
        // 441 tiles less 31 walls; 16 floor tiles on one mirror line, 18 on the other
        assert_eq!((m.tiles.len(), m.mirrors.len()), (410, 4));
        assert_eq!(m.placements(), [410 * 409, (410 * 409 + 16 * 15 + 18 * 17) / 4, (410 * 409 + 16 * 15 + 18 * 17 + 394 + 392 + 410) / 8]);
        assert_eq!(m.n_waits(), 22);
        assert_eq!(m.with_states(22)[1], 42_059 * 22 * 22);
        assert_eq!(m.count(&m.layer(|_, _, _, _| true)), 42_059 * 22 * 22);
    }

    #[test]
    fn moves_lead_where_the_engine_says_and_the_check_sees_a_wrong_one() {
        let (e, mut m) = columns();
        let ours: Vec<u16> = m.homes.iter().copied().step_by(37).collect();
        let (played, wrong) = m.check(&e, &ours);
        assert!(played > 1_000_000 && wrong == 0, "{wrong} of {played}");
        // a tile that is no home, seen through a mirror
        let other = *m.tiles.last().unwrap();
        assert!(!m.homes.contains(&other));
        assert_eq!(m.check(&e, &[other]).1, 0);
        let hi = m.homes.binary_search(&ours[1]).unwrap();
        let c = m.clashes[hi * GOS * GOS..(hi + 1) * GOS * GOS].iter_mut().find(|c| !c.is_empty()).unwrap();
        c[0].b2 = c[0].b;
        c[0].a2 = c[0].b;
        assert!(m.check(&e, &ours[1..2]).1 > 0);
    }

    #[test]
    fn a_tick_back_is_what_trying_every_move_gives() {
        let (_, m) = columns();
        let goal = beside(&m);
        let clear = m.outside(&goal);
        assert_eq!(m.by_escapes(&goal)[0], m.count(&m.back(Some(&goal), None, &goal)) - m.count(&goal));
        let (mut force, mut out) = (goal.clone(), clear.clone());
        for _ in 0..3 {
            let (f, o) = (m.back(Some(&goal), None, &force), m.back(None, Some(&clear), &out));
            let mut seen = [0; 4];
            for (a, b, wa, wb) in some(&m, 1009) {
                let sure = |then: &Layer| m.choices(then, a, b, wa, wb).any(|c| c.escapes == 0);
                let (want_f, want_o) = (m.has(&goal, a, b, wa, wb) || sure(&force), !m.has(&goal, a, b, wa, wb) && sure(&out));
                assert_eq!((m.has(&f, a, b, wa, wb), m.has(&o, a, b, wa, wb)), (want_f, want_o), "{a} {b} {wa} {wb}");
                seen[want_f as usize] += 1;
                seen[2 + want_o as usize] += 1;
            }
            assert!(seen.iter().all(|n| *n > 100), "{seen:?}");
            (force, out) = (f, o);
        }
    }

    #[test]
    fn marked_positions_are_the_ones_numbered() {
        let (_, m) = columns();
        // the same wall push from the left and from the right
        let (mut l, mut r) = (m.none(), m.none());
        m.mark(&mut l, [2, 5], [3, 5], |w| w.dash == 0, |w| w.step >= 1);
        m.mark(&mut r, [18, 5], [17, 5], |w| w.dash == 0, |w| w.step >= 1);
        assert!(l == r);
        assert_eq!(m.count(&l), 2 * 10);
        let (mut seen, mut most) = (std::collections::HashSet::new(), 0);
        for a in &m.tiles {
            for b in m.tiles.iter().filter(|b| *b != a) {
                let k = m.number(*a, *b, 21, 21);
                assert_eq!(k, m.number(m.home(*a, *b).0, m.home(*a, *b).1, 21, 21));
                seen.insert(k);
                most = most.max(k);
            }
        }
        assert_eq!(seen.len() as u64, m.placements()[1]);
        assert!((most as usize) < m.homes.len() * 22 * 22 * 441);
        assert_eq!((m.waits.iter().map(|w| w.step).max(), m.waits.iter().map(|w| w.dash).max()), (Some(1), Some(11)));
        assert_eq!(m.waits[m.wait(0, 11).unwrap()].held, 1);
    }

    #[test]
    fn the_other_side_sees_the_same_set_swapped() {
        let (_, m) = columns();
        let force = m.back(Some(&beside(&m)), None, &beside(&m));
        let theirs = m.swapped(&force);
        for (a, b, wa, wb) in some(&m, 1013) {
            assert_eq!(m.has(&force, a, b, wa, wb), m.has(&theirs, b, a, wb, wa));
        }
        assert!(m.swapped(&theirs) == force);
    }
}
