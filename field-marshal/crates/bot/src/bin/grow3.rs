//! grow3: what a position is worth over the next ticks when NEITHER fighter knows the other's
//! turn (each situation is a game between the two turn lists, solved with its true odds), the
//! horizon grown one tick at a time.
//!
//!   grow3 --list FILES.txt --ticks TICKS.txt --vs NAME --out OUT.jsonl [--max 15] [--budget 100]
//!         [--mode drop|full] [--merge 1] [--waste 1] [--check D] [--threads T] [--maxdist 99]
//!
//! Worth = the change in hp lead over the window, nothing after. A kill counts for --win hp more
//! than it takes (default 130, full hp), dying costs the same, and both in one tick neither.
//! Lines solved so have `"kill": true`; --win 0: only the hp. `dies_in`: within how many ticks
//! one of them could lose all it has (none: not within --max, or --dies D: with --max 0 nothing
//! else is worked out).
//! --mode full: every pair of turns at every situation.
//! --mode drop: moves that are certain never to be chosen are left out, three ways:
//!   1. --merge: two turns of one fighter that lead to the same situation against every turn
//!      of the other are one turn;
//!   2. --waste: a turn that leads to the same situations as another, only with its own timers
//!      no shorter, is left out (more of your own moves ready is never worse for you);
//!   3. a situation is first solved with the turns each side used one tick shallower; then every
//!      turn left out is tested against the answer, the best one that does better is put back
//!      and it is solved again, until none does better. The answer is then that of every pair.
//! A situation reached twice is looked up, not solved again: the same one in a solve's own
//! table, and one that `marshal::window` says must be worth the same in tables all threads share.
//! A pair of turns is played only when its cell of the game is asked for (`lean`).
//! --check D: also solves with --mode full down to D ticks and reports the difference.
//! --bound 1: a left-out turn is thrown out without solving it when, against the turns the other
//!   side answers with, its ceilings (we know their turns from there on) do not come to more than
//!   the answer; the same for their turns with the floors (they know ours).
//! Frost thrown with too few ticks left to go off or to slow a second step is not on the lists.
//! --one-tick 1 (default): the last tick of a solve, nearly all of its work, is a lookup: a
//!   game of one tick is worked out once for every situation where the same can happen in a tick.
//! --whys 1 (default): what an answer rests on is kept with it (`Why`), and settles every other
//!   shot that does the same on those few tiles. --why-check 1: each of those is solved too.
//! --sweep 1 (default): and all shots of a move that do nothing on those tiles in one go.
//! --holds 1 (default): "this fighter gets no more than v" settles every situation on the same
//!   tiles where it has no more to play with, and the other no less (`Hold`).
//! --volleys R, --volleys-bound R (default 6): with `R` ticks to go or more, in games and in the
//!   search for bounds, shots of a move are ruled out several at a time: with all of them in the
//!   air a fighter gets no less than with any one (`Kids::volleys`). 0: never.
//! --limits 1 (default): to rule a left-out turn out it is first asked only whether the next
//!   situation is worth more than a limit to one side (`limit`), before it is solved in full.
//! --guess R, --first R, --lazy R: in what order a game is solved with `R` ticks to go or more
//!   (see there); the worths are the same.
//! --ties 1: also every turn that makes sure of the worth by itself, for both, as places in the
//!   turn list for that many ticks (2: some of them are checked with `gives_up`).
//!   --within 1,2: with it, for each of these margins in hp, the turns that by themselves make
//!   sure of the worth less that much (`within_us`, `within_them`: a list for every margin), and
//!   those that get no less than that against the other's best mix (`gives_us`, `gives_them`). So
//!   a turn on the first list gives up no more than the margin, and one not on the second more.
//! --lists R: every line also gets the whole situation and all turns of both for R ticks (with
//!   --max 0 nothing is solved).
//! --plain 1: where floor and ceiling of a situation agree, that is its worth; no game is solved.
//! --vary D [--vary-set small]: the pattern test. Each position is solved D ticks deep, then one
//!   detail is changed at a time (the map's mirrors and turns, the whole fight shifted, hp, each
//!   shot or frost in the air taken out) and it is solved again; reported per change: the new
//!   worth and what the first answer, moved with the change, loses there (0 = still right).

use serde_json::json;
use std::collections::HashMap;
use std::io::Write;
use std::time::Instant;
use victris_engine::pvnet::turns_full;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::geom::{DIR_VEC, SUB};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};
use marshal::onetick::{Slab, NO, Cache, OneTick, Worth};
use victris_engine::geom::P;
use victris_engine::map::PadKind;
use marshal::store::{self, Answer, Store, Sym};
use marshal::window::{counts, loses, Window, KILL};

mod grow3_lists;

struct Hsh(u64, u64);
impl Hsh {
    #[inline]
    fn add(&mut self, x: i64) {
        let x = x as u64;
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
    fn out(&self) -> u128 {
        ((self.0 as u128) << 64) | self.1 as u128
    }
}

const NCD: usize = 8;
type Cds = [i16; NCD];

/// Everything that decides what can still happen in `r` ticks, in two parts: all of it but
/// the fighters' own timers (move, dash, shout, attacks), and those timers per fighter. A timer
/// that runs past the horizon is one value (with `r` ticks to go it can never come ready).
fn parts(s: &State, r: u32) -> (u128, [Cds; 2]) {
    let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
    let ri = r as i32;
    h.add(r as i64);
    h.add(s.tick as i64);
    h.add(s.zone_radius as i64);
    h.add(match s.result {
        None => -1,
        Some(m) => m.winner.map(|w| w as i64 + 1).unwrap_or(0),
    });
    let mut cds = [[0i16; NCD]; 2];
    for (i, f) in s.fighters.iter().enumerate() {
        let cd = |v: i32| v.clamp(0, ri) as i16;
        let until = |v: i32| (v - s.tick).clamp(-1, ri + 1);
        let power = if f.power_until == victris_engine::state::NO_BUFF { -2 } else { until(f.power_until) };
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
    (h.out(), cds)
}

fn whole(base: u128, cds: &[Cds; 2]) -> u128 {
    let mut h = Hsh((base >> 64) as u64, base as u64);
    for c in cds {
        for v in c {
            h.add(*v as i64);
        }
    }
    h.out()
}

fn key(s: &State, r: u32) -> u128 {
    let (b, c) = parts(s, r);
    whole(b, &c)
}

fn lead(s: &State, x: usize) -> i32 {
    counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp)
}

/// --every 0: the short list of aims the solver had before Dec 22 (it misses shots: only to compare)
static EVERY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// --best 0: keep also the shots that another shot stands for
static BEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Aims are offsets up to this from the tile a move should end on.
const REACH: i32 = 32;

/// The lines a shot can fly along, told apart by the tiles it crosses in `r` ticks on open
/// ground: whatever walls it meets, aims along one line here do the same.
struct Lines {
    wide: i32,
    /// for every offset up to `wide`, its line (`NONE` for no offset)
    of: Vec<u16>,
    /// the plainest offset of each line
    first: Vec<P>,
    /// the offsets up to `REACH`, the plainest first
    all: Vec<P>,
}

const NONE: u16 = u16::MAX;

impl Lines {
    fn new(e: &Engine, attack: usize, r: u32, wide: i32) -> Lines {
        let AttackKind::Projectile { speed, .. } = e.rules.attacks[attack].kind else { panic!("not a gun") };
        let mut dirs: Vec<P> = (-wide..=wide).flat_map(|y| (-wide..=wide).map(move |x| [x, y])).filter(|d| *d != [0, 0]).collect();
        dirs.sort_by_key(|d| (d[0].abs().max(d[1].abs()), d[0].abs() + d[1].abs(), *d));
        let mut l = Lines { wide, of: vec![NONE; ((2 * wide + 1) * (2 * wide + 1)) as usize], first: Vec::new(), all: Vec::new() };
        let mut seen: HashMap<Vec<P>, u16> = HashMap::new();
        let mut buf = victris_engine::geom::ShotBuf::new();
        for d in &dirs {
            let ray = victris_engine::geom::Ray::new([0, 0], *d);
            let mut on: Vec<P> = Vec::new();
            for k in 0..r as i64 {
                let (at, to) = (k * speed as i64 * SUB, (k + 1) * speed as i64 * SUB);
                victris_engine::geom::shot_tiles(&ray, at, to, &mut buf);
                on.extend(buf.as_slice().iter().map(|t| t.tile));
                // the tile it rests on between ticks
                let rest = victris_engine::geom::sub_to_tile(victris_engine::geom::ray_point(&ray, to));
                on.push([1000 + rest[0] as i32, rest[1] as i32]);
            }
            let n = seen.len() as u16;
            let i = *seen.entry(on).or_insert_with(|| {
                l.first.push(*d);
                n
            });
            let at = l.at(*d);
            l.of[at] = i;
        }
        l.all = dirs.into_iter().filter(|d| d[0].abs().max(d[1].abs()) <= REACH.max(8 * r as i32)).collect();
        l
    }

    fn at(&self, d: P) -> usize {
        ((d[1] + self.wide) * (2 * self.wide + 1) + d[0] + self.wide) as usize
    }

    /// The lines over `r` ticks, worked out once a process (one rule set a process). Offsets
    /// up to 4 x the tiles a shot flies in that time give every line there is (`--lines W`
    /// counts them with offsets up to W).
    fn over(e: &Engine, attack: usize, r: u32) -> &'static Lines {
        static ALL: [std::sync::OnceLock<Lines>; 16] = [const { std::sync::OnceLock::new() }; 16];
        ALL[r as usize].get_or_init(|| Lines::new(e, attack, r, (8 * r as i32).max(REACH) + 4))
    }
}

/// What decides which shots there are to choose from.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Aim {
    e: usize,
    /// where the shooter's turn starts, where its move ends, where the other stands
    start: P,
    from: P,
    you: P,
    /// ticks until the other can step and dash, until the shooter can use its repulsor (not in
    /// the tick it fires), and whether the other's is ready
    step: u8,
    dash: u8,
    burst: [u8; 2],
    /// the move is a dash
    dashes: bool,
    r: u8,
    /// a shot that does all another does, and maybe more, stands for it
    best: bool,
}

impl std::hash::Hash for Aim {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        let tiles = [self.start, self.from, self.you].iter().flatten().fold(0u64, |h, v| h << 8 | (*v as u8) as u64);
        let rest = [self.step, self.dash, self.burst[0], self.burst[1], self.r, self.dashes as u8, self.best as u8].iter().fold(self.e as u64, |h, v| h.rotate_left(7) ^ *v as u64);
        let v = (tiles.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ rest).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h.write_u64(v ^ v >> 32);
    }
}

type ByAim<T> = HashMap<Aim, T, std::hash::BuildHasherDefault<Asis>>;

/// How far a repulsor pushes.
fn push(e: &Engine) -> i32 {
    e.rules.attacks.iter().find_map(|a| if let AttackKind::Burst { push } = a.kind { Some(push) } else { None }).unwrap_or(0)
}

/// The tiles of a step or a dash from `a` to `b`, both with it.
fn between(a: P, b: P) -> Vec<P> {
    let d = [(b[0] - a[0]).signum(), (b[1] - a[1]).signum()];
    let mut v = vec![a];
    while v[v.len() - 1] != b {
        let p = v[v.len() - 1];
        v.push([p[0] + d[0], p[1] + d[1]]);
    }
    v
}

/// Where the other fighter can be, for each of the `a.r` ticks.
struct Ground {
    /// the tiles it can be on when a shot meets it: it steps, dashes (and cannot be hit in that
    /// tick) and is pushed. Never one too few.
    on: Vec<Tiles>,
    /// the tiles it can step from
    steps: Vec<Tiles>,
    /// how many there are in `on`
    n: usize,
}

impl Ground {
    /// For every tick and tile the number of that pair in `on` (`u16::MAX`: not there).
    fn bits(&self, map: &victris_engine::map::MapData) -> Vec<u16> {
        let tiles = (map.w * map.h) as usize;
        let mut bit = vec![u16::MAX; tiles * self.on.len()];
        for (n, (k, t)) in self.on.iter().enumerate().flat_map(|(k, l)| spots(l).map(move |t| (k, t))).enumerate() {
            bit[k * tiles + t] = n as u16;
        }
        bit
    }
}

/// The numbers of the tiles in a set.
fn spots(l: &Tiles) -> impl Iterator<Item = usize> + '_ {
    l.iter().enumerate().flat_map(|(i, w)| {
        let mut w = *w;
        std::iter::from_fn(move || {
            (w != 0).then(|| {
                let b = w.trailing_zeros() as usize;
                w &= w - 1;
                i * 64 + b
            })
        })
    })
}

/// A set of tiles, each `by` further on in number (none leaves the map: see `Doors`).
#[inline]
fn moved(l: &Tiles, by: i32) -> Tiles {
    let (n, k) = ((by.unsigned_abs() / 64) as usize, by.unsigned_abs() % 64);
    std::array::from_fn(|i| {
        let at = |j: Option<usize>| j.and_then(|j| l.get(j)).copied().unwrap_or(0);
        let (near, next) = if by >= 0 { (at(i.checked_sub(n)), at(i.checked_sub(n + 1))) } else { (at(Some(i + n)), at(Some(i + n + 1))) };
        match (k, by >= 0) {
            (0, _) => near,
            (_, true) => near << k | next >> (64 - k),
            (_, false) => near >> k | next << (64 - k),
        }
    })
}

fn both(a: &Tiles, b: &Tiles) -> Tiles {
    std::array::from_fn(|i| a[i] & b[i])
}

fn join(to: &mut Tiles, l: &Tiles) {
    to.iter_mut().zip(l).for_each(|(a, b)| *a |= b);
}

/// For each direction the tiles a fighter can step from that way.
type Doors = [Tiles; 8];

fn doors(e: &Engine) -> &'static Doors {
    static ALL: std::sync::RwLock<Vec<(usize, &'static Doors)>> = std::sync::RwLock::new(Vec::new());
    let at = e as *const Engine as usize;
    if let Some(d) = ALL.read().unwrap().iter().find(|d| d.0 == at) {
        return d.1;
    }
    let map = &e.map;
    let open: Doors = std::array::from_fn(|d| {
        let mut l = [0; 7];
        for y in 0..map.h {
            for x in (0..map.w).filter(|x| !map.step_blocked([*x, y], d as u8)) {
                Why::add(&mut l, map.w, [x, y]);
            }
        }
        l
    });
    let open: &'static Doors = Box::leak(Box::new(open));
    ALL.write().unwrap().push((at, open));
    open
}

/// In place of an `Aim`'s second `burst`: nothing the other does moves the shooter or stops it.
const PLAIN: u8 = u8::MAX;

/// Can a move stop the other's dash?
fn stops(e: &Engine, a: &Aim) -> bool {
    a.dash == 0 && between(a.start, a.from).iter().any(|t| cheb(*t, a.you) <= e.rules.dash_distance)
}

/// The ground of a move, which hangs on the move only as far as it can stop the other's dash.
/// Each thread keeps those it made.
fn ground(e: &Engine, a: &Aim) -> std::rc::Rc<Ground> {
    thread_local!(static KEPT: std::cell::RefCell<ByAim<std::rc::Rc<Ground>>> = Default::default());
    let (start, from) = if stops(e, a) { (a.start, a.from) } else { (a.you, a.you) };
    let a = Aim { start, from, burst: [a.burst[0], 0], dashes: false, best: false, ..*a };
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if let Some(g) = k.get(&a) {
            return g.clone();
        }
        let (on, steps) = treads(e, &a);
        let n = on.iter().flatten().map(|w| w.count_ones() as usize).sum();
        let g = std::rc::Rc::new(Ground { on, steps, n });
        if k.len() >= 16384 {
            k.clear();
        }
        k.insert(a, g.clone());
        g
    })
}

/// The tiles of `Ground`: where a shot can meet the other, and where it can step from.
fn treads(e: &Engine, a: &Aim) -> (Vec<Tiles>, Vec<Tiles>) {
    let (w, open, none) = (e.map.w, doors(e), [0; 7]);
    let by: [i32; 8] = std::array::from_fn(|d| DIR_VEC[d][1] * w + DIR_VEC[d][0]);
    let set = |l: &[P]| {
        let mut on = none;
        l.iter().for_each(|p| Why::add(&mut on, w, *p));
        on
    };
    // tiles by the ticks until a step and until a dash
    type Now = Vec<(i32, i32, Tiles)>;
    let put = |l: &mut Now, left: i32, step: i32, dash: i32, on: &Tiles| {
        if *on == none {
            return;
        }
        // (a timer that does not run out within the ticks left never does)
        let (step, dash) = (step.clamp(0, left), dash.clamp(0, left));
        match l.iter_mut().find(|q| (q.0, q.1) == (step, dash)) {
            Some(q) => join(&mut q.2, on),
            None => l.push((step, dash, *on)),
        }
    };
    let way = set(&between(a.start, a.from));
    let (mut on, mut steps) = (Vec::with_capacity(a.r as usize), Vec::with_capacity(a.r as usize));
    let mut now: Now = vec![(a.step as i32, a.dash as i32, set(&[a.you]))];
    for k in 0..a.r as i32 {
        let left = a.r as i32 - k - 1;
        let (mut next, mut here, mut from) = (Now::new(), none, none);
        for (step, dash, l) in &now {
            put(&mut next, left, step - 1, dash - 1, l);
            join(&mut here, l);
            if *step <= 0 {
                join(&mut from, l);
                for d in 0..8 {
                    let to = moved(&both(l, &open[d]), by[d]);
                    put(&mut next, left, e.rules.move_cooldown - 1, dash - 1, &to);
                    join(&mut here, &to);
                }
            }
            if *dash <= 0 {
                let after = (step - 1).max(e.rules.dash_recovery);
                for d in 0..8 {
                    let mut q = *l;
                    for _ in 0..e.rules.dash_distance {
                        let on = both(&q, &open[d]);
                        // it stops early only at a wall or at the shooter
                        let to = moved(&on, by[d]);
                        let stops = if k > 0 { q } else { std::array::from_fn(|i| q[i] & !on[i] | moved(&both(&to, &way), -by[d])[i]) };
                        put(&mut next, left, after, e.rules.dash_cooldown, &stops);
                        q = to;
                    }
                    put(&mut next, left, after, e.rules.dash_cooldown, &q);
                }
            }
        }
        // pushed by the shooter's repulsor (not in the tick it fires)
        if k > 0 && a.burst[0] as i32 <= k {
            for (step, dash, l) in next.clone() {
                for d in 0..8 {
                    let mut q = l;
                    for _ in 0..push(e) {
                        q = moved(&both(&q, &open[d]), by[d]);
                        put(&mut next, left, step, dash, &q);
                        join(&mut here, &q);
                    }
                }
            }
        }
        // (where it can be with timers no later in both, it is that)
        for i in 0..next.len() {
            for j in (0..next.len()).filter(|j| *j != i) {
                if next[j].0 <= next[i].0 && next[j].1 <= next[i].1 {
                    let l = next[j].2;
                    next[i].2.iter_mut().zip(l).for_each(|(a, b)| *a &= !b);
                }
            }
        }
        next.retain(|q| q.2 != none);
        steps.push(from);
        on.push(here);
        now = next;
    }
    (on, steps)
}

/// Lists of offsets by what they hang on, for all threads. They are kept end to end in one piece:
/// millions of small ones that stay, made between others that go, hold on to memory all over.
#[derive(Default)]
struct Shelf(std::sync::RwLock<(ByAim<(u32, u32)>, Vec<[i8; 2]>)>);

impl Shelf {
    fn get(&self, a: &Aim) -> Option<Vec<[i8; 2]>> {
        let q = self.0.read().unwrap();
        q.0.get(a).map(|(from, n)| q.1[*from as usize..(*from + *n) as usize].to_vec())
    }

    /// `v` for each of `all`; with `most` of them it starts again.
    fn put(&self, all: &[Aim], v: &[[i8; 2]], most: usize) {
        let mut q = self.0.write().unwrap();
        if q.0.len() >= most {
            q.0.clear();
            q.1.clear();
        }
        let from = q.1.len() as u32;
        q.1.extend_from_slice(v);
        for a in all {
            q.0.insert(*a, (from, v.len() as u32));
        }
    }

    /// `a` has the list that `like` has: then that.
    fn same(&self, a: Aim, like: &Aim) -> Option<Vec<[i8; 2]>> {
        let at = self.0.read().unwrap().0.get(like).copied()?;
        let mut q = self.0.write().unwrap();
        // (another thread can have started it again in between)
        if q.0.get(like) != Some(&at) {
            return None;
        }
        q.0.insert(a, at);
        Some(q.1[at.0 as usize..(at.0 + at.1) as usize].to_vec())
    }
}

/// The shots worth telling apart for a fighter whose move ends on `a.from`, as offsets: every
/// line that crosses, in some tick, a tile the other can be on in that tick. Of lines that cross
/// the same such tiles one is kept, and with `a.best` none that crosses only tiles another
/// crosses in the same ticks: that other shot hits whenever it does and no later (see
/// `sooner_is_better`).
fn aims(e: &Engine, gun: usize, a: Aim, s: &State, seat: usize, mv: RawTurn) -> Vec<[i8; 2]> {
    // (worked out once for all threads)
    static ALL: [std::sync::OnceLock<Shelf>; 64] = [const { std::sync::OnceLock::new() }; 64];
    let shelf = ALL[((a.from[0] * 7 + a.from[1] * 13 + a.you[0] * 3 + a.you[1] * 29) & 63) as usize].get_or_init(Default::default);
    if let Some(v) = shelf.get(&a) {
        return v;
    }
    let left = leaves(e, &a, s, seat, mv);
    let (ends, origins) = (&left.0, &left.1);
    // a move the other cannot get in the way of has the shots of any other move that ends there
    let plain = (origins.len() == 1).then(|| {
        let r = a.r;
        let start = if r > 1 && stops(e, &a) { a.start } else { a.from };
        let dash = if r == 1 || a.dash + 1 >= r && a.burst[0] >= r { r } else { a.dash };
        Aim { start, dash, burst: [a.burst[0], PLAIN], dashes: false, ..a }
    });
    if let Some(v) = plain.and_then(|p| shelf.same(a, &p)) {
        return v;
    }
    let ground = ground(e, &a);
    // an aim is a tile, so from another tile it is another line: aims are told apart by their
    // lines from all the tiles the move can end on
    let ways = Ways::over(e, gun, a.r as u32);
    let some = apart(ways.lines, &ends.iter().map(|p| [a.from[0] - p[0], a.from[1] - p[1]]).collect::<Vec<P>>());
    let words = ground.n.div_ceil(64);
    // (the last word: from which of the tiles the move can end on it is no shot at all, being
    // aimed at that very tile, and the gun stays ready)
    let wide = words * origins.len() + 1;
    let fans: Vec<(usize, &Fan)> = origins.iter().map(|(end, o)| (ends.iter().position(|p| p == end).unwrap(), ways.from(*o))).collect();
    // for every aim kept: which one, how many tiles it crosses, and them as bits in `bits`
    let mut kept: Vec<(u32, u32)> = Vec::new();
    let mut bits: Vec<u64> = Vec::new();
    let mut seen: std::collections::HashSet<u128, std::hash::BuildHasherDefault<Asis128>> = Default::default();
    let mut keep = |i: usize, hits: &[u64]| {
        // (without a hit it is the move alone, or worse)
        if hits[..wide - 1].iter().all(|w| *w == 0) {
            return;
        }
        let many = hits.iter().map(|w| w.count_ones()).sum::<u32>();
        let h = hits.iter().fold((1u64, 2u64), |h, w| ((h.0 ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29), (h.1.rotate_left(31) ^ w).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)));
        if seen.insert((h.0 as u128) << 64 | h.1 as u128) {
            kept.push((i as u32, many));
            bits.extend_from_slice(hits);
        }
    };
    let tiles = (e.map.w * e.map.h) as usize;
    if ends.len() == 1 {
        // (each aim is a line: from every tile the other can be on to the lines that cross it)
        let mut all = vec![0u64; some.aims.len() * wide];
        for (z, (_, fan)) in fans.iter().enumerate() {
            let mut b = 0usize;
            for (k, on) in ground.on.iter().enumerate() {
                for t in spots(on) {
                    let at = k * tiles + t;
                    for line in &fan.by[fan.starts[at] as usize..fan.starts[at + 1] as usize] {
                        all[*line as usize * wide + z * words + (b >> 6)] |= 1 << (b & 63);
                    }
                    b += 1;
                }
            }
        }
        all.chunks_exact(wide).enumerate().for_each(|(i, hits)| keep(i, hits));
    } else {
        let mut hits = vec![0u64; wide];
        let bit = ground.bits(&e.map);
        for i in 0..some.aims.len() {
            hits.fill(0);
            for (z, (end, fan)) in fans.iter().enumerate() {
                let line = some.lines[i * ends.len() + end];
                if line == NONE {
                    hits[wide - 1] |= 1 << end;
                    continue;
                }
                for t in fan.way(line) {
                    let b = bit[t[0] as usize * tiles + (t[2] as i32 * e.map.w + t[1] as i32) as usize];
                    if b != u16::MAX {
                        hits[z * words + (b >> 6) as usize] |= 1 << (b & 63);
                    }
                }
            }
            keep(i, &hits);
        }
    }
    let mut order: Vec<usize> = (0..kept.len()).collect();
    if a.best {
        order.sort_by_key(|k| std::cmp::Reverse(kept[*k].1));
        let row = |k: usize| &bits[k * wide..(k + 1) * wide];
        // (all the words of a row in one: what is not in that is not in the row)
        let mut top: Vec<(u64, usize)> = Vec::new();
        for k in order {
            let one = row(k).iter().fold(0, |a, w| a | w);
            if !top.iter().any(|(all, t)| one & !all == 0 && row(*t).iter().zip(row(k)).all(|(t, k)| k & !t == 0)) {
                top.push((one, k));
            }
        }
        order = top.into_iter().map(|k| k.1).collect();
    }
    let v: Vec<[i8; 2]> = order.into_iter().map(|k| some.aims[kept[k].0 as usize]).collect();
    shelf.put(&[Some(a), plain].into_iter().flatten().collect::<Vec<_>>(), &v, 14_000);
    v
}

/// The tiles worth throwing ice at with a move that ends on `a.from`. Ice slows a step the other
/// makes from inside it, from the tick after it is thrown until it goes off, and hits then. What
/// counts is which of the tiles the other can be on in those ticks it covers (a slowed step
/// only counts when the next one would still have come in time). Of throws that cover the same
/// one is kept, and none that covers only what another does. A target out of range or out of
/// sight from a tile the move can end on is no throw there, and the ice stays ready.
fn throws(e: &Engine, ice: usize, a: Aim, s: &State, seat: usize, mv: RawTurn) -> Vec<[i8; 2]> {
    static ALL: std::sync::OnceLock<Shelf> = std::sync::OnceLock::new();
    let shelf = ALL.get_or_init(Default::default);
    if let Some(v) = shelf.get(&a) {
        return v;
    }
    let AttackKind::Area { range, fuse, radius, .. } = e.rules.attacks[ice].kind else { panic!("not ice") };
    let map = &e.map;
    let r = a.r as i32;
    let ground = ground(e, &a);
    let (on, steps) = (&ground.on, &ground.steps);
    let mut near: Vec<(i32, P)> = Vec::new();
    for k in 1..=fuse.min(r - 1 - e.rules.move_cooldown) {
        near.extend(spots(&steps[k as usize]).map(|t| (k, [t as i32 % map.w, t as i32 / map.w])));
    }
    if fuse < r {
        near.extend(spots(&on[fuse as usize]).map(|t| (100, [t as i32 % map.w, t as i32 / map.w])));
    }
    let left = leaves(e, &a, s, seat, mv);
    let ends = &left.0;
    let words = near.len().div_ceil(64);
    let wide = words * ends.len() + 1;
    let mut kept: Vec<(P, Vec<u64>, u32)> = Vec::new();
    for y in 0..map.h {
        for x in 0..map.w {
            let q = [x, y];
            if map.is_wall(q) || ends.iter().all(|p| cheb(*p, q) > range) {
                continue;
            }
            let covers: Vec<usize> = (0..near.len()).filter(|i| map.in_blast(q, radius, near[*i].1)).collect();
            if covers.is_empty() {
                continue;
            }
            let mut row = vec![0u64; wide];
            for (z, p) in ends.iter().enumerate() {
                let far = (p[0] - x).abs().max((p[1] - y).abs());
                if far == 0 || far > range || far > e.rules.sight_radius || !map.has_line_of_sight(*p, q) {
                    row[wide - 1] |= 1 << z;
                    continue;
                }
                for i in &covers {
                    row[z * words + i / 64] |= 1 << (i % 64);
                }
            }
            if row[..wide - 1].iter().all(|w| *w == 0) || kept.iter().any(|k| k.1 == row) {
                continue;
            }
            let n = row.iter().map(|w| w.count_ones()).sum();
            kept.push((q, row, n));
        }
    }
    if a.best {
        kept.sort_by_key(|k| std::cmp::Reverse(k.2));
        let mut top: Vec<(P, Vec<u64>, u32)> = Vec::new();
        for k in kept {
            if !top.iter().any(|t| t.1.iter().zip(&k.1).all(|(t, k)| k & !t == 0)) {
                top.push(k);
            }
        }
        kept = top;
    }
    let v: Vec<[i8; 2]> = kept.iter().map(|k| [(k.0[0] - a.from[0]) as i8, (k.0[1] - a.from[1]) as i8]).collect();
    shelf.put(&[a], &v, 100_000);
    v
}

/// Where the turn `mv` can end before any push (`from`, with the other out of its way, first),
/// and where a shot fired with it then leaves from: that tile, or where the other's repulsor puts
/// the shooter. Found by playing every move of the other with the engine.
fn leaves(e: &Engine, a: &Aim, s: &State, seat: usize, mv: RawTurn) -> std::rc::Rc<Leaves> {
    // too far for the other to get in the way or next to the tile it ends on
    let reach = if a.dash == 0 { e.rules.dash_distance } else { (a.step == 0) as i32 };
    if between(a.start, a.from).iter().all(|t| cheb(*t, a.you) > reach + 1) {
        return std::rc::Rc::new((vec![a.from], vec![(a.from, a.from)]));
    }
    // (it hangs on where both are and what the other can do in this one tick; kept by thread)
    thread_local!(static KEPT: std::cell::RefCell<ByAim<std::rc::Rc<Leaves>>> = Default::default());
    let a = Aim { step: a.step.min(1), dash: a.dash.min(1), burst: [0, a.burst[1].min(1)], r: 0, best: false, ..*a };
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if k.len() >= 65536 {
            k.clear();
        }
        k.entry(a).or_insert_with(|| std::rc::Rc::new(leaves_of(e, s, seat, mv, a.from))).clone()
    })
}

/// The tiles a move can end on, and for each of them the tiles its shot can leave from.
type Leaves = (Vec<P>, Vec<(P, P)>);

fn leaves_of(e: &Engine, s: &State, seat: usize, mv: RawTurn, from: P) -> Leaves {
    let burst = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let (mut ends, mut origins) = (vec![from], vec![(from, from)]);
    let mut st = s.clone();
    // (what flies or lies there does not move anyone)
    st.n_projectiles = 0;
    st.n_areas = 0;
    let end = |t: RawTurn| {
        let mut n = st.clone();
        e.step(&mut n, &if seat == 0 { [mv, t] } else { [t, mv] });
        n.fighters[seat].pos
    };
    for t in std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)) {
        let p = end(t);
        if !ends.contains(&p) {
            ends.push(p);
        }
        for o in std::iter::once(p).chain(burst.map(|b| end(t.with_burst(b as u8)))) {
            if !origins.contains(&(p, o)) {
                origins.push((p, o));
            }
        }
    }
    (ends, origins)
}

/// The aims to tell apart when a move can end on several tiles.
struct Apart {
    aims: Vec<[i8; 2]>,
    /// for every aim, its line from each of the tiles
    lines: Vec<u16>,
}

/// `off`: what to add to an offset from the tile the move should end on for each tile it can end
/// on (the first is that tile itself: nothing).
fn apart(l: &'static Lines, off: &[P]) -> &'static Apart {
    type Kept = std::sync::RwLock<HashMap<(usize, Vec<P>), &'static Apart>>;
    static ALL: std::sync::OnceLock<Kept> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(Default::default);
    let k = (l as *const Lines as usize, off.to_vec());
    if let Some(v) = all.read().unwrap().get(&k) {
        return v;
    }
    let mut v = Apart { aims: Vec::new(), lines: Vec::new() };
    let mut told = std::collections::HashSet::new();
    for d in if off.len() == 1 { l.first.iter().chain(&[]) } else { l.all.iter().chain(&[[0, 0]]) } {
        let from: Vec<u16> = off.iter().map(|o| l.of[l.at([d[0] + o[0], d[1] + o[1]])]).collect();
        if told.insert(from.clone()) {
            v.aims.push([d[0] as i8, d[1] as i8]);
            v.lines.extend(from);
        }
    }
    all.write().unwrap().entry(k).or_insert_with(|| Box::leak(Box::new(v)))
}

/// How many pads of a kind fighter `i` can get to within `r` ticks that are stocked by then.
fn pads_near(e: &Engine, s: &State, i: usize, r: u32, kind: PadKind) -> i32 {
    if e.rules.pickups.is_none() {
        return 0;
    }
    let r = r as i32;
    let f = &s.fighters[i];
    let steps = if f.cd_move >= r { 0 } else { 1 + (r - 1 - f.cd_move.max(0)) / e.rules.move_cooldown.max(1) };
    let dash = if f.cd_dash < r { e.rules.dash_distance } else { 0 };
    let pushed = e.rules.attacks.iter().enumerate().any(|(n, a)| matches!(a.kind, AttackKind::Burst { .. }) && s.fighters[1 - i].cd_attack[n] < r);
    let far = steps + dash + if pushed { push(e) } else { 0 };
    e.map.pads.iter().zip(&s.pads).filter(|(p, q)| p.kind == kind && (q.available || q.respawn_tick <= s.tick + r) && (p.pos[0] - f.pos[0]).abs().max((p.pos[1] - f.pos[1]).abs()) <= far).count() as i32
}

/// What one shot of fighter `i` takes at most, and all the other can lose, in the next `r` ticks.
fn harm(e: &Engine, s: &State, i: usize, r: u32) -> (i32, i32) {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let runs = f.power_until != victris_engine::state::NO_BUFF || pads_near(e, s, i, r, PadKind::Power) > 0;
    let r = r as i32;
    let power = |v: i32| match e.rules.pickups.as_ref().and_then(|p| p.power) {
        Some(p) if runs => (v as i64 * p.mul_num as i64).div_euclid(p.mul_den as i64) as i32,
        _ => v,
    };
    let hurt = |v: i32| power((v - e.rules.armor).max(1));
    let (mut shot, mut most) = (0, 0);
    for (n, a) in e.rules.attacks.iter().enumerate() {
        let times = if f.cd_attack[n] >= r { 0 } else { 1 + (r - 1 - f.cd_attack[n].max(0)) / a.cooldown.max(1) };
        most += times * hurt(a.damage);
        if matches!(a.kind, AttackKind::Burst { .. }) {
            most += times * (power(e.rules.wall_slam_damage) + power(e.rules.fighter_collision_damage));
        }
        if matches!(a.kind, AttackKind::Projectile { .. }) {
            shot = shot.max(hurt(a.damage));
        }
    }
    most += s.projectiles().iter().filter(|p| p.owner as usize == i).map(|p| hurt(p.damage)).sum::<i32>();
    most += s.areas().iter().filter(|a| a.owner as usize == i).map(|a| hurt(a.damage)).sum::<i32>();
    // its own repulsor can put it against a fighter too, and the zone takes what it takes
    most += power(e.rules.fighter_collision_damage) + r * (e.rules.zone.damage_base + e.rules.zone.damage_step * ((o.ticks_outside + r) / e.rules.zone.damage_step_ticks.max(1)));
    (shot, most)
}

/// Is a shot of fighter `i` that hits whenever another does, no later, at least as good over
/// `r` ticks? In the last tick always. Else a later hit can be the better one when `i` gets a
/// power pad in between, when the other is healed to the full in between (what a hit took
/// before is given back), or when the hit kills and `i` could still have been healed.
fn sooner_is_better(e: &Engine, s: &State, i: usize, r: u32) -> bool {
    if r == 1 {
        return true;
    }
    let heals = pads_near(e, s, 1 - i, r, PadKind::Health);
    let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
    pads_near(e, s, i, r, PadKind::Power) == 0
        && (heals == 0 || s.fighters[1 - i].hp + heals * heal <= e.rules.max_hp)
        && (pads_near(e, s, i, r, PadKind::Health) == 0 || s.fighters[1 - i].hp > harm(e, s, i, r).1)
}

/// How far fighter `i` can be from the tile it is on at `s` when a shot meets it in tick `k`
/// from there (0: the one about to be played): its steps, a dash ended before (a dashing
/// fighter cannot be hit), and the other's push.
fn strays(e: &Engine, s: &State, i: usize, k: i32) -> i32 {
    let (f, o) = (&s.fighters[i], &s.fighters[1 - i]);
    let steps = if f.cd_move > k { 0 } else { 1 + (k - f.cd_move.max(0)) / e.rules.move_cooldown.max(1) };
    let dash = if f.cd_dash < k { e.rules.dash_distance } else { 0 };
    let apart = (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs());
    // in the first tick the pusher gets no nearer than its own dash or step and the other's step
    let near = k > 0 || apart <= 2 + if o.cd_dash <= 0 { e.rules.dash_distance } else { 1 };
    let push = e.rules.attacks.iter().enumerate().find_map(|(n, a)| if let AttackKind::Burst { push } = a.kind { Some(if o.cd_attack[n] <= k && near { push } else { 0 }) } else { None });
    steps + dash + push.unwrap_or(0)
}

/// Every turn the rules allow a fighter that can change anything within `r` ticks: each move,
/// also onto the tile the other stands on, with nothing, the repulsor or a shot along every
/// line that crosses a tile the other can be on when the shot gets there. Lines that cross the
/// same such tiles at the same ticks are one. Ice where it covers a tile the other can step from
/// or be hit on in time (`throws`).
fn every_turn(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    // (its shots are left out below: those are `aims`)
    turns_full(e, s, seat, &[None; 3], 0, out);
    late_frost_out(e, r, out);
    if f.state != FState::Idle || !f.alive || !o.alive {
        return;
    }
    out.retain(|t| !matches!(t.attack, AttackIn::Named { attack, .. } if !matches!(e.rules.attacks[attack as usize].kind, AttackKind::Burst { .. })));
    // the step onto the other's tile
    if f.cd_move == 0 {
        for d in 0..8u8 {
            if [f.pos[0] + DIR_VEC[d as usize][0], f.pos[1] + DIR_VEC[d as usize][1]] == o.pos && !e.map.step_blocked(f.pos, d) {
                let mv = RawTurn::step(d);
                out.push(mv);
                if let Some((i, _)) = e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && matches!(a.kind, AttackKind::Burst { .. })) {
                    out.push(mv.with_burst(i as u8));
                }
            }
        }
    }
    let ready = |f_: fn(&AttackKind) -> bool| e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && f_(&a.kind)).map(|k| k.0);
    let gun = ready(|k| matches!(k, AttackKind::Projectile { .. })).filter(|g| matches!(e.rules.attacks[*g].kind, AttackKind::Projectile { speed, .. } if shot_reaches(e, s, seat, r, speed)));
    // (ice that neither goes off nor slows a step in time is its move alone)
    let ice = ready(|k| matches!(k, AttackKind::Area { .. })).filter(|_| r as i32 > e.rules.move_cooldown + 1);
    if gun.is_none() && ice.is_none() {
        return;
    }
    // in the last tick a shot that hits more is better whatever else happens
    let best = BEST.load(std::sync::atomic::Ordering::Relaxed) && sooner_is_better(e, s, seat, r);
    let wait = |v: i32| v.clamp(0, r as i32) as u8;
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    let n = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let burst = [n.map_or(r as u8, |n| wait(f.cd_attack[n])), n.map_or(r as u8, |n| wait(o.cd_attack[n].max(held)))];
    // (the shots of a move come after the move alone)
    let mut l = Vec::with_capacity(8 * out.len());
    for mv in out.drain(..) {
        l.push(mv);
        if mv.attack != AttackIn::None {
            continue;
        }
        // where the shot leaves from: the tile the move ends on with the other out of the way
        let from = match (mv.mv, mv.dash) {
            (_, DirIn::Dir(d)) => {
                let mut p = f.pos;
                for _ in 0..e.rules.dash_distance {
                    let q = [p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]];
                    if e.map.step_blocked(p, d) {
                        break;
                    }
                    p = q;
                }
                p
            }
            (DirIn::Dir(d), _) => [f.pos[0] + DIR_VEC[d as usize][0], f.pos[1] + DIR_VEC[d as usize][1]],
            _ => f.pos,
        };
        let a = Aim { e: e as *const Engine as usize, start: f.pos, from, you: o.pos, step: wait(o.cd_move.max(held)), dash: wait(o.cd_dash.max(held)), burst: [burst[0].max(1), burst[1].min(1)], dashes: matches!(mv.dash, DirIn::Dir(_)), r: r as u8, best };
        for (n, l_) in [gun.map(|g| (g, aims(e, g, a, s, seat, mv))), ice.map(|i| (i, throws(e, i, Aim { best: BEST.load(std::sync::atomic::Ordering::Relaxed), ..a }, s, seat, mv)))].into_iter().flatten() {
            l.extend(l_.iter().map(|d| mv.with_attack(n as u8, [from[0] + d[0] as i32, from[1] + d[1] as i32])));
        }
    }
    *out = l;
}

/// All that `every_turn` looks at, in one number (but for the map and the rules): one number,
/// one list.
fn turns_key(e: &Engine, s: &State, seat: usize, r: u32) -> u64 {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    let mut k = 0u64;
    let mut put = |v: i32, bits: u32| {
        debug_assert!(v >= 0 && v < 1 << bits);
        k = k << bits | v as u64;
    };
    for v in [f.pos[0], f.pos[1], o.pos[0], o.pos[1]] {
        put(v, 5);
    }
    let idle = f.state == FState::Idle && f.alive && o.alive;
    put(idle as i32, 1);
    put(r.min(16) as i32, 5);
    if !idle {
        return k;
    }
    for v in [f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], f.cd_attack[3]] {
        put((v == 0) as i32, 1);
    }
    put(sooner_is_better(e, s, seat, r) as i32, 1);
    let wait = |v: i32| v.clamp(0, r as i32).min(16);
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    let n = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    put(wait(o.cd_move.max(held)), 5);
    put(wait(o.cd_dash.max(held)), 5);
    put(n.map_or(16, |n| wait(f.cd_attack[n])), 5);
    put(n.map_or(16, |n| wait(o.cd_attack[n].max(held))), 5);
    k
}

/// A fighter's turns, and each of them without its shot.
struct Listed {
    turns: Vec<RawTurn>,
    /// for each turn: which body, and the tile aimed at
    of: Vec<(u16, Option<P>)>,
    /// the turns without the shot
    bodies: Vec<RawTurn>,
    /// for each body: the same move without the repulsor or the ice
    bare: Vec<u16>,
    /// for each turn its move alone and its weapon: 1 the gun, 2 frost, 0 none that flies
    arm: Vec<(u16, u8)>,
    /// for each body its shots: the turn and the tile aimed at; and for each move alone the ice
    shots: Vec<Vec<(u32, P)>>,
    ices: Vec<Vec<(u32, P)>>,
    /// where in the list a turn is, plus one: from the place its `code` says on, up to a 0
    place: Vec<u16>,
}

impl Listed {
    /// A turn as a number.
    fn code(t: &RawTurn) -> u64 {
        let dir = |d: DirIn| match d {
            DirIn::None => 0,
            DirIn::Bad => 1,
            DirIn::Dir(k) => 2 + k as u64,
        };
        let (what, at) = match t.attack {
            AttackIn::None => (0, [0; 2]),
            AttackIn::Unknown => (1, [0; 2]),
            AttackIn::Named { attack, target: TargetIn::Tile(p) } => (2 + 3 * attack as u64, p),
            AttackIn::Named { attack, target } => (3 + 3 * attack as u64 + (target == TargetIn::Bad) as u64, [0; 2]),
        };
        (dir(t.mv) | dir(t.dash) << 8 | what << 16 | (at[0] as u16 as u64) << 32 | (at[1] as u16 as u64) << 48).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// Where in the list `t` is.
    fn find(&self, t: &RawTurn) -> Option<usize> {
        let mut at = Listed::code(t) as usize >> 32;
        loop {
            match self.place[at & (self.place.len() - 1)] {
                0 => return None,
                i if self.turns[i as usize - 1] == *t => return Some(i as usize - 1),
                _ => at += 1,
            }
        }
    }

    /// The places of all turns, those of `first` (the ones there are) before the others; and how
    /// many those are.
    fn front(&self, first: &[RawTurn]) -> (Vec<u32>, usize) {
        let mut o: Vec<u32> = Vec::with_capacity(self.turns.len());
        for i in first.iter().filter_map(|t| self.find(t)) {
            if !o.contains(&(i as u32)) {
                o.push(i as u32);
            }
        }
        let n = o.len();
        for i in 0..self.turns.len() as u32 {
            if !o[..n].contains(&i) {
                o.push(i);
            }
        }
        (o, n)
    }

    fn new(e: &Engine, turns: Vec<RawTurn>) -> Listed {
        let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(usize::MAX);
        let (mut of, mut bodies, mut bare) = (Vec::with_capacity(turns.len()), Vec::<RawTurn>::new(), Vec::<u16>::new());
        for t in &turns {
            let (body, aim) = match t.attack {
                AttackIn::Named { attack, target: TargetIn::Tile(p) } if attack as usize == gun => (RawTurn { attack: RawTurn::IDLE.attack, ..*t }, Some(p)),
                _ => (*t, None),
            };
            let mut find = |body: RawTurn| {
                bodies.iter().rposition(|b| *b == body).unwrap_or_else(|| {
                    bodies.push(body);
                    bodies.len() - 1
                })
            };
            let without = find(RawTurn { attack: RawTurn::IDLE.attack, ..body });
            let b = find(body);
            bare.resize(bodies.len(), without as u16);
            bare[b] = without as u16;
            of.push((b as u16, aim));
        }
        let arm: Vec<(u16, u8)> = of
            .iter()
            .map(|&(b, aim)| {
                let ice = matches!(bodies[b as usize].attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Area { .. }));
                if aim.is_some() { (b, 1) } else if ice { (bare[b as usize], 2) } else { (b, 0) }
            })
            .collect();
        let (mut shots, mut ices) = (vec![Vec::new(); bodies.len()], vec![Vec::new(); bodies.len()]);
        let mut place = vec![0u16; (2 * turns.len() + 1).next_power_of_two()];
        for (i, (t, (b, aim))) in turns.iter().zip(&of).enumerate() {
            let mut at = Listed::code(t) as usize >> 32;
            while place[at & (place.len() - 1)] != 0 {
                at += 1;
            }
            let n = place.len() - 1;
            place[at & n] = i as u16 + 1;
            if let Some(p) = aim {
                shots[*b as usize].push((i as u32, *p));
            }
            if let ((m, 2), AttackIn::Named { target: TargetIn::Tile(p), .. }) = (arm[i], t.attack) {
                ices[m as usize].push((i as u32, p));
            }
        }
        Listed { turns, of, bodies, bare, arm, shots, ices, place }
    }
}

/// A fighter's turns: the engine's full list, and its shots led onto every tile the other can
/// step to this tick.
fn turns(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    if !EVERY.load(std::sync::atomic::Ordering::Relaxed) {
        return listed_turns(e, s, seat, r, out);
    }
    // the list hangs on little of the situation, so each thread keeps those it made
    type Lists = HashMap<(usize, u128), Box<[RawTurn]>, std::hash::BuildHasherDefault<Asis128>>;
    thread_local!(static LISTS: [std::cell::RefCell<Lists>; 3] = Default::default());
    let k = (e as *const Engine as usize, list_key(e, s, seat, r));
    LISTS.with(|l| {
        let mut l = l[(r as usize).clamp(1, 3) - 1].borrow_mut();
        if let Some(v) = l.get(&k) {
            out.clear();
            out.extend_from_slice(v);
            return;
        }
        every_turn(e, s, seat, r, out);
        fewer(e, s, seat, r, out);
        // (the shorter ones, near the end, are the many)
        if l.len() >= [32768, 8192, 4096][(r as usize).clamp(1, 3) - 1] {
            l.clear();
        }
        l.insert(k, out.as_slice().into());
    })
}

/// A fighter's turns for the last tick.
struct LastTurns {
    turns: Box<[RawTurn]>,
    /// a digest of them
    digest: u64,
    /// the farthest it can get by itself, and whether it has a repulsor that may reach the other
    far: i32,
    pushes: bool,
}

/// `turns` for the last tick without the repulsors that cannot reach the other, as `say` reads
/// them.
fn last_turns<T>(e: &Engine, s: &State, seat: usize, say: impl Fn(&LastTurns) -> T) -> T {
    type Lists = HashMap<(usize, u128), LastTurns, std::hash::BuildHasherDefault<Asis128>>;
    thread_local!(static LISTS: std::cell::RefCell<Lists> = Default::default());
    let make = || {
        let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
        let free = o.state == FState::Idle;
        let theirs = if free && o.cd_dash <= 0 { e.rules.dash_distance } else { (free && o.cd_move <= 0) as i32 };
        let go = |t: &RawTurn| match (t.mv, t.dash) {
            (_, DirIn::Dir(d)) => (e.rules.dash_distance, d),
            (DirIn::Dir(d), _) => (1, d),
            _ => (0, 0),
        };
        let mut l = Vec::with_capacity(256);
        turns(e, s, seat, 1, &mut l);
        let burst = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Burst { .. }));
        l.retain(|t| {
            if !burst(t) {
                return true;
            }
            let (n, d) = go(t);
            let v = DIR_VEC[d as usize];
            (0..=n).any(|k| (f.pos[0] + k * v[0] - o.pos[0]).abs().max((f.pos[1] + k * v[1] - o.pos[1]).abs()) <= theirs + 1)
        });
        let digest = l.iter().fold(l.len() as u64, |h, t| (h.rotate_left(23) ^ Listed::code(t)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        LastTurns { digest: digest ^ digest >> 32, far: l.iter().map(|t| go(t).0).max().unwrap_or(0), pushes: l.iter().any(burst), turns: l.into() }
    };
    if !EVERY.load(std::sync::atomic::Ordering::Relaxed) {
        return say(&make());
    }
    let k = (e as *const Engine as usize, list_key(e, s, seat, 1));
    LISTS.with(|l| {
        let mut l = l.borrow_mut();
        if let Some(v) = l.get(&k) {
            return say(v);
        }
        if l.len() >= 32768 {
            l.clear();
        }
        say(l.entry(k).or_insert(make()))
    })
}

/// `--few-side`, `--few-ring`: the fighter the worth is for (1), the other (2) or both (3) fire, with two ticks to go or
/// more, only along the lines that pass nearest the middle of a tile the other can be on after
/// that many steps (0: the one it is on), and throws frost onto those tiles only.
///
/// Kept as the fighter itself: 0, 1, 2 nobody, 3 both.
static FEW: [std::sync::atomic::AtomicUsize; 2] = [std::sync::atomic::AtomicUsize::new(2), std::sync::atomic::AtomicUsize::new(0)];

fn fewer(e: &Engine, s: &State, seat: usize, r: u32, l: &mut Vec<RawTurn>) {
    let who = FEW[0].load(std::sync::atomic::Ordering::Relaxed);
    if r < 2 || who != seat && who != 3 {
        return;
    }
    let ring = FEW[1].load(std::sync::atomic::Ordering::Relaxed) as i32;
    let (me, you) = (s.fighters[seat].pos, s.fighters[1 - seat].pos);
    let from = |t: &RawTurn| {
        let mut p = me;
        let (d, n) = match (t.mv, t.dash) {
            (_, DirIn::Dir(d)) => (d, e.rules.dash_distance),
            (DirIn::Dir(d), _) => (d, 1),
            _ => return p,
        };
        for _ in 0..n {
            if e.map.step_blocked(p, d) {
                break;
            }
            p = [p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]];
        }
        p
    };
    let feet = |t: &RawTurn| RawTurn { attack: AttackIn::None, ..*t };
    let mut keep = vec![false; l.len()];
    let mut i = 0;
    while i < l.len() {
        let mut j = i;
        while j < l.len() && feet(&l[j]) == feet(&l[i]) {
            j += 1;
        }
        let p = from(&l[i]);
        let wide = ring.max(0);
        let mut near = vec![(f64::MAX, usize::MAX); ((2 * wide + 1) * (2 * wide + 1)) as usize];
        for k in i..j {
            let AttackIn::Named { attack, target: TargetIn::Tile(q) } = l[k].attack else {
                keep[k] = true;
                continue;
            };
            if !matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                keep[k] = (q[0] - you[0]).abs().max((q[1] - you[1]).abs()) <= wide;
                continue;
            }
            let d = [(q[0] - p[0]) as f64, (q[1] - p[1]) as f64];
            let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
            for (z, near) in near.iter_mut().enumerate() {
                let (x, y) = (z as i32 % (2 * wide + 1) - wide, z as i32 / (2 * wide + 1) - wide);
                let g = [(you[0] + x - p[0]) as f64, (you[1] + y - p[1]) as f64];
                let along = (g[0] * d[0] + g[1] * d[1]) / n;
                let off = if along < 0.0 { 1e6 } else { ((g[0] * d[1] - g[1] * d[0]) / n).abs() };
                if off < near.0 - 1e-9 {
                    *near = (off, k);
                }
            }
        }
        near.iter().filter(|n| n.0 < 1e5).for_each(|n| keep[n.1] = true);
        i = j;
    }
    let mut k = 0;
    l.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    // (`--few-ring -1`: not the nearest of the lines there are but the very shot at the tile the other is on)
    if ring < 0 {
        let gun = |t: &RawTurn| matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }));
        // (a step onto that tile too: it goes off if the other stays and holds the step up)
        for t in l.iter_mut().filter(|t| gun(t)) {
            if let AttackIn::Named { target, .. } = &mut t.attack {
                *target = TargetIn::Tile(you);
            }
        }
        // (and the frost at that very tile: of throws that come to the same the list may have another)
        let kind = |t: &RawTurn| match t.attack {
            AttackIn::Named { attack, .. } => Some(attack as usize),
            _ => None,
        };
        let ice = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. }));
        l.retain(|t| ice.is_none() || kind(t) != ice);
        if let Some(n) = ice.filter(|n| r as i32 > e.rules.move_cooldown + 1 && s.fighters[seat].cd_attack[*n] == 0 && s.fighters[seat].state == FState::Idle) {
            let AttackKind::Area { range, .. } = e.rules.attacks[n].kind else { unreachable!() };
            let bare: Vec<RawTurn> = l.iter().filter(|t| t.attack == AttackIn::None).copied().collect();
            for t in bare {
                let p = from(&t);
                if (p[0] - you[0]).abs().max((p[1] - you[1]).abs()) <= range && e.map.has_line_of_sight(p, you) {
                    let at = l.iter().rposition(|k| feet(k) == t).unwrap();
                    l.insert(at + 1, RawTurn { attack: AttackIn::Named { attack: n as u8, target: TargetIn::Tile(you) }, ..t });
                }
            }
        }
    }
}

/// The same with its parts, for two ticks and more: both are kept, and nothing is copied.
fn listed(e: &Engine, s: &State, seat: usize, r: u32) -> std::rc::Rc<Listed> {
    type Lists = HashMap<(usize, u128), std::rc::Rc<Listed>, std::hash::BuildHasherDefault<Asis128>>;
    thread_local!(static LISTS: std::cell::RefCell<Lists> = Default::default());
    let mut made = Vec::with_capacity(256);
    if !EVERY.load(std::sync::atomic::Ordering::Relaxed) {
        listed_turns(e, s, seat, r, &mut made);
        return std::rc::Rc::new(Listed::new(e, made));
    }
    let k = (e as *const Engine as usize, list_key(e, s, seat, r));
    LISTS.with(|l| {
        let mut l = l.borrow_mut();
        if let Some(v) = l.get(&k) {
            return v.clone();
        }
        every_turn(e, s, seat, r, &mut made);
        fewer(e, s, seat, r, &mut made);
        if l.len() >= 8192 {
            l.clear();
        }
        let v = std::rc::Rc::new(Listed::new(e, made));
        l.insert(k, v.clone());
        v
    })
}

/// Can a shot of that speed fired this tick be where the other is within `r` ticks?
fn shot_reaches(e: &Engine, s: &State, seat: usize, r: u32, speed: i32) -> bool {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    let own = if f.cd_dash == 0 { e.rules.dash_distance } else { (f.cd_move == 0) as i32 };
    let apart = (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs());
    apart <= own + speed * r as i32 + strays(e, s, 1 - seat, r as i32 - 1) + 1
}

/// All that `every_turn` (and `last_turns`) looks at: where both are, what the fighter can do this
/// tick, when the other can step, dash and fire its repulsor, and whether one shot can stand for
/// another. What cannot matter is left out: all of it for a fighter that cannot act, and the
/// other's timers where no shot or ice can reach it, so that such lists are made once.
fn list_key(e: &Engine, s: &State, seat: usize, r: u32) -> u128 {
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    let mut k = Pack(0, 0);
    // (times an odd number: still another number for every other key, spread over all the bits)
    let done = |k: Pack| k.0.wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835);
    let acts = f.state == FState::Idle && f.alive && o.alive;
    k.put(acts as i32, 1);
    if !acts {
        return done(k);
    }
    let apart = (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs());
    let (mut gun, mut ice, mut burst) = (false, false, false);
    for (a, _) in e.rules.attacks.iter().zip(&f.cd_attack).filter(|k| *k.1 == 0) {
        match a.kind {
            AttackKind::Projectile { speed, .. } => gun |= shot_reaches(e, s, seat, r, speed),
            AttackKind::Area { .. } => ice |= r as i32 > e.rules.move_cooldown + 1,
            AttackKind::Burst { .. } => burst = true,
        }
    }
    for v in [gun, ice, burst, f.cd_move == 0, f.cd_dash == 0, r == 1] {
        k.put(v as i32, 1);
    }
    for v in f.pos {
        k.put(v, 6);
    }
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    if !gun && !ice {
        // the moves, one of which may be onto the other's tile, and the repulsor near it
        let near = apart <= if burst { 2 * e.rules.dash_distance + 1 } else { 1 };
        k.put(near as i32, 1);
        if near {
            for v in [o.pos[0], o.pos[1]] {
                k.put(v, 6);
            }
            if burst && r == 1 {
                k.put((o.cd_move.max(held) <= 0) as i32 * 2 + (o.cd_dash.max(held) <= 0) as i32, 2);
            }
        }
        return done(k);
    }
    for v in o.pos {
        k.put(v, 6);
    }
    k.put(r as i32, 5);
    let wait = |v: i32| v.clamp(0, r as i32);
    k.put(wait(o.cd_move.max(held)), 5);
    k.put(wait(o.cd_dash.max(held)), 5);
    for (i, a) in e.rules.attacks.iter().enumerate() {
        if matches!(a.kind, AttackKind::Burst { .. }) {
            k.put(wait(f.cd_attack[i]), 5);
            k.put(wait(o.cd_attack[i].max(held)), 5);
        }
    }
    k.put((BEST.load(std::sync::atomic::Ordering::Relaxed) && sooner_is_better(e, s, seat, r)) as i32, 1);
    done(k)
}

/// Small numbers side by side: what is put in, and how many bits it takes.
struct Pack(u128, u32);

impl Pack {
    fn put(&mut self, v: i32, bits: u32) {
        assert!((0..1 << bits).contains(&v) && self.1 + bits <= 128, "does not fit: {v} in {bits} bits");
        self.0 |= (v as u128) << self.1;
        self.1 += bits;
    }
}

/// Frost thrown now goes off after its fuse, and until then only makes the wait after a step
/// longer: with too few ticks left for either, it is its move alone.
fn late_frost_out(e: &Engine, r: u32, out: &mut Vec<RawTurn>) {
    out.retain(|t| !matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Area { fuse, .. } if r as i32 <= fuse.min(e.rules.move_cooldown + 1))));
}

fn listed_turns(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    turns_full(e, s, seat, &[None; 3], 2, out);
    late_frost_out(e, r, out);
    let o = 1 - seat;
    let at = s.fighters[o].pos;
    // the tiles the other can step to this tick, for a shot to be led onto
    let f = &s.fighters[o];
    let mut reach = Vec::with_capacity(8);
    if f.alive && f.state == FState::Idle && f.cd_move <= 0 {
        for d in 0..8u8 {
            let p = [at[0] + DIR_VEC[d as usize][0], at[1] + DIR_VEC[d as usize][1]];
            if !e.map.step_blocked(at, d) && p != s.fighters[seat].pos {
                reach.push(p);
            }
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

/// What the row mix `x` holds against every column, and the most the column mix `y` gives to
/// any row: the game's worth lies between the two, and they meet when both mixes are right.
fn holds_between(m: &[f64], nr: usize, nc: usize, x: &[f64], y: &[f64]) -> (f64, f64) {
    let lo = (0..nc).map(|b| (0..nr).map(|a| x[a] * m[a * nc + b]).sum::<f64>()).fold(f64::INFINITY, f64::min);
    let hi = (0..nr).map(|a| (0..nc).map(|b| y[b] * m[a * nc + b]).sum::<f64>()).fold(f64::NEG_INFINITY, f64::max);
    (lo, hi)
}

/// The game with our worth `m[a * nc + b]` for our row `a` against their column `b`, neither
/// seeing the other's choice: its worth, our best mix of rows and their best mix of columns.
/// Solved exactly as a linear program (simplex on the column side, our mix from the duals).
fn lp_game(m: &[f64], nr: usize, nc: usize) -> (f64, Vec<f64>, Vec<f64>) {
    if nr == 1 {
        let (mut b, mut v) = (0, f64::INFINITY);
        for j in 0..nc {
            if m[j] < v {
                (b, v) = (j, m[j]);
            }
        }
        let mut y = vec![0.0; nc];
        y[b] = 1.0;
        return (v, vec![1.0], y);
    }
    if nc == 1 {
        let (mut a, mut v) = (0, f64::NEG_INFINITY);
        for i in 0..nr {
            if m[i] > v {
                (a, v) = (i, m[i]);
            }
        }
        let mut x = vec![0.0; nr];
        x[a] = 1.0;
        return (v, x, vec![1.0]);
    }
    // a row that holds its worth against every column, met by a column that gives no more to
    // any row: the answer without mixing
    {
        let (mut lo, mut la) = (f64::NEG_INFINITY, 0);
        for a in 0..nr {
            let v = m[a * nc..(a + 1) * nc].iter().copied().fold(f64::INFINITY, f64::min);
            if v > lo {
                (lo, la) = (v, a);
            }
        }
        let (mut hi, mut hb) = (f64::INFINITY, 0);
        for b in 0..nc {
            let v = (0..nr).map(|a| m[a * nc + b]).fold(f64::NEG_INFINITY, f64::max);
            if v < hi {
                (hi, hb) = (v, b);
            }
        }
        if hi - lo <= 1e-12 {
            let (mut x, mut y) = (vec![0.0; nr], vec![0.0; nc]);
            x[la] = 1.0;
            y[hb] = 1.0;
            return (lo, x, y);
        }
    }
    // solved, then checked: our mix must hold the worth against every column and their mix must
    // give no row more. A solve that fails the check is done again another way.
    LP_COUNT[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut best: Option<(f64, (f64, Vec<f64>, Vec<f64>))> = None;
    for (way, (bland, nudge)) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
        let (v, x, y) = simplex(m, nr, nc, bland, nudge);
        let (lo, hi) = holds_between(m, nr, nc, &x, &y);
        let gap = hi - lo;
        if gap.is_finite() && gap <= 1e-7 && (v - lo).abs() <= 1e-6 {
            if way > 0 {
                LP_COUNT[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return (v, x, y);
        }
        if gap.is_finite() && best.as_ref().map_or(true, |b| gap < b.0) {
            best = Some((gap, ((lo + hi) / 2.0, x, y)));
        }
    }
    LP_COUNT[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    match best {
        Some((gap, out)) => {
            let worst = LP_WORST.load(std::sync::atomic::Ordering::Relaxed);
            if (gap * 1e6) as u64 > worst {
                LP_WORST.store((gap * 1e6) as u64, std::sync::atomic::Ordering::Relaxed);
            }
            out
        }
        None => (0.0, vec![1.0 / nr as f64; nr], vec![1.0 / nc as f64; nc]),
    }
}

/// Games solved by the simplex, those that needed a second way, those no way got right, and
/// the largest gap left in one of those (millionths of an hp).
static LP_COUNT: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
static LP_WORST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The simplex on the column side (our mix from the duals). `bland`: the first column that
/// improves enters and ties leave by lowest index, which cannot go round in circles; `nudge`:
/// each row's limit is moved by a tiny, different amount so that no two ties are exact.
fn simplex(m: &[f64], nr: usize, nc: usize, bland: bool, nudge: bool) -> (f64, Vec<f64>, Vec<f64>) {
    let mn = m.iter().copied().fold(f64::INFINITY, f64::min);
    let shift = 1.0 - mn;
    let w = nc + nr + 1;
    let mut t = vec![0.0f64; (nr + 1) * w];
    for a in 0..nr {
        for b in 0..nc {
            t[a * w + b] = m[a * nc + b] + shift;
        }
        t[a * w + nc + a] = 1.0;
        t[a * w + w - 1] = if nudge { 1.0 + 1e-9 * (1.0 + ((a * 7919) % 1009) as f64 / 1009.0) } else { 1.0 };
    }
    for b in 0..nc {
        t[nr * w + b] = -1.0;
    }
    let mut basis: Vec<usize> = (0..nr).map(|a| nc + a).collect();
    let mut iters = 0usize;
    let cap = 50 * (nr + nc) + 1000;
    loop {
        let mut enter = None;
        if bland {
            enter = (0..w - 1).find(|j| t[nr * w + j] < -1e-9);
        } else {
            let mut best = -1e-9;
            for j in 0..w - 1 {
                if t[nr * w + j] < best {
                    best = t[nr * w + j];
                    enter = Some(j);
                }
            }
        }
        let Some(en) = enter else { break };
        let mut leave: Option<usize> = None;
        let mut ratio = f64::INFINITY;
        for i in 0..nr {
            let v = t[i * w + en];
            if v > 1e-9 {
                let q = t[i * w + w - 1].max(0.0) / v;
                if q < ratio - 1e-12 || (q <= ratio + 1e-12 && leave.map_or(true, |l| basis[i] < basis[l])) {
                    ratio = ratio.min(q);
                    leave = Some(i);
                }
            }
        }
        let Some(lv) = leave else { break };
        let p = t[lv * w + en];
        for j in 0..w {
            t[lv * w + j] /= p;
        }
        for i in 0..=nr {
            if i != lv {
                let f = t[i * w + en];
                if f != 0.0 {
                    for j in 0..w {
                        t[i * w + j] -= f * t[lv * w + j];
                    }
                }
            }
        }
        basis[lv] = en;
        iters += 1;
        if iters > cap {
            break;
        }
    }
    let total = t[nr * w + w - 1];
    let v = 1.0 / total;
    let mut y = vec![0.0; nc];
    for (i, b) in basis.iter().enumerate() {
        if *b < nc {
            y[*b] = (t[i * w + w - 1] * v).max(0.0);
        }
    }
    let mut x: Vec<f64> = (0..nr).map(|a| (t[nr * w + nc + a] * v).max(0.0)).collect();
    let (sx, sy): (f64, f64) = (x.iter().sum(), y.iter().sum());
    x.iter_mut().for_each(|p| *p /= sx);
    y.iter_mut().for_each(|p| *p /= sy);
    (v - shift, x, y)
}

struct Node {
    v: f64,
    xs: Vec<(RawTurn, f32)>,
    ys: Vec<(RawTurn, f32)>,
}

#[derive(Clone, Copy)]
struct Pair {
    k: u128,
    g: i32,
    c: [Cds; 2],
}

#[derive(Default, Clone)]
struct Count {
    nodes: u64,
    hits: u64,
    steps: u64,
    kids: u64,
    lps: u64,
    rows: u64,
    cols: u64,
    rows_merged: u64,
    cols_merged: u64,
    rows_used: u64,
    cols_used: u64,
    put_back: u64,
    /// moves whose shots were all ruled out at once
    idle: u64,
    /// left-out turns thrown out by the floor or ceiling without solving them, and those solved
    cut: u64,
    tested: u64,
    /// situations where floor and ceiling agree (no game to solve)
    plain: u64,
    pure_nodes: u64,
    /// situations another thread or position had solved
    shared: u64,
    /// pairs played on the GPU, those it sent back to be played here, tables it could not take
    gpu: u64,
    gpu_flagged: u64,
    gpu_unfit: u64,
    /// last ticks looked up, and those not met before (worked out)
    ones: u64,
    ones_new: u64,
    /// of those, answered by the GPU
    fed: u64,
    /// slabs of the last tick worked out
    slabs_new: u64,
    /// bounds two ticks from the end by `pure_two_quick`; in it the pairs of bodies met, the
    /// searches of a slab, and the pairs of turns played after all
    quick: u64,
    duels: u64,
    needs: u64,
    slab_played: u64,
    /// questions of the bound search answered by another shot of the same move
    alike: u64,
    limits: u64,
    limited: u64,
    plainly: u64,
    guesses: u64,
    swept: u64,
    guessed: u64,
    /// turns thrown out by another shot of the same move alone
    topped: u64,
    /// --fold-check: pairs with one digest and two fingerprints
    unlike: u64,
}

#[derive(Clone, Copy)]
struct PEntry {
    v: i32,
    /// 0 exact, 1 at least v, 2 at most v
    flag: u8,
    best: Option<RawTurn>,
}

struct Ctx<'a> {
    e: &'a Engine,
    win: &'a Window<'a>,
    x: usize,
    full: bool,
    merge: bool,
    waste: bool,
    /// throw out left-out turns by the floor (they know our turn) and ceiling (we know theirs)
    bound: bool,
    /// where floor and ceiling agree, take that as the answer without solving the game
    plain: bool,
    /// per fighter: what it can guarantee when the other answers knowing its turn
    pure: [HashMap<u128, PEntry>; 2],
    memo: HashMap<u128, Node>,
    n: Count,
    t0: Instant,
    budget: f64,
    max_entries: usize,
    stop: bool,
    /// answers for the store: every solved situation at least `keep_min` ticks deep, once from
    /// each fighter's side
    keep: Option<Vec<(u128, Answer, u128, Digest, Option<Box<State>>)>>,
    keep_states: bool,
    keep_min: u32,
    /// the store to look situations up in before solving them (at least `keep_min` ticks deep)
    shelf: Option<&'a std::sync::RwLock<Store>>,
    store_hits: u64,
    /// fold: inside one solve too, a situation whose fingerprint was already solved is not
    /// solved again (`fresh` holds this solve's answers by fingerprint)
    fold: bool,
    fresh: HashMap<u128, Answer>,
    fold_hits: u64,
    /// --gpu 1: the move-pair tables played on the GPU
    gpu: Option<GpuLink<'a>>,
    /// --feeders N: this solve steps aside while the GPU works its last ticks out
    aside: Option<Aside<'a>>,
    /// --one-tick 1: the last tick of a solve is looked up (`one_tick`), not solved again
    last: Option<Last<'a>>,
    /// per fighter: the turns that did best, and the answers that hurt it most, in the bound
    /// searches that many ticks from the end just before (they usually do so again)
    kill: Kill,
    /// what every thread has found so far, by what can matter (`Window::key`)
    near: Option<Near<'a>>,
    /// the ticks the position itself is being solved for: its own answer is always worked out
    /// (it is asked for with its mixes), whatever another thread found
    depth: u32,
}

/// Worths and bounds of situations two or more ticks from the end, shared by every thread and
/// every position: one entry for all the situations where the same can happen.
#[derive(Clone, Copy)]
struct Near<'a> {
    worths: &'a Cache,
    bounds: &'a Cache,
}

/// The one-tick games already worked out, by every thread, and this map's rules for them.
#[derive(Clone, Copy)]
struct Last<'a> {
    rules: &'a OneTick<'a>,
    games: &'a Cache,
}

/// The GPU's side of a solve: the pool every thread shares, this map's world on it, and the
/// smallest table worth sending (a small one is quicker on the CPU than the trip there).
#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
struct GpuLink<'a> {
    pool: &'a victris_gpu::pool::Pool,
    world: u32,
    min: usize,
}
#[cfg(not(feature = "gpu"))]
#[derive(Clone, Copy)]
struct GpuLink<'a>(std::marker::PhantomData<&'a ()>);

/// Who a solve steps aside for.
#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
enum Wait<'a> {
    /// --feeders N: a feeder has the GPU work one of its last ticks out
    Feed(&'a marshal::feed::Pause<'a>),
    /// --mills N: the GPU's own solver works the whole position out
    Mill(&'a marshal::mill::Pause<'a>),
}

/// A position solved by the GPU's own solver, while others go on on this thread.
#[cfg(feature = "gpu")]
fn from_mill(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    let Aside { pause: Wait::Mill(pause), e } = c.aside? else { return None };
    if r < 2 || c.full {
        return None;
    }
    // the turns that were right one tick shallower
    let turns = |l: &[(RawTurn, f32)]| l.iter().map(|k| k.0).collect();
    let from = c.memo.get(&key(s, r - 1)).map(|n| [turns(&n.xs), turns(&n.ys)]).unwrap_or_default();
    let a = pause.solve(e, s, c.x, r, from);
    c.n.nodes += 1;
    Some(Node { v: a.v, xs: a.xs, ys: a.ys })
}
#[cfg(not(feature = "gpu"))]
fn from_mill(_: &mut Ctx, _: &State, _: u32) -> Option<Node> {
    None
}

#[cfg(feature = "gpu")]
#[derive(Clone, Copy)]
struct Aside<'a> {
    pause: Wait<'a>,
    /// the solve's engine: the GPU's tables go by it, so it is kept for the whole run
    e: &'static Engine,
}
#[cfg(not(feature = "gpu"))]
#[derive(Clone, Copy)]
struct Aside<'a>(std::marker::PhantomData<&'a ()>);

/// The floor and ceiling of the last tick from `s`, from the GPU, while other solves go on on
/// this thread. None: not asked, or not for the GPU.
#[cfg(feature = "gpu")]
fn from_gpu(c: &mut Ctx, s: &State) -> Option<(i32, i32)> {
    let Aside { pause: Wait::Feed(pause), e } = c.aside? else { return None };
    let (got, stood) = pause.ask(e, s, c.x);
    // the time a solve stands still is not its own
    c.t0 += stood;
    c.n.fed += got.is_some() as u64;
    if BENCH.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        let mut l = BENCHED.lock().unwrap();
        if l.len() < BENCH.load(std::sync::atomic::Ordering::Relaxed) {
            l.push((e, *s, c.x));
        }
    }
    got
}
/// --feed-bench N: the first N last ticks asked for are kept, and timed on their own at the end
#[cfg(feature = "gpu")]
static BENCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "gpu")]
static BENCHED: std::sync::Mutex<Vec<(&'static Engine, State, usize)>> = std::sync::Mutex::new(Vec::new());

/// What a last tick costs one CPU thread, and what it costs a feeder and the GPU, by the size of
/// a trip, on the fast cores and on the slow ones.
#[cfg(feature = "gpu")]
fn feed_bench() {
    use victris_gpu::last::{Game, LastGpu};
    let all = std::mem::take(&mut *BENCHED.lock().unwrap());
    let list = |e: &Engine, s: &State, seat: usize, l: &mut Vec<RawTurn>| turns(e, s, seat, 1, l);
    for class in [21, 9] {
        let all = &all;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                marshal::feed::class_of_work(class);
                let n = all.len() as f64;
                let mut want = Vec::with_capacity(all.len());
                for pass in 0..2 {
                    want.clear();
                    let (mut lists, mut open, t0) = (0.0, 0, Instant::now());
                    for (e, s, x) in all {
                        let t1 = Instant::now();
                        let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
                        list(e, s, *x, &mut ours);
                        list(e, s, 1 - *x, &mut theirs);
                        lists += t1.elapsed().as_secs_f64();
                        let b = OneTick::new(e).play(s, *x, &mut ours, &mut theirs).bounds();
                        open += (b.0 != b.1) as usize;
                        want.push(b);
                    }
                    if pass == 1 {
                        println!("class {class}: CPU {:.2} us a last tick, {:.2} of it the lists; {open} of {n} open", t0.elapsed().as_secs_f64() * 1e6 / n, lists * 1e6 / n);
                    }
                }
                let mut gpu = LastGpu::open().expect("cannot open the GPU");
                let games: Vec<Game> = all.iter().map(|(e, s, x)| Game { e, s, x: *x }).collect();
                let mut out = Vec::new();
                for size in [4096, 64, 256, 1024, 4096] {
                    let was = gpu.trips;
                    let (mut wrong, t0) = (0, Instant::now());
                    for (part, w) in games.chunks(size).zip(want.chunks(size)) {
                        gpu.play(part, &list, &mut out).unwrap();
                        wrong += out.iter().zip(w).filter(|k| k.0.is_some_and(|o| o != *k.1)).count();
                    }
                    let (t, us) = (gpu.trips, |ms: f64| ms * 1e3 / n);
                    println!("class {class}: trips of {size}: {:.2} us a last tick, feeder at work {:.2} ({:.2} on {} new sides), GPU at work {:.2}, waiting {:.2}; {wrong} wrong, {} sent back, {:.0} pairs and {:.0} turns each",
                        t0.elapsed().as_secs_f64() * 1e6 / n, us(t.pack_ms - was.pack_ms), us(t.sides_ms - was.sides_ms), t.sides - was.sides, us(t.gpu_ms - was.gpu_ms), us(t.wait_ms - was.wait_ms), t.back - was.back, (t.pairs - was.pairs) as f64 / n, (t.turns - was.turns) as f64 / n);
                }
            });
        });
    }
}

#[cfg(not(feature = "gpu"))]
fn from_gpu(c: &mut Ctx, _s: &State) -> Option<(i32, i32)> {
    c.aside.and(None)
}

/// --gpu-check N: the first N tables the GPU plays are played on the CPU too and compared
static GPU_CHECK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GPU_CHECKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static GPU_WRONG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Every pair of the table played on the GPU (false: not sent, play it here). A pair the GPU
/// could not hold exactly comes back flagged and is played here.
#[cfg(feature = "gpu")]
fn gpu_pairs(c: &mut Ctx, s: &State, r: u32, ours: &[RawTurn], theirs: &[RawTurn], pairs: &mut Vec<Pair>) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(l) = c.gpu else { return false };
    let (nr, nc) = (ours.len(), theirs.len());
    if nr * nc < l.min || r > 200 {
        return false;
    }
    let mut out = Vec::new();
    if !l.pool.pairs(c.e, l.world, s, c.x, r - 1, ours, theirs, &mut out) {
        c.n.gpu_unfit += 1;
        return false;
    }
    let here = lead(s, c.x);
    for (q, o) in out.iter().enumerate() {
        if o.flags != 0 {
            let st = step(c, s, ours[q / nc], theirs[q % nc]);
            let (kb, cds) = parts(&st, r - 1);
            pairs.push(Pair { k: kb, g: lead(&st, c.x) - here, c: cds });
            c.n.gpu_flagged += 1;
        } else {
            let mut cds = [[0i16; NCD]; 2];
            cds[0].copy_from_slice(&o.c[..NCD]);
            cds[1].copy_from_slice(&o.c[NCD..]);
            pairs.push(Pair { k: ((o.k_hi as u128) << 64) | o.k_lo as u128, g: o.g, c: cds });
        }
    }
    c.n.gpu += out.len() as u64;
    c.n.steps += out.len() as u64;
    if GPU_CHECK.load(Relaxed) > 0 && GPU_CHECK.fetch_sub(1, Relaxed) > 0 {
        let mut bad = 0u64;
        for (q, p) in pairs.iter().enumerate() {
            let mut st = *s;
            let mut pair = [RawTurn::IDLE; 2];
            pair[c.x] = ours[q / nc];
            pair[1 - c.x] = theirs[q % nc];
            c.e.step(&mut st, &pair);
            let (kb, cds) = parts(&st, r - 1);
            if kb != p.k || cds != p.c || lead(&st, c.x) - here != p.g {
                bad += 1;
            }
        }
        GPU_CHECKED.fetch_add(pairs.len() as u64, Relaxed);
        if bad > 0 && GPU_WRONG.fetch_add(bad, Relaxed) == 0 {
            eprintln!("GPU WRONG: {bad} of {} pairs differ at tick {} r {r}: {:?}", pairs.len(), s.tick, s);
        }
    }
    // the stop check the CPU's steps would have made
    if c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries {
        c.stop = true;
    }
    true
}
#[cfg(not(feature = "gpu"))]
fn gpu_pairs(c: &mut Ctx, _s: &State, _r: u32, _ours: &[RawTurn], _theirs: &[RawTurn], _pairs: &mut Vec<Pair>) -> bool {
    c.gpu.is_some() && false
}

fn step(c: &mut Ctx, s: &State, ours: RawTurn, theirs: RawTurn) -> State {
    let mut st = *s;
    let mut pair = [RawTurn::IDLE; 2];
    pair[c.x] = ours;
    pair[1 - c.x] = theirs;
    c.e.step(&mut st, &pair);
    c.n.steps += 1;
    if c.n.steps & 0x3FFF == 0 && (c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries) {
        c.stop = true;
    }
    st
}

const INF: i32 = 1_000_000;

/// The store's answer for this situation solved `r` ticks deep, when it has one: nothing is
/// solved again. Our mix comes from our side's record, theirs from their side's (if stored).
fn stored(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    if r < c.keep_min || (c.shelf.is_none() && !c.fold) {
        return None;
    }
    let (k, sym) = c.win.key(s, c.x, r);
    let (k2, sym2) = c.win.key(s, 1 - c.x, r);
    let ok = |a: &Answer| a.depth as u32 == r && !a.cut;
    if c.fold {
        if let Some(a) = c.fresh.get(&k).filter(|a| ok(a)) {
            let ys = c.fresh.get(&k2).filter(|b| ok(b)).map(|b| b.mix(s.fighters[1 - c.x].pos, sym2)).unwrap_or_default();
            c.fold_hits += 1;
            return Some(Node { v: a.worth as f64, xs: a.mix(s.fighters[c.x].pos, sym), ys });
        }
    }
    let st = c.shelf?.read().unwrap();
    let a = st.get(k).filter(|a| ok(a))?;
    let ys = st.get(k2).filter(|b| ok(b)).map(|b| b.mix(s.fighters[1 - c.x].pos, sym2)).unwrap_or_default();
    c.store_hits += 1;
    Some(Node { v: a.worth as f64, xs: a.mix(s.fighters[c.x].pos, sym), ys })
}

/// A short description of a situation, to show two situations that share a fingerprint.
type Digest = [i16; 58];
fn digest(s: &State, seat: usize) -> Digest {
    let mut d = [0i16; 58];
    d[0] = s.tick as i16;
    d[1] = s.zone_radius as i16;
    d[57] = seat as i16;
    for (i, f) in s.fighters.iter().enumerate() {
        let power = if f.power_until == victris_engine::state::NO_BUFF { -1 } else { f.power_until - s.tick };
        let v = [f.pos[0], f.pos[1], f.hp, f.state as i32, f.state_end - s.tick, f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], f.cd_attack[3], power];
        for (j, x) in v.iter().enumerate() {
            d[2 + i * 12 + j] = (*x).clamp(-999, 999) as i16;
        }
    }
    d[26] = s.n_projectiles as i16;
    for (i, p) in s.projectiles().iter().take(3).enumerate() {
        let v = [p.owner as i32, p.pos[0], p.pos[1], p.target[0], p.target[1], p.traveled, p.bounces_left];
        for (j, x) in v.iter().enumerate() {
            d[27 + i * 7 + j] = *x as i16;
        }
    }
    d[48] = s.n_areas as i16;
    for (i, a) in s.areas().iter().take(2).enumerate() {
        let v = [a.owner as i32, a.pos[0], a.pos[1], a.explodes_tick - s.tick];
        for (j, x) in v.iter().enumerate() {
            d[49 + i * 4 + j] = *x as i16;
        }
    }
    d
}
fn digest_json(d: &Digest) -> serde_json::Value {
    let f = |i: usize| json!({ "pos": [d[2 + i * 12], d[3 + i * 12]], "hp": d[4 + i * 12], "state": d[5 + i * 12], "state_left": d[6 + i * 12], "cd_move": d[7 + i * 12], "cd_dash": d[8 + i * 12], "cd_attack": [d[9 + i * 12], d[10 + i * 12], d[11 + i * 12], d[12 + i * 12]], "power": d[13 + i * 12] });
    let shots: Vec<_> = (0..(d[26] as usize).min(3)).map(|i| json!({ "owner": d[27 + i * 7], "pos": [d[28 + i * 7], d[29 + i * 7]], "target": [d[30 + i * 7], d[31 + i * 7]], "traveled": d[32 + i * 7], "bounces": d[33 + i * 7] })).collect();
    let areas: Vec<_> = (0..(d[48] as usize).min(2)).map(|i| json!({ "owner": d[49 + i * 4], "pos": [d[50 + i * 4], d[51 + i * 4]], "in": d[52 + i * 4] })).collect();
    json!({ "tick": d[0], "zone": d[1], "seat": d[57], "f0": f(0), "f1": f(1), "n_shots": d[26], "shots": shots, "n_areas": d[48], "areas": areas })
}

/// How many turns the answers handed to the store had (16 = 16 or more).
static MIX_SIZES: [std::sync::atomic::AtomicU64; 17] = [const { std::sync::atomic::AtomicU64::new(0) }; 17];

/// The first `State { .. }` in `text`, read back from how it was printed; `s` is any one.
fn printed(text: &str, mut s: State) -> State {
    let text = &text[text.find("State {").expect("no State { in the file")..];
    let text = &text[..text.find('\n').unwrap_or(text.len())];
    // the numbers after `key` in a piece of it
    let nums = |t: &str, key: &str| -> Vec<i64> {
        let at = t.find(&format!("{key}: ")).unwrap_or_else(|| panic!("no {key} in {t}")) + key.len() + 2;
        let t = &t[at..];
        let end = if t.starts_with('[') { t.find(']').unwrap() } else { t.find([',', ' ', '}']).unwrap() };
        t[..end].split(|c: char| c != '-' && !c.is_ascii_digit()).filter_map(|v| v.parse().ok()).collect()
    };
    let one = |t: &str, key: &str| nums(t, key)[0] as i32;
    let two = |t: &str, key: &str| -> P { nums(t, key).iter().map(|v| *v as i32).collect::<Vec<i32>>().try_into().unwrap() };
    let yes = |t: &str, key: &str| t.contains(&format!("{key}: true"));
    let pieces = |name: &str| -> Vec<&str> { text.split(&format!("{name} {{")).skip(1).map(|p| &p[..p.find('}').unwrap() + 1]).collect() };
    s.tick = one(text, "tick");
    for (f, t) in s.fighters.iter_mut().zip(pieces("Fighter")) {
        f.pos = two(t, "pos");
        f.hp = one(t, "hp");
        f.state = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead].into_iter().find(|k| t.contains(&format!("state: {k:?},"))).expect("a fighter's state");
        (f.state_end, f.cd_move, f.cd_dash, f.cd_shout) = (one(t, "state_end"), one(t, "cd_move"), one(t, "cd_dash"), one(t, "cd_shout"));
        f.cd_attack.iter_mut().zip(nums(t, "cd_attack")).for_each(|(c, v)| *c = v as i32);
        (f.ticks_outside, f.damage_dealt, f.power_until) = (one(t, "ticks_outside"), one(t, "damage_dealt"), one(t, "power_until"));
        (f.invulnerable, f.alive) = (yes(t, "invulnerable"), yes(t, "alive"));
    }
    for (p, t) in s.projectiles.iter_mut().zip(pieces("Projectile")) {
        (p.id, p.owner, p.attack) = (one(t, "id") as u32, one(t, "owner") as u8, one(t, "attack") as u8);
        (p.origin, p.target, p.pos, p.exact_pos) = (two(t, "origin"), two(t, "target"), two(t, "pos"), two(t, "exact_pos"));
        (p.traveled, p.max_travel, p.speed, p.damage, p.bounces_left) = (one(t, "traveled"), one(t, "max_travel"), one(t, "speed"), one(t, "damage"), one(t, "bounces_left"));
    }
    for (a, t) in s.areas.iter_mut().zip(pieces("Area")) {
        (a.id, a.owner, a.attack, a.pos, a.origin) = (one(t, "id") as u32, one(t, "owner") as u8, one(t, "attack") as u8, two(t, "pos"), two(t, "origin"));
        (a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow) = (one(t, "launched_tick"), one(t, "explodes_tick"), one(t, "radius"), one(t, "damage"), one(t, "slow"));
    }
    for (p, t) in s.pads.iter_mut().zip(pieces("Pad")) {
        (p.available, p.respawn_tick) = (yes(t, "available"), one(t, "respawn_tick"));
    }
    (s.n_projectiles, s.n_areas) = (one(text, "n_projectiles") as u8, one(text, "n_areas") as u8);
    (s.zone_radius, s.next_projectile_id, s.result) = (one(text, "zone_radius"), one(text, "next_projectile_id") as u32, None);
    s
}

/// Hands a solved situation to the store's list, from both fighters' sides.
fn keep(c: &mut Ctx, s: &State, r: u32, v: f64, xs: &[(RawTurn, f32)], ys: &[(RawTurn, f32)]) {
    if (c.keep.is_none() && !c.fold) || r < c.keep_min {
        return;
    }
    for (seat, worth, mix) in [(c.x, v, xs), (1 - c.x, -v, ys)] {
        MIX_SIZES[mix.len().min(16)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (k, sym) = c.win.key(s, seat, r);
        if let Some(a) = Answer::of(r, worth, mix, s.fighters[seat].pos, sym) {
            if c.fold {
                c.fresh.entry(k).or_insert_with(|| a.clone());
            }
            if c.keep.is_some() {
                let full = if c.keep_states { Some(Box::new(*s)) } else { None };
                c.keep.as_mut().unwrap().push((k, a, key(s, r), digest(s, seat), full));
            }
        }
    }
}

/// `seat`'s turns, the likeliest best for it first (by its lead after the tick if the other
/// idles), or the other's turns, the worst for `seat` first.
fn ordered(c: &mut Ctx, s: &State, seat: usize, whose: usize, r: u32) -> Vec<RawTurn> {
    let mut v = Vec::with_capacity(256);
    turns(c.e, s, whose, r, &mut v);
    let mut scored: Vec<(i32, RawTurn)> = v
        .into_iter()
        .map(|t| {
            let st = if whose == c.x { step(c, s, t, RawTurn::IDLE) } else { step(c, s, RawTurn::IDLE, t) };
            (lead(&st, seat), t)
        })
        .collect();
    if whose == seat {
        scored.sort_by_key(|k| -k.0);
    } else {
        scored.sort_by_key(|k| k.0);
    }
    scored.into_iter().map(|k| k.1).collect()
}

/// One engine for all the games on one map under one set of rules: what an engine finds out
/// about its map as it goes (who sees whom) then serves them all.
/// A position from what `Engine::state_json` writes. Panics when it does not come out the same.
fn state_of(e: &Engine, j: &serde_json::Value) -> State {
    let int = |v: &serde_json::Value, k: &str| v[k].as_i64().unwrap_or_else(|| panic!("no {k} in {v}"));
    let n = |v: &serde_json::Value, k: &str| int(v, k) as i32;
    let at = |v: &serde_json::Value, k: &str| [0, 1].map(|i| v[k][i].as_i64().unwrap() as i32);
    let attack = |v: &serde_json::Value| e.rules.attack_index(v["attack"].as_str().unwrap()).unwrap();
    let list = |k: &str| j[k].as_array().unwrap();
    let mut s = e.new_match(int(j, "seed"));
    (s.tick, s.next_projectile_id, s.zone_radius, s.rng) = (n(j, "tick"), int(j, "next_projectile_id") as u32, n(&j["zone"], "radius"), j["rng"]["s"].as_str().unwrap().parse().unwrap());
    for (f, v) in s.fighters.iter_mut().zip(list("fighters")) {
        use victris_engine::state::FState;
        (f.pos, f.hp, f.alive, f.invulnerable) = (at(v, "pos"), n(v, "hp"), v["alive"] == true, v["invulnerable"] == true);
        f.state = [FState::Idle, FState::Dashing, FState::Recovering, FState::Stunned, FState::Dead].into_iter().find(|k| v["state"] == k.name()).unwrap();
        (f.state_end, f.ticks_outside, f.damage_dealt) = (n(v, "state_end"), n(v, "ticks_outside"), n(v, "damage_dealt"));
        f.power_until = v["buffs"]["power"].as_i64().map_or(victris_engine::state::NO_BUFF, |t| t as i32);
        for (name, slot) in &e.rules.cooldown_keys {
            use victris_engine::rules::CdSlot;
            let c = n(&v["cooldowns"], name);
            match slot {
                CdSlot::Move => f.cd_move = c,
                CdSlot::Dash => f.cd_dash = c,
                CdSlot::Shout => f.cd_shout = c,
                CdSlot::Attack(a) => f.cd_attack[*a as usize] = c,
            }
        }
    }
    s.n_projectiles = list("projectiles").len() as u8;
    for (p, v) in s.projectiles.iter_mut().zip(list("projectiles")) {
        (p.id, p.owner, p.attack) = (int(v, "id") as u32, n(v, "owner") as u8 - 1, attack(v));
        (p.origin, p.target, p.pos, p.exact_pos) = (at(v, "origin"), at(v, "target"), at(v, "pos"), at(v, "exact_pos"));
        (p.traveled, p.max_travel, p.speed, p.damage, p.bounces_left) = (n(v, "traveled"), n(v, "max_travel"), n(v, "speed"), n(v, "damage"), n(v, "bounces_left"));
    }
    s.n_areas = list("areas").len() as u8;
    for (a, v) in s.areas.iter_mut().zip(list("areas")) {
        (a.id, a.owner, a.attack) = (int(v, "id") as u32, n(v, "owner") as u8 - 1, attack(v));
        (a.pos, a.origin) = (at(v, "pos"), at(v, "origin"));
        (a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow) = (n(v, "launched_tick"), n(v, "explodes_tick"), n(v, "radius"), n(v, "damage"), n(v, "slow"));
    }
    for (p, v) in s.pads.iter_mut().zip(list("pickups")) {
        (p.available, p.respawn_tick) = (v["available"] == true, n(v, "respawn_tick"));
    }
    let mut text = String::new();
    e.state_json(&s, &mut text);
    assert_eq!(&serde_json::from_str::<serde_json::Value>(&text).unwrap(), j, "the position does not come out the same");
    s
}

fn kept_engine(e: &Engine) -> &'static Engine {
    static ALL: std::sync::Mutex<Vec<&'static Engine>> = std::sync::Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap();
    let same = |k: &Engine| {
        k.rules.hash == e.rules.hash
            && k.rules.legacy_pickups == e.rules.legacy_pickups
            && k.map.name == e.map.name
            && [k.map.w, k.map.h] == [e.map.w, e.map.h]
            && (0..e.map.w * e.map.h).all(|i| k.map.is_wall([i % e.map.w, i / e.map.w]) == e.map.is_wall([i % e.map.w, i / e.map.w]))
            && k.map.pads.iter().map(|p| (p.pos, p.kind)).eq(e.map.pads.iter().map(|p| (p.pos, p.kind)))
    };
    if let Some(k) = all.iter().find(|k| same(k)) {
        return k;
    }
    all.push(Box::leak(Box::new(e.clone())));
    all[all.len() - 1]
}

/// The game with equal rows and equal columns taken once, and which rows and columns those are.
fn distinct(g: &[i32], nr: usize, nc: usize) -> (Vec<f64>, Vec<usize>, Vec<usize>) {
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<usize> = (0..nr).filter(|i| seen.insert(g[i * nc..(i + 1) * nc].to_vec())).collect();
    seen.clear();
    let cols: Vec<usize> = (0..nc).filter(|j| seen.insert(rows.iter().map(|i| g[i * nc + j]).collect())).collect();
    let m = rows.iter().flat_map(|&i| cols.iter().map(move |j| (i, *j))).map(|(i, j)| g[i * nc + j] as f64).collect();
    (m, rows, cols)
}

/// The answer one tick from the end with both sides' mixes, from the last tick's table.
fn last(c: &mut Ctx, l: &Last, s: &State) -> Node {
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    c.n.nodes += 1;
    c.n.rows += ours.len() as u64;
    c.n.cols += theirs.len() as u64;
    let t = l.rules.play(s, c.x, &mut ours, &mut theirs);
    c.n.steps += t.steps;
    let (m, rows, cols) = distinct(&t.gains(), ours.len(), theirs.len());
    c.n.lps += 1;
    let (v, x, y) = lp_game(&m, rows.len(), cols.len());
    c.n.rows_used += rows.len() as u64;
    c.n.cols_used += cols.len() as u64;
    let mix = |at: &[usize], odds: &[f64], l: &[RawTurn]| at.iter().zip(odds).filter(|k| *k.1 > 1e-9).map(|k| (l[*k.0], *k.1 as f32)).collect();
    Node { v, xs: mix(&rows, &x, &ours), ys: mix(&cols, &y, &theirs) }
}

/// The game of one tick from `s`, looked up, or worked out once. None when this solve does not
/// look its last tick up.
fn one_tick(c: &mut Ctx, s: &State) -> Option<Worth> {
    let l = c.last?;
    if s.result.is_some() {
        return Some(Worth { v: 0.0, floor: [0, 0] });
    }
    c.n.ones += 1;
    let look = c.win.look(s, 1);
    if let Some(v) = c.win.settled(s, c.x, &look) {
        return Some(Worth { v: v as f64, floor: [v, -v] });
    }
    let k = c.win.key_of(s, c.x, &look).0;
    if let Some(w) = l.games.get(k) {
        return Some(w);
    }
    c.n.ones_new += 1;
    let far = from_gpu(c, s);
    if let Some((floor, ceiling)) = far.filter(|f| f.0 == f.1 && !ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) && !FEED_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
        let w = Worth { v: floor as f64, floor: [floor, -ceiling] };
        l.games.put(k, w);
        l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -w.v, floor: [-ceiling, floor] });
        return Some(w);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let t = l.rules.play(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    if ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        let here = lead(s, c.x);
        for (q, had) in t.gains().iter().enumerate() {
            let st = step(c, s, ours[q / nc], theirs[q % nc]);
            if lead(&st, c.x) - here != *had && ONE_WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                eprintln!("ONE TICK WRONG: {had} v {} for {:?} {:?} at tick {}: {:?}", lead(&st, c.x) - here, ours[q / nc], theirs[q % nc], s.tick, s);
            }
        }
    }
    let (floor, ceiling) = t.bounds();
    if far.is_some_and(|f| f != (floor, ceiling)) && ONE_WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
        eprintln!("GPU LAST TICK WRONG: {far:?} v {floor} {ceiling} at tick {}: {:?}", s.tick, s);
    }
    let v = if floor == ceiling {
        floor as f64
    } else {
        let (m, rows, cols) = distinct(&t.gains(), nr, nc);
        lp_game(&m, rows.len(), cols.len()).0
    };
    let w = Worth { v, floor: [floor, -ceiling] };
    l.games.put(k, w);
    // the same game seen from the other side
    l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -v, floor: [-ceiling, floor] });
    // the stop check `step` would have made
    let before = c.n.steps;
    c.n.steps += t.steps;
    if before >> 14 != c.n.steps >> 14 && (c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries) {
        c.stop = true;
    }
    Some(w)
}

/// `one_tick`, and for `c.x` and the other the tiles (`Slab::spot`) they are on when the other
/// can get no more, and when `c.x` can get no more: a shot of the other's in the air that
/// crosses none of the first, and one of `c.x`'s that crosses none of the second, change
/// nothing.
fn one_tick_on(c: &mut Ctx, s: &State) -> Option<(Worth, [u128; 2])> {
    let l = c.last?;
    if s.result.is_some() {
        return Some((Worth { v: 0.0, floor: [0, 0] }, [0, 0]));
    }
    c.n.ones += 1;
    let look = c.win.look(s, 1);
    let who = [c.x, 1 - c.x];
    if let Some((v, on)) = c.win.settled_on(s, c.x, &look) {
        let spot = |i: usize| on[i].map_or(0, |p| marshal::onetick::Slab::spot(s.fighters[i].pos, p).map_or(u128::MAX, |b| 1 << b));
        return Some((Worth { v: v as f64, floor: [v, -v] }, who.map(spot)));
    }
    let (k, sym) = c.win.key_of(s, c.x, &look);
    // (the tiles are kept beside the worth, by the turns there are too: `Why::key`)
    let own = Why::key((k, sym.id()), s, 2, 1);
    let aside = |k: u128, z: usize| k ^ [0x5851_F42D_4C95_7F2D_1405_7B7E_F767_814F_u128, 0x2545_F491_4F6C_DD1D_9FB2_1C65_1E98_DF25][z];
    let tiles = |k: u128, z: usize| l.games.bits(aside(k, z)).map(|(a, b)| (a as u128) << 64 | b as u128);
    if let (Some(w), Some(a), Some(b)) = (l.games.get(k), tiles(own, 0), tiles(own, 1)) {
        return Some((w, [a, b]));
    }
    c.n.ones_new += 1;
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let (g, ends, steps) = l.rules.table_on(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    let low: Vec<i32> = (0..nr).map(|i| g[i * nc..(i + 1) * nc].iter().copied().min().unwrap()).collect();
    let high: Vec<i32> = (0..nc).map(|j| (0..nr).map(|i| g[i * nc + j]).max().unwrap()).collect();
    let (floor, ceiling) = (*low.iter().max().unwrap(), *high.iter().min().unwrap());
    let (v, on) = if floor == ceiling {
        // of the turns that do, the one that can be on the fewest tiles
        let a = (0..nr).filter(|i| low[*i] == floor).map(|i| ends.on(0, i)).min_by_key(|t| t.count_ones()).unwrap();
        let b = (0..nc).filter(|j| high[*j] == ceiling).map(|j| ends.on(1, j)).min_by_key(|t| t.count_ones()).unwrap();
        (floor as f64, [a, b])
    } else {
        // equal rows and equal columns once
        let mut seen = std::collections::HashSet::new();
        let rows: Vec<usize> = (0..nr).filter(|i| seen.insert(g[i * nc..(i + 1) * nc].to_vec())).collect();
        seen.clear();
        let cols: Vec<usize> = (0..nc).filter(|j| seen.insert(rows.iter().map(|i| g[i * nc + j]).collect())).collect();
        let m: Vec<f64> = rows.iter().flat_map(|&i| cols.iter().map(move |j| (i, *j))).map(|(i, j)| g[i * nc + j] as f64).collect();
        let (v, xs, ys) = lp_game(&m, rows.len(), cols.len());
        let a = rows.iter().zip(&xs).filter(|k| *k.1 > 1e-12).fold(0, |a, k| a | ends.on(0, *k.0));
        let b = cols.iter().zip(&ys).filter(|k| *k.1 > 1e-12).fold(0, |a, k| a | ends.on(1, *k.0));
        (v, [a, b])
    };
    let w = Worth { v, floor: [floor, -ceiling] };
    l.games.put(k, w);
    // the same game seen from the other side
    let (o, back) = c.win.key_of(s, 1 - c.x, &look);
    l.games.put(o, Worth { v: -v, floor: [-ceiling, floor] });
    for z in 0..2 {
        for (k, z, on) in [(own, z, on[z]), (Why::key((o, back.id()), s, 2, 1), 1 - z, on[z])] {
            l.games.put_bits(aside(k, z), (on >> 64) as u64, on as u64);
        }
    }
    let before = c.n.steps;
    c.n.steps += steps;
    if before >> 14 != c.n.steps >> 14 && (c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries) {
        c.stop = true;
    }
    Some((w, on))
}

/// `one_tick_on` with chances in place of tiles: how likely at most each of the two is on a tile (`Slab::spot`) when shots fly, in
/// 65535ths, whatever the other does. (The tables are made again each time: for trying things out.)
#[cfg(feature = "gpu")]
fn one_tick_chances(c: &mut Ctx, s: &State) -> Option<(f64, [[u16; 121]; 2])> {
    let l = c.last?;
    if s.result.is_some() {
        return Some((0.0, [[0; 121]; 2]));
    }
    let of = |masks: &mut dyn Iterator<Item = (u128, f64)>| {
        let mut p = [0f64; 121];
        for (m, w) in masks {
            (0..121).filter(|b| m == u128::MAX || m >> b & 1 == 1).for_each(|b| p[b] += w);
        }
        p.map(|p| (p * 65535.0 + 0.01).ceil().min(65535.0) as u16)
    };
    let look = c.win.look(s, 1);
    if let Some((v, on)) = c.win.settled_on(s, c.x, &look) {
        let spot = |i: usize| on[i].map_or(0, |p| marshal::onetick::Slab::spot(s.fighters[i].pos, p).map_or(u128::MAX, |b| 1 << b));
        return Some((v as f64, [c.x, 1 - c.x].map(|i| of(&mut std::iter::once((spot(i), 1.0))))));
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let (g, ends, _) = l.rules.table_on(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    let low: Vec<i32> = (0..nr).map(|i| g[i * nc..(i + 1) * nc].iter().copied().min().unwrap()).collect();
    let high: Vec<i32> = (0..nc).map(|j| (0..nr).map(|i| g[i * nc + j]).max().unwrap()).collect();
    let (floor, ceiling) = (*low.iter().max().unwrap(), *high.iter().min().unwrap());
    if floor == ceiling {
        let a = (0..nr).filter(|i| low[*i] == floor).map(|i| ends.on(0, i)).min_by_key(|t| t.count_ones()).unwrap();
        let b = (0..nc).filter(|j| high[*j] == ceiling).map(|j| ends.on(1, j)).min_by_key(|t| t.count_ones()).unwrap();
        return Some((floor as f64, [of(&mut std::iter::once((a, 1.0))), of(&mut std::iter::once((b, 1.0)))]));
    }
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<usize> = (0..nr).filter(|i| seen.insert(g[i * nc..(i + 1) * nc].to_vec())).collect();
    seen.clear();
    let cols: Vec<usize> = (0..nc).filter(|j| seen.insert(rows.iter().map(|i| g[i * nc + j]).collect())).collect();
    let m: Vec<f64> = rows.iter().flat_map(|&i| cols.iter().map(move |j| (i, *j))).map(|(i, j)| g[i * nc + j] as f64).collect();
    let (v, xs, ys) = lp_game(&m, rows.len(), cols.len());
    let a = of(&mut rows.iter().zip(&xs).map(|k| (ends.on(0, *k.0), *k.1)));
    let b = of(&mut cols.iter().zip(&ys).map(|k| (ends.on(1, *k.0), *k.1)));
    Some((v, [a, b]))
}

/// --one-check 1: every one-tick table is also played pair by pair by the engine
static ONE_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// --feed-check 1: every last tick the GPU answers is also worked out here and compared
static FEED_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ONE_WRONG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where the bound search keeps what it finds for a situation: by the situation itself in this
/// solve's own table, or by what can matter in it in the one all threads share.
#[derive(Clone, Copy)]
enum Spot {
    Own(u128),
    Shared(u128, Sym),
}

impl Spot {
    fn of(c: &Ctx, seat: usize, s: &State, r: u32) -> Spot {
        match c.near {
            Some(_) => {
                let (k, sym) = c.win.key(s, seat, r);
                Spot::Shared(k, sym)
            }
            None => Spot::Own(key(s, r)),
        }
    }
    fn bound(&self, c: &Ctx, seat: usize, s: &State) -> Option<PEntry> {
        match self {
            Spot::Own(k) => c.pure[seat].get(k).copied(),
            Spot::Shared(k, sym) => {
                let w = c.near?.bounds.get(*k)?;
                let turn = w.floor[1] as u32 >> 2;
                Some(PEntry { v: w.floor[0], flag: (w.floor[1] & 3) as u8, best: if turn == 0 { None } else { Some(store::unpack(turn, s.fighters[seat].pos, *sym)) } })
            }
        }
    }
    /// The key, and the picture it was made in.
    fn id(&self) -> (u128, u8) {
        match self {
            Spot::Own(k) => (*k, 0),
            Spot::Shared(k, sym) => (*k, sym.id()),
        }
    }
    fn keep(&self, c: &mut Ctx, seat: usize, s: &State, e: PEntry) {
        match self {
            Spot::Own(k) => {
                c.pure[seat].insert(*k, e);
            }
            Spot::Shared(k, sym) => {
                let turn = e.best.and_then(|t| store::pack(&t, s.fighters[seat].pos, *sym)).unwrap_or(0);
                if let Some(n) = c.near {
                    n.bounds.put(*k, Worth { v: 0.0, floor: [e.v, (turn << 2 | e.flag as u32) as i32] });
                }
            }
        }
    }
}

/// The change in its hp lead `seat` can guarantee from `s` over `r` ticks when the other
/// answers each tick knowing its turn. Every turn of both is tried; an answer is skipped only
/// when it cannot change the result. Exact inside (alpha, beta); at or under alpha it says
/// "no more than", at or over beta "at least". For us this is a floor under the true-odds
/// worth; for them, with the sign turned, a ceiling over it.
fn pure(c: &mut Ctx, seat: usize, s: &State, r: u32, alpha: i32, beta: i32) -> i32 {
    if r == 0 || s.result.is_some() || c.stop {
        return 0;
    }
    if r == 1 {
        if let Some(w) = one_tick(c, s) {
            return w.floor[(seat != c.x) as usize];
        }
    }
    let k = Spot::of(c, seat, s, r);
    let mut hint = None;
    c.kill.why = Why::default();
    let whys = beta == alpha + 1 && WHYS.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(e) = k.bound(c, seat, s) {
        if e.flag == 0 || (e.flag == 1 && e.v >= beta) || (e.flag == 2 && e.v <= alpha) {
            // (not known what it rests on: with two ticks to go it is found again rather than
            // taken to rest on every tile)
            if !whys || c.kill.recall(c.win, k.id(), s, seat, r, e.v, e.v >= beta) || r > AGAIN.load(std::sync::atomic::Ordering::Relaxed) as u32 {
                return e.v;
            }
        }
        hint = e.best;
    }
    if whys && c.kill.uses_holds() {
        return pure_held(c, seat, s, r, k, hint, alpha);
    }
    pure_search(c, seat, s, r, k, hint, alpha, beta)
}

/// `pure` for "more than `alpha`, or not", by what is known of situations no worse for the one
/// it holds down.
fn pure_held(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32) -> i32 {
    let on = Stand::at(c, s, r, key(s, r));
    for at_least in [false, true] {
        let had = if at_least { c.kill.held(&c.e.map, &on, 1 - seat, -alpha as f64 - 1.0, false, false) } else { c.kill.held(&c.e.map, &on, seat, alpha as f64, true, false) };
        if let Some((v, why)) = had {
            BOUNDS_HELD[0][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let v = if at_least { (-v + 1e-7).floor() } else { (v + 1e-7).floor() } as i32;
            if at_least {
                hold_check(c, s, r, 1 - seat, -v as f64, "a bound looked up");
            } else if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                let w = floor_by_itself(c, s, r, seat, v);
                let wrong = !c.stop && w > v;
                if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                    eprintln!("BOUND HELD WRONG with {r} ticks to go: {} {v} for fighter {}, {w} by itself: {}", if at_least { "at least" } else { "no more than" }, seat + 1, short_state(s));
                }
            }
            c.kill.why = (*why).clone();
            k.keep(c, seat, s, PEntry { v, flag: if at_least { 1 } else { 2 }, best: hint });
            return v;
        }
    }
    BOUNDS_HELD[1][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let v = pure_search(c, seat, s, r, k, hint, alpha, alpha + 1);
    if !c.stop && !c.kill.why.hit.is_empty() {
        let why = std::rc::Rc::new(c.kill.why.clone());
        if v > alpha {
            hold_check(c, s, r, 1 - seat, -v as f64, "a bound");
            c.kill.hold(&c.e.map, &on, 1 - seat, -v as f64, false, why);
        } else {
            c.kill.hold(&c.e.map, &on, seat, v as f64, true, why);
        }
    }
    v
}

/// How often `pure_held` found an answer, and how often not, by ticks to go.
static BOUNDS_HELD: [[std::sync::atomic::AtomicU64; 16]; 2] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; 16] }; 2];

fn pure_search(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    c.n.pure_nodes += 1;
    c.kill.why = Why::default();
    if r == 2 && c.last.is_some() {
        if beta == alpha + 1 && SLABS.load(std::sync::atomic::Ordering::Relaxed) {
            c.n.quick += 1;
            return pure_two_quick(c, seat, s, k, hint, alpha);
        }
        return pure_two(c, seat, s, k, hint, alpha, beta);
    }
    if r > 2 && c.last.is_some() && r as usize <= LONG {
        return pure_deep(c, seat, s, r, k, hint, alpha, beta);
    }
    let mut mine = ordered(c, s, seat, seat, r);
    if let Some(h) = hint {
        if let Some(i) = mine.iter().position(|m| *m == h) {
            let m = mine.remove(i);
            mine.insert(0, m);
        }
    }
    let theirs = ordered(c, s, seat, 1 - seat, r);
    let here = lead(s, seat);
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    let mut seen: std::collections::HashSet<u128> = std::collections::HashSet::new();
    let mut kids: Vec<State> = Vec::with_capacity(if r == 1 { 0 } else { theirs.len() });
    let mut by_lead: Vec<(i32, u32)> = Vec::with_capacity(theirs.len());
    for m in mine {
        let mut v = INF;
        if r == 1 {
            // the last tick: only the worst answer's lead counts, no situation is kept
            for t in &theirs {
                let st = if seat == c.x { step(c, s, m, *t) } else { step(c, s, *t, m) };
                v = v.min(lead(&st, seat) - here);
            }
        }
        kids.clear();
        by_lead.clear();
        if r > 1 {
            for t in &theirs {
                let st = if seat == c.x { step(c, s, m, *t) } else { step(c, s, *t, m) };
                by_lead.push((lead(&st, seat), kids.len() as u32));
                kids.push(st);
            }
            // lowest lead first, equal leads in the turns' order
            by_lead.sort();
        }
        seen.clear();
        for &(_, at) in &by_lead {
            let st = &kids[at as usize];
            let d = lead(st, seat) - here;
            if !seen.insert(key(st, r - 1)) {
                continue;
            }
            let val = d + pure(c, seat, st, r - 1, a - d, beta.min(v) - d);
            v = v.min(val);
            if v <= a || c.stop {
                break;
            }
        }
        if c.stop {
            return 0;
        }
        if v > best {
            best = v;
            best_turn = Some(m);
        }
        a = a.max(best);
        if a >= beta {
            break;
        }
    }
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    // (what it rests on is not known here)
    c.kill.why = Why::default();
    best
}

/// A hasher for keys that are digests already.
#[derive(Default)]
struct Asis(u64);
impl std::hash::Hasher for Asis {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = v;
    }
}

/// The pairs of turns of one situation two ticks from the end, each played once per outcome
/// and not once per line of fire. A pair of moves brings both fighters to two tiles; a shot
/// fired with one then either hits, or crosses tiles the other can still be on, or neither.
/// Shots that do the same after the same two moves are one pair: the engine plays the first
/// of them, and the rest read its gain and worth.
struct Fold {
    side: [std::rc::Rc<Listed>; 2],
    ways: Option<&'static Ways>,
    /// for every pair of bodies: the place in `bases` of where both end, plus one (0: not played)
    base: Vec<u32>,
    bases: Vec<Base>,
    got: HashMap<u64, (i32, Worth), std::hash::BuildHasherDefault<Asis>>,
    r: u32,
    /// two ticks from the end: the last-tick games solved, and which of them come of the same
    /// two bodies with the shots doing the same in this tick (`Fold::game`)
    games: Vec<Game>,
    alike: HashMap<u64, Vec<u32>, std::hash::BuildHasherDefault<Asis>>,
    /// the moves of a side whose shots have been told of a game against a turn of the other's
    /// (`Fold::spread`)
    told: std::collections::HashSet<u64, std::hash::BuildHasherDefault<Asis>>,
}

/// A last-tick game: the tick's gain before it, its worth, the tiles this tick's shots cross in
/// it by whose they are, and the tiles each side is on when the other can get no more
/// (`one_tick_on`). All tiles as `Slab::spot` from where the one they are about stands.
#[derive(Clone, Copy, Debug)]
struct Game {
    g: i32,
    v: f64,
    on: [u128; 2],
    rest: [u128; 2],
}

/// Ticks a fold can look ahead.
const LONG: usize = 15;

#[derive(Clone, Copy)]
struct Base {
    at: [P; 2],
    dash: [bool; 2],
    /// how far each can be from there when a shot meets it in each of the ticks after this one
    far: [[i8; LONG]; 2],
    over: bool,
}

impl Fold {
    fn new(c: &Ctx, side: [std::rc::Rc<Listed>; 2], r: u32) -> Fold {
        let gun = c.e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(usize::MAX);
        let n = side[0].bodies.len() * side[1].bodies.len();
        Fold { side, ways: (gun != usize::MAX).then(|| Ways::over(c.e, gun, r)), r, base: vec![0; n], bases: Vec::with_capacity(64), got: HashMap::with_capacity_and_hasher(512, Default::default()), games: Vec::new(), alike: Default::default(), told: Default::default() }
    }

    /// Where the bodies `a` of the fighter `c.x` and `b` of the other end.
    fn base(&mut self, c: &mut Ctx, s: &State, a: usize, b: usize) -> Base {
        let n = a * self.side[1].bodies.len() + b;
        if self.base[n] > 0 {
            return self.bases[self.base[n] as usize - 1];
        }
        let st = step(c, s, self.side[0].bodies[a], self.side[1].bodies[b]);
        let (x, o) = (c.x, 1 - c.x);
        let q = Base {
            at: [st.fighters[x].pos, st.fighters[o].pos],
            dash: [matches!(self.side[0].bodies[a].dash, DirIn::Dir(_)), matches!(self.side[1].bodies[b].dash, DirIn::Dir(_))],
            far: [x, o].map(|i| std::array::from_fn(|k| if k + 1 < self.r as usize { strays(c.e, &st, i, k as i32) as i8 } else { 0 })),
            over: st.result.is_some(),
        };
        self.bases.push(q);
        self.base[n] = self.bases.len() as u32;
        q
    }

    /// What the shot of side `z` aimed at `aim` does after these two bodies: 0 nothing, 1 it
    /// hits this tick, else a digest of the tiles it crosses in the ticks after on which the
    /// other can be.
    fn does(&mut self, c: &mut Ctx, s: &State, q: &Base, z: usize, a: usize, b: usize, aim: P) -> u64 {
        // the aim is set where the move ended, before any push
        let (ra, rb) = (self.side[0].bare[a] as usize, self.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.base(c, s, ra, rb).at[z] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let line = self.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide).map_or(NONE, |w| w.lines.of[w.lines.at(dir)]);
        let (Some(ways), false) = (self.ways, line == NONE) else {
            return 2 | (dir[0] as u16 as u64) << 48 | (dir[1] as u16 as u64) << 32;
        };
        let you = q.at[1 - z];
        let mut h = 0u64;
        for t in ways.from(q.at[z]).way(line) {
            let (k, t) = (t[0], [t[1] as i32, t[2] as i32]);
            let d = (t[0] - you[0]).abs().max((t[1] - you[1]).abs());
            if k == 0 {
                if d == 0 && !q.dash[1 - z] {
                    return 1;
                }
            } else if d <= q.far[1 - z][k as usize - 1] as i32 {
                h = (h ^ ((t[1] as u64) << 8 | t[0] as u64 | (k as u64) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
            }
        }
        if h == 0 { 0 } else { h | 4 }
    }

    /// A digest of what comes of the pair `i`, `j`: pairs with one digest lead to one situation.
    #[inline]
    fn code(&mut self, c: &mut Ctx, s: &State, i: usize, j: usize) -> u64 {
        let ((a, aim), (b, bim)) = (self.side[0].of[i], self.side[1].of[j]);
        let (a, b) = (a as usize, b as usize);
        let q = self.base(c, s, a, b);
        let mut h = ((a as u64) << 32 | (b as u64) << 16 | (aim.is_some() as u64) << 1 | bim.is_some() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for (z, t) in [aim, bim].into_iter().enumerate() {
            let does = match t {
                // (where the game ends without it, it can still hit in this tick, and that is all)
                Some(p) => Some(self.does(c, s, &q, z, a, b, p)).filter(|h| !q.over || h & 4 == 0).unwrap_or(0),
                None => 0,
            };
            h = (h ^ does).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            h ^= h >> 29;
        }
        h
    }

    /// The tick's gain and what is left to win in the last tick, for the pair `i`, `j`.
    fn cell(&mut self, c: &mut Ctx, s: &State, ours: &[RawTurn], theirs: &[RawTurn], i: usize, j: usize) -> (i32, Worth) {
        let h = self.code(c, s, i, j);
        let had = self.got.get(&h).copied();
        if let (Some(w), false) = (had, FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
            return w;
        }
        let st = step(c, s, ours[i], theirs[j]);
        let w = (lead(&st, c.x) - lead(s, c.x), one_tick(c, &st).unwrap_or(Worth { v: 0.0, floor: [0, 0] }));
        if let Some(q) = had {
            let wrong = q.0 != w.0 || (q.1.v - w.1.v).abs() > 1e-9 || q.1.floor != w.1.floor;
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("FOLD WRONG: {q:?} v {w:?} for {:?} {:?} at tick {}: {:?}", ours[i], theirs[j], s.tick, s);
            }
        }
        self.got.insert(h, w);
        w
    }
}

impl Fold {
    /// What the shot of side `z` aimed at `aim` comes to with two ticks to go: whether it hits
    /// in this one, and the tiles it crosses in the last that the other can be on. None: not
    /// known here.
    fn lands(&mut self, c: &mut Ctx, s: &State, q: &Base, z: usize, a: usize, b: usize, aim: P) -> Option<(bool, u128)> {
        let (ra, rb) = (self.side[0].bare[a] as usize, self.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.base(c, s, ra, rb).at[z] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let ways = self.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide)?;
        let line = ways.lines.of[ways.lines.at(dir)];
        if line == NONE {
            return None;
        }
        let you = q.at[1 - z];
        let mut on = 0u128;
        for t in ways.from(q.at[z]).way(line) {
            let p = [t[1] as i32, t[2] as i32];
            let d = (p[0] - you[0]).abs().max((p[1] - you[1]).abs());
            if t[0] == 0 {
                if d == 0 && !q.dash[1 - z] {
                    return Some((true, 0));
                }
            } else if d <= q.far[1 - z][0] as i32 {
                on |= 1 << marshal::onetick::Slab::spot(you, p)?;
            }
        }
        Some((false, on))
    }

    /// The pair `i`, `j` two ticks from the end: which of `games` says what comes of it. A shot
    /// that crosses in the last tick none of the tiles the other is on in its best play there
    /// changes nothing: the other holds the shooter to the same with it. Nor does it ever hurt
    /// the shooter. So the game with fewer shots stands for this one when those it lacks cross
    /// none of the tiles that game rests on.
    fn game(&mut self, c: &mut Ctx, s: &State, ours: &[RawTurn], theirs: &[RawTurn], i: usize, j: usize) -> usize {
        let ((a, aim), (b, bim)) = (self.side[0].of[i], self.side[1].of[j]);
        let (a, b) = (a as usize, b as usize);
        let q = self.base(c, s, a, b);
        let mut on = [0u128; 2];
        let mut did = [0u64; 2];
        let mut known = !q.over;
        for (z, t) in [aim, bim].into_iter().enumerate() {
            let Some(p) = t.filter(|_| known) else { continue };
            match self.lands(c, s, &q, z, a, b, p) {
                Some((now, tiles)) => (did[z], on[z]) = (1 + now as u64, tiles),
                None => known = false,
            }
        }
        if !known {
            let (g, w) = self.cell(c, s, ours, theirs, i, j);
            let rest = if q.over { [0; 2] } else { [u128::MAX; 2] };
            self.games.push(Game { g, v: w.v, on: [0; 2], rest });
            return self.games.len() - 1;
        }
        let kind = ((a as u64) << 32 | (b as u64) << 16 | did[0] << 2 | did[1]).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let stands = |k: &Game| (0..2).all(|z| k.on[z] & !on[z] == 0 && on[z] & k.rest[1 - z] & !k.on[z] == 0);
        let l = self.alike.entry(kind).or_default();
        let had = l.iter().copied().find(|n| stands(&self.games[*n as usize]));
        let first = l.is_empty();
        if let Some(n) = had {
            if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                let k = self.games[n as usize];
                let st = step(c, s, ours[i], theirs[j]);
                let (g, v) = (lead(&st, c.x) - lead(s, c.x), one_tick(c, &st).map_or(0.0, |w| w.v));
                let wrong = !c.stop && (g != k.g || (v - k.v).abs() > 1e-7);
                if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                    eprintln!("GAME WRONG: {k:?} for shots over {on:?}, by itself {g} {v}: {:?} {:?} at {s:?}", ours[i], theirs[j]);
                }
            }
            return n as usize;
        }
        let st = step(c, s, ours[i], theirs[j]);
        let g = lead(&st, c.x) - lead(s, c.x);
        if first && on != [0; 2] && st.result.is_none() {
            // without this tick's shots
            let mut bare = st;
            let mut n = 0;
            for p in st.projectiles().iter().filter(|p| s.projectiles().iter().any(|q| q.id == p.id)) {
                bare.projectiles[n] = *p;
                n += 1;
            }
            bare.n_projectiles = n as u8;
            let (w, rest) = one_tick_on(c, &bare).unwrap();
            let k = Game { g, v: w.v, on: [0; 2], rest };
            self.games.push(k);
            self.alike.get_mut(&kind).unwrap().push(self.games.len() as u32 - 1);
            if stands(&k) {
                return self.games.len() - 1;
            }
        }
        let (w, rest) = one_tick_on(c, &st).unwrap();
        self.games.push(Game { g, v: w.v, on, rest });
        self.alike.get_mut(&kind).unwrap().push(self.games.len() as u32 - 1);
        self.games.len() - 1
    }

    /// The pair `i`, `j` two ticks from the end has come to the game `n`, and side `z` fired in it
    /// a shot that game does without: so do all shots of the same move that neither hit in this
    /// tick nor cross a tile the game rests on. `tell` gets their places in the list.
    fn spread(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize, n: usize, mut tell: impl FnMut(usize)) {
        let ((a, aim), (b, bim)) = (self.side[0].of[i], self.side[1].of[j]);
        let (m, o) = if z == 0 { (a, j) } else { (b, i) };
        let side = self.side[z].clone();
        let shots = &side.shots[m as usize];
        let g = self.games[n];
        let (Some(aim), Some(ways)) = ([aim, bim][z], self.ways) else { return };
        let k = ((z as u64) << 48 | (m as u64) << 32 | o as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if shots.len() < 2 || g.on[z] != 0 || g.rest[1 - z] == u128::MAX || self.told.contains(&k) {
            return;
        }
        let (a, b) = (a as usize, b as usize);
        let q = self.base(c, s, a, b);
        let (ra, rb) = (self.side[0].bare[a] as usize, self.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.base(c, s, ra, rb).at[z] };
        let mut on = Why::of(2);
        self.rests(c, n, i, j, 1 - z, &mut on);
        let mut touch = Touch::new(ways);
        for (k, l) in on.hit.iter().enumerate() {
            touch.mark(ways.from(q.at[z]), (c.e.map.w * c.e.map.h) as usize, k, l);
        }
        // (a hit in this tick is part of the game)
        if !touch.misses(ways, moved, aim) {
            return;
        }
        self.told.insert(k);
        for (k, p) in shots {
            if touch.misses(ways, moved, *p) {
                tell(*k as usize);
            }
        }
    }

    /// Adds to `to` the tiles side `z` is on in the pair `i`, `j` two ticks from the end when
    /// the other can get no more than the worth of its game `n`.
    fn rests(&self, c: &Ctx, n: usize, i: usize, j: usize, z: usize, to: &mut Why) {
        let (a, b) = (self.side[0].of[i].0 as usize, self.side[1].of[j].0 as usize);
        let q = self.bases[self.base[a * self.side[1].bodies.len() + b] as usize - 1];
        let (w, h) = (c.e.map.w, c.e.map.h);
        if !q.dash[z] {
            Why::add(&mut to.hit[0], w, q.at[z]);
        }
        let far = marshal::onetick::SLAB_FAR;
        let wide = 2 * far + 1;
        let mut on = self.games[n].rest[z];
        if on == u128::MAX {
            on = (1 << (wide * wide)) - 1;
        }
        while on != 0 {
            let k = on.trailing_zeros() as i32;
            on &= on - 1;
            let p = [q.at[z][0] + k % wide - far, q.at[z][1] + k / wide - far];
            if p[0] >= 0 && p[1] >= 0 && p[0] < w && p[1] < h {
                Why::add(&mut to.hit[1], w, p);
            }
        }
    }
}

/// The turns that did it lately in the bound search, by ticks to go and seat, and what the last
/// answer of that search rests on.
#[derive(Default)]
struct Kill {
    of: [[[Vec<RawTurn>; 2]; 2]; LONG + 1],
    why: Why,
    /// that, for the situations met before: by situation and seat, for "no more than" the first
    /// number and for "at least" the second
    kept: HashMap<u128, [Option<(i32, std::rc::Rc<Why>)>; 2], std::hash::BuildHasherDefault<Asis128>>,
    /// what the worth `value` has just given rests on, when that is known: that `c.x` can get no
    /// more (the other's tiles), and that the other can get no more (`c.x`'s tiles)
    whole: Option<Whole>,
    worths: HashMap<u128, Whole, std::hash::BuildHasherDefault<Asis128>>,
    /// by ticks to go: what `limit` was asked, how often it held, and how often it was passed over
    tries: [[u32; 3]; LONG + 1],
    /// the same for groups of shots (`Kids::volleys`), in the search for bounds and in games
    groups: [[[u32; 3]; LONG + 1]; 2],
    /// what has been shown one fighter can get at most, by where both are and whose it is
    holds: HashMap<u128, Vec<Hold>, std::hash::BuildHasherDefault<Asis128>>,
    n_holds: usize,
    /// by ticks to go, the situation last looked at so
    stands: [Option<(u128, std::rc::Rc<Stand>)>; LONG + 1],
    /// (with --why-check 1) an answer is being checked: solved without `holds` and `guess`
    checks: bool,
    /// turns of both that the next situation solved may start from
    seed: Option<std::rc::Rc<[Vec<RawTurn>; 2]>>,
    /// what `limit` has found, by situation
    limits: HashMap<u128, Limit, std::hash::BuildHasherDefault<Asis128>>,
}

/// "This fighter gets no more than `v`", shown by a way for the other to play. It holds in every
/// situation where both stand on the same tiles and the one held down has no more than here, and
/// the other no less: weapons, steps and dashes ready no sooner for the one and no later for the
/// other, and in the air on the tiles that way of playing leads over no more against it.
struct Hold {
    v: f64,
    /// `Stand::wait` for the one held down
    wait: [u8; 16],
    why: std::rc::Rc<Why>,
    /// what the one held down has in the air on the tiles of `why`
    against: Vec<u64>,
    /// what the other has in the air that can meet the one held down
    with: Vec<u64>,
    /// can the other die of it
    dies: bool,
}

/// A situation as `Hold`s are held against it.
struct Stand {
    /// where both are, and all else that has to be the same
    id: u128,
    /// for each fighter held down: how long it need not wait for each thing, and how long the
    /// other has to. No number may be larger than the `Hold`'s.
    wait: [[u8; 16]; 2],
    /// what each has in the air: all of it, and what of it can meet the other
    air: [Air; 2],
    all: [Vec<u64>; 2],
    meets: [Vec<u64>; 2],
    /// can it lose all it has, can it get to a health pad
    dies: [bool; 2],
    heals: [bool; 2],
}

impl Stand {
    /// `of`, or what it gave when it was last asked for this situation.
    fn at(c: &mut Ctx, s: &State, r: u32, k: u128) -> std::rc::Rc<Stand> {
        let n = (r as usize).min(LONG);
        if let Some((_, v)) = c.kill.stands[n].as_ref().filter(|v| v.0 == k) {
            return v.clone();
        }
        let v = std::rc::Rc::new(Stand::of(c, s, r));
        c.kill.stands[n] = Some((k, v.clone()));
        v
    }

    fn of(c: &Ctx, s: &State, r: u32) -> Stand {
        let (e, d) = (c.e, r as i32);
        let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
        h.add(r as i64 | (s.tick as i64) << 8);
        let mut wait = [[0u8; 16]; 2];
        let heals = [0, 1].map(|i| pads_near(e, s, i, r, PadKind::Health));
        let dies = [0, 1].map(|i| s.fighters[i].hp <= harm(e, s, 1 - i, r).1);
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        for (i, f) in s.fighters.iter().enumerate() {
            let hp = if dies[i] || heals[i] > 0 && f.hp + heals[i] * heal > e.rules.max_hp { f.hp + 1 } else { 0 };
            let power = if f.power_until == victris_engine::state::NO_BUFF { 0 } else { (f.power_until - s.tick).clamp(-1, d) + 2 };
            let busy = if f.state == FState::Idle { 0 } else { (f.state as i64 + 1) << 32 | (f.state_end - s.tick + 1) as i64 };
            h.add(f.pos[0] as i64 | (f.pos[1] as i64) << 8 | (hp as i64) << 16 | (power as i64) << 32 | (f.alive as i64) << 48 | (f.invulnerable as i64) << 49);
            h.add(busy);
            h.add(f.ticks_outside as i64);
            for (n, v) in [f.cd_move, f.cd_dash].iter().chain(&f.cd_attack[..e.rules.attacks.len()]).enumerate() {
                let v = (*v).clamp(0, d);
                wait[i][n] = (d - v) as u8;
                wait[1 - i][n + 8] = v as u8;
            }
        }
        for p in &s.pads {
            h.add(if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(0, d + 1) as i64 + 1 });
        }
        let air = [0, 1].map(|i| Air::of(c.win, s, i, r));
        let all = [0, 1].map(|i| air[i].with(None));
        let meets = [0, 1].map(|i| air[i].with(Some((s.fighters[1 - i].pos, &|k| strays(e, s, 1 - i, k as i32)))));
        Stand { id: h.out(), wait, air, all, meets, dies, heals: heals.map(|n| n > 0) }
    }

    /// Where `Hold`s for fighter `a` are kept; `floor`: those that say only that it cannot
    /// guarantee more when the other answers knowing its turns.
    fn key(&self, a: usize, floor: bool) -> u128 {
        self.id ^ ((a as u128) << 1 | floor as u128 | 1 << 2).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835)
    }
}

/// The shots and the frost one fighter has in the air, for `Why`s to be held against.
struct Air {
    /// for each shot its damage, and the ticks and tiles it crosses
    shots: Vec<(i32, Vec<(u8, P)>)>,
    frost: Vec<Frost>,
}

/// Frost on the ground: it slows whoever steps off one of its tiles up to the tick it goes off,
/// and in that tick hits whoever is on one at the end of it and is not dashing: just what a shot
/// does that crosses them all in that tick.
struct Frost {
    at: P,
    radius: i32,
    slow: i32,
    /// it goes off in the `goes`-th tick from the situation on (0: the one about to be played)
    goes: usize,
    damage: i32,
}

impl Frost {
    /// The tiles of `why` it touches: tick by tick those it slows on, and those it hits on.
    fn touches(&self, map: &victris_engine::map::MapData, why: &Why, mut see: impl FnMut(bool, usize, P)) {
        let r = self.radius;
        let mut look = |hits: bool, k: usize, on: &Tiles| {
            if on.iter().all(|v| *v == 0) {
                return;
            }
            for y in (self.at[1] - r).max(0)..=(self.at[1] + r).min(map.h - 1) {
                for x in (self.at[0] - r).max(0)..=(self.at[0] + r).min(map.w - 1) {
                    if Why::has(on, map.w, [x, y]) && map.in_blast(self.at, r, [x, y]) {
                        see(hits, k, [x, y]);
                    }
                }
            }
        };
        if self.slow > 0 {
            why.slow.iter().enumerate().take(self.goes + 1).for_each(|(k, on)| look(false, k, on));
        }
        if let Some(on) = why.hit.get(self.goes) {
            look(true, self.goes, on);
        }
    }

    /// A number for what it does on the tiles of `why`: 0 for nothing.
    fn does(&self, map: &victris_engine::map::MapData, why: &Why) -> u64 {
        let mut h = 0u64;
        self.touches(map, why, |hits, k, p| h = Air::add(h, k | (hits as usize) << 6, p));
        h
    }
}

impl Air {
    fn of(win: &Window, s: &State, whose: usize, r: u32) -> Air {
        let shots = s
            .projectiles()
            .iter()
            .filter(|p| p.owner as usize == whose)
            .map(|p| {
                let mut on = Vec::with_capacity(16);
                win.flight(p, r as i32, |k, t| on.push((k as u8, t)));
                (p.damage, on)
            })
            .collect();
        let frost = s
            .areas()
            .iter()
            .filter(|a| a.owner as usize == whose)
            .map(|a| Frost { at: a.pos, radius: a.radius, slow: a.slow, goes: (a.explodes_tick - s.tick).clamp(0, r as i32) as usize, damage: a.damage })
            .filter(|a| a.slow > 0 || a.goes < r as usize)
            .collect();
        Air { shots, frost }
    }

    fn add(h: u64, k: usize, t: P) -> u64 {
        (h ^ ((t[1] as u64) << 8 | t[0] as u64 | (k as u64 + 1) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)
    }

    /// What of it touches the tiles of `why`, and how: a number for each that does, in order.
    fn against(&self, map: &victris_engine::map::MapData, why: &Why) -> Vec<u64> {
        let mut all = Vec::new();
        for (hurts, on) in &self.shots {
            let h = on.iter().filter(|(k, t)| why.hit.get(*k as usize).is_some_and(|w| Why::has(w, map.w, *t))).fold(0, |h, (k, t)| Air::add(h, *k as usize, *t));
            if h != 0 {
                all.push((h ^ *hurts as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ h >> 31);
            }
        }
        for f in &self.frost {
            let h = f.does(map, why);
            if h != 0 {
                let goes = if f.goes < why.hit.len() { f.damage as u64 + 1 } else { 0 };
                all.push((h ^ f.slow as u64 ^ goes << 8).wrapping_mul(0x1656_67B1_9E37_79F9) ^ h >> 29);
            }
        }
        all.sort_unstable();
        all
    }

    /// A number for each of them; with `near` only for those that can meet a fighter on that
    /// tile, which in tick `k` is no farther from there than that says.
    #[allow(clippy::type_complexity)]
    fn with(&self, near: Option<(P, &dyn Fn(usize) -> i32)>) -> Vec<u64> {
        let mut all = Vec::new();
        for (hurts, on) in &self.shots {
            if near.is_none_or(|(you, far)| on.iter().any(|(k, t)| (t[0] - you[0]).abs().max((t[1] - you[1]).abs()) <= far(*k as usize))) {
                let h = on.iter().fold(0, |h, (k, t)| Air::add(h, *k as usize, *t));
                all.push((h ^ *hurts as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ h >> 31);
            }
        }
        for f in &self.frost {
            if near.is_none_or(|(you, far)| (f.at[0] - you[0]).abs().max((f.at[1] - you[1]).abs()) <= f.radius + far(f.goes)) {
                let h = (f.at[0] as u64 | (f.at[1] as u64) << 8 | (f.radius as u64) << 16 | (f.slow as u64) << 24 | (f.goes as u64) << 32 | 1 << 40).wrapping_mul(0x1656_67B1_9E37_79F9);
                all.push((h ^ f.damage as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ h >> 31);
            }
        }
        all.sort_unstable();
        all
    }
}

/// Is all of `a` in `b` (both in order)?
fn within(a: &[u64], b: &[u64]) -> bool {
    let mut b = b.iter();
    a.iter().all(|x| b.by_ref().any(|y| y == x))
}

impl Kill {
    fn uses_holds(&self) -> bool {
        HOLDS.load(std::sync::atomic::Ordering::Relaxed) && !self.checks
    }

    /// Is it known that fighter `a` gets no more than `need`? With `floor` it is enough that it
    /// cannot guarantee more. `least`: not the first found but the least it is held to.
    fn held(&self, map: &victris_engine::map::MapData, on: &Stand, a: usize, mut need: f64, floor: bool, least: bool) -> Option<(f64, std::rc::Rc<Why>)> {
        let o = 1 - a;
        let mut found = None;
        for floor in [false, true].into_iter().take(1 + floor as usize) {
            let Some(l) = self.holds.get(&on.key(a, floor)) else { continue };
            for q in l {
                if q.v > need || !on.wait[a].iter().zip(&q.wait).fold(true, |y, (n, h)| y & (n <= h)) {
                    continue;
                }
                // (more in the air against `a` can end the game sooner, and with it what the
                // other would still have got from a pad)
                if !within(&q.with, &on.all[o]) || on.dies[a] && on.heals[o] && !within(&on.meets[o], &q.with) {
                    continue;
                }
                let now = on.air[a].against(map, &q.why);
                if now == q.against || within(&now, &q.against) && !(q.dies && on.heals[a]) {
                    found = Some((q.v, q.why.clone()));
                    if !least {
                        return found;
                    }
                    need = q.v - 1e-9;
                }
            }
        }
        found
    }

    /// That fighter `a` gets no more than `v`, as `why` says.
    fn hold(&mut self, map: &victris_engine::map::MapData, on: &Stand, a: usize, v: f64, floor: bool, why: std::rc::Rc<Why>) {
        if self.n_holds >= WHYS_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
            self.holds.clear();
            self.n_holds = 0;
        }
        self.n_holds += 1;
        let against = on.air[a].against(map, &why);
        let q = Hold { v, wait: on.wait[a], why, against, with: on.meets[1 - a].clone(), dies: on.dies[1 - a] };
        self.holds.entry(on.key(a, floor)).or_default().push(q);
    }
}

/// --holds 1 (default): what has been shown is used in every situation that is no better for the fighter it
/// holds down (see `Hold`)
static HOLDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// How often what an answer rests on was known when the answer was looked up, and how often not.
static TOLD: [std::sync::atomic::AtomicU64; 32] = [const { std::sync::atomic::AtomicU64::new(0) }; 32];

type Whole = std::rc::Rc<[Why; 2]>;

impl std::ops::Index<usize> for Kill {
    type Output = [[Vec<RawTurn>; 2]; 2];
    fn index(&self, r: usize) -> &Self::Output {
        &self.of[r]
    }
}

impl std::ops::IndexMut<usize> for Kill {
    fn index_mut(&mut self, r: usize) -> &mut Self::Output {
        &mut self.of[r]
    }
}

#[derive(Default, Clone, Copy)]
struct Asis128(u64);

impl std::hash::Hasher for Asis128 {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        b.iter().for_each(|b| self.0 = self.0.rotate_left(8) ^ *b as u64);
    }
    fn write_u128(&mut self, v: u128) {
        self.0 = v as u64 ^ (v >> 64) as u64;
    }
}

/// A set of tiles of the map.
type Tiles = [u64; 7];

/// What an answer of the bound search rests on, as far as the shots and the frost in the air go.
///
/// "`seat` can guarantee no more than v" is shown by an answer of the other to every turn of
/// `seat`, tick after tick. The other is on few tiles in all those lines, and what `seat` has in
/// the air enters them only on those tiles. So with another shot in place of one of `seat`'s,
/// which is the same on those tiles, the same answers show the same thing. "At least v" is
/// shown by one turn of `seat` against every answer, and rests on `seat`'s tiles in the same
/// way, for what the other has in the air.
///
/// For the k-th tick from the situation on: `hit[k]` the tiles on which a shot would matter in
/// that tick, `slow[k]` the tiles from which a step is made in it that another could follow.
#[derive(Default, Clone)]
struct Why {
    hit: Vec<Tiles>,
    slow: Vec<Tiles>,
}

impl Why {
    fn of(r: u32) -> Why {
        Why { hit: vec![[0; 7]; r as usize], slow: vec![[0; 7]; r as usize] }
    }

    fn show(&self, w: i32) -> String {
        let l = |on: &[Tiles]| on.iter().map(|t| (0..448).filter(|n| t[n >> 6] >> (n & 63) & 1 != 0).map(|n| format!("{},{}", n as i32 % w, n as i32 / w)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" | ");
        format!("tiles hit [{}] stepped from [{}]", l(&self.hit), l(&self.slow))
    }

    fn clear(&mut self) {
        self.hit.iter_mut().chain(&mut self.slow).for_each(|t| *t = [0; 7]);
    }

    fn add(on: &mut Tiles, w: i32, p: P) {
        let n = (p[1] * w + p[0]) as usize;
        on[n >> 6] |= 1 << (n & 63);
    }

    #[inline]
    fn has(on: &Tiles, w: i32, p: P) -> bool {
        let n = (p[1] * w + p[0]) as usize;
        on[n >> 6] >> (n & 63) & 1 != 0
    }

    /// Everywhere fighter `i` could be: it is not known what the answer rests on.
    fn anywhere(e: &Engine, s: &State, i: usize, r: u32) -> Why {
        let mut v = Why::of(r);
        let f = s.fighters[i].pos;
        for k in 0..r as usize {
            let far = strays(e, s, i, k as i32);
            for y in (f[1] - far).max(0)..=(f[1] + far).min(e.map.h - 1) {
                for x in (f[0] - far).max(0)..=(f[0] + far).min(e.map.w - 1) {
                    Why::add(&mut v.hit[k], e.map.w, [x, y]);
                    if k + 1 < r as usize {
                        Why::add(&mut v.slow[k + 1], e.map.w, [x, y]);
                    }
                }
            }
        }
        Why::add(&mut v.slow[0], e.map.w, f);
        v
    }

    /// Where fighter `i` is when it does nothing at all.
    fn still(e: &Engine, s: &State, i: usize, r: u32) -> Why {
        let mut v = Why::of(r);
        v.hit.iter_mut().for_each(|t| Why::add(t, e.map.w, s.fighters[i].pos));
        v
    }

    /// `under`, which is one tick later, with this.
    fn join(&mut self, under: &Why) {
        for (l, u) in [(&mut self.hit, &under.hit), (&mut self.slow, &under.slow)] {
            for (a, b) in l[1..].iter_mut().zip(u) {
                a.iter_mut().zip(b).for_each(|(a, b)| *a |= b);
            }
        }
    }

    /// Where it is kept: by what matters in the situation (`k`), and by all that decides where
    /// the fighters can go and when. Two situations can be worth the same because a dash or a
    /// step does not matter in either, and yet only in one of them is the turn there is one: what
    /// an answer rests on is the turns it was found with.
    fn key((k, sym): (u128, u8), s: &State, seat: usize, r: u32) -> u128 {
        let mut h = [seat as u64 | (sym as u64) << 8, 0x9E37_79B9_7F4A_7C15];
        let mut add = |v: u64| {
            h[0] = (h[0] ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
            h[1] = (h[1].rotate_left(31) ^ v.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
        };
        let d = r as i32;
        for f in &s.fighters {
            let busy = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).clamp(0, d) + 1 };
            let mut v = f.pos[0] as u64 | (f.pos[1] as u64) << 8 | (busy as u64) << 16;
            // (an attack that cannot reach the other in these ticks is not in `k`, and moves
            // nobody; one that can is)
            for t in [f.cd_move, f.cd_dash] {
                v = v << 8 | t.clamp(0, d) as u64;
            }
            add(v);
        }
        k ^ ((h[0] as u128) << 64 | h[1] as u128)
    }
}

/// --whys 0: every shot is searched by itself
static WHYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// --why-from R: only with that many ticks to go or more.
static WHY_FROM: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// --why-check 1: every answer taken from another shot of the same move is also searched
static WHY_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How many of them a solve keeps.
static WHYS_KEPT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(400_000);
/// --again R: with up to `R` ticks to go a bound whose reason is not known is searched again.
static AGAIN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(3);

impl Kill {
    /// `why` for the answer the bound search has just given on `s` (`k`: its `Spot`'s key).
    fn note(&mut self, k: (u128, u8), s: &State, seat: usize, r: u32, v: i32, at_least: bool) {
        if self.kept.len() >= WHYS_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
            self.kept.clear();
        }
        let why = std::rc::Rc::new(self.why.clone());
        self.kept.entry(Why::key(k, s, seat, r)).or_default()[at_least as usize] = Some((v, why));
    }

    /// `whole` for the situation `s`, just solved.
    fn note_whole(&mut self, k: (u128, u8), s: &State, r: u32, whole: Whole) {
        if self.worths.len() >= WHYS_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
            self.worths.clear();
        }
        self.worths.insert(Why::key(k, s, 2, r), whole);
    }

    fn recall_whole(&self, k: (u128, u8), s: &State, r: u32) -> Option<Whole> {
        self.worths.get(&Why::key(k, s, 2, r)).cloned()
    }

    /// `why` for an answer looked up: `seat` can guarantee at least `v`, or no more than that.
    fn recall(&mut self, win: &Window, k: (u128, u8), s: &State, seat: usize, r: u32, v: i32, at_least: bool) -> bool {
        let who = if at_least { seat } else { 1 - seat };
        if k.0 == win.quiet(s, r) {
            // (nothing can happen: each may as well stay)
            self.why = Why::still(win.e, s, who, r);
            return true;
        }
        let had = self.kept.get(&Why::key(k, s, seat, r)).and_then(|q| q[at_least as usize].as_ref()).filter(|q| if at_least { q.0 >= v } else { q.0 <= v });
        TOLD[(had.is_none() as usize) * 8 + (r as usize).min(7)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let known = had.is_some();
        self.why = match had {
            Some(q) => (*q.1).clone(),
            None => Why::anywhere(win.e, s, who, r),
        };
        known
    }
}

/// The situations the pairs of turns of one situation lead to, three or more ticks from the
/// end, each played, looked up and searched once.
struct Kids {
    fold: Fold,
    got: HashMap<u64, u32, std::hash::BuildHasherDefault<Asis>>,
    list: Vec<Kid>,
    /// by side, move, weapon and the other's turn: what the bound search has shown for one aim
    shown: HashMap<u64, Vec<Shown>, std::hash::BuildHasherDefault<Asis>>,
    /// the same from worths: by whose shot it is (`z`), what that side can get at most
    tops: HashMap<u64, Vec<Top>, std::hash::BuildHasherDefault<Asis>>,
    /// by the moves alone of both, what the last situation solved after them was solved with: with
    /// another shot in the air it mostly takes the same turns
    starts: HashMap<(u16, u16), std::rc::Rc<[Vec<RawTurn>; 2]>>,
    /// for each side what its turns get at most, the tick's gain included, so that a turn is
    /// weighed against a new mix without asking for each pair again: first what holds however
    /// the two play, then what it cannot guarantee when the other answers knowing its turns
    most: [[Most; 2]; 2],
    bases: Vec<Basis>,
    /// (in the search for bounds) the reasons already added to what "no more than" and "at least"
    /// rest on: by moves and `bases`
    added: Option<[std::collections::HashSet<u64, std::hash::BuildHasherDefault<Asis>>; 2]>,
    /// what the last answer of `ask` rests on
    said: Option<std::rc::Rc<Why>>,
    /// for each side: is less of its own in the air never better for it (more can kill the other,
    /// which ends the game before this one gets to a health pad)
    calm: [bool; 2],
}

/// A situation without the empty places of its lists.
fn short_state(s: &State) -> String {
    format!("tick {} {:?} {:?} {:?} pads {:?} zone {}", s.tick, s.fighters, s.projectiles(), s.areas(), s.pads, s.zone_radius)
}

/// What an answer rests on.
enum Reason {
    Whole(Whole, usize),
    Bound(std::rc::Rc<Why>),
}

impl Reason {
    fn why(&self) -> &Why {
        match self {
            Reason::Whole(w, z) => &w[*z],
            Reason::Bound(w) => w,
        }
    }
}

/// Why a pair gives a side no more than so much: from this pair's own worth (the situation's
/// place in `Kids::list`), or shown in another way.
enum Basis {
    Worth(usize),
    Shown(Reason),
}

/// The lines of fire from one tile that touch some tiles (`Lines`), as bits.
struct Touch {
    few: [u64; 8],
    many: Vec<u64>,
}

impl Touch {
    fn new(ways: &Ways) -> Touch {
        let words = (ways.lines.first.len() + 1).div_ceil(64);
        Touch { few: [0; 8], many: if words > 8 { vec![0; words] } else { Vec::new() } }
    }

    fn bits(&mut self) -> &mut [u64] {
        if self.many.is_empty() { &mut self.few } else { &mut self.many }
    }

    /// Those that cross one of the tiles `on` in the tick `k`, on a map of so many `tiles`.
    fn mark(&mut self, fan: &Fan, tiles: usize, k: usize, on: &Tiles) {
        let bits = self.bits();
        for (n, v) in on.iter().enumerate() {
            let mut v = *v;
            while v != 0 {
                let t = k * tiles + n * 64 + v.trailing_zeros() as usize;
                for l in &fan.by[fan.starts[t] as usize..fan.starts[t + 1] as usize] {
                    bits[*l as usize >> 6] |= 1 << (l & 63);
                }
                v &= v - 1;
            }
        }
    }

    /// Whether a shot at `aim` by one whose move ended on `moved` crosses none of them.
    fn misses(&mut self, ways: &Ways, moved: P, aim: P) -> bool {
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        if dir[0].abs().max(dir[1].abs()) > ways.lines.wide {
            return false;
        }
        let line = ways.lines.of[ways.lines.at(dir)];
        line != NONE && self.bits()[line as usize >> 6] >> (line & 63) & 1 == 0
    }
}

/// For one side what each of its turns was shown to get at most against a turn of the other, and
/// the place in `Kids::bases` of why; by the other's turns, those asked about only.
#[derive(Default)]
struct Most {
    /// how many turns the side has
    n: usize,
    /// for each of the other's: where its part of `of` begins, plus one (0: none yet)
    at: Vec<u32>,
    of: Vec<(f64, u32)>,
}

impl Most {
    #[inline]
    fn get(&self, q: usize, o: usize) -> (f64, u32) {
        match self.at.get(o) {
            Some(k) if *k > 0 => self.of[*k as usize - 1 + q],
            _ => (f64::INFINITY, 0),
        }
    }

    /// `n`, `m`: how many turns the side and the other have.
    fn of(&mut self, n: usize, m: usize, o: usize) -> &mut [(f64, u32)] {
        if self.at.is_empty() {
            self.n = n;
            self.at.resize(m, 0);
        }
        if self.at[o] == 0 {
            self.at[o] = self.of.len() as u32 + 1;
            self.of.resize(self.of.len() + n, (f64::INFINITY, 0));
        }
        let from = self.at[o] as usize - 1;
        &mut self.of[from..from + n]
    }
}

struct Top {
    /// for the side whose shot it is, the tick's gain included
    v: f64,
    whole: Whole,
    on: u64,
}

struct Shown {
    seat: usize,
    /// `seat` can guarantee at least `v` with the tick's gain, or no more than that
    at_least: bool,
    v: i32,
    why: std::rc::Rc<Why>,
    /// what the aim it was shown for does on the tiles of `why`
    on: u64,
}

struct Kid {
    st: State,
    /// the moves alone that led here
    moves: (u16, u16),
    /// the tick's gain for the fighter `c.x`
    g: i32,
    /// its worth to `c.x` with the ticks left, and with one: NaN when not asked yet
    worth: f64,
    near: f64,
    asked: bool,
    /// per seat, what the bound search has found: no less than, no more than
    least: [i32; 2],
    most: [i32; 2],
    /// per seat, what the last "no more than" and the last "at least" rest on
    why: [[Option<std::rc::Rc<Why>>; 2]; 2],
    /// what its worth rests on, when that is known, and its key
    whole: Option<Whole>,
    key: Option<(u128, u8)>,
    /// its keys for fewer ticks, by ticks (0: not made yet)
    keys: Vec<u128>,
}

impl Kid {
    /// Its key for `d` ticks seen from `x`, made once.
    fn key_for(&mut self, win: &Window, x: usize, d: u32) -> u128 {
        let d = d as usize;
        if self.keys.len() <= d {
            self.keys.resize(d + 1, 0);
        }
        if self.keys[d] == 0 {
            self.keys[d] = win.key(&self.st, x, d as u32).0;
        }
        self.keys[d]
    }
}

impl Kids {
    fn new(c: &Ctx, s: &State, side: [std::rc::Rc<Listed>; 2], r: u32) -> Kids {
        let fold = Fold::new(c, side, r);
        let calm = [c.x, 1 - c.x].map(|a| c.kill.uses_holds() && (pads_near(c.e, s, a, r, PadKind::Health) == 0 || s.fighters[1 - a].hp > harm(c.e, s, a, r).1));
        Kids { calm, fold, got: HashMap::with_capacity_and_hasher(512, Default::default()), list: Vec::with_capacity(64), shown: Default::default(), tops: Default::default(), starts: Default::default(), most: Default::default(), bases: Vec::new(), added: None, said: None }
    }

    fn basis(&mut self, b: Basis) -> u32 {
        self.bases.push(b);
        self.bases.len() as u32 - 1
    }

    /// Side `z` gets no more than `v` with its turn `q` against `o`, by `bases[why]`. `kind`: see
    /// `most`.
    fn at_most(&mut self, kind: usize, z: usize, q: usize, o: usize, v: f64, why: u32) {
        let (n, m) = (self.fold.side[z].turns.len(), self.fold.side[1 - z].turns.len());
        let l = self.most[kind][z].of(n, m, o);
        if v < l[q].0 {
            l[q] = (v, why);
        }
    }

    /// The same for the pair `i`, `j`, by a reason not kept yet.
    fn keep(&mut self, z: usize, i: usize, j: usize, v: f64, why: Basis) {
        if WHYS.load(std::sync::atomic::Ordering::Relaxed) {
            let (q, o) = if z == 0 { (i, j) } else { (j, i) };
            if v < self.most[0][z].get(q, o).0 {
                let why = self.basis(why);
                self.at_most(0, z, q, o, v, why);
            }
        }
    }

    /// What side `z` gets at most in the pair `i`, `j` was just shown: so do all shots of the gun
    /// (or all throws of `ice`) after the move `m` (its place in `Listed::bodies`) that do nothing
    /// on the tiles that rests on.
    #[allow(clippy::too_many_arguments)]
    fn spread(&mut self, c: &mut Ctx, s: &State, kind: usize, z: usize, i: usize, j: usize, (m, ice): (usize, bool), v: f64, on: &Why, why: u32) {
        let side = self.fold.side[z].clone();
        if ice {
            return self.spread_ice(c, s, kind, z, i, j, &side.ices[m], v, on, why);
        }
        let Some(ways) = self.fold.ways else { return };
        let shots = &side.shots[m];
        if shots.len() < 2 {
            return;
        }
        let (a, b) = (self.fold.side[0].of[i].0 as usize, self.fold.side[1].of[j].0 as usize);
        let base = self.fold.base(c, s, a, b);
        if base.over {
            return;
        }
        let (ra, rb) = (self.fold.side[0].bare[a] as usize, self.fold.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { base.at[z] } else { self.fold.base(c, s, ra, rb).at[z] };
        let (fan, tiles) = (ways.from(base.at[z]), (c.e.map.w * c.e.map.h) as usize);
        let mut touch = Touch::new(ways);
        if !base.dash[1 - z] {
            let mut here = Tiles::default();
            Why::add(&mut here, c.e.map.w, base.at[1 - z]);
            touch.mark(fan, tiles, 0, &here);
        }
        for (k, l) in on.hit.iter().enumerate().take(ways.ticks as usize - 1) {
            touch.mark(fan, tiles, k + 1, l);
        }
        let o = if z == 0 { j } else { i };
        let l = self.most[kind][z].of(side.turns.len(), self.fold.side[1 - z].turns.len(), o);
        let check = WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed);
        let mut told = Vec::new();
        for (k, aim) in shots {
            let had = &mut l[*k as usize];
            if v < had.0 && touch.misses(ways, moved, *aim) {
                *had = (v, why);
                c.n.swept += 1;
                if check {
                    told.push(*k as usize);
                }
            }
        }
        for k in told {
            let (i, j) = if z == 0 { (k, o) } else { (o, k) };
            let wrong = self.does(c, s, z, i, j, on) != Some(0);
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("SPREAD WRONG with {} ticks to go: {:?} {:?} at {}", self.fold.r, self.fold.side[0].turns[i], self.fold.side[1].turns[j], short_state(s));
            }
        }
    }

    /// `spread` for the throws `l` of a move.
    #[allow(clippy::too_many_arguments)]
    fn spread_ice(&mut self, c: &mut Ctx, s: &State, kind: usize, z: usize, i: usize, j: usize, l: &[(u32, P)], v: f64, on: &Why, why: u32) {
        let o = if z == 0 { j } else { i };
        for (k, _) in l {
            let k = *k as usize;
            let (i, j) = if z == 0 { (k, o) } else { (o, k) };
            if v < self.most[kind][z].get(k, o).0 && self.does(c, s, z, i, j, on) == Some(0) {
                self.at_most(kind, z, k, o, v, why);
                c.n.swept += 1;
            }
        }
    }

    /// What side `z`'s turn `q` is known to get at most against the mix `on` of the other's.
    fn mix(&self, z: usize, q: usize, on: &[(f64, usize)]) -> f64 {
        on.iter().map(|(w, o)| w * self.most[0][z].get(q, *o).0).sum()
    }

    /// Adds to `to` what `mix` rests on for the turns `l`.
    fn rests(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, l: &[usize], on: &[(f64, usize)], to: &mut Why) {
        let mut last = vec![(u16::MAX, u32::MAX); on.len()];
        for &q in l {
            for (last, &(_, o)) in last.iter_mut().zip(on) {
                let (v, why) = self.most[0][z].get(q, o);
                // (it hangs on the moves and the reason alone: mostly the same for the shot before)
                let now = (self.fold.side[z].of[q].0, why);
                if *last != now {
                    *last = now;
                    self.add(c, s, lists, z, q, o, why, to);
                }
                if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) && self.fold.r as i32 >= WHY_FROM.load(std::sync::atomic::Ordering::Relaxed) {
                    let (i, j) = if z == 0 { (q, o) } else { (o, q) };
                    let n = self.at(c, s, lists[0], lists[1], i, j);
                    let (st, g) = (self.list[n].st, self.list[n].g as f64 * if z == 0 { 1.0 } else { -1.0 });
                    let w = g + by_itself(c, &st, self.fold.r - 1, if z == 0 { c.x } else { 1 - c.x });
                    let wrong = !c.stop && w > v + 1e-6;
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("MOST WRONG with {} ticks to go: no more than {v}, {w} by itself: {:?} {:?} at {}", self.fold.r, lists[0][i], lists[1][j], short_state(s));
                    }
                }
            }
        }
    }

    /// Adds to `to` what `bases[why]` says of side `z`'s turn `q` against `o`.
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, q: usize, o: usize, why: u32, to: &mut Why) {
        let (i, j) = if z == 0 { (q, o) } else { (o, q) };
        let on = match &self.bases[why as usize] {
            Basis::Worth(n) => {
                let n = *n;
                return self.learn(c, s, lists, z, i, j, n, Some(to));
            }
            Basis::Shown(Reason::Whole(w, z)) => Reason::Whole(w.clone(), *z),
            Basis::Shown(Reason::Bound(w)) => Reason::Bound(w.clone()),
        };
        self.under(c, s, lists, if z == 0 { 1 - c.x } else { c.x }, i, j, on.why(), to);
    }

    /// What the shot or the frost of side `z` in the pair `i`, `j` does on the tiles of `why`:
    /// two that do the same there are the same to an answer that rests on it. None: it does
    /// something in this very tick, or this does not know.
    fn does(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize, why: &Why) -> Option<u64> {
        let ((a, aim), (b, bim)) = (self.fold.side[0].of[i], self.fold.side[1].of[j]);
        let (a, b) = (a as usize, b as usize);
        let q = self.fold.base(c, s, a, b);
        if q.over {
            return None;
        }
        let w = c.e.map.w;
        let mut h = 0u64;
        let mut add = |k: usize, p: P| h = (h ^ ((p[1] as u64) << 8 | p[0] as u64 | (k as u64 + 1) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
        let t = if z == 0 { i } else { j };
        if self.fold.side[z].arm[t].1 == 2 {
            let AttackIn::Named { attack, target: TargetIn::Tile(at) } = self.fold.side[z].bodies[if z == 0 { a } else { b }].attack else { return None };
            let AttackKind::Area { fuse, radius, range, slow } = c.e.rules.attacks[attack as usize].kind else { return None };
            if fuse < 1 {
                return None;
            }
            // thrown from where the move ended, before any push: where the rules refuse that
            // there is no frost, and it is still ready
            let (ra, rb) = (self.fold.side[0].bare[a] as usize, self.fold.side[1].bare[b] as usize);
            let from = if (ra, rb) == (a, b) { q.at[z] } else { self.fold.base(c, s, ra, rb).at[z] };
            let far = (from[0] - at[0]).abs().max((from[1] - at[1]).abs());
            if far == 0 || far > range.min(c.e.rules.sight_radius) || c.e.map.is_wall(at) || !c.e.map.has_line_of_sight(from, at) {
                return None;
            }
            // (`why` is of the tick after this one on)
            let frost = Frost { at, radius, slow, goes: fuse as usize - 1, damage: 0 };
            return Some(frost.does(&c.e.map, why));
        }
        let aim = if z == 0 { aim } else { bim }?;
        let (ra, rb) = (self.fold.side[0].bare[a] as usize, self.fold.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.fold.base(c, s, ra, rb).at[z] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let ways = self.fold.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide)?;
        let line = ways.lines.of[ways.lines.at(dir)];
        if line == NONE {
            return None;
        }
        for t in ways.from(q.at[z]).way(line) {
            let p = [t[1] as i32, t[2] as i32];
            if t[0] == 0 {
                if p == q.at[1 - z] && !q.dash[1 - z] {
                    return None;
                }
            } else if Why::has(&why.hit[t[0] as usize - 1], w, p) {
                add(t[0] as usize, p);
            }
        }
        Some(h)
    }

    /// Shot (or ice) `q` of side `z` has just been ruled out against `on` (odds, turn of the other):
    /// are the others of the same move, several at a time? With all of a group in the air at once
    /// it gets at least what it gets with any one of them, so when even that is no more than
    /// `need`, all of them are out. A group that is not is tried again in halves. Marks them in
    /// `out`, and adds what it rests on to `rest`; the most any of them was shown to get.
    #[allow(clippy::too_many_arguments)]
    fn volleys(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, q: usize, on: &[(f64, usize)], need: f64, how: Shows, out: &mut [bool], done: &mut Vec<u16>, rest: &mut Why) -> f64 {
        let r = self.fold.r;
        let arm = self.fold.side[z].arm[q];
        if r < if how == Shows::Limit { &VOLLEYS } else { &VOLLEYS_BOUND }.load(std::sync::atomic::Ordering::Relaxed) || arm.1 == 0 || done.contains(&arm.0) {
            return f64::NEG_INFINITY;
        }
        done.push(arm.0);
        // (where most groups were not out lately, only one move in eight is tried)
        let kind = (how == Shows::Limit) as usize;
        let [asked, held, passed] = &mut c.kill.groups[kind][(r as usize).min(LONG)];
        if *asked >= 32 && *held * 100 < *asked * OFTEN.load(std::sync::atomic::Ordering::Relaxed) {
            *passed += 1;
            if *passed & 7 != 0 {
                return f64::NEG_INFINITY;
            }
        }
        if *asked >= 256 {
            *asked /= 2;
            *held /= 2;
        }
        let ice = arm.1 == 2;
        let me = if z == 0 { c.x } else { 1 - c.x };
        let foe = &s.fighters[1 - me];
        // (how many more they can still send off in these ticks)
        let Some(arms) = c.e.rules.attacks.iter().position(|a| if ice { matches!(a.kind, AttackKind::Area { .. }) } else { matches!(a.kind, AttackKind::Projectile { .. }) }) else { return f64::NEG_INFINITY };
        let (every, wait) = (c.e.rules.attacks[arms].cooldown.max(1), foe.cd_attack[arms].max(0));
        let more = (r as i32 - 1) / every + if wait < r as i32 { 1 + (r as i32 - 1 - wait) / every } else { 0 };
        let room = if ice { victris_engine::state::MAX_AREAS - s.n_areas as usize } else { victris_engine::state::MAX_PROJECTILES - s.n_projectiles as usize };
        let mut most = room.saturating_sub(more as usize).min(12);
        // More shots can also kill sooner. That takes all the other has, but keeps the shooter from
        // a health pad: no loss when with one shot the other would still have been left with more
        // than such a pad gives, and else only so many as cannot kill.
        let heals = pads_near(c.e, s, me, r, PadKind::Health);
        if heals > 0 {
            let heal = c.e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
            let (shot, all) = harm(c.e, s, me, r);
            if foe.hp < all + heals * heal {
                most = if ice { 1 } else { most.min(1 + ((foe.hp - all - 1) / shot.max(1)).max(0) as usize) };
            }
        }
        if most < 2 {
            return f64::NEG_INFINITY;
        }
        let n = self.fold.side[z].arm.len();
        let from = (0..q).rev().find(|k| self.fold.side[z].arm[*k] != arm).map_or(0, |k| k + 1);
        let to = (q + 1..n).find(|k| self.fold.side[z].arm[*k] != arm).unwrap_or(n);
        let none = Why::of(r);
        let pair = |k: usize, o: usize| if z == 0 { (k, o) } else { (o, k) };
        let mut l: Vec<(f64, usize)> = Vec::with_capacity(to - from);
        let mut on_ice: Vec<(usize, P)> = Vec::new();
        for k in (from..to).filter(|k| !out[*k] && *k != q) {
            if ice {
                // (a throw the rules refuse leaves none)
                let AttackIn::Named { target: TargetIn::Tile(at), .. } = lists[z][k].attack else { continue };
                if on.iter().all(|(_, o)| { let (i, j) = pair(k, *o); let n = self.at(c, s, lists[0], lists[1], i, j); fresh(&self.list[n].st, s, me).1.is_some() }) {
                    on_ice.push((k, at));
                }
                continue;
            }
            let Some(aim) = self.fold.side[z].of[k].1 else { continue };
            // (one that an answer to another settles costs nothing by itself)
            if how != Shows::Limit && on.iter().all(|(_, o)| { let (i, j) = pair(k, *o); self.settled(c, s, z, i, j, need, how) }) {
                continue;
            }
            // (one that hits in this tick, or is none, is tried by itself)
            if on.iter().all(|(_, o)| { let (i, j) = pair(k, *o); self.does(c, s, z, i, j, &none).is_some() }) {
                let at = s.fighters[me].pos;
                l.push((((aim[1] - at[1]) as f64).atan2((aim[0] - at[0]) as f64), k));
            }
        }
        if l.len().max(on_ice.len()) < 2 {
            return f64::NEG_INFINITY;
        }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        // what it is held to with the shot just ruled out: the group gets no less, as a rule
        let mut caps = Vec::with_capacity(on.len());
        for (_, o) in on {
            if on.len() == 1 {
                caps.push(need);
                break;
            }
            let (i, j) = pair(q, *o);
            let n = self.at(c, s, lists[0], lists[1], i, j);
            let Some((v, _)) = self.cap(c, s, lists, z, (i, j), n) else { return f64::NEG_INFINITY };
            caps.push(v);
        }
        let radius = match c.e.rules.attacks[arms].kind { AttackKind::Area { radius, .. } => radius, _ => 0 };
        let wide = WIDE.load(std::sync::atomic::Ordering::Relaxed);
        let l: Vec<Salvo> = if ice { salvos(&c.e.map, radius, &on_ice, foe.pos, wide) } else { l.into_iter().map(|k| Salvo { of: vec![(k.1, [0, 0])], at: [0, 0], radius: 0, wide: 0 }).collect() };
        let mut gets = f64::NEG_INFINITY;
        let mut stack: Vec<Vec<Salvo>> = l.chunks(most).map(|g| g.to_vec()).collect();
        while let Some(g) = stack.pop() {
            let held = self.volley(c, s, lists, z, &g, ice, on, &caps, need, how, rest);
            if c.stop {
                return f64::NEG_INFINITY;
            }
            let told = if how == Shows::Limit { &VOLLEYED } else { &VOLLEYED_BOUND };
            told[held.is_none() as usize][(r as usize).min(LONG)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let size = g.iter().map(|k| k.of.len()).sum::<usize>();
            let [asked, out_, _] = &mut c.kill.groups[kind][(r as usize).min(LONG)];
            *asked += 1;
            *out_ += held.is_some() as u32;
            if let Some(v) = held {
                gets = gets.max(v);
                told[2][(r as usize).min(LONG)].fetch_add(size as u64, std::sync::atomic::Ordering::Relaxed);
                g.iter().flat_map(|k| &k.of).for_each(|k| out[k.0] = true);
            } else if size >= 2 * SMALLEST.load(std::sync::atomic::Ordering::Relaxed) {
                if g.len() > 1 {
                    let (a, b) = g.split_at(g.len() / 2);
                    stack.extend([a.to_vec(), b.to_vec()]);
                } else if g[0].wide > 0 {
                    stack.extend(salvos(&c.e.map, radius, &g[0].of, foe.pos, g[0].wide - 1).chunks(most).map(|g| g.to_vec()));
                }
            }
        }
        gets
    }

    /// Whether side `z` gets no more than `need` against `on` with all of the shots (or the `ice`)
    /// of `g` in the air.
    /// `caps`: what each of `on` is thought to leave it. Then how much.
    #[allow(clippy::too_many_arguments)]
    fn volley(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, g: &[Salvo], ice: bool, on: &[(f64, usize)], caps: &[f64], need: f64, how: Shows, rest: &mut Why) -> Option<f64> {
        let r = self.fold.r - 1;
        let me = if z == 0 { c.x } else { 1 - c.x };
        let sign = if z == 0 { 1.0 } else { -1.0 };
        let pair = |k: usize, o: usize| if z == 0 { (k, o) } else { (o, k) };
        let (mut sum, mut left) = (0.0, on.iter().map(|k| k.0).sum::<f64>());
        let mut after: f64 = on.iter().zip(caps).map(|(k, v)| k.0 * v).sum();
        let mut whys = Vec::with_capacity(on.len());
        let first = g[0].of[0].0;
        for (&(w, o), cap) in on.iter().zip(caps) {
            let (i, j) = pair(first, o);
            let n = self.at(c, s, lists[0], lists[1], i, j);
            let (mut st, gain) = (self.list[n].st, sign * self.list[n].g as f64);
            if st.result.is_some() {
                return None;
            }
            let bare = |st: &State| State { projectiles: s.projectiles, n_projectiles: 0, areas: s.areas, n_areas: st.areas().iter().filter(|a| a.id < s.next_projectile_id).count() as u8, next_projectile_id: 0, rng: 0, ..*st };
            let same = bare(&st);
            for (k, _) in g.iter().flat_map(|k| &k.of).skip(1) {
                let (i, j) = pair(*k, o);
                let n = self.at(c, s, lists[0], lists[1], i, j);
                let t = &self.list[n].st;
                if bare(t) != same {
                    return None;
                }
                if let (false, Some(p)) = (ice, fresh(t, s, me).0) {
                    st.projectiles[st.n_projectiles as usize] = p;
                    st.n_projectiles += 1;
                }
            }
            if ice {
                let Some(one) = st.areas().iter().position(|a| a.owner as usize == me && a.id >= s.next_projectile_id) else { return None };
                let like = st.areas[one];
                for (n, k) in g.iter().enumerate() {
                    let to = if n == 0 { one } else { st.n_areas as usize };
                    st.areas[to] = victris_engine::state::Area { pos: k.at, radius: k.radius, ..like };
                    st.n_areas += (n > 0) as u8;
                }
            }
            // what is left over is shared out evenly
            after -= w * cap;
            let t = cap + (need - sum - after - w * cap) / left;
            left -= w;
            let Some((v, why)) = held_to(c, &st, r, me, t - gain, how) else { return None };
            sum += w * (v + gain);
            if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                for (k, _) in g.iter().flat_map(|k| &k.of) {
                    let (i, j) = pair(*k, o);
                    let n = self.at(c, s, lists[0], lists[1], i, j);
                    let st = self.list[n].st;
                    let u = if how == Shows::Floor {
                        floor_by_itself(c, &st, r, me, v as i32) as f64
                    } else {
                        by_itself(c, &st, r, me)
                    };
                    let wrong = !c.stop && u > v + 1e-6;
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("VOLLEY WRONG with {} ticks to go: {} together no more than {v}, one by itself {u}: {:?} {:?} at {}", r + 1, g.iter().map(|k| k.of.len()).sum::<usize>(), lists[0][i], lists[1][j], short_state(s));
                    }
                }
            }
            whys.push((v + gain, why));
        }
        if sum > need + 1e-9 {
            return None;
        }
        for ((_, o), (v, why)) in on.iter().zip(&whys) {
            let (i, j) = pair(first, *o);
            self.under(c, s, lists, 1 - me, i, j, why, rest);
            if how == Shows::Limit {
                let why = self.basis(Basis::Shown(Reason::Bound(why.clone())));
                for (k, _) in g.iter().flat_map(|k| &k.of) {
                    self.at_most(0, z, *k, *o, *v, why);
                }
            }
        }
        Some(sum)
    }

    /// The least that side `z` is known to be held to in the pair `i`, `j`, which leads to the
    /// situation `n`, and what that rests on.
    fn cap(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, (i, j): (usize, usize), n: usize) -> Option<(f64, Reason)> {
        let g = self.list[n].g as f64 * if z == 0 { 1.0 } else { -1.0 };
        if let (Some(v), Some(whole)) = (self.known(c, n), self.whole(c, n)) {
            return Some((g + if z == 0 { v } else { -v }, Reason::Whole(whole, z)));
        }
        let mut found = self.top(c, s, lists, z, i, j, f64::INFINITY);
        let r = self.fold.r - 1;
        let st = self.list[n].st;
        let k = key(&st, r);
        if let Some((v, Some(whole))) = c.kill.limits.get(&k).map(|q| (q.most[z].0, q.most[z].1.clone())) {
            if found.as_ref().is_none_or(|f| g + v < f.0) {
                found = Some((g + v, Reason::Whole(whole, z)));
            }
        }
        if c.kill.uses_holds() {
            let on = Stand::at(c, &st, r, k);
            let need = found.as_ref().map_or(f64::INFINITY, |f| f.0 - g - 1e-9);
            if let Some((v, why)) = c.kill.held(&c.e.map, &on, if z == 0 { c.x } else { 1 - c.x }, need, false, true) {
                found = Some((g + v, Reason::Bound(why)));
            }
        }
        found
    }

    /// `pure` for `seat` on what the pair `i`, `j` leads to, the tick's gain included. `rests`:
    /// what the answer rests on is added to the first for "no more than" and to the second for
    /// "at least".
    fn ask(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], seat: usize, i: usize, j: usize, alpha: i32, beta: i32, rests: Option<&mut [Why; 2]>) -> i32 {
        let on = WHYS.load(std::sync::atomic::Ordering::Relaxed) && beta == alpha + 1;
        // (the side whose shots an answer of each kind does not turn on)
        let mine = (seat != c.x) as usize;
        let fam = |z: usize| {
            let (m, w) = self.fold.side[z].arm[if z == 0 { i } else { j }];
            let t = if z == 0 { j } else { i };
            (w > 0).then_some((z as u64 | (w as u64) << 1 | (m as u64) << 3 | (t as u64) << 20).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        };
        let fams = [fam(mine), fam(1 - mine)];
        let known = on && SWEEP.load(std::sync::atomic::Ordering::Relaxed);
        if known {
            for at_least in [false, true] {
                let z = if at_least { 1 - mine } else { mine };
                let (q, o) = if z == 0 { (i, j) } else { (j, i) };
                for kind in 0..2 - at_least as usize {
                    let (v, why) = self.most[kind][z].get(q, o);
                    if v > if at_least { -beta } else { alpha } as f64 + 1e-7 {
                        continue;
                    }
                    c.n.alike += 1;
                    if let Some(rests) = rests {
                        // (the same moves and reason: added already)
                        let moves = (self.fold.side[0].of[i].0 as u64) << 48 | (self.fold.side[1].of[j].0 as u64) << 32 | why as u64;
                        if self.added.as_mut().is_none_or(|l| l[at_least as usize].insert(moves.wrapping_mul(0x9E37_79B9_7F4A_7C15))) {
                            self.add(c, s, lists, z, q, o, why, &mut rests[at_least as usize]);
                        }
                    }
                    self.said = None;
                    return if at_least { (-v + 1e-7).floor() } else { (v + 1e-7).floor() } as i32;
                }
            }
        }
        if on {
            for (at_least, f) in [false, true].into_iter().zip(fams) {
                let Some(l) = f.and_then(|f| self.shown.remove(&f)) else { continue };
                let z = if at_least { 1 - mine } else { mine };
                let had = l.iter().find(|q| q.seat == seat && q.at_least == at_least && (if at_least { q.v >= beta } else { q.v <= alpha }) && { let now = self.does(c, s, z, i, j, &q.why); self.fits(z, now, q.on) }).map(|q| (q.v, q.why.clone()));
                self.shown.insert(f.unwrap(), l);
                if let Some((v, why)) = had {
                    c.n.alike += 1;
                    self.said = Some(why.clone());
                    if let Some(rests) = rests {
                        self.under(c, s, lists, if at_least { seat } else { 1 - seat }, i, j, &why, &mut rests[at_least as usize]);
                    }
                    if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                        let n = self.at(c, s, lists[0], lists[1], i, j);
                        let d = if seat == c.x { self.list[n].g } else { -self.list[n].g };
                        let w = d + pure(c, seat, &self.list[n].st, self.fold.r - 1, v - d - at_least as i32, v - d + !at_least as i32);
                        let wrong = !c.stop && self.fold.r as i32 >= WHY_FROM.load(std::sync::atomic::Ordering::Relaxed) && (if at_least { w < v } else { w > v });
                        if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                            eprintln!("WHY WRONG with {} ticks to go: {} {v} for fighter {} from another shot, {w} by itself: {:?} {:?} at {s:?}", self.fold.r, if at_least { "at least" } else { "no more than" }, seat + 1, lists[0][i], lists[1][j]);
                        }
                    }
                    return v;
                }
            }
        }
        let n = self.at(c, s, lists[0], lists[1], i, j);
        let d = if seat == c.x { self.list[n].g } else { -self.list[n].g };
        let r = self.fold.r - 1;
        c.kill.why = Why::default();
        let v = d + self.bound(c, seat, n, alpha - d, beta - d);
        if c.stop || !on {
            return v;
        }
        let at_least = v >= beta;
        let st = &self.list[n].st;
        // (known without a search: from the bounds kept with it, or the game is over)
        if c.kill.why.hit.is_empty() {
            c.kill.why = if st.result.is_some() {
                Why::of(r)
            } else if let Some(w) = &self.list[n].why[seat][at_least as usize] {
                (**w).clone()
            } else {
                Why::anywhere(c.e, st, if at_least { seat } else { 1 - seat }, r)
            };
        }
        let why = std::rc::Rc::new(std::mem::take(&mut c.kill.why));
        self.list[n].why[seat][at_least as usize] = Some(why.clone());
        self.said = Some(why.clone());
        if let Some(rests) = rests {
            self.under(c, s, lists, if at_least { seat } else { 1 - seat }, i, j, &why, &mut rests[at_least as usize]);
        }
        let z = if at_least { 1 - mine } else { mine };
        let (m, w) = self.fold.side[z].arm[if z == 0 { i } else { j }];
        let bare = w == 0;
        let most = if at_least { -v } else { v } as f64;
        let mut basis = None;
        if known {
            let (q, o) = if z == 0 { (i, j) } else { (j, i) };
            let k = self.basis(Basis::Shown(Reason::Bound(why.clone())));
            self.at_most(!at_least as usize, z, q, o, most, k);
            basis = Some(k);
        }
        for (ice, f) in self.homes(c, s, z, i, j).into_iter().enumerate().filter_map(|(k, f)| Some((if bare { k == 1 } else { w == 2 }, f?))) {
            if let Some(on) = if bare { Some(0) } else { self.does(c, s, z, i, j, &why) } {
                self.shown.entry(f).or_default().push(Shown { seat, at_least, v, why: why.clone(), on });
                if let (true, Some(k)) = (on == 0 || self.calm[z], basis) {
                    self.spread(c, s, !at_least as usize, z, i, j, (m as usize, ice), most, &why, k);
                }
            }
        }
        v
    }

    /// Whether `ask` has an answer to another shot of side `z` that shows it gets no more than
    /// `need` from the pair `i`, `j` too.
    fn settled(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize, need: f64, how: Shows) -> bool {
        let Some(f) = self.family(z, i, j) else { return false };
        let Some(l) = self.shown.remove(&f) else { return false };
        let at_least = how == Shows::Ceiling;
        let seat = if (z == 0) != at_least { c.x } else { 1 - c.x };
        let had = l.iter().any(|q| q.seat == seat && q.at_least == at_least && (if at_least { -q.v } else { q.v }) as f64 <= need && { let now = self.does(c, s, z, i, j, &q.why); self.fits(z, now, q.on) });
        self.shown.insert(f, l);
        had
    }

    /// Adds to `to` what an answer on what the pair `i`, `j` leads to rests on, `why`, and what
    /// it rests on in this tick: where fighter `who` is after it, if a shot could hit it, and
    /// where it steps from.
    fn under(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], who: usize, i: usize, j: usize, why: &Why, to: &mut Why) {
        let z = (who != c.x) as usize;
        let turn = lists[z][[i, j][z]];
        if !matches!(turn.dash, DirIn::Dir(_)) {
            let at = self.fold.base(c, s, self.fold.side[0].of[i].0 as usize, self.fold.side[1].of[j].0 as usize).at[z];
            Why::add(&mut to.hit[0], c.e.map.w, at);
            if matches!(turn.mv, DirIn::Dir(_)) {
                Why::add(&mut to.slow[0], c.e.map.w, s.fighters[who].pos);
            }
        }
        to.join(why);
    }

    fn at(&mut self, c: &mut Ctx, s: &State, ours: &[RawTurn], theirs: &[RawTurn], i: usize, j: usize) -> usize {
        let h = self.fold.code(c, s, i, j);
        if let Some(n) = self.got.get(&h) {
            if !FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                return *n as usize;
            }
            // (played too: does it lead to the same as far as can matter)
            let (st, had) = (step(c, s, ours[i], theirs[j]), &self.list[*n as usize]);
            let r = self.fold.r - 1;
            let (g, over, other) = (had.g, had.st.result.is_some(), had.st);
            let mut wrong = lead(&st, c.x) - lead(s, c.x) != g || st.result.is_some() != over;
            // (two fingerprints can also differ in what cannot matter: then the worths decide)
            if !wrong && !over && c.win.key(&st, c.x, r).0 != c.win.key(&other, c.x, r).0 {
                let v = [value(c, &st, r), value(c, &other, r)];
                wrong = !c.stop && (v[0] - v[1]).abs() > 1e-7;
                c.n.unlike += 1;
            }
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("FOLD WRONG over {} ticks for {:?} {:?} at tick {}: {:?}", r + 1, ours[i], theirs[j], s.tick, s);
            }
            return *n as usize;
        }
        let st = step(c, s, ours[i], theirs[j]);
        let g = lead(&st, c.x) - lead(s, c.x);
        let over = st.result.is_some();
        let (least, most) = if over { ([0; 2], [0; 2]) } else { ([-INF; 2], [INF; 2]) };
        self.list.push(Kid { st, moves: (self.fold.side[0].arm[i].0, self.fold.side[1].arm[j].0), g, worth: if over { 0.0 } else { f64::NAN }, near: if over { 0.0 } else { f64::NAN }, asked: over, least, most, why: Default::default(), whole: None, key: None, keys: Vec::new() });
        self.got.insert(h, self.list.len() as u32 - 1);
        self.list.len() - 1
    }

    /// `pure` for `seat` on the situation `n`.
    fn bound(&mut self, c: &mut Ctx, seat: usize, n: usize, alpha: i32, beta: i32) -> i32 {
        let k = &mut self.list[n];
        if k.least[seat] >= beta || k.least[seat] == k.most[seat] {
            return k.least[seat];
        }
        if k.most[seat] <= alpha {
            return k.most[seat];
        }
        let v = pure(c, seat, &k.st, self.fold.r - 1, alpha, beta);
        if beta > alpha + 1 {
            // (what it rests on is not kept for these)
            k.why[seat] = [None, None];
        }
        if !c.stop {
            if v < beta {
                k.most[seat] = k.most[seat].min(v);
            }
            if v > alpha {
                k.least[seat] = k.least[seat].max(v);
            }
        }
        v
    }

    /// Its worth to `c.x` with one tick left.
    fn near(&mut self, c: &mut Ctx, n: usize) -> f64 {
        let k = &mut self.list[n];
        if k.near.is_nan() {
            k.near = one_tick(c, &k.st).map_or(0.0, |w| w.v);
        }
        k.near
    }

    /// What a situation not solved yet seems worth to `c.x`: what it is worth with as many ticks
    /// as is known, else with the few that are quickly solved (`--seems`).
    fn seems(&mut self, c: &mut Ctx, n: usize) -> f64 {
        let r = self.fold.r;
        let k = &mut self.list[n];
        if k.st.result.is_some() {
            return 0.0;
        }
        let quick = r.saturating_sub(SEEMS.load(std::sync::atomic::Ordering::Relaxed)).max(1);
        for d in (quick + 1..r.saturating_sub(1)).rev() {
            if let Some(w) = c.near.and_then(|t| t.worths.get(k.key_for(c.win, c.x, d))) {
                return w.v;
            }
        }
        if quick > 1 {
            let had = (c.kill.whole.take(), c.kill.seed.take());
            let v = value(c, &self.list[n].st, quick);
            (c.kill.whole, c.kill.seed) = had;
            return v;
        }
        self.near(c, n)
    }

    /// Side `z`'s turns against the other's mix, by what they seem worth: with a tick less than
    /// is asked here where that is known, else with one tick.
    fn likely(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, met: &[(f64, usize)]) -> Vec<usize> {
        let mut l: Vec<(f64, usize)> = (0..lists[z].len())
            .map(|q| {
                let v: f64 = met
                    .iter()
                    .map(|(w, o)| {
                        let n = if z == 0 { self.at(c, s, lists[0], lists[1], q, *o) } else { self.at(c, s, lists[0], lists[1], *o, q) };
                        w * (self.list[n].g as f64 + self.seems(c, n))
                    })
                    .sum();
                (if z == 0 { -v } else { v }, q)
            })
            .collect();
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        l.into_iter().map(|k| k.1).collect()
    }

    /// Its worth to `c.x` when that is known already.
    fn known(&mut self, c: &mut Ctx, n: usize) -> Option<f64> {
        let r = self.fold.r - 1;
        let k = &mut self.list[n];
        if !k.asked {
            k.asked = true;
            k.worth = if let Some(n) = c.near {
                let (key, sym) = c.win.key(&k.st, c.x, r);
                k.key = Some((key, sym.id()));
                let w = n.worths.get(key);
                c.n.shared += w.is_some() as u64;
                w.map_or(f64::NAN, |w| w.v)
            } else {
                known(c, &k.st, r).unwrap_or(f64::NAN)
            };
        }
        Some(k.worth).filter(|v| !v.is_nan())
    }

    fn worth(&mut self, c: &mut Ctx, n: usize) -> f64 {
        if self.list[n].worth.is_nan() {
            c.n.kids += 1;
            c.kill.seed = self.start(n);
            let v = value(c, &self.list[n].st, self.fold.r - 1);
            if c.stop {
                return 0.0;
            }
            if let Some(q) = c.memo.get(&key(&self.list[n].st, self.fold.r - 1)).filter(|q| !q.xs.is_empty()) {
                self.starts.insert(self.list[n].moves, std::rc::Rc::new([&q.xs, &q.ys].map(|l| l.iter().map(|t| t.0).collect())));
            }
            self.list[n].worth = v;
            self.list[n].whole = c.kill.whole.take();
        }
        self.list[n].worth
    }

    /// Turns to start from in the situation `n`.
    fn start(&self, n: usize) -> Option<std::rc::Rc<[Vec<RawTurn>; 2]>> {
        SEED.load(std::sync::atomic::Ordering::Relaxed).then(|| self.starts.get(&self.list[n].moves).cloned()).flatten()
    }

    /// What the worth of the situation `n` rests on, if that is known.
    fn whole(&mut self, c: &Ctx, n: usize) -> Option<Whole> {
        let r = self.fold.r - 1;
        let k = &mut self.list[n];
        if k.whole.is_none() && k.st.result.is_none() {
            k.whole = k.key.and_then(|q| if q.0 == c.win.quiet(&k.st, r) { Some(std::rc::Rc::new([1 - c.x, c.x].map(|i| Why::still(c.e, &k.st, i, r)))) } else { c.kill.recall_whole(q, &k.st, r) });
            TOLD[16 + (k.whole.is_none() as usize) * 8 + (r as usize).min(7)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        k.whole.clone()
    }

    /// Whether what holds for a shot of side `z` that does `on` on the tiles it rests on holds
    /// for one that does `now` there.
    fn fits(&self, z: usize, now: Option<u64>, on: u64) -> bool {
        now == Some(on) || now == Some(0) && self.calm[z]
    }

    /// The families for which it counts what side `z` gets at most from the pair `i`, `j`: its
    /// own, and for a move alone all those of the move (with the weapon still ready it can do
    /// all that it can after a shot that hits nothing).
    fn homes(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize) -> [Option<u64>; 2] {
        let t = if z == 0 { i } else { j };
        let (m, w) = self.fold.side[z].arm[t];
        if w > 0 {
            return [self.family(z, i, j), None];
        }
        if !c.kill.uses_holds() || self.fold.side[z].bodies[m as usize].attack != AttackIn::None {
            return [None; 2];
        }
        let (a, b) = (self.fold.side[0].of[i].0 as usize, self.fold.side[1].of[j].0 as usize);
        if self.fold.base(c, s, a, b).over {
            return [None; 2];
        }
        [1, 2].map(|w| Some(Kids::name(z, m, w, if z == 0 { j } else { i })))
    }

    fn name(z: usize, m: u16, w: u8, t: usize) -> u64 {
        (z as u64 | (w as u64) << 1 | (m as u64) << 3 | (t as u64) << 20).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    /// The family of the pair `i`, `j`: every shot of side `z` with the same move and weapon.
    fn family(&self, z: usize, i: usize, j: usize) -> Option<u64> {
        let (m, w) = self.fold.side[z].arm[if z == 0 { i } else { j }];
        let t = if z == 0 { j } else { i };
        (w > 0).then_some(Kids::name(z, m, w, t))
    }

    /// The worth of the pair `i`, `j`, just found, for the other shots of the same moves; and
    /// what it rests on, for side `1 - z` to hold side `z` to it, added to `to`.
    fn learn(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, i: usize, j: usize, n: usize, to: Option<&mut Why>) {
        if !WHYS.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let who = if z == 0 { 1 - c.x } else { c.x };
        let whole = self.whole(c, n);
        if let Some(to) = to {
            if self.list[n].st.result.is_some() {
                self.under(c, s, lists, who, i, j, &Why::of(self.fold.r - 1), to);
            } else if let Some(w) = &whole {
                self.under(c, s, lists, who, i, j, &w[z], to);
            } else {
                let w = Why::anywhere(c.e, &self.list[n].st, who, self.fold.r - 1);
                self.under(c, s, lists, who, i, j, &w, to);
            }
        }
        let Some(whole) = whole else { return };
        let v = (self.list[n].g as f64 + self.list[n].worth) * if z == 0 { 1.0 } else { -1.0 };
        self.top_for(c, s, z, i, j, v, whole);
    }

    /// That side `z` gets no more than `v` from the pair `i`, `j`, for the other shots of the
    /// same move. Of `whole` only that side's part counts.
    fn told(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize, v: f64, whole: Whole) {
        self.top_for(c, s, z, i, j, v, whole);
    }

    fn top_for(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize, v: f64, whole: Whole) {
        let (m, w) = self.fold.side[z].arm[if z == 0 { i } else { j }];
        let bare = w == 0;
        for (ice, f) in self.homes(c, s, z, i, j).into_iter().enumerate().filter_map(|(k, f)| Some((if bare { k == 1 } else { w == 2 }, f?))) {
            if self.tops.get(&f).is_some_and(|l| l.iter().any(|t| std::rc::Rc::ptr_eq(&t.whole, &whole) && t.v <= v)) {
                continue;
            }
            if let Some(on) = if bare { Some(0) } else { self.does(c, s, z, i, j, &whole[z]) } {
                let l = self.tops.entry(f).or_default();
                l.insert(l.partition_point(|t| t.v <= v), Top { v, whole: whole.clone(), on });
                if (on == 0 || self.calm[z]) && SWEEP.load(std::sync::atomic::Ordering::Relaxed) {
                    let k = self.basis(Basis::Shown(Reason::Whole(whole.clone(), z)));
                    self.spread(c, s, 0, z, i, j, (m as usize, ice), v, &whole[z], k);
                }
            }
        }
    }

    /// The most side `z` can get from the pair `i`, `j`, from another shot of the same move that
    /// does the same on the tiles that rests on, where that is no more than `enough`; and what
    /// it rests on.
    fn top(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, i: usize, j: usize, enough: f64) -> Option<(f64, Reason)> {
        let f = self.family(z, i, j)?;
        let who = if z == 0 { 1 - c.x } else { c.x };
        let mut found: Option<(f64, Reason)> = None;
        if let Some(l) = self.tops.remove(&f) {
            // (the least first)
            for t in l.iter().take_while(|t| t.v <= enough) {
                let now = self.does(c, s, z, i, j, &t.whole[z]);
                if self.fits(z, now, t.on) {
                    found = Some((t.v, Reason::Whole(t.whole.clone(), z)));
                    break;
                }
            }
            self.tops.insert(f, l);
        }
        if let Some(l) = self.shown.remove(&f) {
            for q in l.iter().filter(|q| q.seat == who && q.at_least) {
                if -q.v as f64 > found.as_ref().map_or(enough, |k| k.0 - 1e-9) {
                    continue;
                }
                let now = self.does(c, s, z, i, j, &q.why);
                if self.fits(z, now, q.on) {
                    found = Some((-q.v as f64, Reason::Bound(q.why.clone())));
                }
            }
            self.shown.insert(f, l);
        }
        if let (Some((v, reason)), true) = (&found, self.fold.r as i32 >= WHY_FROM.load(std::sync::atomic::Ordering::Relaxed) && WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
            let n = self.at(c, s, lists[0], lists[1], i, j);
            let st = self.list[n].st;
            let w = self.list[n].g as f64 * if z == 0 { 1.0 } else { -1.0 } + by_itself(c, &st, self.fold.r - 1, if z == 0 { c.x } else { 1 - c.x });
            let wrong = !c.stop && w > *v + 1e-6;
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("TOP WRONG with {} ticks to go: no more than {v} from another shot, {w} by itself: {:?} {:?} at {}; it rests on {}", self.fold.r, lists[0][i], lists[1][j], short_state(s), reason.why().show(c.e.map.w));
            }
        }
        found
    }
}

/// --seed 0: no situation is started from what it took after the same moves with other shots
static SEED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// --also N: with the best turn found, the last `N` before it that did better too are put back
/// (their worths against the other's mix are known by then)
static ALSO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(3);
/// --volleys R: with `R` ticks to go or more the shots of a move are ruled out several at a time
/// (0: never)
static VOLLEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(6);
/// --volleys-bound R: the same in the search for bounds
static VOLLEYS_BOUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(6);
/// --wide W: ice is tried together by squares of 2 W + 1 tiles
static WIDE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(2);
/// --often P: groups are tried where at least `P` in 100 of the last ones were out
static OFTEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(60);
/// --smallest N: a group that cannot be ruled out is halved down to so many shots
static SMALLEST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);
/// Groups ruled out, not ruled out, and the shots ruled out with them, by ticks to go.
static VOLLEYED: [[std::sync::atomic::AtomicU64; LONG + 1]; 3] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; LONG + 1] }; 3];
/// The same in the search for bounds.
static VOLLEYED_BOUND: [[std::sync::atomic::AtomicU64; LONG + 1]; 3] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; LONG + 1] }; 3];

/// --fold-check 1: every pair a fold answers is also played
static FOLD_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FOLDED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// For every tile of a map, the ways of the shots fired from it, one for each line of `Lines`:
/// the tiles a shot crosses in the next `ticks` ticks with nobody in its way, each as (tick,
/// x, y). A tile's are worked out once a process.
struct Ways {
    e: &'static Engine,
    attack: usize,
    ticks: u32,
    lines: &'static Lines,
    of: Vec<std::sync::OnceLock<Fan>>,
}

/// The ways from one tile: way `i` is `tiles[ends[i]..ends[i + 1]]`.
struct Fan {
    ends: Vec<u32>,
    tiles: Vec<[u8; 3]>,
    /// the other way round: the ways that cross tile `t` in tick `k` are
    /// `by[starts[k * tiles + t]..starts[k * tiles + t + 1]]`
    starts: Vec<u32>,
    by: Vec<u16>,
}

impl Fan {
    #[inline]
    fn way(&self, i: u16) -> &[[u8; 3]] {
        &self.tiles[self.ends[i as usize] as usize..self.ends[i as usize + 1] as usize]
    }
}

impl Ways {
    fn over(e: &Engine, attack: usize, ticks: u32) -> &'static Ways {
        static ALL: std::sync::RwLock<Vec<((usize, u32), &'static Ways)>> = std::sync::RwLock::new(Vec::new());
        let at = (e as *const Engine as usize, ticks);
        if let Some(w) = ALL.read().unwrap().iter().find(|w| w.0 == at) {
            return w.1;
        }
        let mut all = ALL.write().unwrap();
        if let Some(w) = all.iter().find(|w| w.0 == at) {
            return w.1;
        }
        let w: &'static Ways = Box::leak(Box::new(Ways { e: kept_engine(e), attack, ticks, lines: Lines::over(e, attack, ticks), of: (0..e.map.w * e.map.h).map(|_| Default::default()).collect() }));
        all.push((at, w));
        w
    }

    fn from(&self, p: P) -> &Fan {
        let e = self.e;
        self.of[(p[1] * e.map.w + p[0]) as usize].get_or_init(|| {
            let mut f = Fan { ends: vec![0], tiles: Vec::new(), starts: Vec::new(), by: Vec::new() };
            let mut now = Vec::new();
            for d in &self.lines.first {
                let mut p = victris_engine::step::fired(&e.rules, self.attack, p, *d).unwrap();
                for k in 0..self.ticks {
                    let flies = victris_engine::step::fly_on(&e.map, &mut p, &mut now);
                    f.tiles.extend(now.iter().map(|t| [k as u8, t[0] as u8, t[1] as u8]));
                    if !flies {
                        break;
                    }
                }
                f.ends.push(f.tiles.len() as u32);
            }
            let tiles = (e.map.w * e.map.h) as usize;
            let mut on: Vec<Vec<u16>> = vec![Vec::new(); self.ticks as usize * tiles];
            for i in 0..f.ends.len() - 1 {
                for t in f.way(i as u16) {
                    let l = &mut on[t[0] as usize * tiles + t[2] as usize * e.map.w as usize + t[1] as usize];
                    if l.last() != Some(&(i as u16)) {
                        l.push(i as u16);
                    }
                }
            }
            f.starts.push(0);
            for l in on {
                f.by.extend(l);
                f.starts.push(f.by.len() as u32);
            }
            f
        })
    }
}

/// What the GPU needs to list a seat's turns two ticks from the end by itself (`twos.metal`):
/// `Lines`, the aims to look at, and `Ways` from every tile. None: it cannot.
fn twos(e: &Engine) -> Option<victris_gpu::twos::Twos> {
    use victris_gpu::twos::{Twos, WAY};
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. }))?;
    if !BEST.load(std::sync::atomic::Ordering::Relaxed) || !EVERY.load(std::sync::atomic::Ordering::Relaxed) || e.map.w > 32 || e.map.h > 32 || e.rules.move_cooldown < 1 {
        return None;
    }
    let ways = Ways::over(e, gun, 2);
    let l = ways.lines;
    let off = |d: P| [d[0] as i8, d[1] as i8];
    // for a move that can be stopped on its way in direction `d`: one aim for all that give the
    // same lines from every tile of the way
    let stopped = |d: usize, far: i32| -> Vec<[i8; 2]> {
        let mut told = std::collections::HashSet::new();
        l.all.iter().chain(&[[0, 0]]).filter(|a| told.insert((0..=far).map(|k| l.of[l.at([a[0] + k * DIR_VEC[d][0], a[1] + k * DIR_VEC[d][1]])]).collect::<Vec<u16>>())).map(|a| off(*a)).collect()
    };
    let mut lists = vec![l.first.iter().map(|d| off(*d)).collect(), l.all.iter().chain(&[[0, 0]]).map(|d| off(*d)).collect()];
    lists.extend((0..8).map(|d| stopped(d, e.rules.dash_distance)));
    lists.extend((0..8).map(|d| stopped(d, 1)));
    let mut fans = vec![0u16; (e.map.w * e.map.h) as usize * l.first.len() * WAY];
    for (at, f) in fans.chunks_exact_mut(l.first.len() * WAY).enumerate() {
        let p = [at as i32 % e.map.w, at as i32 / e.map.w];
        if e.map.is_wall(p) {
            continue;
        }
        for (i, f) in f.chunks_exact_mut(WAY).enumerate() {
            let way = ways.from(p).way(i as u16);
            // (one that is too long for it says so)
            f[4] = if way.len() <= WAY - 5 { way.len() as u16 } else { u16::MAX };
            for t in way {
                let square = (t[2] / 4 * 8 + t[1] / 4) as usize;
                f[square / 16] |= 1 << (square % 16);
            }
            f[5..].iter_mut().zip(way).for_each(|(f, t)| *f = (t[0] as u16) << 10 | (t[2] as u16) << 5 | t[1] as u16);
        }
    }
    if std::env::var("MILL_LOG").is_ok() {
        let long = fans.chunks_exact(WAY).map(|f| f[4]).filter(|n| *n < u16::MAX).max();
        eprintln!("lists of turns by the GPU: {} lines, aims {:?}, up to {long:?} tiles, {} MB", l.first.len(), lists.iter().map(|l| l.len()).collect::<Vec<_>>(), fans.len() >> 19);
    }
    Some(Twos { wide: l.wide, of: l.of.clone(), lists, lines: l.first.len(), fans })
}

/// `pure` two ticks from the end, where what a pair of turns leads to is one lookup: the
/// answers are tried one by one, the ones that hurt most lately first, and none is played
/// before it is needed.
fn pure_two(c: &mut Ctx, seat: usize, s: &State, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    let side = [listed(c.e, s, seat, 2), listed(c.e, s, 1 - seat, 2)];
    let (mine, theirs) = (&side[0].turns[..], &side[1].turns[..]);
    let mut fold = Fold::new(c, if seat == c.x { side.clone() } else { [side[1].clone(), side[0].clone()] }, 2);
    let mut lately = std::mem::take(&mut c.kill[2][seat]);
    if let Some(h) = hint {
        lately[0].insert(0, h);
    }
    // the turns met lately to the front, the latest first
    let on_mine = side[0].front(&lately[0]).0;
    let mut on_theirs = side[1].front(&lately[1]).0;
    if hint.is_some() {
        lately[0].remove(0);
    }
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    for m in on_mine {
        let mut v = INF;
        for i in 0..on_theirs.len() {
            let t = on_theirs[i];
            let val = if seat == c.x {
                let (g, w) = fold.cell(c, s, &mine, &theirs, m as usize, t as usize);
                g + w.floor[0]
            } else {
                let (g, w) = fold.cell(c, s, &theirs, &mine, t as usize, m as usize);
                w.floor[1] - g
            };
            v = v.min(val);
            if c.stop {
                break;
            }
            if v <= a {
                note(&mut lately[1], theirs[t as usize]);
                on_theirs[..=i].rotate_right(1);
                break;
            }
        }
        if c.stop {
            c.kill[2][seat] = lately;
            return 0;
        }
        if v > best {
            best = v;
            best_turn = Some(mine[m as usize]);
        }
        a = a.max(best);
        if a >= beta {
            break;
        }
    }
    if best > alpha {
        if let Some(t) = best_turn {
            note(&mut lately[0], t);
        }
    }
    c.kill[2][seat] = lately;
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    best
}

/// --slabs 0: two ticks from the end every shot is played
static SLABS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The slab of `s` for fighter `x`, worked out once for all threads.
fn slab_of(c: &mut Ctx, s: &State, x: usize) -> std::sync::Arc<Slab> {
    type Shelf = std::sync::RwLock<HashMap<u128, std::sync::Arc<Slab>>>;
    static ALL: [std::sync::OnceLock<Shelf>; 64] = [const { std::sync::OnceLock::new() }; 64];
    let rules = c.last.unwrap().rules;
    let l = [0, 1].map(|i| last_turns(c.e, s, i, |l| (l.digest, l.far, l.pushes)));
    let push = c.e.rules.attacks.iter().filter_map(|a| if let AttackKind::Burst { push } = a.kind { Some(push) } else { None }).max().unwrap_or(0);
    let k = rules.slab_key(s, x, [0, 1].map(|i| (l[i].0, l[i].1 + if l[1 - i].2 { push } else { 0 })));
    let shelf = ALL[(k >> 64) as usize & 63].get_or_init(Default::default);
    if let Some(v) = shelf.read().unwrap().get(&k) {
        return v.clone();
    }
    c.n.slabs_new += 1;
    let v = std::sync::Arc::new(rules.slab(s, x, last_turns(c.e, s, x, |l| l.turns.to_vec()), last_turns(c.e, s, 1 - x, |l| l.turns.to_vec())));
    let mut all = shelf.write().unwrap();
    if all.len() >= 4000 {
        all.clear();
    }
    all.insert(k, v.clone());
    v
}

/// What a shot of this tick does after a pair of bodies.
#[derive(Clone, Copy)]
enum Does {
    /// it hits in this tick
    Now,
    /// the tiles it crosses in the last tick, numbered from the other's (none: it does nothing)
    Later(u128),
    /// it is aimed at the shooter's own tile: no shot, and the gun is left
    Never,
    /// not known here: played
    Odd,
}

/// A pair of bodies two ticks from the end, side 0 being the fighter that shows its turns.
struct Duel {
    /// the situation after them; None: every pair of turns with these bodies is played (the
    /// game ends)
    st: Option<Box<State>>,
    /// its last tick, by who has fired in this one (1: side 0, 2: side 1) and has no gun left
    slab: [Option<std::sync::Arc<Slab>>; 4],
    /// side 0's gain in this tick without this tick's shots
    gain: i32,
    /// where both are after it
    at: [P; 2],
    /// the hp left after it, and whether a pad may heal one to the full in the last tick
    hp: [i32; 2],
    own: [bool; 2],
    /// what each side loses to the shots in the air from before in the last tick, by pair of its
    /// bodies (empty: nothing)
    air: [Vec<i16>; 2],
    /// what a hit in this tick by each side's shot takes, once asked
    now: [Option<i32>; 2],
}

/// The game two ticks from the end for the bound search: is there a turn of `seat` whose worth
/// is over `t` whatever the other answers?
struct Brink<'b> {
    seat: usize,
    s: &'b State,
    /// `seat`'s turns and the other's
    l: [&'b [RawTurn]; 2],
    fold: Fold,
    /// the same with their parts
    listed: [std::rc::Rc<Listed>; 2],
    duels: Vec<Option<Duel>>,
    t: i32,
    /// what one hit of the gun takes, by a fighter without power and with it
    hit: [i32; 2],
    gun: usize,
    /// what "no more than" and "at least" rest on (`Why`), when that is asked
    rests: Option<[Why; 2]>,
    /// for a pair `over` has found not to be over: the tiles of the last tick it rests on
    at: Option<u128>,
}

/// Rows of a slab against a threshold: each must cover all of its tiles.
struct Needs {
    rows: Vec<u128>,
    /// the tiles on which two or more further shots, but not one, would change what is said of
    /// some row: an answer rests on them too
    more: u128,
    /// a row is over the threshold as things are, and one more shot does not change it (then
    /// `more` is of that row, and there are no `rows`)
    stays: bool,
}

/// Of every row that is still short of the threshold with a shot over the tiles `on`, one tile
/// on which it is: with those tiles as they are they all stay short.
fn short(l: &Needs, on: u128) -> u128 {
    let mut at = l.more;
    for m in &l.rows {
        let open = m & !on;
        if open & at == 0 {
            at |= open & open.wrapping_neg();
        }
    }
    at
}

/// Adds to `at` the tiles one row over the threshold must not be hit on, when a shot already
/// crosses `on` (`met`: the tiles anyone is on; a second hit on one of `on` was not counted).
fn unhit(l: &Needs, on: u128, met: u128, at: &mut Option<u128>) {
    let Some(at) = at else { return };
    *at |= on & met | l.more;
    let open = l.rows.iter().filter(|m| *m & on == 0);
    if let Some(m) = open.min_by_key(|m| (*m & !*at).count_ones()) {
        *at |= m;
    }
}

impl Brink<'_> {
    /// the side in `fold`'s lists of side `z` here (there `c.x` comes first)
    fn side(&self, c: &Ctx, z: usize) -> usize {
        if self.seat == c.x { z } else { 1 - z }
    }

    fn duel(&mut self, c: &mut Ctx, a: usize, b: usize) -> usize {
        let n = a * self.listed[1].bodies.len() + b;
        if self.duels[n].is_some() {
            return n;
        }
        let (x, o) = (self.seat, 1 - self.seat);
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (ta, tb) = (self.fold.side[za].bodies[a], self.fold.side[zb].bodies[b]);
        let st = if x == c.x { step(c, self.s, ta, tb) } else { step(c, self.s, tb, ta) };
        c.n.duels += 1;
        let gain = lead(&st, x) - lead(self.s, x);
        let mut d = Duel { st: None, slab: Default::default(), gain, at: [st.fighters[x].pos, st.fighters[o].pos], hp: [st.fighters[x].hp, st.fighters[o].hp], own: [false; 2], air: Default::default(), now: [None; 2] };
        if st.result.is_none() {
            let rules = c.last.unwrap().rules;
            let slab = slab_of(c, &st, x);
            if !slab.bad {
                d.own = [rules.own_hp(&st, x), rules.own_hp(&st, o)];
                for p in st.projectiles() {
                    // the shot of side `z`
                    let z = (p.owner as usize != x) as usize;
                    let on = rules.crosses(p, st.fighters[if z == 0 { o } else { x }].pos);
                    if on == 0 || slab.at[1 - z].iter().all(|at| on >> at & 1 == 0) {
                        continue;
                    }
                    let takes = [false, true].map(|power| rules.hit(p.damage, power) as i16);
                    let l = &mut d.air[1 - z];
                    l.resize(slab.at[0].len(), 0);
                    for (n, l) in l.iter_mut().enumerate() {
                        if on >> slab.at[1 - z][n] & 1 != 0 {
                            *l += takes[slab.powered[z][n] as usize];
                        }
                    }
                }
                d.slab[0] = Some(slab);
                d.st = Some(Box::new(st));
            }
        }
        self.duels[n] = Some(d);
        n
    }

    /// The last tick after the pair `n` and these shots of this tick.
    fn slab(&mut self, c: &mut Ctx, n: usize, fired: usize) {
        let d = self.duels[n].as_mut().unwrap();
        if d.slab[fired].is_none() {
            let st = d.st.as_mut().unwrap();
            let had = [0, 1].map(|i| st.fighters[i].cd_attack[self.gun]);
            for (z, i) in [self.seat, 1 - self.seat].into_iter().enumerate() {
                if fired >> z & 1 != 0 {
                    st.fighters[i].cd_attack[self.gun] = c.e.rules.attacks[self.gun].cooldown;
                }
            }
            let v = slab_of(c, st, self.seat);
            for i in 0..2 {
                st.fighters[i].cd_attack[self.gun] = had[i];
            }
            d.slab[fired] = Some(v);
        }
    }

    /// What the shot of side `z` at `aim` does after the bodies `a` (side 0) and `b`.
    fn does(&mut self, c: &mut Ctx, z: usize, a: usize, b: usize, aim: P) -> Does {
        let (fa, fb) = if self.seat == c.x { (a, b) } else { (b, a) };
        let y = self.side(c, z);
        let q = self.fold.base(c, self.s, fa, fb);
        let (ra, rb) = (self.fold.side[0].bare[fa] as usize, self.fold.side[1].bare[fb] as usize);
        let moved = if (ra, rb) == (fa, fb) { q.at[y] } else { self.fold.base(c, self.s, ra, rb).at[y] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        if dir == [0, 0] {
            return Does::Never;
        }
        let Some(ways) = self.fold.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide) else { return Does::Odd };
        let line = ways.lines.of[ways.lines.at(dir)];
        if line == NONE {
            return Does::Odd;
        }
        let you = q.at[1 - y];
        let mut on = 0u128;
        for t in ways.from(q.at[y]).way(line) {
            let p = [t[1] as i32, t[2] as i32];
            if t[0] == 0 {
                if p == you && !q.dash[1 - y] {
                    return Does::Now;
                }
            } else if let Some(n) = Slab::spot(you, p) {
                on |= 1 << n;
            }
        }
        Does::Later(on)
    }

    /// What the other loses to a hit in this tick by side `z`'s shot (the turns with it).
    fn now(&mut self, c: &mut Ctx, n: usize, z: usize, i: usize, j: usize) -> i32 {
        if let Some(v) = self.duels[n].as_ref().unwrap().now[z] {
            return v;
        }
        let (mut t, other) = ([self.l[0][i], self.l[1][j]], 1 - z);
        t[other] = if t[other].attack == AttackIn::None || !shoots(c.e, &t[other]) { t[other] } else { RawTurn { attack: AttackIn::None, ..t[other] } };
        let st = if self.seat == c.x { step(c, self.s, t[0], t[1]) } else { step(c, self.s, t[1], t[0]) };
        let d = self.duels[n].as_mut().unwrap();
        let v = d.hp[other] - st.fighters[if other == 0 { self.seat } else { 1 - self.seat }].hp;
        d.now[z] = Some(v);
        v
    }

    /// The rows of the pair `n` that are over `t` in the last tick with the shots `add` in the
    /// air besides those from before (side 0's, side 1's). `fired`: see `Duel::slab`. `hits`:
    /// what each side has lost to the other's shot in this tick. `open` 0: over it once side 0's
    /// own shot crosses all the tiles given; 1: until side 1's shot crosses one of them.
    fn needs(&mut self, c: &mut Ctx, n: usize, fired: usize, hits: [i32; 2], add: [u128; 2], open: usize) -> Needs {
        c.n.needs += 1;
        self.slab(c, n, fired);
        let d = self.duels[n].as_ref().unwrap();
        let s = d.slab[fired].as_ref().unwrap();
        let hp = [d.hp[0] - hits[0], d.hp[1] - hits[1]];
        if hp[0] <= 0 || hp[1] <= 0 {
            // (the game is over)
            let v = d.gain - loses(hits[0], d.hp[0]) + loses(hits[1], d.hp[1]);
            return Needs { rows: Vec::new(), more: 0, stays: v > self.t };
        }
        let t = self.t - d.gain + hits[0] - hits[1];
        let nb = s.bodies[1];
        let mut all: Vec<u128> = Vec::new();
        let mut more_on = 0u128;
        // for the body of side 0 at hand, against each of the other's: what it loses, and with
        // one more shot; what the other loses to shots, and with one more
        let mut now = usize::MAX;
        let (mut mine, mut hurt, mut theirs, mut more) = ([0i32; 64], [0i32; 64], [0i32; 64], [0i32; 64]);
        'rows: for (a, g) in s.rows.iter().zip(s.lost.chunks_exact(nb)) {
            let from = *a as usize * nb;
            if now != from {
                now = from;
                for b in 0..nb {
                    let k = from + b;
                    let mut v = s.loses[k] as i32 + d.air[0].get(k).map_or(0, |v| *v as i32);
                    let took = self.hit[s.powered[1][k] as usize];
                    if add[1] >> s.at[0][k] & 1 != 0 {
                        v += took;
                    }
                    mine[b] = loses(v, hp[0]);
                    hurt[b] = loses(v + took, hp[0]);
                    let mut v = d.air[1].get(k).map_or(0, |v| *v as i32);
                    let takes = self.hit[s.powered[0][k] as usize];
                    if add[0] >> s.at[1][k] & 1 != 0 {
                        v += takes;
                    }
                    theirs[b] = v;
                    more[b] = v + takes;
                }
            }
            let (mut need, mut twice) = (0u128, 0u128);
            for b in 0..nb {
                let v = loses(g[b] as i32 + theirs[b], hp[1]) - mine[b];
                if open == 0 {
                    if v <= t {
                        let you = s.at[1][from + b];
                        if you == NO || loses(hp[1], hp[1]) - mine[b] <= t {
                            continue 'rows;
                        }
                        if loses(g[b] as i32 + more[b], hp[1]) - mine[b] <= t {
                            more_on |= 1 << you;
                            continue 'rows;
                        }
                        need |= 1 << you;
                    }
                } else {
                    if v <= t {
                        continue 'rows;
                    }
                    let me = s.at[0][from + b];
                    if me != NO && v + mine[b] - loses(hp[0], hp[0]) <= t {
                        if v + mine[b] - hurt[b] <= t {
                            need |= 1 << me;
                        } else {
                            twice |= 1 << me;
                        }
                    }
                }
            }
            if need == 0 {
                return Needs { rows: Vec::new(), more: twice, stays: true };
            }
            if open == 1 {
                more_on |= twice;
            }
            if !all.iter().any(|m| m & !need == 0) {
                all.retain(|m| need & !m != 0);
                all.push(need);
            }
        }
        Needs { rows: all, more: more_on, stays: false }
    }

    /// Adds to what an answer rests on: for "no more than" (0) side 1's tiles, for "at least" (1)
    /// side 0's. After the pair `n` of the bodies `a`, `b`: where that one is, if a shot can hit
    /// it, and of the last tick the tiles `at` (as `Slab::spot`), or None for all it can get to.
    fn rest(&mut self, c: &Ctx, kind: usize, a: usize, b: usize, at: Option<u128>) {
        let Some(rests) = &mut self.rests else { return };
        let z = 1 - kind;
        let (za, zb) = if self.seat == c.x { (0, 1) } else { (1, 0) };
        let body = if z == 0 { self.fold.side[za].bodies[a] } else { self.fold.side[zb].bodies[b] };
        let i = if z == 0 { self.seat } else { 1 - self.seat };
        let d = self.duels[a * self.listed[1].bodies.len() + b].as_ref().unwrap();
        let (w, h) = (c.e.map.w, c.e.map.h);
        let to = &mut rests[kind];
        if !matches!(body.dash, DirIn::Dir(_)) {
            Why::add(&mut to.hit[0], w, d.at[z]);
        }
        match (at, &d.st) {
            (Some(mut on), _) => {
                while on != 0 {
                    let n = on.trailing_zeros() as i32;
                    on &= on - 1;
                    let wide = 2 * marshal::onetick::SLAB_FAR + 1;
                    let p = [d.at[z][0] + n % wide - marshal::onetick::SLAB_FAR, d.at[z][1] + n / wide - marshal::onetick::SLAB_FAR];
                    if p[0] >= 0 && p[1] >= 0 && p[0] < w && p[1] < h {
                        Why::add(&mut to.hit[1], w, p);
                    }
                }
            }
            (None, st) => {
                let far = st.as_ref().map_or(marshal::onetick::SLAB_FAR, |st| strays(c.e, st, i, 0));
                for y in (d.at[z][1] - far).max(0)..=(d.at[z][1] + far).min(h - 1) {
                    for x in (d.at[z][0] - far).max(0)..=(d.at[z][0] + far).min(w - 1) {
                        Why::add(&mut to.hit[1], w, [x, y]);
                    }
                }
            }
        }
    }

    /// `rest` for "no more than", after `over` has said no to the pair `i`, `j`.
    fn rest_on(&mut self, c: &Ctx, i: usize, j: usize) {
        let (a, b) = (self.fold.side[self.side(c, 0)].of[i].0 as usize, self.fold.side[self.side(c, 1)].of[j].0 as usize);
        self.rest(c, 0, a, b, self.at);
    }

    /// The pair of turns `i`, `j` played: is it over `t`?
    fn played(&mut self, c: &mut Ctx, i: usize, j: usize) -> bool {
        c.n.slab_played += 1;
        let v = if self.seat == c.x {
            let (g, w) = self.fold.cell(c, self.s, self.l[0], self.l[1], i, j);
            g + w.floor[0]
        } else {
            let (g, w) = self.fold.cell(c, self.s, self.l[1], self.l[0], j, i);
            w.floor[1] - g
        };
        v > self.t
    }

    /// Is side 0's turn `i` (its body, and what it aims at) over `t` against the turn `j`?
    /// `kept`: the rows for this body and `j` when side 0's shot flies on.
    fn over(&mut self, c: &mut Ctx, i: usize, j: usize, kept: &mut Vec<(u32, u32, bool, Needs)>) -> bool {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let ((a, aim), (b, bim)) = (self.fold.side[za].of[i], self.fold.side[zb].of[j]);
        let n = self.duel(c, a as usize, b as usize);
        self.at = None;
        if self.duels[n].as_ref().unwrap().st.is_none() {
            return self.played(c, i, j);
        }
        let mine = aim.map_or(Does::Never, |p| self.does(c, 0, a as usize, b as usize, p));
        let shot = !matches!(mine, Does::Never);
        let mine = if shot { mine } else { Does::Later(0) };
        if let (Does::Later(on), Some(k)) = (mine, kept.iter().find(|k| k.0 == a as u32 && k.1 == j as u32 && k.2 == shot)) {
            self.at = (!k.3.stays).then(|| short(&k.3, on) | on & self.all(n, 1));
            return k.3.stays || k.3.rows.iter().any(|m| m & !on == 0);
        }
        let yours = bim.map_or(Does::Never, |p| self.does(c, 1, a as usize, b as usize, p));
        let fired = shot as usize | (!matches!(yours, Does::Never) as usize) << 1;
        let own = self.duels[n].as_ref().unwrap().own;
        let (mut hits, mut add) = ([0, 0], [0, 0]);
        match yours {
            Does::Odd => return self.played(c, i, j),
            Does::Now if own[0] => return self.played(c, i, j),
            Does::Now => hits[0] = self.now(c, n, 1, i, j),
            Does::Later(on) => add[1] = on,
            Does::Never => {}
        }
        match mine {
            Does::Odd | Does::Never => self.played(c, i, j),
            Does::Now if own[1] => self.played(c, i, j),
            Does::Now => {
                hits[1] = self.now(c, n, 0, i, j);
                let l = self.needs(c, n, fired, hits, add, 0);
                self.at = (!l.stays).then(|| short(&l, 0));
                l.stays
            }
            Does::Later(on) => {
                let l = self.needs(c, n, fired, hits, add, 0);
                let v = l.stays || l.rows.iter().any(|m| m & !on == 0);
                self.at = (!l.stays).then(|| short(&l, on) | on & self.all(n, 1));
                kept.push((a as u32, j as u32, shot, l));
                v
            }
        }
    }

    /// The tiles side `z` can end the last tick on after the pair `n`.
    fn all(&self, n: usize, z: usize) -> u128 {
        self.duels[n].as_ref().and_then(|d| d.slab.iter().flatten().next()).map_or(u128::MAX, |s| s.all[z])
    }

    /// The first turn of the other that keeps side 0's turn `i` at `t` or under, if there is one.
    fn answer(&mut self, c: &mut Ctx, i: usize) -> Option<usize> {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (a, aim) = self.fold.side[za].of[i];
        let a = a as usize;
        if let Some(rests) = &mut self.rests {
            rests[1] = Why::of(2);
        }
        for b in 0..self.listed[1].bodies.len() {
            // (its turn without a shot, which is on every list)
            let bare = self.fold.side[zb].of.iter().position(|q| q.0 as usize == b && q.1.is_none());
            let n = self.duel(c, a, b);
            let side = self.listed[1].clone();
            let shots = &side.shots[b];
            let slab = self.duels[n].as_ref().unwrap().st.is_some();
            let mine = if slab { aim.map_or(Does::Never, |p| self.does(c, 0, a, b, p)) } else { Does::Odd };
            let fired = !matches!(mine, Does::Never) as usize;
            let own = self.duels[n].as_ref().unwrap().own;
            // the tiles of side 0 in the last tick on which its turn's rows must not be hit
            // once more (None: not known)
            let mut on_me = Some(0u128);
            let known = slab && !matches!(mine, Does::Odd) && !(matches!(mine, Does::Now) && own[1]);
            let found = if let (true, Some(j)) = (known, bare) {
                let (mut hits, mut add) = ([0, 0], [0, 0]);
                match mine {
                    Does::Now => hits[1] = self.now(c, n, 0, i, j),
                    Does::Later(on) => add[0] = on,
                    Does::Never => {}
                    Does::Odd => unreachable!(),
                }
                let rows = self.needs(c, n, fired, hits, add, 1);
                let met = self.all(n, 0);
                unhit(&rows, 0, met, &mut on_me);
                if !rows.stays && rows.rows.is_empty() {
                    Some(j)
                } else if shots.is_empty() {
                    None
                } else {
                    let rows = self.needs(c, n, fired | 2, hits, add, 1);
                    // (a hit in this tick is another threshold)
                    let mut hurt: Option<bool> = None;
                    let mut found = None;
                    for (j, p) in shots {
                        let down = match self.does(c, 1, a, b, *p) {
                            Does::Later(on) => {
                                unhit(&rows, on, met, &mut on_me);
                                !rows.stays && rows.rows.iter().all(|m| m & on != 0)
                            }
                            Does::Now => {
                                if hurt.is_none() {
                                    hurt = Some(if own[0] {
                                        on_me = None;
                                        !self.played(c, i, *j as usize)
                                    } else {
                                        hits[0] = self.now(c, n, 1, i, *j as usize);
                                        let l = self.needs(c, n, fired | 2, hits, add, 1);
                                        hits[0] = 0;
                                        unhit(&l, 0, met, &mut on_me);
                                        !l.stays && l.rows.is_empty()
                                    });
                                }
                                hurt.unwrap()
                            }
                            // (as without the shot)
                            Does::Never => false,
                            Does::Odd => {
                                on_me = None;
                                !self.played(c, i, *j as usize)
                            }
                        };
                        if down {
                            found = Some(*j as usize);
                            break;
                        }
                    }
                    found
                }
            } else {
                on_me = None;
                bare.into_iter().chain(shots.iter().map(|q| q.0 as usize)).find(|j| !self.played(c, i, *j))
            };
            if found.is_some() || c.stop {
                return found;
            }
            self.rest(c, 1, a, b, on_me);
        }
        None
    }
}

/// `pure_two` when only one thing is asked: can `seat` guarantee more than `alpha`? What a
/// shot does in the last tick is read off the tiles it crosses, on the game of that tick with
/// nothing in the air (`Slab`), so the shots of one move are answered together.
fn pure_two_quick(c: &mut Ctx, seat: usize, s: &State, k: Spot, hint: Option<RawTurn>, alpha: i32) -> i32 {
    let side = [listed(c.e, s, seat, 2), listed(c.e, s, 1 - seat, 2)];
    let (mine, theirs) = (&side[0].turns[..], &side[1].turns[..]);
    let fold = Fold::new(c, if seat == c.x { side.clone() } else { [side[1].clone(), side[0].clone()] }, 2);
    let rules = c.last.unwrap().rules;
    let gun = c.e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(0);
    let hit = [false, true].map(|p| rules.hit(c.e.rules.attacks[gun].damage, p));
    let mut b = Brink { seat, s, l: [&mine, &theirs], fold, listed: side.clone(), duels: Vec::new(), t: alpha, hit, gun, rests: WHYS.load(std::sync::atomic::Ordering::Relaxed).then(|| [Why::of(2), Why::of(2)]), at: None };
    b.duels.resize_with(side[0].bodies.len() * side[1].bodies.len(), || None);
    let mut lately = std::mem::take(&mut c.kill[2][seat]);
    // the answers that did it lately, as places in the list
    let mut down: Vec<usize> = lately[1].iter().filter_map(|t| side[1].find(t)).collect();
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let first: Vec<usize> = hint.iter().chain(&lately[0]).filter_map(|t| side[0].find(t)).collect();
    let mut kept = Vec::new();
    let mut best = None;
    'mine: for (n, i) in first.iter().copied().chain(0..mine.len()).enumerate() {
        if n >= first.len() && first.contains(&i) || n < first.len() && first[..n].contains(&i) {
            continue;
        }
        for q in 0..down.len() {
            if !b.over(c, i, down[q], &mut kept) {
                b.rest_on(c, i, down[q]);
                if q > 0 {
                    down[..=q].rotate_right(1);
                }
                continue 'mine;
            }
        }
        match b.answer(c, i) {
            Some(j) => {
                if b.rests.is_some() && !c.stop {
                    if b.over(c, i, j, &mut kept) {
                        b.at = None;
                    }
                    b.rest_on(c, i, j);
                }
                note(&mut lately[1], theirs[j]);
                down.insert(0, j);
                down.truncate(KILLERS);
            }
            None => {
                best = Some(i);
                break;
            }
        }
    }
    if let Some(i) = best {
        note(&mut lately[0], mine[i]);
    }
    if let Some(j) = down.first() {
        note(&mut lately[1], theirs[*j]);
    }
    c.kill[2][seat] = lately;
    // (out of time: nothing here is known)
    if c.stop {
        return 0;
    }
    let (v, flag) = if best.is_some() { (alpha + 1, 1) } else { (alpha, 2) };
    if SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        let had = c.kill[2][seat].clone();
        let w = pure_two(c, seat, s, k, hint, alpha, alpha + 1);
        c.kill[2][seat] = had;
        let wrong = !c.stop && (w > alpha) != best.is_some();
        if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
            eprintln!("SLAB WRONG: over {alpha}? {:?} v {w} for fighter {} at {:?}", best.map(|i| mine[i]), seat + 1, s);
        }
    }
    k.keep(c, seat, s, PEntry { v, flag, best: best.map(|i| mine[i]) });
    if let Some([no_more, at_least]) = b.rests {
        c.kill.why = if best.is_some() { at_least } else { no_more };
        c.kill.note(k.id(), s, seat, 2, v, best.is_some());
    }
    v
}

/// --slab-check 1: every bound two ticks from the end is also searched the plain way
static SLAB_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `pure` three or more ticks from the end: no pair is played before it is needed. An answer
/// that has refuted a turn lately is tried first; if none does, the answers go in the order of
/// what they are worth one tick on. The turns too, against the two answers in front.
fn pure_deep(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    let side = [listed(c.e, s, seat, r), listed(c.e, s, 1 - seat, r)];
    let (mine, theirs) = (&side[0].turns[..], &side[1].turns[..]);
    let ours = seat == c.x;
    let sign = if ours { 1 } else { -1 };
    let mut kids = Kids::new(c, s, if ours { side.clone() } else { [side[1].clone(), side[0].clone()] }, r);
    macro_rules! kid {
        ($m:expr, $t:expr) => {
            if ours { kids.at(c, s, &mine, &theirs, $m as usize, $t as usize) } else { kids.at(c, s, &theirs, &mine, $t as usize, $m as usize) }
        };
    }
    let hint = hint.or_else(|| Spot::of(c, seat, s, r - 1).bound(c, seat, s).and_then(|e| e.best));
    let mut lately = std::mem::take(&mut c.kill[r as usize][seat]);
    if let Some(h) = hint {
        lately[0].insert(0, h);
    }
    let (mut on_mine, known_mine) = side[0].front(&lately[0]);
    let (mut on_theirs, mut known_theirs) = side[1].front(&lately[1]);
    if hint.is_some() {
        lately[0].remove(0);
    }
    let note = |l: &mut Vec<RawTurn>, t: RawTurn| {
        if let Some(i) = l.iter().position(|q| *q == t) {
            l[..=i].rotate_right(1);
        } else {
            l.truncate(KILLERS - 1);
            l.insert(0, t);
        }
    };
    let (mut best, mut best_turn, mut a) = (-INF, None, alpha);
    let mut rest: Vec<(i32, u32)> = Vec::new();
    let whys = beta == alpha + 1 && WHYS.load(std::sync::atomic::Ordering::Relaxed);
    let mut rests = [Why::of(r), Why::of(r)];
    kids.added = Some(Default::default());
    macro_rules! ask {
        ($m:expr, $t:expr, $a:expr, $b:expr) => {
            if ours {
                kids.ask(c, s, [&mine, &theirs], seat, $m as usize, $t as usize, $a, $b, whys.then_some(&mut rests))
            } else {
                kids.ask(c, s, [&theirs, &mine], seat, $t as usize, $m as usize, $a, $b, whys.then_some(&mut rests))
            }
        };
    }
    // (shots ruled out several at a time: ours by one answer, theirs against the turn being tried)
    let volleys = whys && r >= VOLLEYS_BOUND.load(std::sync::atomic::Ordering::Relaxed) && SWEEP.load(std::sync::atomic::Ordering::Relaxed);
    let lists = if ours { [&mine[..], &theirs[..]] } else { [&theirs[..], &mine[..]] };
    let mut out = [vec![false; if volleys { mine.len() } else { 0 }], vec![false; if volleys { theirs.len() } else { 0 }]];
    let mut fired = [Vec::new(), Vec::new()];
    for at in 0..on_mine.len() {
        if at == known_mine && on_mine.len() - at > 1 {
            // the turns not met lately: the best against the first answers first, and after
            // them the shots (one that is no better than its move alone is thrown out by an
            // answer to another shot of that move without being played: `Kids::ask`)
            let mut order: Vec<(i32, u32)> = Vec::with_capacity(on_mine.len() - at);
            for m in &on_mine[at..] {
                if whys && kids.fold.side[!ours as usize].arm[*m as usize].1 > 0 {
                    order.push((INF, *m));
                    continue;
                }
                let mut v = INF;
                for t in &on_theirs[..on_theirs.len().min(2)] {
                    let n = kid!(*m, *t);
                    v = v.min(sign * (kids.list[n].g + kids.near(c, n) as i32));
                }
                order.push((-v, *m));
            }
            order.sort_by_key(|k| k.0);
            for (o, k) in on_mine[at..].iter_mut().zip(&order) {
                *o = k.1;
            }
        }
        let m = on_mine[at];
        if volleys && out[0][m as usize] {
            continue;
        }
        let mut v = INF;
        let mut by = None;
        if whys {
            rests[1] = Why::of(r);
            kids.added.as_mut().unwrap()[1].clear();
        }
        for i in 0..known_theirs {
            v = v.min(ask!(m, on_theirs[i], a, beta.min(v)));
            if v <= a || c.stop {
                by = Some(i);
                break;
            }
        }
        if by.is_none() {
            rest.clear();
            for i in known_theirs..on_theirs.len() {
                if whys && kids.fold.side[ours as usize].arm[on_theirs[i] as usize].1 > 0 {
                    rest.push((INF, i as u32));
                    continue;
                }
                let n = kid!(m, on_theirs[i]);
                rest.push((sign * (kids.list[n].g + kids.near(c, n) as i32), i as u32));
            }
            rest.sort();
            if volleys {
                out[1].iter_mut().for_each(|o| *o = false);
                fired[1].clear();
            }
            for &(_, i) in &rest {
                let t = on_theirs[i as usize] as usize;
                if volleys && out[1][t] {
                    continue;
                }
                v = v.min(ask!(m, t, a, beta.min(v)));
                if v <= a || c.stop {
                    by = Some(i as usize);
                    break;
                }
                if volleys {
                    let gets = kids.volleys(c, s, lists, ours as usize, t, &[(1.0, m as usize)], -beta as f64, Shows::Ceiling, &mut out[1], &mut fired[1], &mut rests[1]);
                    v = (v as f64).min(-gets) as i32;
                }
            }
        }
        if c.stop {
            c.kill[r as usize][seat] = lately;
            return 0;
        }
        if let Some(i) = by {
            if volleys {
                let gets = kids.volleys(c, s, lists, !ours as usize, m as usize, &[(1.0, on_theirs[i] as usize)], a as f64, Shows::Floor, &mut out[0], &mut fired[0], &mut rests[0]);
                best = (best as f64).max(gets) as i32;
                if c.stop {
                    c.kill[r as usize][seat] = lately;
                    return 0;
                }
            }
            note(&mut lately[1], theirs[on_theirs[i] as usize]);
            on_theirs[..=i].rotate_right(1);
            known_theirs = known_theirs.max(1).max(if i >= known_theirs { known_theirs + 1 } else { 0 });
        }
        if v > best {
            best = v;
            best_turn = Some(mine[m as usize]);
        }
        a = a.max(best);
        if a >= beta {
            note(&mut lately[0], mine[m as usize]);
            break;
        }
    }
    c.kill[r as usize][seat] = lately;
    let flag = if best >= beta { 1 } else if best <= alpha { 2 } else { 0 };
    k.keep(c, seat, s, PEntry { v: best, flag, best: best_turn });
    if whys {
        let [no_more, at_least] = rests;
        c.kill.why = if best >= beta { at_least } else { no_more };
        c.kill.note(k.id(), s, seat, r, best, best >= beta);
    }
    best
}

/// how many of the turns met lately are tried first
const KILLERS: usize = 6;

/// A pair in 64 bits twice: where it leads and its gain with fighter `x`'s timers, and the
/// same with the other fighter's. Pairs that differ give different digests (but for chance).
#[inline]
fn pair_digest(p: &Pair, x: usize) -> (u64, u64) {
    let base = ((p.k >> 64) as u64 ^ (p.k as u64).rotate_left(32).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (p.g as u32 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    let with = |c: &Cds| {
        let mut h = base;
        for half in c.chunks_exact(4) {
            let w = (half[0] as u16 as u64) | (half[1] as u16 as u64) << 16 | (half[2] as u16 as u64) << 32 | (half[3] as u16 as u64) << 48;
            h = (h.rotate_left(27) ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        h ^ (h >> 29)
    };
    (with(&p.c[x]), with(&p.c[1 - x]))
}

/// The lines (rows, or columns) worth keeping: one of each set that lead to the same
/// situations against everything across, and with `waste` none that leads to the same
/// situations as another line only with the owner's timers no shorter. `own`: whose lines.
/// Returns the kept lines and, for every line, the kept line that stands for it.
/// `pairs` is the table (`nc` columns); the lines are its rows (`by_rows`) or its columns.
/// `dig` holds, for every pair, `pair_digest` of it with the timers of the fighter that is not the
/// lines' owner.
#[allow(clippy::too_many_arguments)]
fn reduce(lines: usize, across: &[usize], pairs: &[Pair], nc: usize, by_rows: bool, dig: &[u64], own: usize, merge: bool, waste: bool) -> (Vec<usize>, Vec<usize>) {
    if !merge {
        return ((0..lines).collect(), (0..lines).collect());
    }
    let at = |i: usize, j: usize| if by_rows { i * nc + j } else { j * nc + i };
    // group by everything but the owner's timers: lines with one signature, in the lines' order
    let mut sigs: Vec<(u128, usize)> = Vec::with_capacity(lines);
    for i in 0..lines {
        let mut h = Hsh(0x1234_5678_9ABC_DEF0, 0x0FED_CBA9_8765_4321);
        for j in across {
            h.add(dig[at(i, *j)] as i64);
        }
        sigs.push((h.out(), i));
    }
    sigs.sort_unstable();
    // the groups, in the order of their first lines
    let mut groups: Vec<(usize, usize, usize)> = Vec::new();
    let mut a = 0;
    while a < sigs.len() {
        let mut b = a + 1;
        while b < sigs.len() && sigs[b].0 == sigs[a].0 {
            b += 1;
        }
        groups.push((sigs[a].1, a, b));
        a = b;
    }
    groups.sort_unstable();
    let mut stands = vec![usize::MAX; lines];
    let mut kept = Vec::new();
    // -1: i's timers are all no longer than j's (i at least as good), 1: the reverse, 0: the same, 2: mixed
    let cmp = |i: usize, j: usize| -> i32 {
        let (mut le, mut ge) = (true, true);
        for a in across {
            let (p, q) = (&pairs[at(i, *a)], &pairs[at(j, *a)]);
            for k in 0..NCD {
                if p.c[own][k] < q.c[own][k] {
                    ge = false;
                }
                if p.c[own][k] > q.c[own][k] {
                    le = false;
                }
            }
        }
        match (le, ge) {
            (true, true) => 0,
            (true, false) => -1,
            (false, true) => 1,
            _ => 2,
        }
    };
    let mut local: Vec<usize> = Vec::new();
    for &(_, from, to) in &groups {
        if to - from == 1 {
            // a line alone in its group stands for itself
            let i = sigs[from].1;
            stands[i] = i;
            kept.push(i);
            continue;
        }
        local.clear();
        for &(_, i) in &sigs[from..to] {
            let mut placed = false;
            for slot in local.iter_mut() {
                let r = cmp(i, *slot);
                if r == 0 || (waste && r == 1) {
                    // the same, or i is the wasteful one
                    stands[i] = *slot;
                    placed = true;
                    break;
                }
                if waste && r == -1 {
                    // i is at least as good: it takes the slot
                    let old = *slot;
                    *slot = i;
                    for s in stands.iter_mut() {
                        if *s == old {
                            *s = i;
                        }
                    }
                    stands[old] = i;
                    stands[i] = i;
                    placed = true;
                    break;
                }
            }
            if !placed {
                stands[i] = i;
                local.push(i);
            }
        }
        // a line that took a slot may also beat other slots: one more pass
        if waste && local.len() > 1 {
            let mut keep: Vec<usize> = Vec::new();
            for &i in &local {
                if let Some(j) = keep.iter().copied().find(|&j| matches!(cmp(i, j), 0 | 1)) {
                    for s in stands.iter_mut() {
                        if *s == i {
                            *s = j;
                        }
                    }
                } else {
                    keep.push(i);
                }
            }
            local = keep;
        }
        kept.extend(local.iter().copied());
    }
    kept.sort_unstable();
    (kept, stands)
}

/// --groups 0: every shot is tried by itself
static GROUPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn shoots(e: &Engine, t: &RawTurn) -> bool {
    matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }))
}

/// The most hp a shot fired now by fighter `i` can add over `r` ticks to what its move alone is
/// worth: what one hit takes. With the shot in the air the other can still play as if there were
/// none, and then loses that much more at most (a heal only gives some of it back). That holds
/// as long as the other cannot die: the game would end, and with it the hits it still had to
/// give. None: not sure here, or no shot.
fn shot_worth(e: &Engine, s: &State, i: usize, r: u32) -> Option<f64> {
    if !e.rules.attacks.iter().enumerate().any(|(n, a)| s.fighters[i].cd_attack[n] == 0 && matches!(a.kind, AttackKind::Projectile { .. })) {
        return None;
    }
    let (shot, most) = harm(e, s, i, r);
    (s.fighters[1 - i].hp > most).then_some(shot as f64)
}

/// The most that shots of fighter `i` that are in the air already add over `r` ticks: as many as it can have
/// fired before in a solve of `depth` ticks. None: the other may not live through it.
fn hit_worth(e: &Engine, s: &State, i: usize, r: u32, depth: u32) -> Option<f64> {
    let cooldown = e.rules.attacks.iter().find(|a| matches!(a.kind, AttackKind::Projectile { .. })).map_or(1, |a| a.cooldown.max(1));
    let (shot, most) = harm(e, s, i, r);
    let hits = (1 + (depth.max(1) as i32 - 1) / cooldown) * shot;
    (s.fighters[1 - i].hp > most + hits).then_some(hits as f64)
}

/// The table of cells of one situation, NaN where not known yet. Few cells are ever asked for,
/// and a table can have over a hundred million, so only blocks of `BLOCK` cells with one that is
/// known are kept: `at` says which (0: none is). A thread keeps its tables and wipes only what
/// was written.
struct Cells {
    at: Vec<u32>,
    /// the blocks, one after the other; the first is all NaN
    v: Vec<f64>,
    set: Vec<u32>,
}

const BLOCK: usize = 64;

thread_local!(static SPARE: std::cell::RefCell<Vec<(Vec<u32>, Vec<f64>, Vec<u32>)>> = const { std::cell::RefCell::new(Vec::new()) });

impl Cells {
    fn new(n: usize) -> Cells {
        let (mut at, mut v, set) = SPARE.with(|s| s.borrow_mut().pop()).unwrap_or_default();
        if at.len() < n.div_ceil(BLOCK) {
            at.resize(n.div_ceil(BLOCK), 0);
        }
        v.resize(BLOCK, f64::NAN);
        Cells { at, v, set }
    }

    #[inline]
    fn get(&self, i: usize) -> f64 {
        self.v[self.at[i / BLOCK] as usize * BLOCK + i % BLOCK]
    }

    #[inline]
    fn put(&mut self, i: usize, v: f64) {
        let b = i / BLOCK;
        if self.at[b] == 0 {
            self.at[b] = (self.v.len() / BLOCK) as u32;
            self.v.resize(self.v.len() + BLOCK, f64::NAN);
            self.set.push(b as u32);
        }
        self.v[self.at[b] as usize * BLOCK + i % BLOCK] = v;
    }
}

impl Drop for Cells {
    fn drop(&mut self) {
        for b in &self.set {
            self.at[*b as usize] = 0;
        }
        self.set.clear();
        self.v.truncate(BLOCK);
        let kept = (std::mem::take(&mut self.at), std::mem::take(&mut self.v), std::mem::take(&mut self.set));
        let _ = SPARE.try_with(|s| s.borrow_mut().push(kept));
    }
}

/// One cell a left-out turn is tested on: the odds the other side plays it with, the pair of
/// turns and where the cell is in the table.
struct Meet {
    odds: f64,
    ours: RawTurn,
    theirs: RawTurn,
    at: usize,
}

/// The worth of `s` over `r` ticks when it is already known.
fn known(c: &mut Ctx, s: &State, r: u32) -> Option<f64> {
    if let Some(n) = c.near {
        let w = n.worths.get(c.win.key(s, c.x, r).0);
        c.n.shared += w.is_some() as u64;
        return w.map(|w| w.v);
    }
    let v = c.memo.get(&key(s, r)).map(|n| n.v);
    c.n.hits += v.is_some() as u64;
    v
}

/// Is a left-out turn of fighter `p` worth more than `need` to `p` against the other side's
/// mix (`on`, its cells)? None: certainly not. Else its worth to `p`, exactly. The cells not
/// known yet are first tried with their ceilings (what `p` could get if it knew the other's
/// turns from there on), which are far cheaper than their worths: when even those do not come
/// to more than `need`, the turn is out. Each cell gets a share of what is left up to `need`,
/// by its one-tick worth; one whose ceiling is over its share is solved. (`only`: nothing is
/// solved; where the ceilings do not settle it the answer is no number.)
fn beats(c: &mut Ctx, s: &State, r: u32, p: usize, on: &[Meet], cell: &mut Cells, need: f64, only: bool) -> Option<f64> {
    let sign = if p == c.x { 1.0 } else { -1.0 };
    let here = lead(s, c.x);
    let mut sum = 0.0;
    // a cell not known yet: which, the situation there, the tick's gain, its one-tick worth to p
    struct Open {
        n: usize,
        st: State,
        g: i32,
        near: f64,
    }
    let mut open: Vec<Open> = Vec::new();
    for (n, m) in on.iter().enumerate() {
        if cell.get(m.at).is_nan() {
            let st = step(c, s, m.ours, m.theirs);
            let g = lead(&st, c.x) - here;
            if st.result.is_some() {
                cell.put(m.at, g as f64);
            } else if let Some(v) = known(c, &st, r - 1) {
                cell.put(m.at, g as f64 + v);
            } else {
                let near = one_tick(c, &st).map(|w| sign * w.v).unwrap_or(0.0);
                open.push(Open { n, st, g, near });
                continue;
            }
        }
        sum += m.odds * sign * cell.get(m.at);
    }
    open.sort_by(|a, b| on[b.n].odds.total_cmp(&on[a.n].odds));
    let mut capped: Vec<usize> = Vec::new();
    for i in 0..open.len() {
        // what is left for the open cells, shared out evenly over their one-tick worths
        let (mut odds, mut guess) = (0.0, 0.0);
        for o in &open[i..] {
            odds += on[o.n].odds;
            guess += on[o.n].odds * (sign * o.g as f64 + o.near);
        }
        let more = (need - sum - guess) / odds;
        let o = &open[i];
        let m = &on[o.n];
        let t = (o.near + more).floor() as i32;
        // ceiling <= t  <=>  what the other can guarantee >= -t
        let low = pure(c, 1 - p, &o.st, r - 1, -t - 1, -t);
        if c.stop {
            return None;
        }
        if low >= -t {
            sum += m.odds * (sign * o.g as f64 - low as f64);
            capped.push(i);
            continue;
        }
        if only {
            return Some(f64::NAN);
        }
        c.n.kids += 1;
        let v = value(c, &o.st, r - 1);
        if c.stop {
            return None;
        }
        cell.put(m.at, o.g as f64 + v);
        sum += m.odds * sign * cell.get(m.at);
    }
    if sum <= need {
        c.n.cut += 1;
        return None;
    }
    if only {
        return Some(f64::NAN);
    }
    c.n.tested += 1;
    for i in capped {
        let o = &open[i];
        c.n.kids += 1;
        let v = value(c, &o.st, r - 1);
        if c.stop {
            return None;
        }
        cell.put(on[o.n].at, o.g as f64 + v);
    }
    Some(on.iter().map(|m| m.odds * sign * cell.get(m.at)).sum())
}

/// How far `beats_kids` goes to rule a turn out: by bounds, by `limit` too, or by worths, and
/// only then it says by how much the turn is better.
#[derive(Clone, Copy, PartialEq)]
enum Try {
    Bounds,
    Limits,
    Worths,
}

/// `beats` where the situations of the pairs are kept (`Kids`): the pair of a cell is `i`, `j` in
/// the lists, and each situation is played, looked up, bounded and solved once.
fn beats_kids(c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], kids: &mut Kids, p: usize, on: &[(f64, usize, usize)], need: f64, how: Try, rests: &mut [Why; 2]) -> Option<f64> {
    let sign = if p == c.x { 1.0 } else { -1.0 };
    let z = (p != c.x) as usize;
    let whys = WHYS.load(std::sync::atomic::Ordering::Relaxed);
    if whys {
        // every cell from another shot of the same move, before anything is played
        let mut sum = 0.0;
        let mut met: Vec<(f64, Result<Reason, u32>)> = Vec::with_capacity(on.len());
        for &(w, i, j) in on {
            let enough = if on.len() == 1 { (need + 1e-9) / w } else { f64::INFINITY };
            let (q, o) = if z == 0 { (i, j) } else { (j, i) };
            let (v, why) = kids.most[0][z].get(q, o);
            if v < f64::INFINITY && v <= enough {
                sum += w * v;
                met.push((v, Err(why)));
                continue;
            }
            let Some((v, why)) = kids.top(c, s, lists, z, i, j, enough) else { break };
            sum += w * v;
            met.push((v, Ok(why)));
        }
        if met.len() == on.len() && sum <= need + 1e-9 {
            for ((v, why), k) in met.into_iter().zip(on) {
                match why {
                    Ok(why) => {
                        kids.under(c, s, lists, 1 - p, k.1, k.2, why.why(), &mut rests[1]);
                        kids.keep(z, k.1, k.2, v, Basis::Shown(why));
                    }
                    Err(why) => {
                        let (q, o) = if z == 0 { (k.1, k.2) } else { (k.2, k.1) };
                        kids.add(c, s, lists, z, q, o, why, &mut rests[1]);
                    }
                }
            }
            c.n.cut += 1;
            c.n.topped += 1;
            return None;
        }
    }
    let mut sum = 0.0;
    // the cells not known yet: odds, situation, its one-tick worth to p with the tick's gain
    let mut open: Vec<(f64, usize, f64, (usize, usize))> = Vec::new();
    let mut all: Vec<(f64, usize, (usize, usize))> = Vec::with_capacity(on.len());
    for &(w, i, j) in on {
        let n = kids.at(c, s, lists[0], lists[1], i, j);
        all.push((w, n, (i, j)));
        match kids.known(c, n) {
            Some(v) => {
                sum += w * sign * (kids.list[n].g as f64 + v);
                kids.learn(c, s, lists, z, i, j, n, Some(&mut rests[1]));
                kids.keep(z, i, j, sign * (kids.list[n].g as f64 + v), Basis::Worth(n));
            }
            None => {
                let near = kids.near(c, n);
                open.push((w, n, sign * (kids.list[n].g as f64 + near), (i, j)));
            }
        }
    }
    open.sort_by(|a, b| b.0.total_cmp(&a.0));
    for i in 0..open.len() {
        let (mut odds, mut guess) = (0.0, 0.0);
        for o in &open[i..] {
            odds += o.0;
            guess += o.0 * o.2;
        }
        let more = (need - sum - guess) / odds;
        let (w, n, near, cell) = open[i];
        let g = sign as i32 * kids.list[n].g;
        // (its worth may have been solved for an earlier cell of this row)
        if let Some(v) = kids.known(c, n) {
            sum += w * (g as f64 + sign * v);
            kids.learn(c, s, lists, z, cell.0, cell.1, n, Some(&mut rests[1]));
            kids.keep(z, cell.0, cell.1, g as f64 + sign * v, Basis::Worth(n));
            continue;
        }
        if whys {
            let (q, o) = if z == 0 { cell } else { (cell.1, cell.0) };
            let (v, why) = kids.most[0][z].get(q, o);
            if v <= near + more {
                kids.add(c, s, lists, z, q, o, why, &mut rests[1]);
                sum += w * v;
                continue;
            }
            if let Some((v, why)) = kids.top(c, s, lists, z, cell.0, cell.1, near + more) {
                kids.under(c, s, lists, 1 - p, cell.0, cell.1, why.why(), &mut rests[1]);
                kids.keep(z, cell.0, cell.1, v, Basis::Shown(why));
                sum += w * v;
                continue;
            }
        }
        let t = (near - g as f64 + more).floor() as i32;
        // ceiling <= t  <=>  what the other can guarantee >= -t
        let low = kids.ask(c, s, lists, 1 - p, cell.0, cell.1, -t - 1 - g, -t - g, whys.then_some(&mut *rests)) + g;
        if c.stop {
            return None;
        }
        if low >= -t {
            sum += w * (g - low) as f64;
            if let (true, Some(why)) = (whys, kids.said.take()) {
                kids.keep(z, cell.0, cell.1, (g - low) as f64, Basis::Shown(Reason::Bound(why)));
            }
            continue;
        }
        if how == Try::Bounds {
            return Some(f64::NAN);
        }
        if whys && kids.fold.r > 2 && LIMITS.load(std::sync::atomic::Ordering::Relaxed) {
            // no more than leaves the row where it has to stay?
            let t = near + more - g as f64;
            let st = kids.list[n].st;
            c.kill.seed = kids.start(n);
            let had = limit(c, &st, kids.fold.r - 1, p, t, how == Try::Worths);
            if c.stop {
                return None;
            }
            if let Some(q) = c.kill.limits.get(&key(&st, kids.fold.r - 1)) {
                kids.starts.insert(kids.list[n].moves, std::rc::Rc::new(q.with.clone()));
            }
            if let Some((v, whole)) = had {
                kids.under(c, s, lists, 1 - p, cell.0, cell.1, &whole[z], &mut rests[1]);
                kids.told(c, s, z, cell.0, cell.1, g as f64 + v, whole.clone());
                kids.keep(z, cell.0, cell.1, g as f64 + v, Basis::Shown(Reason::Whole(whole, z)));
                sum += w * (g as f64 + v);
                continue;
            }
        }
        if how == Try::Limits {
            return Some(f64::NAN);
        }
        let v = kids.worth(c, n);
        if c.stop {
            return None;
        }
        kids.learn(c, s, lists, z, cell.0, cell.1, n, Some(&mut rests[1]));
        kids.keep(z, cell.0, cell.1, g as f64 + sign * v, Basis::Worth(n));
        sum += w * (g as f64 + sign * v);
    }
    // (a limit that held is what was left of `need`: added up again it can come out a hair over)
    if sum <= need + 1e-9 {
        c.n.cut += 1;
        return None;
    }
    if how != Try::Worths {
        return Some(f64::NAN);
    }
    c.n.tested += 1;
    let mut sum = 0.0;
    for (w, n, (i, j)) in all {
        let v = kids.worth(c, n);
        if c.stop {
            return None;
        }
        kids.learn(c, s, lists, z, i, j, n, Some(&mut rests[1]));
        kids.keep(z, i, j, sign * (kids.list[n].g as f64 + v), Basis::Worth(n));
        sum += w * sign * (kids.list[n].g as f64 + v);
    }
    Some(sum)
}

/// `value` two or more ticks from the end, when the last tick is looked up: a pair of turns is
/// played only when its cell is asked for. It starts from one good turn a side (or those that
/// were right one tick shallower) and puts back what does better, so most pairs never are.
///
/// With `ask` = (seat, t) it is only asked whether that fighter gets more than `t`: then one side
/// alone is tried at a time, and against `t`. Either every turn of the fighter gets no more than
/// `t` against the other's mix (`Asked::NoMore`), or every turn of the other leaves it more
/// against its own (`Asked::More`), and that ends it, wherever between the worth lies.
fn lean(c: &mut Ctx, s: &State, r: u32, ask: Option<(usize, f64)>) -> Option<(Node, Asked)> {
    let side = [listed(c.e, s, c.x, r), listed(c.e, s, 1 - c.x, r)];
    let (ours, theirs) = (&side[0].turns[..], &side[1].turns[..]);
    let (nr, nc) = (ours.len(), theirs.len());
    c.n.nodes += 1;
    c.n.rows += nr as u64;
    c.n.cols += nc as u64;
    let mut fold = (r == 2).then(|| Fold::new(c, side.clone(), 2));
    let mut kids = (r > 2).then(|| Kids::new(c, s, side.clone(), r));
    // the most a shot of ours, and of theirs, adds to its move
    let hit = if r > 2 && GROUPS.load(std::sync::atomic::Ordering::Relaxed) { [shot_worth(c.e, s, c.x, r), shot_worth(c.e, s, 1 - c.x, r)] } else { [None; 2] };
    let mut cell = Cells::new(nr * nc);
    // what its worth rests on, gathered anew each time every turn left out is tried: for each
    // side what it takes for the other to hold it to the worth
    let whys = WHYS.load(std::sync::atomic::Ordering::Relaxed);
    let mut rests = [0; 2].map(|_| [Why::of(r), Why::of(r)]);
    let kept = whys && SWEEP.load(std::sync::atomic::Ordering::Relaxed);
    // (two ticks from the end: which game each cell is)
    let mut game = Cells::new(if whys && r == 2 { nr * nc } else { 0 });
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let v = if let Some(f) = &mut fold {
                    c.n.kids += 1;
                    if whys {
                        let n = f.game(c, s, &ours, &theirs, i, j);
                        game.put(i * nc + j, n as f64);
                        let v = f.games[n].g as f64 + f.games[n].v;
                        if kept {
                            for z in 0..2 {
                                f.spread(c, s, z, i, j, n, |k| {
                                    let at = if z == 0 { k * nc + j } else { i * nc + k };
                                    if cell.get(at).is_nan() {
                                        cell.put(at, v);
                                        game.put(at, n as f64);
                                    }
                                });
                            }
                        }
                        v
                    } else {
                        let (g, w) = f.cell(c, s, &ours, &theirs, i, j);
                        g as f64 + w.v
                    }
                } else {
                    let k = kids.as_mut().unwrap();
                    let n = k.at(c, s, &ours, &theirs, i, j);
                    let v = k.known(c, n).unwrap_or_else(|| k.worth(c, n));
                    if whys && !c.stop {
                        for z in 0..2 {
                            k.learn(c, s, [&ours, &theirs], z, i, j, n, None);
                        }
                    }
                    k.list[n].g as f64 + v
                };
                cell.put(i * nc + j, v);
            }
            cell.get(i * nc + j)
        }};
    }
    let (mut rr, mut cc): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    if let Some(q) = c.kill.limits.get(&key(s, r)) {
        rr.extend(q.with[0].iter().filter_map(|t| ours.iter().position(|q| q == t)));
        cc.extend(q.with[1].iter().filter_map(|t| theirs.iter().position(|q| q == t)));
    } else if let Some(n) = c.memo.get(&key(s, r - 1)) {
        rr.extend(n.xs.iter().filter_map(|t| ours.iter().position(|q| *q == t.0)));
        cc.extend(n.ys.iter().filter_map(|t| theirs.iter().position(|q| *q == t.0)));
    }
    if let Some(q) = c.kill.seed.take() {
        for (l, on, from) in [(&side[0], &mut rr, &q[0]), (&side[1], &mut cc, &q[1])] {
            for t in from {
                on.extend(l.find(t).filter(|i| !on.contains(i)));
            }
        }
    }
    // else the turn the bound search found best here, or lately
    for (seat, l, on) in [(c.x, &ours, &mut rr), (1 - c.x, &theirs, &mut cc)] {
        if on.is_empty() {
            let best = Spot::of(c, seat, s, r).bound(c, seat, s).and_then(|e| e.best);
            let i = best.iter().chain(c.kill[(r as usize).min(LONG)][seat][0].iter()).find_map(|t| l.iter().position(|q| q == t));
            on.push(i.unwrap_or(0));
        }
    }
    let sweeps = kids.is_some() && kept;
    let lazy = kids.is_some() && r >= LAZY.load(std::sync::atomic::Ordering::Relaxed);
    if lazy {
        // more to begin with costs next to nothing
        for (seat, l, on) in [(c.x, &ours, &mut rr), (1 - c.x, &theirs, &mut cc)] {
            for t in c.kill[(r as usize).min(LONG)][seat][0].iter().take(MORE.load(std::sync::atomic::Ordering::Relaxed) as usize) {
                on.extend(l.iter().position(|q| q == t).filter(|i| !on.contains(i)));
            }
        }
    }
    if let (Some((seat, t)), Some(kids)) = (ask, kids.as_mut()) {
        // first without a guess: one turn of the other that leaves the fighter no more than `t`
        // whatever it does, or one of its own that gives it more. A turn that answers the one
        // tried is tried next, until one comes back
        let zs = (seat != c.x) as usize;
        let lists = [&ours[..], &theirs[..]];
        let front: [Vec<usize>; 2] = [0, 1].map(|z| {
            let who = if z == 0 { c.x } else { 1 - c.x };
            let mut l: Vec<usize> = if z == 0 { rr.clone() } else { cc.clone() };
            for t in &c.kill[(r as usize).min(LONG)][who][0] {
                if let Some(i) = lists[z].iter().position(|q| q == t).filter(|i| !l.contains(i)) {
                    l.push(i);
                }
            }
            l
        });
        let (mut mine, mut answer) = (front[zs][0], front[1 - zs][0]);
        let first = if zs == 0 { kids.at(c, s, &ours, &theirs, mine, answer) } else { kids.at(c, s, &ours, &theirs, answer, mine) };
        let near = kids.list[first].g as f64 + kids.near(c, first);
        // (side whose turns are all tried: the fighter's own to show "no more")
        let mut all = if (if zs == 0 { near } else { -near }) <= t { zs } else { 1 - zs };
        let mut met = [vec![mine], vec![answer]];
        loop {
            let (z, need, against) = (all, if all == zs { t } else { -t - 1e-7 }, if all == zs { answer } else { mine });
            rests[z][1].clear();
            let mut better = None;
            let rest = if r >= ORDER.load(std::sync::atomic::Ordering::Relaxed) { kids.likely(c, s, lists, z, &[(1.0, against)]) } else { (0..lists[z].len()).collect() };
            let mut out = vec![false; if sweeps { lists[z].len() } else { 0 }];
            let mut fired = Vec::new();
            let mut held: Vec<usize> = Vec::new();
            for q in front[z].iter().copied().chain(rest.into_iter().filter(|q| !front[z].contains(q))) {
                if sweeps && out[q] {
                    continue;
                }
                if kept && kids.mix(z, q, &[(1.0, against)]) <= need + 1e-9 {
                    held.push(q);
                    continue;
                }
                let on = [if z == 0 { (1.0, q, against) } else { (1.0, against, q) }];
                if beats_kids(c, s, lists, kids, if z == 0 { c.x } else { 1 - c.x }, &on, need, Try::Limits, &mut rests[z]).is_some() {
                    better = Some(q);
                    break;
                }
                if sweeps && !c.stop {
                    kids.volleys(c, s, lists, z, q, &[(1.0, against)], need, Shows::Limit, &mut out, &mut fired, &mut rests[z][1]);
                }
                if c.stop {
                    return None;
                }
            }
            let Some(q) = better else {
                kids.rests(c, s, lists, z, &held, &[(1.0, against)], &mut rests[z][1]);
                let (own, others) = (lists[z], lists[1 - z]);
                let with = [(own[met[(z != zs) as usize][0]], 1.0), (others[against], 1.0)];
                let (xs, ys) = if z == 0 { (vec![with[0]], vec![with[1]]) } else { (vec![with[1]], vec![with[0]]) };
                let [[_, a], [_, b]] = rests;
                c.kill.whole = Some(std::rc::Rc::new([a, b]));
                c.n.plainly += 1;
                return Some((Node { v: if zs == 0 { t } else { -t }, xs, ys }, if z == zs { Asked::NoMore } else { Asked::More }));
            };
            let side = (z != zs) as usize;
            let again = met[side].contains(&q);
            if !again {
                met[side].push(q);
            }
            if z == zs { mine = q } else { answer = q }
            if again || met[0].len() + met[1].len() > 7 {
                break;
            }
            all = 1 - z;
        }
        let [a, b] = met;
        (rr, cc) = if zs == 0 { (a, b) } else { (b, a) };
    }
    // the side whose turns are tried first
    let mut lead_off = 0;
    loop {
        let mut m = vec![0.0; rr.len() * cc.len()];
        // (cells not known yet: what they seem worth stands in for them)
        let mut open = vec![false; if lazy { m.len() } else { 0 }];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                if lazy && cell.get(i * nc + j).is_nan() {
                    let k = kids.as_mut().unwrap();
                    let n = k.at(c, s, &ours, &theirs, *i, *j);
                    if k.known(c, n).is_none() {
                        m[a * cc.len() + b] = k.list[n].g as f64 + k.seems(c, n);
                        open[a * cc.len() + b] = true;
                        continue;
                    }
                }
                m[a * cc.len() + b] = at!(*i, *j);
                if c.stop {
                    return None;
                }
            }
        }
        c.n.lps += 1;
        let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
        if lazy && ask.is_none() {
            // the worth hangs on the cells both play: each has to be known, the likeliest first
            let mut next = (1e-12, None);
            for (a, i) in rr.iter().enumerate() {
                for (b, j) in cc.iter().enumerate() {
                    let w = gx[a] * gy[b];
                    if open[a * cc.len() + b] && w > next.0 {
                        next = (w, Some((*i, *j)));
                    }
                }
            }
            if let Some((i, j)) = next.1 {
                at!(i, j);
                if c.stop {
                    return None;
                }
                continue;
            }
        }
        // a turn it was solved with that is only known by what it seems worth is tried too
        let vague = |z: usize, q: usize| {
            lazy && if z == 0 {
                rr.iter().position(|i| *i == q).is_some_and(|a| (0..cc.len()).any(|b| gy[b] > 1e-12 && open[a * cc.len() + b]))
            } else {
                cc.iter().position(|j| *j == q).is_some_and(|b| (0..rr.len()).any(|a| gx[a] > 1e-12 && open[a * cc.len() + b]))
            }
        };
        // every turn left out, against the other side's mix: put back the best that does better
        let mut best = [(None, gv + 1e-7), (None, -(gv - 1e-7))];
        // those found on the way that did better too
        let mut also: [Vec<usize>; 2] = Default::default();
        // the turns that what is known of their pairs already rules out, and against what
        let mut held: [(Vec<usize>, Vec<(f64, usize)>); 2] = Default::default();
        // (asked about one side: which side has to be tried)
        let mut only = None;
        if let Some((seat, t)) = ask {
            let z = (seat != c.x) as usize;
            let has = if z == 0 { gv } else { -gv };
            if has <= t {
                only = Some(z);
                best[z].1 = t;
            } else {
                only = Some(1 - z);
                best[1 - z].1 = -t - (has - t).min(2e-7) / 2.0;
            }
        }
        for z in [lead_off, 1 - lead_off] {
            let n = [nr, nc][z];
            if only.is_some_and(|o| o != z) {
                continue;
            }
            // (a side that does better plays another mix next: what the other side can do about
            // this one is not worth looking at)
            if BY_TURNS.load(std::sync::atomic::Ordering::Relaxed) <= r && best[1 - z].0.is_some() {
                break;
            }
            let (own, other, odds) = if z == 0 { (&rr, &cc, &gy) } else { (&cc, &rr, &gx) };
            let sign = if z == 0 { 1.0 } else { -1.0 };
            if whys {
                rests[z][1].clear();
            }
            // the shots of the move last looked at cannot make it good enough
            let mut idle = false;
            // the likeliest to do better first: the bar is then where it belongs for the rest
            let order = match kids.as_mut() {
                Some(k) if r >= ORDER.load(std::sync::atomic::Ordering::Relaxed) && hit[z].is_none() => {
                    let met: Vec<(f64, usize)> = other.iter().zip(odds).filter(|k| *k.1 > 1e-12).map(|(o, w)| (*w, *o)).collect();
                    k.likely(c, s, [&ours, &theirs], z, &met)
                }
                _ => (0..n).collect(),
            };
            let mut out = vec![false; if sweeps { n } else { 0 }];
            let mut fired = Vec::new();
            if sweeps {
                // (a move alone still has to say whether its shots are worth a look: `idle`)
                own.iter().filter(|q| !vague(z, **q) && (hit[z].is_none() || (if z == 0 { &ours } else { &theirs })[**q].attack != AttackIn::None)).for_each(|q| out[*q] = true);
            }
            if kept && kids.is_some() {
                held[z].1 = other.iter().zip(odds).filter(|k| *k.1 > 1e-12).map(|(o, w)| (*w, *o)).collect();
            }
            for q in order {
                if sweeps && out[q] {
                    continue;
                }
                let t = if z == 0 { ours[q] } else { theirs[q] };
                let most = kids.as_ref().filter(|_| kept).map_or(f64::INFINITY, |k| k.mix(z, q, &held[z].1));
                if let Some(worth) = hit[z] {
                    if t.attack == AttackIn::None && most <= best[z].1 - worth + 1e-9 {
                        idle = true;
                        c.n.idle += 1;
                        held[z].0.push(q);
                    } else if t.attack == AttackIn::None {
                        let on: Vec<(f64, usize, usize)> = other.iter().zip(odds).filter(|k| *k.1 > 1e-12).map(|(o, w)| if z == 0 { (*w, q, *o) } else { (*w, *o, q) }).collect();
                        idle = beats_kids(c, s, [&ours, &theirs], kids.as_mut().unwrap(), if z == 0 { c.x } else { 1 - c.x }, &on, best[z].1 - worth, Try::Bounds, &mut rests[z]).is_none();
                        if c.stop {
                            return None;
                        }
                        c.n.idle += idle as u64;
                    }
                    if idle && (t.attack == AttackIn::None || shoots(c.e, &t)) {
                        continue;
                    }
                }
                if own.contains(&q) && !vague(z, q) {
                    continue;
                }
                if most <= best[z].1 + 1e-9 {
                    held[z].0.push(q);
                    continue;
                }
                let met = other.iter().zip(odds).filter(|k| *k.1 > 1e-12);
                let u = if r == 2 {
                    let mut u = 0.0;
                    for (o, w) in met {
                        let (i, j) = if z == 0 { (q, *o) } else { (*o, q) };
                        u += w * at!(i, j);
                        if whys && !kept {
                            fold.as_ref().unwrap().rests(c, game.get(i * nc + j) as usize, i, j, 1 - z, &mut rests[z][1]);
                        }
                    }
                    Some(sign * u)
                } else {
                    let on: Vec<(f64, usize, usize)> = met.map(|(o, w)| if z == 0 { (*w, q, *o) } else { (*w, *o, q) }).collect();
                    let kids = kids.as_mut().unwrap();
                    let u = beats_kids(c, s, [&ours, &theirs], kids, if z == 0 { c.x } else { 1 - c.x }, &on, best[z].1, Try::Worths, &mut rests[z]);
                    if sweeps && !c.stop && u.is_none() {
                        let on: Vec<(f64, usize)> = on.iter().map(|k| (k.0, if z == 0 { k.2 } else { k.1 })).collect();
                        kids.volleys(c, s, [&ours, &theirs], z, q, &on, best[z].1, Shows::Limit, &mut out, &mut fired, &mut rests[z][1]);
                    }
                    u
                };
                if c.stop {
                    return None;
                }
                if let Some(u) = u.filter(|u| *u > best[z].1) {
                    also[z].extend(best[z].0);
                    best[z] = (Some(q), u);
                    if r >= FIRST.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                }
            }
        }
        if best[0].0.is_none() && best[1].0.is_none() {
            c.n.rows_used += rr.len() as u64;
            c.n.cols_used += cc.len() as u64;
            let xs = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-9).map(|k| (ours[*k.0], *k.1 as f32)).collect();
            let ys = cc.iter().zip(&gy).filter(|k| *k.1 > 1e-9).map(|k| (theirs[*k.0], *k.1 as f32)).collect();
            if let (Some(f), true) = (&fold, kept) {
                // what the turns left out rest on: by moves and game, the same for many shots
                for (z, n, own, other, odds) in [(0, nr, &rr, &cc, &gy), (1, nc, &cc, &rr, &gx)] {
                    if only.is_some_and(|o| o != z) {
                        continue;
                    }
                    // (the shots of a move stand together)
                    let mut last = vec![(u16::MAX, usize::MAX); other.len()];
                    for q in (0..n).filter(|q| !own.contains(q)) {
                        for (b, o) in other.iter().enumerate().filter(|k| odds[k.0] > 1e-12) {
                            let (i, j) = if z == 0 { (q, *o) } else { (*o, q) };
                            let now = (side[z].of[q].0, game.get(i * nc + j) as usize);
                            if last[b] != now {
                                last[b] = now;
                                f.rests(c, now.1, i, j, 1 - z, &mut rests[z][1]);
                            }
                        }
                    }
                }
            }
            for (z, (l, on)) in held.iter().enumerate().filter(|k| !k.1.0.is_empty()) {
                kids.as_mut().unwrap().rests(c, s, [&ours, &theirs], z, l, on, &mut rests[z][1]);
            }
            if whys {
                // the turns it was solved with too
                for (z, own, other, odds) in [(0, &rr, &cc, &gy), (1, &cc, &rr, &gx)] {
                    if only.is_some_and(|o| o != z) {
                        continue;
                    }
                    for q in own.iter().filter(|q| !vague(z, **q)) {
                        for (o, _) in other.iter().zip(odds).filter(|k| *k.1 > 1e-12) {
                            let (i, j) = if z == 0 { (*q, *o) } else { (*o, *q) };
                            if let Some(f) = &fold {
                                f.rests(c, game.get(i * nc + j) as usize, i, j, 1 - z, &mut rests[z][1]);
                            } else {
                                let k = kids.as_mut().unwrap();
                                let n = k.at(c, s, &ours, &theirs, i, j);
                                k.learn(c, s, [&ours, &theirs], z, i, j, n, Some(&mut rests[z][1]));
                            }
                        }
                    }
                }
                let [[_, a], [_, b]] = rests;
                c.kill.whole = Some(std::rc::Rc::new([a, b]));
            }
            let said = match (ask, only) {
                (Some((seat, _)), Some(o)) => if o == (seat != c.x) as usize { Asked::NoMore } else { Asked::More },
                _ => Asked::Worth,
            };
            return Some((Node { v: gv, xs, ys }, said));
        }
        for (z, on) in [(0, &mut rr), (1, &mut cc)] {
            let from = also[z].len().saturating_sub(ALSO.load(std::sync::atomic::Ordering::Relaxed));
            for q in also[z][from..].iter().copied().chain(best[z].0) {
                if !on.contains(&q) {
                    on.push(q);
                }
            }
        }
        if BY_TURNS.load(std::sync::atomic::Ordering::Relaxed) <= r {
            lead_off = best[0].0.is_some() as usize;
        }
        c.n.put_back += best.iter().filter(|b| b.0.is_some()).count() as u64;
    }
}

/// In which way it is shown that a fighter gets no more than so much.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shows {
    /// it cannot guarantee more when the other answers knowing its turns
    Floor,
    /// the other can guarantee the rest
    Ceiling,
    /// that, or a position no better for it where it was shown in any way
    Limit,
}

/// Whether fighter `who` gets no more than `t` from `s` over `r` ticks: then how much, and what
/// that rests on.
fn held_to(c: &mut Ctx, s: &State, r: u32, who: usize, t: f64, how: Shows) -> Option<(f64, std::rc::Rc<Why>)> {
    let most = (t + 1e-9).floor() as i32;
    if how == Shows::Limit && c.kill.uses_holds() {
        let on = Stand::at(c, s, r, key(s, r));
        if let Some(had) = c.kill.held(&c.e.map, &on, who, t, false, false) {
            return Some(had);
        }
    }
    let floor = how == Shows::Floor;
    let v = if floor { pure(c, who, s, r, most, most + 1) } else { -pure(c, 1 - who, s, r, -most - 1, -most) };
    if c.stop {
        return None;
    }
    (v <= most).then(|| {
        let why = std::mem::take(&mut c.kill.why);
        let why = if why.hit.is_empty() { Why::anywhere(c.e, s, 1 - who, r) } else { why };
        (v as f64, std::rc::Rc::new(why))
    })
}

/// Shots of one move (by their places in the list of turns) that are tried as one: a shot, or
/// ice on tiles so near each other that one throw of a wider ice covers all that any of them does.
#[derive(Clone, Debug)]
struct Salvo {
    of: Vec<(usize, P)>,
    at: P,
    radius: i32,
    /// they lie in a square of 2 * `wide` + 1 tiles
    wide: i32,
}

/// The throws `l` of ice of `radius`, put together by squares of 2 * `wide` + 1 tiles, those
/// farthest from `foe` first.
fn salvos(map: &victris_engine::map::MapData, radius: i32, l: &[(usize, P)], foe: P, wide: i32) -> Vec<Salvo> {
    let far = |a: P, b: P| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    let mut all = Vec::new();
    if wide == 0 {
        all.extend(l.iter().map(|k| Salvo { of: vec![*k], at: k.1, radius, wide }));
    } else {
        let low = [0, 1].map(|d| l.iter().map(|k| k.1[d]).min().unwrap_or(0));
        let mut squares: std::collections::BTreeMap<[i32; 2], Vec<(usize, P)>> = Default::default();
        for k in l {
            squares.entry([0, 1].map(|d| (k.1[d] - low[d]) / (2 * wide + 1))).or_default().push(*k);
        }
        for (_, of) in squares {
            let mid = [0, 1].map(|d| (of.iter().map(|k| k.1[d]).min().unwrap() + of.iter().map(|k| k.1[d]).max().unwrap()) / 2);
            // the middle from which most of them are covered: a wall can be in the way
            let covers = |at: P, r: i32, q: P| (0..(2 * radius + 1).pow(2)).map(|n| [q[0] - radius + n % (2 * radius + 1), q[1] - radius + n / (2 * radius + 1)]).all(|p| !map.in_blast(q, radius, p) || map.in_blast(at, r, p));
            let mut best = (0, 0, mid);
            for n in 0..9 {
                let at = [mid[0] + n % 3 - 1, mid[1] + n / 3 - 1];
                if at[0] < 0 || at[1] < 0 || at[0] >= map.w || at[1] >= map.h || map.is_wall(at) {
                    continue;
                }
                let r = of.iter().map(|k| far(at, k.1)).max().unwrap() + radius;
                best = best.max((of.iter().filter(|k| covers(at, r, k.1)).count(), -r, at));
            }
            let (_, r, at) = (best.0, -best.1, best.2);
            let (of, rest): (Vec<_>, Vec<_>) = of.into_iter().partition(|k| best.0 > 0 && covers(at, r, k.1));
            if !of.is_empty() {
                all.push(Salvo { of, at, radius: r, wide });
            }
            if !rest.is_empty() {
                all.extend(salvos(map, radius, &rest, foe, wide - 1));
            }
        }
    }
    all.sort_by_key(|k| -far(k.at, foe));
    all
}

/// The shot and the ice that fighter `i` has sent off in the tick that led from `from` to `s`.
fn fresh(s: &State, from: &State, i: usize) -> (Option<victris_engine::state::Projectile>, Option<victris_engine::state::Area>) {
    let new = |owner: u8, id: u32| owner as usize == i && id >= from.next_projectile_id;
    (s.projectiles().iter().find(|p| new(p.owner, p.id)).copied(), s.areas().iter().find(|a| new(a.owner, a.id)).copied())
}

/// What `lean` has found: the worth, or for one fighter that it gets more than was asked, or not.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Asked {
    Worth,
    More,
    NoMore,
}

/// What is known of a situation from `limit`, for each side: the most it can get and what that
/// rests on (that side's entry of the pair only), and what it gets more than.
struct Limit {
    most: [(f64, Option<Whole>); 2],
    over: [f64; 2],
    /// the turns that showed it last, ours and theirs
    with: [Vec<RawTurn>; 2],
    /// for each side the other's mix that holds it to the most it can get
    held: [Vec<(RawTurn, f32)>; 2],
}

/// --order R: with `R` ticks to go or more the turns left out are tried in the order of what they
/// seem worth
static ORDER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// --first R: with `R` ticks to go or more the first turn found to do better is put back, not the
/// best of them all (default 5; 0: never)
static FIRST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// --least P: `limit` is asked where at least `P` in 100 of the last ones held
static LEAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(35);

/// --limits 0: a turn left out that the bounds cannot rule out is always solved in full
static LIMITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether fighter `seat` gets no more than `t` from `s` over `r` ticks when both choose without
/// seeing the other's turn: then the most it can get as far as shown, and what that rests on.
/// That takes much less than the worth: it is enough to try the turns of one side.
fn limit(c: &mut Ctx, s: &State, r: u32, seat: usize, t: f64, must: bool) -> Option<(f64, Whole)> {
    let seed = c.kill.seed.take();
    let k = key(s, r);
    let z = (seat != c.x) as usize;
    if let Some(q) = c.kill.limits.get(&k) {
        if q.most[z].0 <= t {
            return q.most[z].1.clone().map(|w| (q.most[z].0, w));
        }
        if q.over[z] >= t {
            return None;
        }
    }
    let on = c.kill.uses_holds().then(|| Stand::at(c, s, r, k));
    if let Some(on) = &on {
        // (known from a situation no worse for the one held down)
        if let Some((v, why)) = c.kill.held(&c.e.map, on, seat, t, false, false) {
            HELD[0][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let mut whole: [Why; 2] = Default::default();
            whole[z] = (*why).clone();
            limit_check(c, s, r, seat, v, false);
            return Some((v, std::rc::Rc::new(whole)));
        }
        if c.kill.held(&c.e.map, on, 1 - seat, -t - 5e-8, false, false).is_some() {
            HELD[1][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            limit_check(c, s, r, seat, t, true);
            return None;
        }
        HELD[2][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    // (an answer "more" is work for nothing where the worth is needed: where most of them were
    // that lately, only one in eight is asked)
    let least = LEAST.load(std::sync::atomic::Ordering::Relaxed);
    let [asked, held, passed] = &mut c.kill.tries[(r as usize).min(LONG)];
    if must && *asked >= 16 && *held * 100 < *asked * least {
        *passed += 1;
        if *passed & 7 != 0 {
            return None;
        }
    }
    if *asked >= 256 {
        *asked /= 2;
        *held /= 2;
    }
    *asked += 1;
    c.n.limits += 1;
    c.kill.whole = None;
    let plainly = c.n.plainly;
    c.kill.seed = seed;
    let (n, said) = lean(c, s, r, Some((seat, t)))?;
    let plainly = c.n.plainly > plainly;
    if c.stop {
        return None;
    }
    if c.kill.limits.len() >= WHYS_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
        c.kill.limits.clear();
    }
    let whole = c.kill.whole.take();
    limit_check(c, s, r, seat, t, said == Asked::More);
    if let (Some(on), Some(w)) = (&on, &whole) {
        let (a, z, v) = if said == Asked::More { (1 - seat, 1 - z, if plainly { -t - 1e-7 } else { -t }) } else { (seat, z, t) };
        if !w[z].hit.is_empty() {
            hold_check(c, s, r, a, v, "a limit");
            c.kill.hold(&c.e.map, on, a, v, false, std::rc::Rc::new(w[z].clone()));
        }
    }
    let q = c.kill.limits.entry(k).or_insert_with(|| Limit { most: [(f64::INFINITY, None), (f64::INFINITY, None)], over: [f64::NEG_INFINITY; 2], with: Default::default(), held: Default::default() });
    q.with = [n.xs.iter().map(|k| k.0).collect(), n.ys.iter().map(|k| k.0).collect()];
    if said == Asked::More {
        q.over[z] = q.over[z].max(t);
        return None;
    }
    c.n.limited += 1;
    c.kill.tries[(r as usize).min(LONG)][1] += 1;
    let whole = whole?;
    q.most[z] = (t, Some(whole.clone()));
    q.held[z] = if z == 0 { n.ys } else { n.xs };
    Some((t, whole))
}

/// How often `limit` was answered by a `Hold` with "no more", with "more", and not, and how often
/// a worth was, and not, by ticks to go.
static HELD: [[std::sync::atomic::AtomicU64; 16]; 5] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; 16] }; 5];

/// With --why-check 1: solves it without `Hold`s, and says when it is not so that fighter `a` gets
/// no more than `v`. `from`: what has shown it.
fn hold_check(c: &mut Ctx, s: &State, r: u32, a: usize, v: f64, from: &str) {
    if !WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) || c.stop {
        return;
    }
    let w = by_itself(c, s, r, a);
    let wrong = !c.stop && w > v + 1e-6;
    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
        eprintln!("HOLD WRONG with {r} ticks to go: from {from}, fighter {} no more than {v}, {w} by itself, at {s:?}", a + 1);
    }
}

/// What fighter `a` gets from `s` over `r` ticks, for a check.
fn by_itself(c: &mut Ctx, s: &State, r: u32, a: usize) -> f64 {
    let had = (c.kill.whole.take(), c.kill.why.clone(), std::mem::replace(&mut c.kill.checks, true));
    let v = value(c, s, r);
    (c.kill.whole, c.kill.why, c.kill.checks) = had;
    if a == c.x { v } else { -v }
}

/// Whether fighter `a` can guarantee more than `v` when the other answers knowing its turns, for a
/// check: more than `v`, or no more. Without the bounds found before: some of those say what it
/// gets at least when both choose unseen, which can be more than it can guarantee so.
fn floor_by_itself(c: &mut Ctx, s: &State, r: u32, a: usize, v: i32) -> i32 {
    let had = (c.kill.why.clone(), std::mem::replace(&mut c.kill.checks, true), std::mem::take(&mut c.pure), c.near.take());
    let w = pure(c, a, s, r, v, v + 1);
    (c.kill.why, c.kill.checks, c.pure, c.near) = had;
    w
}

/// With --why-check 1: solves it, and says when an answer of `limit` is not so.
fn limit_check(c: &mut Ctx, s: &State, r: u32, seat: usize, t: f64, more: bool) {
    if !WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) || c.stop {
        return;
    }
    let v = by_itself(c, s, r, seat);
    let wrong = !c.stop && if more { v < t - 1e-6 } else { v > t + 1e-6 };
    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
        eprintln!("LIMIT WRONG with {r} ticks to go: fighter {} {} than {t}, {v} by itself, at {s:?}", seat + 1, if more { "more" } else { "no more" });
    }
}

/// How good the turns of one side are, by their places in the turn list.
struct Close {
    /// for every margin asked, the turns that by themselves make sure of the worth less that much,
    /// whatever the other plays
    sure: Vec<Vec<usize>>,
    /// for every margin, the turns that against the other's best mix get the worth less that much
    /// or more (None: only the first margin was asked)
    mixed: Option<Vec<Vec<usize>>>,
}

/// With --ties 2, how many turns were checked: neither marked nor said to give up more, marked, said
/// to give up more, both; and all played against the other's mix.
static NEARS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// Two results no farther apart than this are the same here. (Asked whether a situation gives more
/// than a limit that is its very worth, `limit` can say either: the limit is kept off it.)
const SAME: f64 = 1e-3;

/// For both sides, ours first: which turns for `r` ticks at `s`, whose worth is `v`, give up no
/// more than each of `margins` (from the least on; the first is 0: as good as the best). None
/// where time ran out.
fn near_best(c: &mut Ctx, s: &State, r: u32, v: f64, margins: &[f64]) -> [Option<Close>; 2] {
    let side = [listed(c.e, s, c.x, r), listed(c.e, s, 1 - c.x, r)];
    let lists = [&side[0].turns[..], &side[1].turns[..]];
    let mut kids = Kids::new(c, s, side.clone(), r);
    let node = c.memo.get(&key(s, r));
    let played = node.map(|n| [n.xs.clone(), n.ys.clone()]).unwrap_or_default();
    let late = |c: &Ctx| c.stop || c.t0.elapsed().as_secs_f64() > c.budget;
    [0, 1].map(|z| {
        let (me, who) = if z == 0 { (c.x, 1 - c.x) } else { (1 - c.x, c.x) };
        // what the worth is to this side
        let worth = if z == 0 { v } else { -v };
        let mix: Vec<(f64, usize)> = played[1 - z].iter().filter_map(|t| lists[1 - z].iter().position(|q| *q == t.0).map(|i| (t.1 as f64, i))).collect();
        // the answer that has beaten a turn lately is tried first
        let mut answers: Vec<usize> = (0..lists[1 - z].len()).collect();
        for (_, i) in &mix {
            if let Some(i) = answers.iter().position(|q| q == i) {
                answers[..=i].rotate_right(1);
            }
        }
        let mut sure = vec![Vec::new(); margins.len()];
        for q in 0..lists[z].len() {
            // (most turns give up more than the most that is asked: that is asked first)
            let mut from = margins.len();
            for m in std::iter::once(margins.len() - 1).chain(0..margins.len() - 1) {
                let mut rests = [Why::of(r), Why::of(r)];
                let mut by = None;
                for (i, a) in answers.iter().enumerate() {
                    let on = [if z == 0 { (1.0, q, *a) } else { (1.0, *a, q) }];
                    let better = beats_kids(c, s, lists, &mut kids, who, &on, margins[m] - worth + SAME, Try::Limits, &mut rests).is_some();
                    if late(c) {
                        return None;
                    }
                    if better {
                        by = Some(i);
                        break;
                    }
                }
                match by {
                    Some(i) => {
                        answers[..=i].rotate_right(1);
                        if m == margins.len() - 1 {
                            break;
                        }
                    }
                    None => {
                        from = m;
                        if m != margins.len() - 1 {
                            break;
                        }
                    }
                }
            }
            sure[from.min(margins.len())..].iter_mut().for_each(|l| l.push(q));
        }
        // against the other's best mix: one that makes sure of it gets it there too
        let all: f64 = mix.iter().map(|k| k.0).sum();
        let mut mixed = None;
        if margins.len() > 1 && (all - 1.0).abs() < 1e-3 {
            // (for a single answer it is enough to ask on which side of the margin it is)
            let how = if mix.len() == 1 { Try::Limits } else { Try::Worths };
            let mut l = vec![Vec::new(); margins.len()];
            for q in 0..lists[z].len() {
                let known = sure.iter().position(|l| l.contains(&q)).unwrap_or(margins.len());
                let on: Vec<(f64, usize, usize)> = mix.iter().map(|(w, a)| if z == 0 { (w / all, q, *a) } else { (w / all, *a, q) }).collect();
                let mut from = known;
                while from > 0 {
                    let mut rests = [Why::of(r), Why::of(r)];
                    let gets = beats_kids(c, s, lists, &mut kids, me, &on, worth - margins[from - 1] - SAME, how, &mut rests);
                    if late(c) {
                        return None;
                    }
                    let Some(u) = gets else { break };
                    if how == Try::Worths {
                        // (what it gets, which can turn out less than what could not be ruled out)
                        from = margins.iter().position(|m| u >= worth - m - SAME).unwrap_or(known).min(known);
                        break;
                    }
                    from -= 1;
                }
                l[from..].iter_mut().for_each(|l| l.push(q));
            }
            mixed = Some(l);
        }
        Some(Close { sure, mixed })
    })
}

/// --lazy R: with `R` ticks to go or more a game is solved with what its cells seem worth, and
/// only those that count are worked out (default 3; 0: never)
static LAZY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(3);
/// --more N: and it begins with up to `N` turns more that did well lately
static MORE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(3);

/// --by-turns R: with `R` ticks to go or more, once a turn of one side does better the game is solved
/// again before the other side's are tried (default 5; 0: never)
static BY_TURNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// --seems N: a turn is judged beforehand by what it leads to with as many ticks as that is known for, else
/// with `N` ticks less than there are to go, one at least (default 9)
static SEEMS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(9);

/// --sweep 1 (default): once a shot is ruled out, all others of its move that do nothing where that counts
/// are too, without looking at each
static SWEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// --guess R: with `R` ticks to go or more it is first asked whether the worth is that with a tick
/// less to go (default 5; 0: never)
static GUESS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// The answer for `s` over `r` ticks when its worth is what it is with a tick less to go, as it is
/// more often than not: neither side gets more than that, which takes no worth of anything after.
fn guess(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    let t = c.memo.get(&key(s, r - 1)).map(|n| n.v).or_else(|| c.near.and_then(|n| n.worths.get(c.win.key(s, c.x, r - 1).0)).map(|w| w.v))?;
    // (the worth of a mix all but never stays the same)
    if (t - t.round()).abs() > 1e-6 {
        return None;
    }
    c.n.guesses += 1;
    let k = key(s, r);
    let (_, a) = limit(c, s, r, c.x, t, false)?;
    let ys = c.kill.limits.get(&k).map(|q| q.held[0].clone()).unwrap_or_default();
    let (_, b) = limit(c, s, r, 1 - c.x, -t, false)?;
    let xs = c.kill.limits.get(&k).map(|q| q.held[1].clone()).unwrap_or_default();
    // (the turns themselves are only asked for of the position to be solved)
    if r == c.depth && (xs.is_empty() || ys.is_empty()) {
        return None;
    }
    c.n.guessed += 1;
    c.kill.whole = Some(std::rc::Rc::new([a[0].clone(), b[1].clone()]));
    Some(Node { v: t, xs, ys })
}

/// What `s` is worth to us over `r` ticks when each tick both choose without seeing the other's turn.
fn value(c: &mut Ctx, s: &State, r: u32) -> f64 {
    let seed = c.kill.seed.take();
    if r == 0 || s.result.is_some() || c.stop {
        return 0.0;
    }
    let k = key(s, r);
    c.kill.whole = None;
    if let Some(n) = c.memo.get(&k) {
        c.n.hits += 1;
        return n.v;
    }
    let id = c.near.filter(|_| r < c.depth).map(|_| c.win.key(s, c.x, r));
    let shared = c.near.zip(id).map(|(n, k)| (n, k.0));
    if let Some((n, wk)) = shared {
        if let Some(w) = n.worths.get(wk) {
            c.n.shared += 1;
            c.memo.insert(k, Node { v: w.v, xs: Vec::new(), ys: Vec::new() });
            return w.v;
        }
    }
    if let Some(n) = stored(c, s, r) {
        let v = n.v;
        c.memo.insert(k, n);
        return v;
    }
    if let Some(n) = from_mill(c, s, r) {
        let v = n.v;
        keep(c, s, r, v, &n.xs, &n.ys);
        c.memo.insert(k, n);
        return v;
    }
    if c.plain && !c.full {
        // floor and ceiling: where they agree that is the worth, and each side has one right turn
        let lo = pure(c, c.x, s, r, -INF, INF);
        let hi = -pure(c, 1 - c.x, s, r, -INF, INF);
        if c.stop {
            return 0.0;
        }
        if lo == hi {
            c.n.plain += 1;
            let xs = c.pure[c.x].get(&k).and_then(|e| e.best).map(|t| vec![(t, 1.0)]).unwrap_or_default();
            let ys = c.pure[1 - c.x].get(&k).and_then(|e| e.best).map(|t| vec![(t, 1.0)]).unwrap_or_default();
            keep(c, s, r, lo as f64, &xs, &ys);
            c.memo.insert(k, Node { v: lo as f64, xs, ys });
            return lo as f64;
        }
    }
    if let Some(l) = c.last.filter(|_| r == 1 && !c.full) {
        let n = last(c, &l, s);
        let v = n.v;
        keep(c, s, r, v, &n.xs, &n.ys);
        if let Some((near, wk)) = shared {
            near.worths.put(wk, Worth { v, floor: [0; 2] });
            near.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
        }
        c.memo.insert(k, n);
        return v;
    }
    if r > 1 && c.last.is_some() && c.gpu.is_none() {
        let on = (r < c.depth && c.kill.uses_holds()).then(|| Stand::at(c, s, r, k));
        if let Some(on) = &on {
            // (each held to what the other makes sure of)
            let most = c.kill.held(&c.e.map, on, c.x, f64::INFINITY, false, true);
            let theirs = most.as_ref().and_then(|m| c.kill.held(&c.e.map, on, 1 - c.x, -m.0 + 1e-7, false, true));
            if let (Some((v, a)), Some((_, b))) = (most, theirs) {
                HELD[3][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                    c.kill.checks = true;
                    let w = lean(c, s, r, None).map_or(0.0, |n| n.0.v);
                    c.kill.checks = false;
                    let wrong = !c.stop && (v - w).abs() > 1e-6;
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("HELD WRONG with {r} ticks to go: {v}, {w} by itself, at {s:?}");
                    }
                }
                let whole = std::rc::Rc::new([(*a).clone(), (*b).clone()]);
                if let Some((k, sym)) = id {
                    c.kill.note_whole((k, sym.id()), s, r, whole.clone());
                }
                if let Some((near, wk)) = shared {
                    near.worths.put(wk, Worth { v, floor: [0; 2] });
                    near.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
                }
                c.memo.insert(k, Node { v, xs: Vec::new(), ys: Vec::new() });
                c.kill.whole = Some(whole);
                return v;
            }
            HELD[4][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let found = if r >= GUESS.load(std::sync::atomic::Ordering::Relaxed) && !c.kill.checks { guess(c, s, r) } else { None };
        if c.stop {
            return 0.0;
        }
        let n = match found {
            Some(n) => n,
            None => {
                c.kill.seed = seed;
                let Some((n, _)) = lean(c, s, r, None) else { return 0.0 };
                n
            }
        };
        let v = n.v;
        let whole = c.kill.whole.take();
        if let (Some((k, sym)), Some(w)) = (id, &whole) {
            c.kill.note_whole((k, sym.id()), s, r, w.clone());
        }
        if let (Some(on), Some(w)) = (&on, &whole) {
            for (a, z, v) in [(c.x, 0, v), (1 - c.x, 1, -v)] {
                if !w[z].hit.is_empty() {
                    c.kill.hold(&c.e.map, on, a, v, false, std::rc::Rc::new(w[z].clone()));
                }
            }
        }
        keep(c, s, r, v, &n.xs, &n.ys);
        if let Some((near, wk)) = shared {
            near.worths.put(wk, Worth { v, floor: [0; 2] });
            near.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
        }
        c.memo.insert(k, n);
        c.kill.whole = whole;
        return v;
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    let here = lead(s, c.x);
    let mut pairs: Vec<Pair> = Vec::with_capacity(nr * nc);
    if !gpu_pairs(c, s, r, &ours, &theirs, &mut pairs) {
        for o in &ours {
            for t in &theirs {
                let st = step(c, s, *o, *t);
                let (kb, cds) = parts(&st, r - 1);
                pairs.push(Pair { k: kb, g: lead(&st, c.x) - here, c: cds });
            }
        }
    }
    let all_cols: Vec<usize> = (0..nc).collect();
    // every pair's digest with their timers (to merge our rows) and with ours (their columns)
    let (mut dig_r, mut dig_c): (Vec<u64>, Vec<u64>) = (Vec::new(), Vec::new());
    if c.merge {
        dig_r.reserve_exact(pairs.len());
        dig_c.reserve_exact(pairs.len());
        for p in &pairs {
            let (a, b) = pair_digest(p, c.x);
            dig_r.push(b);
            dig_c.push(a);
        }
    }
    let (rows, row_of) = reduce(nr, &all_cols, &pairs, nc, true, &dig_r, c.x, c.merge, c.waste);
    let (cols, col_of) = reduce(nc, &rows, &pairs, nc, false, &dig_c, 1 - c.x, c.merge, c.waste);
    let (mr, mc) = (rows.len(), cols.len());
    c.n.nodes += 1;
    c.n.rows += nr as u64;
    c.n.cols += nc as u64;
    c.n.rows_merged += mr as u64;
    c.n.cols_merged += mc as u64;
    // a cell: the gain of the tick plus what the situation it leads to is worth
    let mut cell = Cells::new(mr * mc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * mc + j).is_nan() {
                let p = pairs[rows[i] * nc + cols[j]];
                let v = if r == 1 {
                    p.g as f64
                } else {
                    let ck = whole(p.k, &p.c);
                    let below = match c.memo.get(&ck) {
                        Some(n) => {
                            c.n.hits += 1;
                            n.v
                        }
                        None => {
                            let st = step(c, s, ours[rows[i]], theirs[cols[j]]);
                            c.n.kids += 1;
                            // (a last tick is not kept in this solve's own table: the lookup has it)
                            match if r == 2 { one_tick(c, &st) } else { None } {
                                Some(w) => w.v,
                                None => value(c, &st, r - 1),
                            }
                        }
                    };
                    p.g as f64 + below
                };
                cell.put(i * mc + j, v);
            }
            cell.get(i * mc + j)
        }};
    }
    let (v, x, y, used_r, used_c): (f64, Vec<f64>, Vec<f64>, Vec<usize>, Vec<usize>);
    if c.full || r == 1 || (mr <= 2 && mc <= 2) {
        let mut m = vec![0.0; mr * mc];
        for i in 0..mr {
            for j in 0..mc {
                m[i * mc + j] = at!(i, j);
                if c.stop {
                    return 0.0;
                }
            }
        }
        c.n.lps += 1;
        let (gv, gx, gy) = lp_game(&m, mr, mc);
        (v, x, y, used_r, used_c) = (gv, gx, gy, (0..mr).collect(), (0..mc).collect());
    } else {
        // start from the turns each side used one tick shallower (else from the one-tick game)
        let pos_r = |a: usize| rows.iter().position(|q| *q == row_of[a]);
        let pos_c = |b: usize| cols.iter().position(|q| *q == col_of[b]);
        let (mut rr, mut cc): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        if let Some(n) = c.memo.get(&key(s, r - 1)) {
            for (t, _) in &n.xs {
                if let Some(i) = ours.iter().position(|q| q == t).and_then(pos_r) {
                    if !rr.contains(&i) {
                        rr.push(i);
                    }
                }
            }
            for (t, _) in &n.ys {
                if let Some(j) = theirs.iter().position(|q| q == t).and_then(pos_c) {
                    if !cc.contains(&j) {
                        cc.push(j);
                    }
                }
            }
        }
        if rr.is_empty() || cc.is_empty() {
            let mut m = vec![0.0; mr * mc];
            for i in 0..mr {
                for j in 0..mc {
                    m[i * mc + j] = pairs[rows[i] * nc + cols[j]].g as f64;
                }
            }
            let (_, gx, gy) = lp_game(&m, mr, mc);
            rr = (0..mr).filter(|i| gx[*i] > 1e-9).collect();
            cc = (0..mc).filter(|j| gy[*j] > 1e-9).collect();
            if rr.is_empty() {
                rr.push(0);
            }
            if cc.is_empty() {
                cc.push(0);
            }
        }
        // a turn is tested by a bound only where that is cheaper than the answer itself: with the
        // last tick looked up it is not, one tick from it
        let bound = c.bound && !(r == 2 && c.last.is_some());
        loop {
            let mut m = vec![0.0; rr.len() * cc.len()];
            for (a, i) in rr.iter().enumerate() {
                for (b, j) in cc.iter().enumerate() {
                    m[a * cc.len() + b] = at!(*i, *j);
                    if c.stop {
                        return 0.0;
                    }
                }
            }
            c.n.lps += 1;
            let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
            // every turn left out, against the other side's mix: put back the best that does better
            let (mut best_r, mut gain_r) = (None, gv + 1e-7);
            for i in 0..mr {
                if rr.contains(&i) {
                    continue;
                }
                if bound {
                    let on: Vec<Meet> = cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| {
                        Meet { odds: *w, ours: ours[rows[i]], theirs: theirs[cols[*j]], at: i * mc + j }
                    }).collect();
                    let got = beats(c, s, r, c.x, &on, &mut cell, gain_r, false);
                    if c.stop {
                        return 0.0;
                    }
                    if let Some(u) = got {
                        if u > gain_r {
                            (best_r, gain_r) = (Some(i), u);
                        }
                    }
                    continue;
                }
                let mut u = 0.0;
                for (b, j) in cc.iter().enumerate() {
                    if gy[b] > 1e-12 {
                        u += gy[b] * at!(i, *j);
                        if c.stop {
                            return 0.0;
                        }
                    }
                }
                if u > gain_r {
                    (best_r, gain_r) = (Some(i), u);
                }
            }
            let (mut best_c, mut gain_c) = (None, gv - 1e-7);
            for j in 0..mc {
                if cc.contains(&j) {
                    continue;
                }
                if bound {
                    let on: Vec<Meet> = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| {
                        Meet { odds: *w, ours: ours[rows[*i]], theirs: theirs[cols[j]], at: i * mc + j }
                    }).collect();
                    let got = beats(c, s, r, 1 - c.x, &on, &mut cell, -gain_c, false);
                    if c.stop {
                        return 0.0;
                    }
                    if let Some(u) = got {
                        if -u < gain_c {
                            (best_c, gain_c) = (Some(j), -u);
                        }
                    }
                    continue;
                }
                let mut l = 0.0;
                for (a, i) in rr.iter().enumerate() {
                    if gx[a] > 1e-12 {
                        l += gx[a] * at!(*i, j);
                        if c.stop {
                            return 0.0;
                        }
                    }
                }
                if l < gain_c {
                    (best_c, gain_c) = (Some(j), l);
                }
            }
            if best_r.is_none() && best_c.is_none() {
                (v, x, y, used_r, used_c) = (gv, gx, gy, rr, cc);
                break;
            }
            if let Some(i) = best_r {
                rr.push(i);
                c.n.put_back += 1;
            }
            if let Some(j) = best_c {
                cc.push(j);
                c.n.put_back += 1;
            }
        }
    }
    if c.stop {
        return 0.0;
    }
    c.n.rows_used += used_r.len() as u64;
    c.n.cols_used += used_c.len() as u64;
    let xs: Vec<(RawTurn, f32)> = used_r.iter().zip(&x).filter(|k| *k.1 > 1e-9).map(|k| (ours[rows[*k.0]], *k.1 as f32)).collect();
    let ys: Vec<(RawTurn, f32)> = used_c.iter().zip(&y).filter(|k| *k.1 > 1e-9).map(|k| (theirs[cols[*k.0]], *k.1 as f32)).collect();
    keep(c, s, r, v, &xs, &ys);
    if let Some((n, wk)) = shared {
        n.worths.put(wk, Worth { v, floor: [0; 2] });
        n.worths.put(c.win.key(s, 1 - c.x, r).0, Worth { v: -v, floor: [0; 2] });
    }
    c.memo.insert(k, Node { v, xs, ys });
    v
}

/// how often `gives_up` makes the turn be played
const SHARE: f64 = 1e-3;

/// What turn `t` gives up at `s` over `r` ticks against best play: 0 when some best way of
/// playing uses it, else the hp lost, a use, against the best answer that punishes it most (of
/// the best answers there are, all of which hold the worth). It is the game again with `t`
/// played one time in `1 / SHARE` whatever else is chosen: that game's worth is less by just as
/// much of the loss. `v`: the worth of `s` itself.
fn gives_up(c: &mut Ctx, s: &State, r: u32, t: RawTurn, v: f64) -> Option<f64> {
    // a turn of the best mix gives up nothing
    if c.memo.get(&key(s, r)).is_some_and(|n| n.xs.iter().any(|q| q.0 == t && q.1 > 1e-6)) {
        return Some(0.0);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    let set = ours.iter().position(|q| *q == t).unwrap_or_else(|| {
        ours.push(t);
        ours.len() - 1
    });
    let (nr, nc) = (ours.len(), theirs.len());
    let here = lead(s, c.x);
    let mut cell = Cells::new(nr * nc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let st = step(c, s, ours[i], theirs[j]);
                let v = (lead(&st, c.x) - here) as f64 + value(c, &st, r - 1);
                cell.put(i * nc + j, v);
            }
            cell.get(i * nc + j)
        }};
    }
    let (mut rr, mut cc) = match c.memo.get(&key(s, r)) {
        Some(n) => (n.xs.iter().filter_map(|t| ours.iter().position(|q| *q == t.0)).collect(), n.ys.iter().filter_map(|t| theirs.iter().position(|q| *q == t.0)).collect()),
        None => (Vec::new(), Vec::new()),
    };
    if rr.is_empty() {
        rr.push(0);
    }
    if cc.is_empty() {
        cc.push(0);
    }
    loop {
        let mut m = vec![0.0; rr.len() * cc.len()];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                m[a * cc.len() + b] = (1.0 - SHARE) * at!(*i, *j) + SHARE * at!(set, *j);
                if c.stop {
                    return None;
                }
            }
        }
        let (gv, gx, gy) = lp_game(&m, rr.len(), cc.len());
        // our whole mix, and what `t`'s own share brings
        let mut mine: Vec<(usize, f64)> = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| (*i, w * (1.0 - SHARE))).collect();
        match mine.iter_mut().find(|k| k.0 == set) {
            Some(k) => k.1 += SHARE,
            None => mine.push((set, SHARE)),
        }
        let mut part = 0.0;
        for (j, w) in cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12) {
            part += w * at!(set, *j);
        }
        let mut best = [(None, (gv + 1e-7 - SHARE * part) / (1.0 - SHARE)), (None, -(gv - 1e-7))];
        for (z, n) in [(0, nr), (1, nc)] {
            for q in 0..n {
                if (if z == 0 { &rr } else { &cc }).contains(&q) {
                    continue;
                }
                let on: Vec<Meet> = if z == 0 {
                    cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| Meet { odds: *w, ours: ours[q], theirs: theirs[*j], at: q * nc + j }).collect()
                } else {
                    mine.iter().map(|(i, w)| Meet { odds: *w, ours: ours[*i], theirs: theirs[q], at: i * nc + q }).collect()
                };
                let u = beats(c, s, r, if z == 0 { c.x } else { 1 - c.x }, &on, &mut cell, best[z].1, false);
                if c.stop {
                    return None;
                }
                if let Some(u) = u.filter(|u| *u > best[z].1) {
                    best[z] = (Some(q), u);
                }
            }
        }
        if best[0].0.is_none() && best[1].0.is_none() {
            return Some((v - gv) / SHARE);
        }
        rr.extend(best[0].0);
        cc.extend(best[1].0);
    }
}

/// What our mix `mix` holds at `s` over `r` ticks against every turn of theirs: the least of
/// its worths against each. `None` when one of its turns cannot be played here.
fn holds(c: &mut Ctx, s: &State, r: u32, mix: &[(RawTurn, f32)]) -> Option<f64> {
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    turns(c.e, s, c.x, r, &mut ours);
    turns(c.e, s, 1 - c.x, r, &mut theirs);
    if mix.is_empty() || mix.iter().any(|m| !ours.contains(&m.0)) {
        return None;
    }
    let here = lead(s, c.x);
    let total: f64 = mix.iter().map(|m| m.1 as f64).sum();
    let mut worst = f64::INFINITY;
    for t in &theirs {
        let mut u = 0.0;
        for (m, p) in mix {
            let st = step(c, s, *m, *t);
            u += (*p as f64 / total) * ((lead(&st, c.x) - here) as f64 + value(c, &st, r - 1));
            if c.stop {
                return None;
            }
        }
        worst = worst.min(u);
    }
    Some(worst)
}

/// A way of moving a whole position about the map: a turn or mirror about the centre
/// (`m` on the offsets from it) and then a shift.
#[derive(Clone, Copy)]
struct Move {
    m: [i32; 4],
    shift: P2,
}
type P2 = [i32; 2];

impl Move {
    fn tile(&self, c: P2, p: P2) -> P2 {
        let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
        [c[0] + self.m[0] * dx + self.m[1] * dy + self.shift[0], c[1] + self.m[2] * dx + self.m[3] * dy + self.shift[1]]
    }
    fn sub(&self, c: P2, p: P2) -> P2 {
        let k = SUB as i32;
        let (dx, dy) = (p[0] - c[0] * k, p[1] - c[1] * k);
        [c[0] * k + self.m[0] * dx + self.m[1] * dy + self.shift[0] * k, c[1] * k + self.m[2] * dx + self.m[3] * dy + self.shift[1] * k]
    }
    fn dir(&self, d: DirIn) -> DirIn {
        match d {
            DirIn::Dir(i) => {
                let v = DIR_VEC[i as usize];
                let w = [self.m[0] * v[0] + self.m[1] * v[1], self.m[2] * v[0] + self.m[3] * v[1]];
                DirIn::Dir(DIR_VEC.iter().position(|q| *q == w).unwrap_or(i as usize) as u8)
            }
            o => o,
        }
    }
    fn turn(&self, c: P2, t: RawTurn) -> RawTurn {
        let attack = match t.attack {
            AttackIn::Named { attack, target: TargetIn::Tile(p) } => AttackIn::Named { attack, target: TargetIn::Tile(self.tile(c, p)) },
            o => o,
        };
        RawTurn { mv: self.dir(t.mv), dash: self.dir(t.dash), attack, shout: t.shout }
    }
    /// The position moved; `None` when the map is not the same there (walls, pads) or a
    /// fighter would stand in a wall.
    fn state(&self, e: &Engine, s: &State) -> Option<State> {
        let c = e.map.center;
        let mut o = *s;
        if self.shift == [0, 0] {
            for y in 0..e.map.h {
                for x in 0..e.map.w {
                    if e.map.is_wall([x, y]) != e.map.is_wall(self.tile(c, [x, y])) {
                        return None;
                    }
                }
            }
            for (i, p) in e.map.pads.iter().enumerate() {
                let q = self.tile(c, p.pos);
                let j = e.map.pads.iter().position(|k| k.pos == q && k.kind == p.kind)?;
                o.pads[j] = s.pads[i];
            }
        }
        for f in o.fighters.iter_mut() {
            f.pos = self.tile(c, f.pos);
            if e.map.is_wall(f.pos) {
                return None;
            }
        }
        for i in 0..o.n_projectiles as usize {
            let p = &mut o.projectiles[i];
            p.origin = self.tile(c, p.origin);
            p.target = self.tile(c, p.target);
            p.pos = self.tile(c, p.pos);
            p.exact_pos = self.sub(c, p.exact_pos);
        }
        for i in 0..o.n_areas as usize {
            let a = &mut o.areas[i];
            a.pos = self.tile(c, a.pos);
            a.origin = self.tile(c, a.origin);
        }
        Some(o)
    }
}

fn cheb(a: P2, b: P2) -> i32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// How far the nearer fighter is from the nearest wall or map edge, the nearest pad, and the
/// zone's edge (tiles; walls looked for up to 9 away).
fn clear(e: &Engine, s: &State) -> [i32; 3] {
    let mut out = [9, 99, 99];
    for f in &s.fighters {
        for d in 1..9i32 {
            let mut hit = false;
            for y in -d..=d {
                for x in -d..=d {
                    if x.abs().max(y.abs()) == d && e.map.is_wall([f.pos[0] + x, f.pos[1] + y]) {
                        hit = true;
                    }
                }
            }
            if hit {
                out[0] = out[0].min(d);
                break;
            }
        }
        for p in &e.map.pads {
            out[1] = out[1].min(cheb(p.pos, f.pos));
        }
        out[2] = out[2].min(s.zone_radius - cheb(f.pos, e.map.center));
    }
    out
}

/// The pattern test: the position solved `d` ticks deep, then one detail changed at a time
/// and solved again. For each change: the new worth, and what the first position's answer
/// (moved along with the change) holds there; `loss` 0 means the same answer is still right.
fn vary(e: &Engine, x: usize, start: &State, d: u32, budget: f64, max_entries: usize, small: bool) -> serde_json::Value {
    let win = Window::new(e);
    let mut c = Ctx { e, win: &win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: None, kill: Default::default(), near: None, depth: 0 };
    let v0 = value(&mut c, start, d);
    if c.stop {
        return json!({ "stopped": true });
    }
    let mix: Vec<(RawTurn, f32)> = c.memo.get(&key(start, d)).map(|n| n.xs.clone()).unwrap_or_default();
    let base_secs = c.t0.elapsed().as_secs_f64();
    let same = Move { m: [1, 0, 0, 1], shift: [0, 0] };
    let mut list: Vec<(&str, String, State, Move, serde_json::Value)> = Vec::new();
    // 1. the 7 turns and mirrors of the map
    for (name, m) in [("turn 90", [0, -1, 1, 0]), ("turn 180", [-1, 0, 0, -1]), ("turn 270", [0, 1, -1, 0]), ("mirror x", [-1, 0, 0, 1]), ("mirror y", [1, 0, 0, -1]), ("diagonal", [0, 1, 1, 0]), ("other diagonal", [0, -1, -1, 0])] {
        if small && name != "turn 180" {
            continue;
        }
        let mv = Move { m, shift: [0, 0] };
        match mv.state(e, start) {
            Some(st) => list.push(("mirror", name.to_string(), st, mv, json!(null))),
            None => list.push(("mirror-none", name.to_string(), *start, same, json!(null))),
        }
    }
    // 2. the whole fight shifted
    let c0 = clear(e, start);
    for shift in [[1i32, 0], [-1, 0], [0, 1], [0, -1], [2, 0], [-2, 0], [0, 2], [0, -2], [1, 1], [-1, -1], [3, 0], [0, -3]] {
        if small && (shift[0].abs() + shift[1].abs() > 2 || shift[0] * shift[1] != 0 || shift == [2, 0] || shift == [0, 2]) {
            continue;
        }
        let mv = Move { m: [1, 0, 0, 1], shift };
        if let Some(st) = mv.state(e, start) {
            let c1 = clear(e, &st);
            list.push(("shift", format!("{},{}", shift[0], shift[1]), st, mv, json!({ "wall": c0[0].min(c1[0]), "pad": c0[1].min(c1[1]), "zone": c0[2].min(c1[2]) })));
        }
    }
    // 3. hp
    for who in 0..2 {
        for delta in [-1, -4, -8, -12, -24, -36] {
            let hp = start.fighters[who].hp;
            if hp + delta < 1 || (small && !matches!(delta, -4 | -12 | -36)) {
                continue;
            }
            let mut st = *start;
            st.fighters[who].hp = hp + delta;
            let hits = |h: i32| (h + 11) / 12;
            list.push(("hp", format!("{} {}", if who == x { "ours" } else { "theirs" }, delta), st, same, json!({ "same_hits": hits(hp) == hits(hp + delta), "hp": hp, "low": start.fighters[0].hp.min(start.fighters[1].hp) })));
        }
    }
    // 4. each shot and each frost in the air taken out
    for i in 0..start.n_projectiles as usize {
        let p = start.projectiles[i];
        let mut st = *start;
        for j in i..st.n_projectiles as usize - 1 {
            st.projectiles[j] = st.projectiles[j + 1];
        }
        st.n_projectiles -= 1;
        st.projectiles[st.n_projectiles as usize] = victris_engine::state::EMPTY_PROJECTILE;
        let victim = start.fighters[1 - p.owner as usize].pos;
        let (dir, to) = ([p.target[0] - p.origin[0], p.target[1] - p.origin[1]], [victim[0] - p.pos[0], victim[1] - p.pos[1]]);
        list.push(("shot", format!("{}", i), st, same, json!({ "ours": p.owner as usize == x, "dist": cheb(p.pos, victim), "left": p.max_travel - p.traveled, "toward": dir[0] * to[0] + dir[1] * to[1] > 0, "bounces": p.bounces_left })));
    }
    for i in 0..start.n_areas as usize {
        let a = start.areas[i];
        let mut st = *start;
        for j in i..st.n_areas as usize - 1 {
            st.areas[j] = st.areas[j + 1];
        }
        st.n_areas -= 1;
        st.areas[st.n_areas as usize] = victris_engine::state::EMPTY_AREA;
        let near = cheb(a.pos, start.fighters[0].pos).min(cheb(a.pos, start.fighters[1].pos));
        list.push(("area", format!("{}", i), st, same, json!({ "ours": a.owner as usize == x, "dist": near, "in": a.explodes_tick - start.tick, "radius": a.radius })));
    }
    let mut rows = Vec::new();
    for (kind, param, st, mv, info) in list {
        if kind == "mirror-none" {
            rows.push(json!({ "kind": kind, "param": param }));
            continue;
        }
        let v = value(&mut c, &st, d);
        if c.stop {
            rows.push(json!({ "kind": kind, "param": param, "stopped": true }));
            break;
        }
        let moved: Vec<(RawTurn, f32)> = mix.iter().map(|k| (mv.turn(e.map.center, k.0), k.1)).collect();
        let held = holds(&mut c, &st, d, &moved);
        if c.stop {
            rows.push(json!({ "kind": kind, "param": param, "stopped": true }));
            break;
        }
        rows.push(json!({ "kind": kind, "param": param, "worth": (v * 1000.0).round() / 1000.0, "legal": held.is_some(), "loss": held.map(|h| ((v - h) * 1000.0).round() / 1000.0), "info": info }));
    }
    json!({ "worth": (v0 * 1000.0).round() / 1000.0, "mix": mix.len(), "secs": base_secs, "all_secs": c.t0.elapsed().as_secs_f64(), "rows": rows, "ours": mix.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), k.1])).collect::<Vec<_>>() })
}

/// A replay's text; a `.gz` file is unpacked by `gzip -dc`.
fn replay_text(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(path).output().ok()?;
        String::from_utf8(out.stdout).ok()
    } else {
        std::fs::read_to_string(path).ok()
    }
}

/// A model of a solver for the GPU (`--waves 1`): every position met is kept once with a floor and a
/// ceiling, and a guess of the few turns each side needs there. In one wave all that is asked for
/// goes down through the ticks and all answers come back up; nothing waits for anything within a
/// wave. A position's floor is what the guess of one side holds against EVERY turn of the other,
/// its ceiling what the guess of the other gives to every turn of the first.
struct Wave {
    s: State,
    lists: Option<[Vec<RawTurn>; 2]>,
    /// the turns in the guess, by side
    on: [Vec<u32>; 2],
    /// those of them whose cells are there
    full: [Vec<u32>; 2],
    kids: HashMap<(u32, u32), (f64, u32)>,
    lo: f64,
    hi: f64,
    /// what is asked in this wave: only worths between the two matter
    ask: Option<(f64, f64)>,
    asks: u32,
    mix: [Vec<(u32, f64)>; 2],
}

#[derive(Default, Clone, Copy, Debug)]
struct Waves {
    waves: u64,
    nodes: [u64; 16],
    asked: [u64; 16],
    cells: u64,
    lps: u64,
}

fn waves(c: &mut Ctx, s0: &State, r0: u32, hints: &mut HashMap<u128, [Vec<RawTurn>; 2]>, eps: f64, most: u64, add: usize) -> (f64, f64, Waves) {
    let x = c.x;
    let mut n = Waves::default();
    let mut all: Vec<Vec<Wave>> = (0..=r0).map(|_| Vec::new()).collect();
    let mut at: Vec<HashMap<u128, u32>> = (0..=r0).map(|_| HashMap::new()).collect();
    let caps = |c: &Ctx, s: &State, r: u32| -> (f64, f64) {
        let e = c.e;
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        let up = |i: usize| {
            let (d, hp) = (harm(e, s, i, r).1, s.fighters[1 - i].hp);
            (if d >= hp { hp + KILL.load(std::sync::atomic::Ordering::Relaxed) } else { d } + heal * pads_near(e, s, i, r, PadKind::Health)) as f64
        };
        (-up(1 - x), up(x))
    };
    fn node(c: &mut Ctx, all: &mut [Vec<Wave>], at: &mut [HashMap<u128, u32>], n: &mut Waves, s: State, r: u32, caps: &dyn Fn(&Ctx, &State, u32) -> (f64, f64)) -> u32 {
        let k = if s.result.is_some() { 1 } else { c.win.key(&s, c.x, r).0 };
        if let Some(i) = at[r as usize].get(&k) {
            return *i;
        }
        let (lo, hi) = if s.result.is_some() || r == 0 {
            (0.0, 0.0)
        } else if r == 1 {
            let v = one_tick(c, &s).map_or(0.0, |w| w.v);
            (v, v)
        } else if k == c.win.quiet(&s, r) {
            (0.0, 0.0)
        } else {
            caps(c, &s, r)
        };
        n.nodes[r as usize] += 1;
        let i = all[r as usize].len() as u32;
        all[r as usize].push(Wave { s, lists: None, on: Default::default(), full: Default::default(), kids: HashMap::new(), lo, hi, ask: None, asks: 0, mix: Default::default() });
        at[r as usize].insert(k, i);
        i
    }
    let root = node(c, &mut all, &mut at, &mut n, s0.clone(), r0, &caps) as usize;
    let big = 1e6;
    while n.waves < most && all[r0 as usize][root].hi - all[r0 as usize][root].lo > eps {
        n.waves += 1;
        all[r0 as usize][root].ask = Some((-big, big));
        // down: twice through every position is not needed, each asks its children from what is
        // known now
        for r in (2..=r0).rev() {
            for i in 0..all[r as usize].len() {
                let Some((alpha, beta)) = all[r as usize][i].ask else { continue };
                let mut w = std::mem::replace(&mut all[r as usize][i], Wave { s: s0.clone(), lists: None, on: Default::default(), full: Default::default(), kids: HashMap::new(), lo: 0.0, hi: 0.0, ask: None, asks: 0, mix: Default::default() });
                if w.hi - w.lo <= eps || w.lo >= beta - eps || w.hi <= alpha + eps {
                    w.ask = None;
                    all[r as usize][i] = w;
                    continue;
                }
                n.asked[r as usize] += 1;
                w.asks += 1;
                if w.lists.is_none() {
                    let mut l = [Vec::new(), Vec::new()];
                    turns(c.e, &w.s, x, r, &mut l[0]);
                    turns(c.e, &w.s, 1 - x, r, &mut l[1]);
                    let h = hints.get(&key(&w.s, 15));
                    for z in 0..2 {
                        if let Some(h) = h {
                            w.on[z] = h[z].iter().filter_map(|t| l[z].iter().position(|q| q == t)).map(|q| q as u32).collect();
                        }
                        if w.on[z].is_empty() {
                            // standing still (or the first turn there is)
                            w.on[z].push(l[z].iter().position(|t| *t == RawTurn::IDLE).unwrap_or(0) as u32);
                        }
                    }
                    w.lists = Some(l);
                }
                wave_game(c, &mut w, r, x, &mut |c, s, r| node(c, &mut all, &mut at, &mut n, s, r, &caps), eps);
                n.lps += 1;
                // (the bounds of the children, as they are known)
                let kids = &mut all[r as usize - 1];
                let asks = wave_ask(&mut w, kids, alpha, beta, eps, add);
                for (k, a, b) in asks {
                    let q = &mut kids[k as usize];
                    q.ask = Some(q.ask.map_or((a, b), |o| (o.0.min(a), o.1.max(b))));
                }
                all[r as usize][i] = w;
            }
        }
        // up
        for r in 2..=r0 {
            let (below, here) = all.split_at_mut(r as usize);
            let kids = &below[r as usize - 1];
            for w in here[0].iter_mut().filter(|w| w.ask.is_some()) {
                wave_worth(w, kids);
                n.lps += 1;
                w.ask = None;
            }
        }
    }
    n.cells = all.iter().flatten().map(|w| w.kids.len() as u64).sum();
    for l in &all {
        for w in l {
            if let Some(q) = &w.lists {
                let of = |z: usize| -> Vec<RawTurn> { w.on[z].iter().filter(|i| w.mix[z].iter().any(|m| m.0 == **i)).map(|i| q[z][*i as usize]).collect() };
                hints.insert(key(&w.s, 15), [of(0), of(1)]);
            }
        }
    }
    let w = &all[r0 as usize][root];
    (w.lo, w.hi, n)
}

/// The cells a game needs: the guess of each side against every turn of the other.
fn wave_game(c: &mut Ctx, w: &mut Wave, r: u32, x: usize, node: &mut dyn FnMut(&mut Ctx, State, u32) -> u32, _eps: f64) {
    let l = w.lists.as_ref().unwrap();
    let here = lead(&w.s, x);
    let mut want = Vec::new();
    for &a in &w.on[0] {
        want.extend((0..l[1].len() as u32).map(|b| (a, b)));
    }
    for &b in &w.on[1] {
        want.extend((0..l[0].len() as u32).map(|a| (a, b)));
    }
    for (a, b) in want {
        if !w.kids.contains_key(&(a, b)) {
            let st = step(c, &w.s, l[0][a as usize], l[1][b as usize]);
            let gain = (lead(&st, x) - here) as f64;
            let k = node(c, st, r - 1);
            w.kids.insert((a, b), (gain, k));
        }
    }
    w.full = w.on.clone();
}

/// The value of the guess against the guess with one bound of the children, and both mixes.
fn wave_lp(w: &Wave, of: &dyn Fn(u32, u32) -> f64) -> (f64, Vec<f64>, Vec<f64>) {
    let (na, nb) = (w.on[0].len(), w.on[1].len());
    let m: Vec<f64> = w.on[0].iter().flat_map(|a| w.on[1].iter().map(|b| of(*a, *b)).collect::<Vec<_>>()).collect();
    lp_game(&m, na, nb)
}

/// What a game asks of its children, after new turns were added to the guess.
fn wave_ask(w: &mut Wave, kids: &[Wave], alpha: f64, beta: f64, eps: f64, add: usize) -> Vec<(u32, f64, f64)> {
    let l = w.lists.as_ref().unwrap();
    let cell = |a: u32, b: u32| {
        let (g, k) = w.kids[&(a, b)];
        let q = &kids[k as usize];
        (g + q.lo, g + q.hi, k, g)
    };
    let mid = |a: u32, b: u32| {
        let q = cell(a, b);
        (q.0 + q.1) / 2.0
    };
    let (v, p, q) = wave_lp(w, &mid);
    // (what matters is on which side of the window it lies)
    let t = v.clamp(alpha.max(w.lo), beta.min(w.hi));
    let mut out = Vec::new();
    let pick = |on: &[u32], p: &[f64]| -> Vec<(u32, f64)> { on.iter().zip(p).filter(|k| *k.1 > 1e-9).map(|k| (*k.0, *k.1)).collect() };
    let (pa, qb) = (pick(&w.on[0], &p), pick(&w.on[1], &q));
    // the guess against the guess: exactly
    for (a, _) in &pa {
        for (b, _) in &qb {
            let (lo, hi, k, _) = cell(*a, *b);
            if hi - lo > eps {
                out.push((k, -1e6, 1e6));
            }
        }
    }
    // the guess against all else: is it at least as much as the game comes to?
    let mut worst: [Vec<(f64, u32)>; 2] = Default::default();
    for b in 0..l[1].len() as u32 {
        let (mut lo, mut m, mut hi) = (0.0, 0.0, 0.0);
        for (a, p) in &pa {
            let q = cell(*a, b);
            lo += p * q.0;
            hi += p * q.1;
            m += p * mid(*a, b);
        }
        if lo >= t - eps {
            continue;
        }
        if hi < t - eps && !w.on[1].contains(&b) {
            // it does worse whatever is found: the other side's guess needs this turn
            worst[1].push((hi, b));
            continue;
        }
        // shares of what is missing by how far each could still come down
        for (a, _) in &pa {
            let q = cell(*a, b);
            if q.1 - q.0 > eps {
                let need = if hi - lo > 1e-9 { q.0 + (q.1 - q.0) * ((t - lo) / (hi - lo)).clamp(0.0, 1.0) } else { m } - q.3;
                out.push((q.2, need - 2.0 * eps, need));
            }
        }
    }
    for a in 0..l[0].len() as u32 {
        let (mut lo, mut hi) = (0.0, 0.0);
        for (b, p) in &qb {
            let q = cell(a, *b);
            lo += p * q.0;
            hi += p * q.1;
        }
        if hi <= t + eps {
            continue;
        }
        if lo > t + eps && !w.on[0].contains(&a) {
            worst[0].push((-lo, a));
            continue;
        }
        for (b, _) in &qb {
            let q = cell(a, *b);
            if q.1 - q.0 > eps {
                let need = if hi - lo > 1e-9 { q.0 + (q.1 - q.0) * ((t - lo) / (hi - lo)).clamp(0.0, 1.0) } else { t } - q.3;
                out.push((q.2, need, need + 2.0 * eps));
            }
        }
    }
    for z in 0..2 {
        worst[z].sort_by(|a, b| a.0.total_cmp(&b.0));
        let new: Vec<u32> = worst[z].iter().take(add).map(|k| k.1).collect();
        w.on[z].extend(new);
    }
    w.mix = [pa, qb];
    out
}

/// The floor and the ceiling of a game from its children's.
fn wave_worth(w: &mut Wave, kids: &[Wave]) {
    let l = w.lists.as_ref().unwrap();
    // (turns added in this wave have no cells yet)
    let has = |a: u32, b: u32| w.kids.get(&(a, b)).map(|q| (q.0 + kids[q.1 as usize].lo, q.0 + kids[q.1 as usize].hi));
    let on = &w.full;
    let (na, nb) = (on[0].len(), on[1].len());
    if na == 0 || nb == 0 {
        return;
    }
    for which in 0..2 {
        let m: Vec<f64> = on[0].iter().flat_map(|a| on[1].iter().map(|b| { let q = has(*a, *b).unwrap(); if which == 0 { q.0 } else { q.1 } }).collect::<Vec<_>>()).collect();
        let (_, p, q) = lp_game(&m, na, nb);
        let lo = (0..l[1].len() as u32).map(|b| on[0].iter().zip(&p).map(|(a, p)| if *p > 0.0 { p * has(*a, b).unwrap().0 } else { 0.0 }).sum::<f64>()).fold(f64::MAX, f64::min);
        let hi = (0..l[0].len() as u32).map(|a| on[1].iter().zip(&q).map(|(b, q)| if *q > 0.0 { q * has(a, *b).unwrap().1 } else { 0.0 }).sum::<f64>()).fold(f64::MIN, f64::max);
        w.lo = w.lo.max(lo);
        w.hi = w.hi.min(hi).max(w.lo);
    }
}

/// `--layers TICKS`: how many different positions can come about after 1, 2, ... ticks from a
/// position, every one of them listed once (by the store's fingerprint for the ticks that are
/// left), whatever either does. A layer of more than `keep` goes on with a sample of it: those
/// whose fingerprint falls in one share of the numbers; the count is then what the sample's own
/// children come to over that share (`~`: each child counted once per sampled parent set, so
/// too low where many parents share children; the pairs played are scaled by the share too).
fn layers(e: &'static Engine, s0: &State, depth: u32, keep: usize, threads: usize) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let mut layer: Vec<State> = vec![s0.clone()];
    let mut share = 1.0f64;
    for r in (1..=depth).rev() {
        let next = std::sync::atomic::AtomicUsize::new(0);
        // fingerprint -> the first with it; the bodies alone; one side's own part, twice
        type Set = HashMap<u128, State, std::hash::BuildHasherDefault<Asis128>>;
        type Nums = std::collections::HashSet<u128, std::hash::BuildHasherDefault<Asis128>>;
        let sum = std::sync::Mutex::new((Vec::<Set>::new(), Vec::<[Nums; 4]>::new(), [0u64; 6]));
        std::thread::scope(|scope| {
            for _ in 0..threads.max(1) {
                scope.spawn(|| {
                    let win = Window::new(e);
                    let (mut a, mut b) = (Vec::new(), Vec::new());
                    let mut set = Set::default();
                    let mut parts_: [Nums; 4] = Default::default();
                    let mut n = [0u64; 6];
                    loop {
                        let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(s) = layer.get(j) else { break };
                        turns(e, s, 0, r, &mut a);
                        turns(e, s, 1, r, &mut b);
                        n[0] += (a.len() * b.len()) as u64;
                        n[4] += a.len() as u64;
                        n[5] += b.len() as u64;
                        if r == 1 {
                            continue;
                        }
                        for x in &a {
                            for y in &b {
                                let mut c = s.clone();
                                e.step(&mut c, &[*x, *y]);
                                if c.result.is_some() || !c.fighters[0].alive || !c.fighters[1].alive {
                                    n[1] += 1;
                                    continue;
                                }
                                let k = win.key(&c, 0, r - 1).0;
                                if k == win.quiet(&c, r - 1) {
                                    n[2] += 1;
                                    continue;
                                }
                                if let std::collections::hash_map::Entry::Vacant(v) = set.entry(k) {
                                    n[3] += 1;
                                    let mut h = [Hsh(1, 2), Hsh(3, 4), Hsh(5, 6)];
                                    for (i, f) in c.fighters.iter().enumerate() {
                                        let cd = |v: i32| v.clamp(0, r as i32 - 1) as i64;
                                        let all = [f.pos[0] as i64, f.pos[1] as i64, f.state as i64, (f.state_end - c.tick).clamp(-1, r as i32) as i64, cd(f.cd_move), cd(f.cd_dash), cd(f.cd_attack[0]), cd(f.cd_attack[1]), cd(f.cd_attack[2])];
                                        for q in all {
                                            h[2].add(q);
                                            h[i].add(q);
                                        }
                                    }
                                    parts_[0].insert(h[0].out());
                                    parts_[1].insert(h[1].out());
                                    parts_[2].insert(h[2].out());
                                    let mut z = Hsh(7, 8);
                                    for p in c.projectiles() {
                                        z.add(p.owner as i64);
                                        for q in [p.exact_pos, [p.target[0] - p.origin[0], p.target[1] - p.origin[1]]] {
                                            z.add(q[0] as i64);
                                            z.add(q[1] as i64);
                                        }
                                    }
                                    parts_[3].insert(z.out());
                                    v.insert(c);
                                }
                            }
                        }
                    }
                    let mut s = sum.lock().unwrap();
                    s.0.push(set);
                    s.1.push(parts_);
                    for i in 0..6 {
                        s.2[i] += n[i];
                    }
                });
            }
        });
        let (sets, nums, n) = sum.into_inner().unwrap();
        let mut all = Set::default();
        for s in sets {
            for (k, v) in s {
                all.entry(k).or_insert(v);
            }
        }
        let mut part: [Nums; 4] = Default::default();
        for p in nums {
            for (a, b) in part.iter_mut().zip(p) {
                a.extend(b);
            }
        }
        let here = layer.len();
        out.push(json!({"left": r, "positions": here as f64 / share, "looked_at": here, "share": share, "pairs": n[0] as f64 / share, "rows": n[4] as f64 / here.max(1) as f64, "cols": n[5] as f64 / here.max(1) as f64,
            "ends": n[1] as f64 / share, "quiet": n[2] as f64 / share, "children": all.len(), "children_scaled": all.len() as f64 / share,
            "side0": part[0].len(), "side1": part[1].len(), "bodies": part[2].len(), "shots": part[3].len()}));
        eprintln!("{}", out.last().unwrap());
        let mut cut = 1.0f64;
        if all.len() > keep {
            cut = keep as f64 / all.len() as f64;
        }
        let limit = (cut * u64::MAX as f64) as u64;
        layer = all.into_iter().filter(|(k, _)| cut >= 1.0 || ((k >> 64) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) <= limit).map(|x| x.1).collect();
        share *= cut;
    }
    out
}

/// How many different positions the listed games hold, by the store's fingerprint `d` ticks
/// deep (a position seen from either fighter is one position). Every tick with both fighters
/// alive counts. Printed for the ticks with the fighters within `close` tiles, for the rest,
/// and for all: positions, different fingerprints, how many positions stand alone, the
/// different fingerprints after the first 10 / 25 / 50 / 75 / 100% of the games (list order),
/// and of the positions in the last tenth of the games how many were already in the games
/// before.
fn count_prints(list: &str, d: u32, threads: usize, close: i32) {
    let files: Vec<String> = std::fs::read_to_string(list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    assert!(files.len() < 1 << 20, "at most a million games");
    let next = std::sync::atomic::AtomicUsize::new(0);
    // close and apart: fingerprint (top 44 bits) and game (20 bits) in one word
    let all: std::sync::Mutex<[Vec<u64>; 2]> = Default::default();
    let read = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                let mut mine: [Vec<u64>; 2] = Default::default();
                loop {
                    let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(path) = files.get(j) else { break };
                    let Some(text) = replay_text(path) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    let e = kept_engine(&r.engine);
                    let win = Window::new(e);
                    let mut s = e.new_match(r.seed);
                    for t in r.ticks.iter() {
                        if s.result.is_some() {
                            break;
                        }
                        if s.fighters[0].alive && s.fighters[1].alive {
                            let (pa, pb) = (s.fighters[0].pos, s.fighters[1].pos);
                            let far = (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs()) > close;
                            let k = win.key(&s, 0, d).0.min(win.key(&s, 1, d).0);
                            mine[far as usize].push(((k >> 84) as u64) << 20 | j as u64);
                        }
                        e.step(&mut s, &t.turns);
                    }
                    let n = read.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if n % 2000 == 0 {
                        eprintln!("{n} games read");
                    }
                }
                let mut a = all.lock().unwrap();
                for c in 0..2 {
                    a[c].append(&mut mine[c]);
                }
            });
        }
    });
    let mut every = all.into_inner().unwrap();
    let games = files.len() as u64;
    let cuts = [10u64, 25, 50, 75, 100];
    let mut sum = (0u64, 0u64, 0u64, [0u64; 5], 0u64, 0u64);
    for (c, name) in [(0usize, "close"), (1, "apart")] {
        let v = &mut every[c];
        v.sort_unstable();
        let positions = v.len() as u64;
        let (mut different, mut alone) = (0u64, 0u64);
        let mut by_cut = [0u64; 5];
        // of the positions in the last tenth of the games: all, and those whose fingerprint
        // an earlier game (before that tenth) already had
        let last = games - games / 10;
        let (mut late, mut late_known) = (0u64, 0u64);
        let mut i = 0;
        while i < v.len() {
            let mut k = i;
            while k < v.len() && v[k] >> 20 == v[i] >> 20 {
                k += 1;
            }
            different += 1;
            if k - i == 1 {
                alone += 1;
            }
            let first = v[i] & 0xFFFFF;
            for (n, cut) in cuts.iter().enumerate() {
                if first < games * *cut / 100 {
                    by_cut[n] += 1;
                }
            }
            for x in &v[i..k] {
                if x & 0xFFFFF >= last {
                    late += 1;
                    if first < last {
                        late_known += 1;
                    }
                }
            }
            i = k;
        }
        println!("{}", json!({ "what": name, "within": close, "depth": d, "games": read.load(std::sync::atomic::Ordering::Relaxed), "positions": positions, "different": different, "standing_alone": alone, "different_after_10_25_50_75_100_pct_of_games": by_cut, "last_tenth_positions": late, "last_tenth_seen_before": late_known }));
        sum.0 += positions;
        sum.1 += different;
        sum.2 += alone;
        for n in 0..5 {
            sum.3[n] += by_cut[n];
        }
        sum.4 += late;
        sum.5 += late_known;
        *v = Vec::new();
    }
    println!("{}", json!({ "what": "all", "depth": d, "games": read.load(std::sync::atomic::Ordering::Relaxed), "positions": sum.0, "different": sum.1, "standing_alone": sum.2, "different_after_10_25_50_75_100_pct_of_games": sum.3, "last_tenth_positions": sum.4, "last_tenth_seen_before": sum.5 }));
}

fn named(want: &Option<String>, name: &str) -> bool {
    match want {
        None => true,
        Some(w) => match w.strip_suffix('*') {
            Some(p) => name.starts_with(p),
            None => name == w,
        },
    }
}

#[allow(unused)]
static LISTED: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// How many pairs of turns `merge_check` saw: of their own, like another in everything a
/// fingerprint holds, unlike but worth the same, wrong.
static MERGED: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Every pair of turns of `s` with `r` ticks to go: those with one digest (`Fold::code`) must
/// lead to the same gain and to situations of the same worth.
fn merge_check(c: &mut Ctx, s: &State, r: u32) -> Vec<String> {
    let mut bad = Vec::new();
    let side = [listed(c.e, s, c.x, r), listed(c.e, s, 1 - c.x, r)];
    let (ours, theirs) = (&side[0].turns[..], &side[1].turns[..]);
    let mut fold = Fold::new(c, side.clone(), r);
    let mut first: HashMap<u64, (u16, u16, i32, bool, u128)> = HashMap::new();
    let mut held: std::collections::HashSet<(u128, u128)> = Default::default();
    for i in 0..ours.len() {
        for j in 0..theirs.len() {
            let h = fold.code(c, s, i, j);
            let st = step(c, s, ours[i], theirs[j]);
            let k = if st.result.is_some() { 0 } else { c.win.key(&st, c.x, r - 1).0 };
            let is = (lead(&st, c.x), st.result.is_some());
            let Some((a, b, v, over, kh)) = first.get(&h).copied() else {
                first.insert(h, (i as u16, j as u16, is.0, is.1, k));
                MERGED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                continue;
            };
            let (a, b) = (a as usize, b as usize);
            let mut n = if is != (v, over) { 3 } else { 1 };
            let mut v = [0.0; 2];
            if n == 1 && k != kh {
                n = 2;
                if held.insert((k, kh)) {
                    let had = step(c, s, ours[a], theirs[b]);
                    v = [value(c, &st, r - 1), value(c, &had, r - 1)];
                    n = if (v[0] - v[1]).abs() > 1e-7 { 3 } else { 2 };
                }
            }
            MERGED[n].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n == 3 {
                bad.push(format!("MERGE WRONG with {r} ticks to go: {:?} {:?} as {:?} {:?}, {v:?}: {s:?}", ours[i], theirs[j], ours[a], theirs[b]));
            }
        }
    }
    bad
}

/// --list-check N (one position in N): is a turn left out that does something no turn on the list does? Every move with
/// every tile of the map as a target is played with the engine against every move of the other,
/// and what comes of it is told apart by `Window::key` over the ticks left. One that is not on
/// the list is then held against the list by its worths: some turn there must do as well
/// against each turn of the other. Returns the turns played, those with an outcome of their own,
/// of them those not on the list, and those nothing on the list stands for.
fn list_check(c: &mut Ctx, s: &State, r: u32) -> ([usize; 4], Vec<String>) {
    let (mut n, mut bad) = ([0; 4], Vec::new());
    let e = c.e;
    let named = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind));
    let gun = named(|k| matches!(k, AttackKind::Projectile { .. }));
    let ice = named(|k| matches!(k, AttackKind::Area { .. }));
    let burst = named(|k| matches!(k, AttackKind::Burst { .. }));
    let moves: Vec<RawTurn> = std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)).collect();
    let bodies: Vec<RawTurn> = moves.iter().flat_map(|m| std::iter::once(*m).chain(burst.map(|b| m.with_burst(b as u8)))).collect();
    for seat in 0..2 {
        let play = |a: RawTurn, b: RawTurn| {
            let mut st = s.clone();
            e.step(&mut st, &if seat == 0 { [a, b] } else { [b, a] });
            st
        };
        let sign = |c: &Ctx, t: RawTurn| -> Vec<(i32, u128)> {
            bodies
                .iter()
                .map(|b| {
                    let st = play(t, *b);
                    (lead(&st, seat), if st.result.is_some() { 0 } else { c.win.key(&st, seat, r - 1).0 })
                })
                .collect()
        };
        let (mut list, mut other) = (Vec::new(), Vec::new());
        turns(e, s, seat, r, &mut list);
        turns(e, s, 1 - seat, r, &mut other);
        let have: std::collections::HashSet<Vec<(i32, u128)>> = list.iter().map(|t| sign(c, *t)).collect();
        let mut own = have.clone();
        let mut worths: HashMap<usize, Vec<f64>> = HashMap::new();
        let worth = |c: &mut Ctx, t: RawTurn, b: RawTurn| {
            let st = play(t, b);
            let v = if st.result.is_some() { 0.0 } else if r == 2 { one_tick(c, &st).unwrap().v } else { value(c, &st, r - 1) };
            lead(&st, seat) as f64 + if seat == c.x { v } else { -v }
        };
        for m in &bodies {
            let tiles = (0..e.map.w * e.map.h).map(|i| [i % e.map.w, i / e.map.w]);
            let shots = [gun, ice].into_iter().flatten().filter(|_| m.attack == AttackIn::None).flat_map(|g| tiles.clone().map(move |p| m.with_attack(g as u8, p)));
            for t in std::iter::once(*m).chain(shots) {
                n[0] += 1;
                if !own.insert(sign(c, t)) {
                    continue;
                }
                n[1] += 1;
                n[2] += 1;
                // (from 3 ticks on the worths take long: some of them, and against the other's
                // moves without its shots)
                if r > 2 {
                    let mut h = Hsh(n[2] as u64, 1);
                    h.add(s.tick as i64);
                    if h.out() as u64 % 16 != 0 {
                        continue;
                    }
                    other.clone_from(&bodies);
                }
                let mine: Vec<f64> = other.iter().map(|b| worth(c, t, *b)).collect();
                let (mut near, mut by) = (f64::INFINITY, None);
                // (the same move first)
                let mut order: Vec<usize> = (0..list.len()).collect();
                order.sort_by_key(|i| (list[*i].mv != t.mv || list[*i].dash != t.dash) as u8);
                for i in order {
                    let w = worths.entry(i).or_insert_with(|| other.iter().map(|b| worth(c, list[i], *b)).collect());
                    let gap = mine.iter().zip(w.iter()).map(|(a, b)| a - b).enumerate().fold((0, 0.0), |m, k| if k.1 > m.1 { k } else { m });
                    if gap.1 < near {
                        near = gap.1;
                        by = Some((list[i], other[gap.0], mine[gap.0], w[gap.0]));
                    }
                    if near <= 1e-6 {
                        break;
                    }
                }
                if near > 1e-6 {
                    n[3] += 1;
                    let tell = |t: &RawTurn| marshal::session::turn_json(s.tick, t, e);
                    let (l, o, a, b) = by.unwrap();
                    bad.push(format!("fighter {} {}: {a:.2} hp, and the nearest turn on the list, {}, {b:.2} hp against {}", seat + 1, tell(&t), tell(&l), tell(&o)));
                }
            }
        }
        n[1] += have.len();
    }
    (n, bad)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--selftest") {
        // rock, paper, scissors: worth 0, thirds; and a game with a plain answer
        let (v, x, y) = lp_game(&[0.0, -1.0, 1.0, 1.0, 0.0, -1.0, -1.0, 1.0, 0.0], 3, 3);
        println!("rps: {v:.6} {x:?} {y:?}");
        let (v, x, y) = lp_game(&[3.0, -1.0, -2.0, 4.0], 2, 2);
        println!("2x2 (worth 1.0, x .6 .4, y .5 .5): {v:.6} {x:?} {y:?}");
        let (v, x, y) = lp_game(&[1.0, 2.0, 0.0, 3.0, 1.0, 5.0], 2, 3);
        println!("2x3 (plain answer, worth 1): {v:.6} {x:?} {y:?}");
        return;
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    // --lptest FILE: lines "MATRIX {nr, nc, m}" solved again, with what the answer really holds
    if let Some(path) = opt("--lptest") {
        for l in std::fs::read_to_string(&path).expect("cannot read --lptest").lines() {
            let Some(rest) = l.strip_prefix("MATRIX ") else { continue };
            let Ok(j) = serde_json::from_str::<serde_json::Value>(rest) else { continue };
            let (nr, nc) = (j["nr"].as_u64().unwrap() as usize, j["nc"].as_u64().unwrap() as usize);
            let m: Vec<f64> = j["m"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            let (v, x, y) = lp_game(&m, nr, nc);
            let (lo, hi) = holds_between(&m, nr, nc, &x, &y);
            println!("{nr} x {nc}: worth {v:.6}, our mix holds {lo:.6}, their mix gives at most {hi:.6}, turns {} {}", x.iter().filter(|p| **p > 1e-9).count(), y.iter().filter(|p| **p > 1e-9).count());
            for (bland, nudge) in [(false, false), (true, false), (false, true), (true, true)] {
                let t0 = Instant::now();
                let (v, x, y) = simplex(&m, nr, nc, bland, nudge);
                let (lo, hi) = holds_between(&m, nr, nc, &x, &y);
                println!("    bland {bland} nudge {nudge}: worth {v:.6}, gap {:.2e}, {:.1} ms", hi - lo, t0.elapsed().as_secs_f64() * 1e3);
            }
        }
        return;
    }
    let num = |name: &str, d: f64| opt(name).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    // --count-prints D --list FILES.txt [--threads T] [--maxdist 6]: no solving. Every tick of
    // every game is given the store's fingerprint D ticks deep, and the different ones are
    // counted (see `count_prints`).
    if let Some(d) = opt("--count-prints").and_then(|v| v.parse::<u32>().ok()) {
        count_prints(&opt("--list").expect("--list FILES.txt"), d, num("--threads", 1.0) as usize, num("--maxdist", 6.0) as i32);
        return;
    }
    // --lines W: how many lines `Lines` tells apart with offsets up to W, at 1 to 4 ticks
    if let Some(w) = opt("--lines").and_then(|v| v.parse::<i32>().ok()) {
        let game = std::fs::read_to_string(opt("--list").expect("--list GAME.jsonl")).unwrap();
        let g = parse_replay(&game).expect("a replay");
        let gun = g.engine.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
        println!("offsets up to {w}: lines at 1 to 4 ticks {:?}", (1..=4).map(|r| Lines::new(&g.engine, gun, r, w).first.len()).collect::<Vec<_>>());
        return;
    }
    let list = opt("--list").expect("--list FILES.txt");
    let ticks_path = opt("--ticks").unwrap_or_default();
    let vs = opt("--vs");
    let out_path = opt("--out").expect("--out OUT.jsonl");
    let max = num("--max", 15.0) as u32;
    let list_checks = num("--list-check", 0.0) as u64;
    // --merge-check 1 with --list-check N: on those positions every pair of turns that `Fold`
    // answers from another is played, and held against that other (`merge_check`)
    let merge_checks = num("--merge-check", 0.0) > 0.0;
    let budget = num("--budget", 100.0);
    let dies = num("--dies", max as f64) as u32;
    KILL.store(num("--win", 130.0) as i32, std::sync::atomic::Ordering::Relaxed);
    // --growth N: a depth is not begun when N times what the one before it took is more than the
    // time left (each takes 8 to 10 times the last)
    let growth = num("--growth", 0.0);
    let max_entries = num("--entries", 6_000_000.0) as usize;
    let threads = num("--threads", 1.0) as usize;
    let maxdist = num("--maxdist", 99.0) as i32;
    let limit = num("--limit", 1e9) as usize;
    let check = num("--check", 0.0) as u32;
    let full = opt("--mode").map(|m| m == "full").unwrap_or(false);
    let (merge, waste) = (num("--merge", 1.0) > 0.0, num("--waste", 1.0) > 0.0);
    let (bound, plain) = (num("--bound", 0.0) > 0.0, num("--plain", 0.0) > 0.0);
    let vary_depth = num("--vary", 0.0) as u32;
    let vary_small = opt("--vary-set").map(|v| v == "small").unwrap_or(false);
    // --store PATH: every solved situation at least --store-min ticks deep goes into the store.
    // --lookup D with --store: nothing is added; each position is looked up (deepest answer of
    // at most D ticks), solved afresh to that depth, and the stored answer is checked against it.
    let store_min = num("--store-min", 2.0) as u32;
    let lookup = num("--lookup", 0.0) as u32;
    // fingerprint -> the first situation that had it and its worth: when a different situation
    // comes with the same fingerprint, its worth is compared (same, other, sum of the gaps)
    let pairs_full = args.iter().any(|a| a == "--pairs-full");
    let first: std::sync::Mutex<HashMap<u128, (u128, f32, Digest, Option<Box<State>>)>> = std::sync::Mutex::new(HashMap::new());
    let agree = std::sync::Mutex::new((0u64, 0u64, 0f64, 0f64, 0u64, 0u64));
    // --stack 1 (default): a situation the store already has is not solved again.
    let stack = num("--stack", 1.0) > 0.0;
    // --one-tick 1 (default): the last tick of every solve is looked up in a table of one-tick
    // games all threads share (`marshal::onetick`), 1 << --one-bits games of 32 bytes. Not with
    // --mode full or --plain (they are the check), nor when one-tick answers go into the store.
    // --one-check 1: every one-tick game worked out is also played pair by pair.
    let one_on = num("--one-tick", 1.0) > 0.0 && !full && !plain && (opt("--store").is_none() || store_min > 1);
    let games = Cache::new_ones(if one_on { num("--one-bits", 22.0) as u32 } else { 0 });
    // --near-bits N: 1 << N worths and as many bounds of situations two or more ticks from the
    // end, shared by all threads, 32 bytes each (0: every solve keeps its own)
    let near_bits = if one_on { num("--near-bits", 21.0) as u32 } else { 0 };
    let (worths, bounds) = (Cache::new(near_bits), Cache::new(near_bits));
    let near = (near_bits > 0).then_some(Near { worths: &worths, bounds: &bounds });
    ONE_CHECK.store(num("--one-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // --fold 1: inside one solve too, situations with one fingerprint are solved once.
    let fold = num("--fold", 0.0) > 0.0;
    // --all-ticks STEP: no --ticks file; every STEP-th tick of each game in --list where the
    // fighters are within --maxdist is solved, the game's last tick first (so a solve finds the
    // ticks after it already in the store).
    let all_ticks = num("--all-ticks", 0.0) as i32;
    // --store-merge N: the store writes its new records to disk each time N have gathered
    // (0: all at the end, into one file). --store-cap N: the run ends once it holds N records.
    let store_merge = num("--store-merge", 0.0) as usize;
    let store_cap = num("--store-cap", 0.0) as usize;
    // --pairs 0: the table of every fingerprint's first situation is not kept in memory (it
    // grows with the store); worths are then compared with the store's own records only.
    let pairs = num("--pairs", if all_ticks > 0 { 0.0 } else { 1.0 }) > 0.0;
    let append = num("--append", 0.0) > 0.0;
    // --grade N: for one tick in N also what the turns both fighters really played give up against best play over
    // --max ticks (`gives_up`), in a row of its own.
    FOLD_CHECK.store(num("--fold-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    SLABS.store(num("--slabs", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    WHYS.store(num("--whys", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    WHYS_KEPT.store(num("--whys-kept", 400000.0) as usize, std::sync::atomic::Ordering::Relaxed);
    let with_ties = num("--ties", 0.0) > 0.0;
    let tie_check = num("--ties", 0.0) > 1.0;
    let within: Vec<f64> = opt("--within").map(|l| l.split(',').map(|v| v.parse().expect("--within")).collect()).unwrap_or_default();
    let margins: Vec<f64> = std::iter::once(0.0).chain(within.iter().copied()).collect();
    assert!(margins.windows(2).all(|w| w[0] < w[1]), "--within: from the least on");
    // --lists R: every line also gets the whole situation and all turns of both for R ticks
    let lists = num("--lists", 0.0) as u32;
    ORDER.store(num("--order", 5.0) as u32, std::sync::atomic::Ordering::Relaxed);
    LEAST.store(num("--least", 35.0) as u32, std::sync::atomic::Ordering::Relaxed);
    FIRST.store(match num("--first", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    LAZY.store(match num("--lazy", 3.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    MORE.store(num("--more", 3.0) as u32, std::sync::atomic::Ordering::Relaxed);
    HOLDS.store(num("--holds", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    VOLLEYS.store(match num("--volleys", 6.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    VOLLEYS_BOUND.store(match num("--volleys-bound", 6.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    SEED.store(num("--seed", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    ALSO.store(num("--also", 3.0) as usize, std::sync::atomic::Ordering::Relaxed);
    WIDE.store(num("--wide", 2.0) as i32, std::sync::atomic::Ordering::Relaxed);
    OFTEN.store(num("--often", 60.0) as u32, std::sync::atomic::Ordering::Relaxed);
    SMALLEST.store(num("--smallest", 2.0) as usize, std::sync::atomic::Ordering::Relaxed);
    SWEEP.store(num("--sweep", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    GUESS.store(match num("--guess", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    SEEMS.store(match num("--seems", 9.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    BY_TURNS.store(match num("--by-turns", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    LIMITS.store(num("--limits", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    AGAIN.store(num("--again", 3.0) as usize, std::sync::atomic::Ordering::Relaxed);
    WHY_FROM.store(num("--why-from", 0.0) as i32, std::sync::atomic::Ordering::Relaxed);
    WHY_CHECK.store(num("--why-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    SLAB_CHECK.store(num("--slab-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    GROUPS.store(num("--groups", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    BEST.store(num("--best", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    let few_side = num("--few-side", 0.0) as usize;
    FEW[0].store(if few_side == 3 { 3 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
    FEW[1].store(num("--few-ring", 0.0) as i64 as usize, std::sync::atomic::Ordering::Relaxed);
    EVERY.store(num("--every", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    let grade = num("--grade", 0.0) as i32;
    let fighters_spec = opt("--fighters");
    let pads_spec = opt("--pads");
    // --gpu 1 (built with --features gpu): the move-pair tables are played on the GPU, one
    // pool shared by every thread (give more --threads than cores: a thread waits while the
    // GPU plays its table). --gpu-min N: tables of fewer pairs stay on the CPU. --gpu-batch N:
    // the most pairs in one GPU batch. --gpu-check N: the first N tables are played on the
    // CPU too and compared.
    let gpu_min = num("--gpu-min", 256.0) as usize;
    GPU_CHECK.store(num("--gpu-check", 0.0) as u64, std::sync::atomic::Ordering::Relaxed);
    #[cfg(feature = "gpu")]
    let pool = if num("--gpu", 0.0) > 0.0 {
        let p = victris_gpu::pool::Pool::start_deep(num("--gpu-tg", 64.0) as u32, num("--gpu-batch", 1_000_000.0) as usize, num("--gpu-depth", 2.0) as usize).expect("cannot open the GPU");
        eprintln!("gpu: {}", p.name);
        assert!(num("--win", 130.0) == 0.0, "the GPU counts hp only: --win 0");
        Some(p)
    } else {
        None
    };
    #[cfg(not(feature = "gpu"))]
    let pool: Option<()> = if num("--gpu", 0.0) > 0.0 { panic!("--gpu needs grow3 built with --features gpu") } else { None };
    // --feeders N (built with --features gpu): last ticks are worked out on the GPU. Each of the
    // --threads keeps up to --solves K positions going and turns to another while one waits;
    // N more threads gather what they all ask for and feed it to the GPU (`marshal::feed`).
    // --feeder-qos and --solver-qos: macOS's class of work for each (9: the slow cores only).
    // --feed-most, --feed-least, --feed-wait US: the most last ticks in a trip, and how long a
    // feeder waits for how many. --feed-check 1: every answer is worked out here too.
    #[cfg(feature = "gpu")]
    let plan = marshal::feed::Plan {
        solvers: threads,
        solves: num("--solves", 64.0).max(1.0) as usize,
        feeders: num("--feeders", 0.0) as usize,
        solver_qos: num("--solver-qos", 0.0) as u32,
        feeder_qos: num("--feeder-qos", 9.0) as u32,
        most: num("--feed-most", 4096.0).max(1.0) as usize,
        least: num("--feed-least", 1.0) as usize,
        wait: std::time::Duration::from_micros(num("--feed-wait", 200.0) as u64),
        stack: num("--stack-kb", 2048.0) as usize * 1024,
    };
    #[cfg(feature = "gpu")]
    BENCH.store(num("--feed-bench", 0.0) as usize, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "gpu"))]
    if num("--feeders", 0.0) > 0.0 {
        panic!("--feeders needs grow3 built with --features gpu");
    }
    FEED_CHECK.store(num("--feed-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // --parts P with --all-ticks: each game's ticks are cut in P runs that are taken one by one,
    // so that a short list still gives every thread (and every waiting solve) something to do.
    let parts_of = num("--parts", 1.0).max(1.0) as i32;
    let halt = std::sync::atomic::AtomicBool::new(false);
    let held_other = std::sync::atomic::AtomicU64::new(0);
    let shelf = opt("--store").map(|p| {
        let mut st = Store::open(std::path::Path::new(&p)).expect("cannot open --store");
        st.merge_at = store_merge;
        st.cap = store_cap;
        st.gather = true;
        std::sync::RwLock::new(st)
    });
    let mut wanted: HashMap<String, Vec<i32>> = HashMap::new();
    let mut order: Vec<(String, i32)> = Vec::new();
    // (a line of --ticks may end in seat0 or seat1: whose worth is asked for, whatever --vs says)
    let mut seats: HashMap<(String, i32), usize> = HashMap::new();
    let ticks_text = if all_ticks > 0 { String::new() } else { std::fs::read_to_string(&ticks_path).expect("cannot read --ticks (or give --all-ticks STEP)") };
    for l in ticks_text.lines() {
        let mut it = l.split_whitespace();
        if let (Some(g), Some(t)) = (it.next(), it.next().and_then(|t| t.parse().ok())) {
            wanted.entry(g.to_string()).or_default().push(t);
            order.push((g.to_string(), t));
            if let Some(x) = it.next().and_then(|x| ["seat0", "seat1"].iter().position(|n| *n == x)) {
                seats.insert((g.to_string(), t), x);
            }
        }
    }
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut jobs: Vec<(String, i32)> = Vec::new();
    for f in &files {
        let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if all_ticks > 0 {
            jobs.extend((0..parts_of).map(|k| (f.clone(), -1 - k)));
        } else if let Some(ts) = wanted.get(&stem) {
            for t in ts {
                jobs.push((f.clone(), *t));
            }
        }
    }
    // --ticks-order 1: the positions in the --ticks file's own order (longest first, say)
    if num("--ticks-order", 0.0) > 0.0 && all_ticks == 0 {
        let path_of: HashMap<String, String> = files.iter().map(|f| (std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), f.clone())).collect();
        jobs = order.iter().filter_map(|(g, t)| path_of.get(g).map(|p| (p.clone(), *t))).collect();
    }
    // --positions MAP=FILE,...: positions written out one a line instead ("state" as the engine
    // writes it, "us" the seat, "game"), every one of them, or those after --skip S, one in --each N
    let mut given: Vec<(&'static Engine, serde_json::Value)> = Vec::new();
    for one in opt("--positions").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
        let (map, file) = one.split_once('=').expect("--positions MAP=FILE");
        let e = kept_engine(&Engine::shipped(map));
        let text = std::fs::read_to_string(file).expect("cannot read --positions");
        given.extend(text.lines().skip(num("--skip", 0.0) as usize).step_by(num("--each", 1.0) as usize).map(|l| (e, serde_json::from_str(l).expect("a position"))));
    }
    if !given.is_empty() {
        jobs = (0..given.len()).map(|k| (String::new(), k as i32)).collect();
    }
    jobs.truncate(limit);
    let out = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&out_path).expect("cannot write --out"));
    // Who takes which position: everyone from the front of the list, but for the solvers of
    // `--beside`, which take from its back (the easy end, where the list is sorted so) and stop
    // after `--beside-budget` seconds; the GPU's solver goes on with what they stopped at. When
    // they have tried all there is, they take back what the GPU has not begun, for four times as
    // long as the last time.
    struct Queue {
        front: usize,
        back: usize,
        /// what they stopped at, and after how many seconds
        given: Vec<(usize, f64)>,
        /// workers of the GPU's solver that have not seen the list empty yet
        gpu: usize,
        /// solvers beside it that are at work
        beside: usize,
    }
    let queue = std::sync::Mutex::new(Queue { front: 0, back: jobs.len(), given: Vec::new(), gpu: 0, beside: 0 });
    // (one solver beside it at work on a position, however it ends)
    struct AtWork<'a>(&'a std::sync::Mutex<Queue>);
    impl Drop for AtWork<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap().beside -= 1;
        }
    }
    let beside_budget = num("--beside-budget", 1e9);
    let with_mills = num("--mills", 0.0) > 0.0;
    let begun = Instant::now();
    {
        #[cfg(feature = "gpu")]
        type Side<'a> = Wait<'a>;
        #[cfg(not(feature = "gpu"))]
        type Side<'a> = &'a ();
        let layers_keep = num("--layers", 0.0) as usize;
        if layers_keep > 0 {
            for (path, tick) in &jobs {
                let g = parse_replay(&std::fs::read_to_string(path).expect("a replay")).expect("a replay");
                let e = kept_engine(&g.engine);
                let mut s = e.new_match(g.seed);
                for t in g.ticks.iter().take_while(|t| t.tick < *tick as i64) {
                    e.step(&mut s, &t.turns);
                }
                // --layers-shots 0: the bodies alone, no gun ready in time and nothing in the air
                if num("--layers-shots", 1.0) == 0.0 {
                    s.n_projectiles = 0;
                    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap();
                    s.fighters.iter_mut().for_each(|f| f.cd_attack[gun] = 99);
                }
                let rows = layers(e, &s, max, layers_keep, threads);
                writeln!(out.lock().unwrap(), "{}", json!({"g": path, "t": tick, "dist": (s.fighters[0].pos[0] - s.fighters[1].pos[0]).abs().max((s.fighters[0].pos[1] - s.fighters[1].pos[1]).abs()), "rows": rows})).unwrap();
            }
            return;
        }
        let gathered = std::sync::Mutex::new(Vec::<(String, State, usize, &'static Engine)>::new());
        let work = |side: Option<Side>| {
            let (of_gpu, beside) = (with_mills && side.is_some(), with_mills && side.is_none());
            if of_gpu {
                queue.lock().unwrap().gpu += 1;
            }
            loop {
                let mut tried = beside_budget;
                let j = loop {
                    let mut q = queue.lock().unwrap();
                    let by_time = |a: &(usize, &(usize, f64)), b: &(usize, &(usize, f64))| a.1 .1.total_cmp(&b.1 .1);
                    let of_given = if of_gpu {
                        q.given.iter().enumerate().max_by(by_time).map(|g| g.0)
                    } else if beside && q.front == q.back {
                        q.given.iter().enumerate().min_by(by_time).map(|g| g.0)
                    } else {
                        None
                    };
                    let j = match of_given.map(|g| q.given.swap_remove(g)) {
                        Some((j, secs)) => {
                            tried = 4.0 * secs;
                            Some(j)
                        }
                        None if q.front == q.back => None,
                        None if beside => {
                            q.back -= 1;
                            Some(q.back)
                        }
                        None => {
                            q.front += 1;
                            Some(q.front - 1)
                        }
                    };
                    if j.is_none() && beside && q.beside > 0 && q.gpu > 0 {
                        // (another of them may still stop at one)
                        drop(q);
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        continue;
                    }
                    if j.is_none() && of_gpu {
                        q.gpu -= 1;
                    }
                    if j.is_some() && beside {
                        q.beside += 1;
                    }
                    break j;
                };
                let Some((path, tick)) = j.map(|j| &jobs[j]) else { break };
                let _at_work = beside.then(|| AtWork(&queue));
                let mut found: Vec<(State, [RawTurn; 2])> = Vec::new();
                let (e, x, stem, r) = if let Some((e, j)) = given.get(*tick as usize).filter(|_| path.is_empty()) {
                    found.push((state_of(e, &j["state"]), [RawTurn::IDLE; 2]));
                    (*e, j["us"].as_u64().unwrap() as usize, j["game"].as_str().unwrap_or("").to_string(), None)
                } else {
                    let Ok(text) = std::fs::read_to_string(path) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    if r.bots.len() < 2 {
                        continue;
                    }
                    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let seat = seats.get(&(stem.clone(), *tick)).copied();
                    let Some(x) = seat.or_else(|| (0..2).find(|&x| named(&vs, &r.bots[1 - x]))) else { continue };
                    (kept_engine(&r.engine), x, stem, Some(r))
                };
                #[cfg(feature = "gpu")]
                let link = pool.as_ref().and_then(|p| match p.world(e) {
                    Ok(world) => Some(GpuLink { pool: p, world, min: gpu_min }),
                    Err(why) => {
                        eprintln!("gpu: {stem} stays on the CPU: {why}");
                        None
                    }
                });
                #[cfg(not(feature = "gpu"))]
                let link: Option<GpuLink> = {
                    let _ = (&pool, gpu_min);
                    None
                };
                #[cfg(feature = "gpu")]
                let aside = side.map(|pause| Aside { pause, e });
                #[cfg(not(feature = "gpu"))]
                let aside: Option<Aside> = side.and(None);
                let rules = OneTick::new(e);
                let win = Window::new(e);
                let last = one_on.then_some(Last { rules: &rules, games: &games });
                let mut s = e.new_match(r.as_ref().map_or(0, |r| r.seed));
                let apart = |s: &State| {
                    let (pa, pb) = (s.fighters[x].pos, s.fighters[1 - x].pos);
                    (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs())
                };
                for t in r.iter().flat_map(|r| r.ticks.iter()) {
                    if s.result.is_some() {
                        break;
                    }
                    if all_ticks > 0 {
                        if s.tick % all_ticks == 0 && apart(&s) <= maxdist {
                            found.push((s, t.turns));
                        }
                    } else if s.tick == *tick {
                        found.push((s, t.turns));
                        break;
                    }
                    e.step(&mut s, &t.turns);
                }
                found.reverse();
                if all_ticks > 0 && parts_of > 1 {
                    let (k, n, p) = ((-1 - *tick) as usize, found.len(), parts_of as usize);
                    found = found[n * k / p..n * (k + 1) / p].to_vec();
                }
                // --state FILE: the first situation printed there (`State { .. }`, as a check that
                // fails prints it) in place of the game's own, on this game's map
                if let Some(p) = opt("--state") {
                    let text = std::fs::read_to_string(&p).expect("cannot read --state");
                    found = vec![(printed(&text, s), [RawTurn::IDLE; 2])];
                }
                // --fighters "x,y,hp,cd_move,cd_dash,a0,a1,a2,a3,power;x,y,..." [| more]: for
                // looking into one situation: the position is solved once per spec with both
                // fighters set so (idle, nothing in the air; power = ticks left or -1)
                if let (Some(spec), Some((base, real))) = (&fighters_spec, found.first().copied()) {
                    found.clear();
                    for one in spec.split('|') {
                        let mut s = base;
                        s.n_projectiles = 0;
                        s.n_areas = 0;
                        // --pads "1,0,1,1": which pads are there (in the map's order)
                        if let Some(p) = &pads_spec {
                            for (i, v) in p.split(',').enumerate() {
                                if i < s.pads.len() {
                                    s.pads[i].available = v.trim() == "1";
                                    s.pads[i].respawn_tick = if v.trim() == "1" { 0 } else { s.tick + 500 };
                                }
                            }
                        }
                        for (i, f) in one.split(';').enumerate().take(2) {
                            let v: Vec<i32> = f.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                            if v.len() < 10 {
                                continue;
                            }
                            let g = &mut s.fighters[i];
                            g.pos = [v[0], v[1]];
                            g.hp = v[2];
                            g.state = victris_engine::state::FState::Idle;
                            g.state_end = 0;
                            g.cd_move = v[3];
                            g.cd_dash = v[4];
                            g.cd_attack = [v[5], v[6], v[7], v[8]];
                            g.power_until = if v[9] < 0 { victris_engine::state::NO_BUFF } else { s.tick + v[9] };
                        }
                        found.push((s, real));
                    }
                }
                for (mut start, both) in found {
                // --disarm N: the fighter the worth is for (1), the other (2), as if it had no gun,
                // no frost and nothing in the air: with 1 no more than the true worth, with 2 no less
                let bare = num("--disarm", 0.0) as usize;
                if few_side == 1 || few_side == 2 {
                    FEW[0].store(if few_side == 1 { x } else { 1 - x }, std::sync::atomic::Ordering::Relaxed);
                }
                if bare > 0 {
                    let i = if bare == 1 { x } else { 1 - x };
                    for (n, a) in e.rules.attacks.iter().enumerate() {
                        if !matches!(a.kind, AttackKind::Burst { .. }) {
                            start.fighters[i].cd_attack[n] = 99;
                        }
                    }
                    let mut n = 0;
                    for j in 0..start.n_projectiles as usize {
                        if start.projectiles[j].owner as usize != i {
                            start.projectiles[n] = start.projectiles[j];
                            n += 1;
                        }
                    }
                    start.n_projectiles = n as u8;
                    let mut n = 0;
                    for j in 0..start.n_areas as usize {
                        if start.areas[j].owner as usize != i {
                            start.areas[n] = start.areas[j];
                            n += 1;
                        }
                    }
                    start.n_areas = n as u8;
                }
                let real = both[x];
                if halt.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let dist = apart(&start);
                if dist > maxdist {
                    continue;
                }
                if let (Some(shelf), true) = (&shelf, lookup > 0) {
                    let hit = (1..=lookup).rev().find_map(|d| {
                        let (k, sym) = win.key(&start, x, d);
                        shelf.read().unwrap().get(k).map(|a| (a, sym))
                    });
                    let mut line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "found": 0 });
                    if let Some((a, sym)) = hit {
                        let d = a.depth as u32;
                        let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: None, kill: Default::default(), near: None, depth: 0 };
                        let v = value(&mut c, &start, d);
                        let mix = a.mix(start.fighters[x].pos, sym);
                        let held = if c.stop { None } else { holds(&mut c, &start, d, &mix) };
                        let now: Vec<(RawTurn, f32)> = c.memo.get(&key(&start, d)).map(|n| n.xs.clone()).unwrap_or_default();
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), (k.1 * 1000.0).round() / 1000.0])).collect::<Vec<_>>();
                        line["found"] = json!(d);
                        line["stopped"] = json!(c.stop);
                        line["stored_worth"] = json!(a.worth);
                        line["worth"] = json!((v * 1000.0).round() / 1000.0);
                        line["legal"] = json!(held.is_some());
                        line["loss"] = json!(held.map(|h| ((v - h) * 1000.0).round() / 1000.0));
                        line["cut"] = json!(a.cut);
                        line["stored"] = json!(show(&mix));
                        line["solved"] = json!(show(&now));
                        line["secs"] = json!(c.t0.elapsed().as_secs_f64());
                    }
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                    continue;
                }
                if vary_depth > 0 {
                    let found = vary(e, x, &start, vary_depth, budget, max_entries, vary_small);
                    let line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "shots": start.n_projectiles, "areas": start.n_areas, "vary": found });
                    let mut f = out.lock().unwrap();
                    let _ = writeln!(f, "{line}");
                    let _ = f.flush();
                    continue;
                }
                if list_checks > 0 {
                    // one position in N, the timers of every second one set ready
                    let mut h = Hsh(7, start.tick as u64);
                    stem.bytes().for_each(|b| h.add(b as i64));
                    let h = h.out() as u64;
                    if h % list_checks != 0 {
                        continue;
                    }
                    let mut s = start.clone();
                    if h >> 32 & 1 == 0 {
                        for (i, f) in s.fighters.iter_mut().enumerate() {
                            for (n, t) in std::iter::once(&mut f.cd_move).chain(std::iter::once(&mut f.cd_dash)).chain(f.cd_attack.iter_mut()).enumerate() {
                                if h >> (33 + 8 * i + n) & 1 == 0 {
                                    *t = 0;
                                }
                            }
                        }
                    }
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last, kill: Default::default(), near, depth: max };
                    if merge_checks {
                        for line in merge_check(&mut c, &s, max) {
                            eprintln!("{stem} tick {}: {line}", start.tick);
                        }
                        continue;
                    }
                    let (n, bad) = list_check(&mut c, &s, max);
                    assert!(!c.stop);
                    LISTED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    for (a, b) in LISTED[1..].iter().zip(n) {
                        a.fetch_add(b as u64, std::sync::atomic::Ordering::Relaxed);
                    }
                    for b in bad {
                        eprintln!("LIST LACKS: {stem} tick {}, {max} ticks, fighters {:?} {:?}: {b}", s.tick, s.fighters[0], s.fighters[1]);
                    }
                    continue;
                }
                let limit = std::cell::Cell::new(if beside { budget.min(tried) } else { budget });
                    if num("--wave", 0.0) > 0.0 {
                        gathered.lock().unwrap().push((stem.clone(), start.clone(), x, e));
                        continue;
                    }
                    if num("--waves", 0.0) > 0.0 {
                        let mut hints = HashMap::new();
                        let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last, kill: Default::default(), near: None, depth: max };
                        let mut rows = Vec::new();
                        for d in (num("--waves-from", 2.0) as u32)..=max {
                            let t0 = Instant::now();
                            let (lo, hi, n) = waves(&mut c, &start, d, &mut hints, num("--waves-eps", 0.001), num("--waves-most", 200.0) as u64, num("--waves-add", 2.0) as usize);
                            rows.push(json!({"d": d, "lo": lo, "hi": hi, "worth": (lo + hi) / 2.0, "waves": n.waves, "nodes": n.nodes[..=d as usize], "asked": n.asked[..=d as usize], "cells": n.cells, "lps": n.lps, "secs": t0.elapsed().as_secs_f64()}));
                            eprintln!("{stem} {} {}", start.tick, rows.last().unwrap());
                            if hi - lo > 0.01 || t0.elapsed().as_secs_f64() > budget {
                                break;
                            }
                        }
                        let _ = writeln!(out.lock().unwrap(), "{}", json!({"g": stem, "t": start.tick, "x": x, "dist": dist, "rows": rows}));
                        continue;
                    }
                let run = |full: bool, max: u32| -> Vec<serde_json::Value> {
                    let budget = limit.get();
                    let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: if shelf.is_some() && !full { Some(Vec::new()) } else { None }, keep_min: store_min, keep_states: pairs_full, shelf: if stack && !full { shelf.as_ref() } else { None }, store_hits: 0, fold: fold && !full, fresh: HashMap::new(), fold_hits: 0, gpu: link, aside, last, kill: Default::default(), near: if full { None } else { near }, depth: 0 };
                    let mut rows = Vec::new();
                    let ends = last;
                    let mut last = (0.0, Count::default());
                    let mut took = 0.0;
                    for d in 1..=max {
                        if growth > 0.0 && took * growth > budget - c.t0.elapsed().as_secs_f64() {
                            rows.push(json!({ "d": d, "put_off": true }));
                            break;
                        }
                        c.depth = d;
                        let v = value(&mut c, &start, d);
                        let now = c.t0.elapsed().as_secs_f64();
                        if c.stop {
                            rows.push(json!({ "d": d, "stopped": true, "secs": now - last.0, "nodes": c.n.nodes - last.1.nodes, "steps": c.n.steps - last.1.steps }));
                            break;
                        }
                        let n = &c.n;
                        let p = &last.1;
                        let nd = (n.nodes - p.nodes).max(1) as f64;
                        let node = c.memo.get(&key(&start, d));
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), (k.1 * 1000.0).round() / 1000.0])).collect::<Vec<_>>();
                        let played = node.map(|n| n.xs.iter().find(|k| k.0 == real).map(|k| k.1).unwrap_or(0.0));
                        rows.push(json!({
                            "d": d, "worth": (v * 1000.0).round() / 1000.0, "secs": now - last.0,
                            "nodes": n.nodes - p.nodes, "hits": n.hits - p.hits, "steps": n.steps - p.steps, "kids": n.kids - p.kids, "lps": n.lps - p.lps,
                            "rows": (n.rows - p.rows) as f64 / nd, "cols": (n.cols - p.cols) as f64 / nd,
                            "rows_merged": (n.rows_merged - p.rows_merged) as f64 / nd, "cols_merged": (n.cols_merged - p.cols_merged) as f64 / nd,
                            "rows_used": (n.rows_used - p.rows_used) as f64 / nd, "cols_used": (n.cols_used - p.cols_used) as f64 / nd,
                            "put_back": n.put_back - p.put_back, "idle": n.idle - p.idle, "entries": c.memo.len(), "cut": n.cut - p.cut, "tested": n.tested - p.tested, "plain": n.plain - p.plain, "pure_nodes": n.pure_nodes - p.pure_nodes, "shared": n.shared - p.shared, "store_hits": c.store_hits, "fold_hits": c.fold_hits, "gpu": n.gpu - p.gpu, "gpu_flagged": n.gpu_flagged - p.gpu_flagged, "gpu_unfit": n.gpu_unfit - p.gpu_unfit, "ones": n.ones - p.ones, "ones_new": n.ones_new - p.ones_new, "fed": n.fed - p.fed, "slabs": [n.quick - p.quick, n.slabs_new - p.slabs_new, n.duels - p.duels, n.needs - p.needs, n.slab_played - p.slab_played, n.alike - p.alike, n.topped - p.topped, n.limits - p.limits, n.limited - p.limited, n.plainly - p.plainly, n.guesses - p.guesses, n.guessed - p.guessed, n.swept - p.swept],
                            "ours": node.map(|n| show(&n.xs)), "theirs": node.map(|n| show(&n.ys)), "real_share": played,
                        }));
                        took = now - last.0;
                        last = (now, c.n.clone());
                        // --ties 1: at the deepest, for both every turn that is as good as the best
                        if with_ties && d == max && d > 2 && !full {
                            let t0 = Instant::now();
                            c.t0 = t0;
                            let found = near_best(&mut c, &start, d, v, &margins);
                            let secs = t0.elapsed().as_secs_f64();
                            c.stop = false;
                            if tie_check {
                                let mut l = Vec::new();
                                turns(e, &start, x, d, &mut l);
                                let (mut seen, mut n) = ([0u32; 4], 0u64);
                                if let Some(f) = &found[0] {
                                    // by turn: a margin it is said to stay within, and one it is
                                    // said to go over
                                    let at = |l: &[Vec<usize>], i: usize| l.iter().position(|l| l.contains(&i));
                                    for (i, t) in l.iter().enumerate() {
                                        n = n.wrapping_mul(6364136223846793005).wrapping_add(i as u64 + 11);
                                        let most = at(&f.sure, i).map(|m| margins[m]);
                                        let least = f.mixed.as_ref().and_then(|l| match at(l, i) {
                                            Some(m) => m.checked_sub(1).map(|m| margins[m]),
                                            None => margins.last().copied(),
                                        });
                                        let tie = most == Some(0.0);
                                        let marked = f.sure.last().map_or(0, |l| l.len()) as u64;
                                        if (n >> 40) % if most.is_some() { (marked / 8).max(1) } else { (l.len() as u64 / 8).max(1) } != 0 {
                                            continue;
                                        }
                                        c.t0 = Instant::now();
                                        // what it gets against their best mix, played out
                                        let mix = c.memo.get(&key(&start, d)).map(|n| n.ys.clone()).unwrap_or_default();
                                        let (mut gets, mut all) = (0.0, 0.0);
                                        for (y, w) in &mix {
                                            let st = step(&mut c, &start, *t, *y);
                                            gets += *w as f64 * ((lead(&st, x) - lead(&start, x)) as f64 + value(&mut c, &st, d - 1));
                                            all += *w as f64;
                                        }
                                        if let (Some(l), false) = (&f.mixed, c.stop || all < 0.999) {
                                            let least = margins.iter().position(|m| gets / all >= v - m - SAME);
                                            let edge = margins.iter().any(|m| (gets / all - v + m + SAME).abs() < 1e-4);
                                            NEARS[4].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                            if least != at(l, i) && !edge {
                                                eprintln!("TIE WRONG: {stem} tick {} turn {i} {t:?} gets {} of {v} against their mix, said to be within margin {:?}", start.tick, gets / all, at(l, i));
                                            }
                                        }
                                        if let Some(u) = gives_up(&mut c, &start, d, *t, v) {
                                            seen[tie as usize * 2 + (u.abs() * SHARE < 1e-4) as usize] += 1;
                                            if most.is_some_and(|m| (u - m) * SHARE > 1e-4) || least.is_some_and(|m| (m - u) * SHARE > 1e-4) {
                                                eprintln!("TIE WRONG: {stem} tick {} turn {i} {t:?} gives up {u}, said at most {most:?}, more than {least:?}", start.tick);
                                            }
                                            NEARS[most.is_some() as usize + 2 * least.is_some() as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                        }
                                        c.stop = false;
                                    }
                                }
                                eprintln!("TIES {stem} {}: not marked and gives something up {}, not marked and gives nothing up {}, marked and gives something up {}, marked and gives nothing up {}", start.tick, seen[0], seen[1], seen[2], seen[3]);
                            }
                            let [us, them] = &found;
                            let sure = |f: &Option<Close>| f.as_ref().map(|f| f.sure[1..].to_vec());
                            let mixed = |f: &Option<Close>| f.as_ref().and_then(|f| f.mixed.as_ref()).map(|l| l[1..].to_vec());
                            let mut row = json!({ "ties": d, "ours": us.as_ref().map(|f| &f.sure[0]), "theirs": them.as_ref().map(|f| &f.sure[0]), "ties_secs": secs });
                            if !within.is_empty() {
                                row["within"] = json!(within);
                                row["within_us"] = json!(sure(us));
                                row["within_them"] = json!(sure(them));
                                row["gives_us"] = json!(mixed(us));
                                row["gives_them"] = json!(mixed(them));
                            }
                            rows.push(row);
                        }
                        // --grade N: what the turns both really played give up, at the deepest
                        if grade > 0 && start.tick % grade == 0 && d == max && d > 1 && !full {
                            let us = gives_up(&mut c, &start, d, both[x], v);
                            let mut o = Ctx { e, win: &win, x: 1 - x, full, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: link, aside, last: ends, kill: Default::default(), near, depth: d };
                            let w = value(&mut o, &start, d);
                            let them = if o.stop { None } else { gives_up(&mut o, &start, d, both[1 - x], w) };
                            // a real turn that does better than the best one is a turn the lists lack
                            for (who, u, t) in [(x, us, both[x]), (1 - x, them, both[1 - x])] {
                                if u.is_some_and(|u| u < -0.05) {
                                    eprintln!("GRADE ALARM: {stem} tick {} fighter {}: {:?} beats the best turn by {:.3} hp", start.tick, who + 1, t, -u.unwrap() * SHARE);
                                }
                            }
                            rows.push(json!({ "grade": d, "us": us, "them": them, "their_worth": w, "sight": dist <= e.rules.sight_radius && e.map.has_line_of_sight(start.fighters[0].pos, start.fighters[1].pos), "their_turn": marshal::session::turn_json(start.tick, &both[1 - x], e) }));
                        }
                    }
                    // what was solved goes into the store (a solve cut short adds only what it finished)
                    if let (Some(shelf), Some(list)) = (&shelf, c.keep.take()) {
                        // first what the store already has (read while the other threads go
                        // on; its worth is compared), then the rest is added
                        let (mut held_same, mut held_diff) = (0u64, 0u64);
                        let lacks: Vec<bool> = {
                            let st = shelf.read().unwrap();
                            list.iter()
                                .map(|(k, a, _, dg, _)| match st.get(*k) {
                                    None => true,
                                    Some(b) => {
                                        if (b.worth - a.worth).abs() < 0.011 {
                                            held_same += 1;
                                        } else {
                                            held_diff += 1;
                                            if held_other.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
                                                eprintln!("{}", json!({ "held": format!("{k:032x}"), "worth": [b.worth, a.worth], "depth": a.depth, "g": stem, "now": digest_json(dg) }));
                                            }
                                        }
                                        false
                                    }
                                })
                                .collect()
                        };
                        let mut st = shelf.write().unwrap();
                        let (offered, mut added) = (list.len(), 0usize);
                        let (mut same, mut other) = (0u64, 0u64);
                        let mut seen = first.lock().unwrap();
                        let mut tally = agree.lock().unwrap();
                        let mut mine: HashMap<u128, f32> = HashMap::new();
                        for ((k, a, exact, dg, whole_state), lack) in list.iter().zip(&lacks) {
                            match mine.get(k) {
                                None => {
                                    mine.insert(*k, a.worth);
                                    if *lack && st.add(*k, a).expect("cannot write the store") {
                                        added += 1;
                                    }
                                }
                                Some(w) if !pairs => {
                                    if (w - a.worth).abs() < 0.011 {
                                        same += 1;
                                    } else {
                                        other += 1;
                                        tally.2 += (w - a.worth).abs() as f64;
                                        tally.3 = tally.3.max((w - a.worth).abs() as f64);
                                    }
                                }
                                _ => {}
                            }
                            if !pairs {
                                continue;
                            }
                            match seen.get(k) {
                                None => {
                                    seen.insert(*k, (*exact, a.worth, *dg, whole_state.clone()));
                                }
                                Some((e0, w0, d0, s0)) if e0 != exact => {
                                    let gap = (a.worth - w0).abs() as f64;
                                    if gap < 0.011 {
                                        same += 1;
                                    } else {
                                        other += 1;
                                        if let (Some(a0), Some(b0), true) = (s0, whole_state, tally.1 + other <= 6) {
                                            eprintln!("FIRST {:?}\nSECOND {:?}", a0, b0);
                                            for st in [&**a0, &**b0] {
                                                let x = dg[57] as usize;
                                                let (mut ours, mut theirs) = (Vec::new(), Vec::new());
                                                turns(e, st, x, 15, &mut ours);
                                                turns(e, st, 1 - x, 15, &mut theirs);
                                                let mut m = Vec::new();
                                                for o in &ours {
                                                    for t in &theirs {
                                                        let mut s1 = *st;
                                                        let mut pair = [RawTurn::IDLE; 2];
                                                        pair[x] = *o;
                                                        pair[1 - x] = *t;
                                                        e.step(&mut s1, &pair);
                                                        m.push((lead(&s1, x) - lead(st, x)) as f64);
                                                    }
                                                }
                                                let (v, _, _) = lp_game(&m, ours.len(), theirs.len());
                                                eprintln!("MATRIX {}", json!({ "nr": ours.len(), "nc": theirs.len(), "v": v, "m": m }));
                                            }
                                            // the same pair of turns played in both (carried over through the
                                            // fingerprint's mirror): where the tick's result differs
                                            let seat = dg[57] as usize;
                                            let (oa, ob) = (a0.fighters[seat].pos, b0.fighters[seat].pos);
                                            let (sa, sb) = (win.key(a0, seat, a.depth as u32).1, win.key(b0, seat, a.depth as u32).1);
                                            let over = |t: &RawTurn| store::pack(t, oa, sa).map(|w| store::unpack(w, ob, sb));
                                            let (mut l0, mut l1) = (Vec::new(), Vec::new());
                                            turns(e, a0, 0, 15, &mut l0);
                                            turns(e, a0, 1, 15, &mut l1);
                                            let (mut m0, mut m1) = (Vec::new(), Vec::new());
                                            turns(e, b0, 0, 15, &mut m0);
                                            turns(e, b0, 1, 15, &mut m1);
                                            let missing = l0.iter().filter(|t| over(t).map(|u| !m0.contains(&u)).unwrap_or(true)).count() + l1.iter().filter(|t| over(t).map(|u| !m1.contains(&u)).unwrap_or(true)).count();
                                            eprintln!("MIRROR {:?} {:?}: turns {} + {} v {} + {}, turns of the first with no twin in the second {}", sa, sb, l0.len(), l1.len(), m0.len(), m1.len(), missing);
                                            let mut shown = 0;
                                            for t0 in &l0 {
                                                for t1 in &l1 {
                                                    let (Some(u0), Some(u1)) = (over(t0), over(t1)) else { continue };
                                                    let (mut s1, mut s2) = (**a0, **b0);
                                                    e.step(&mut s1, &[*t0, *t1]);
                                                    e.step(&mut s2, &[u0, u1]);
                                                    let (ha, hb) = ([s1.fighters[0].hp, s1.fighters[1].hp], [s2.fighters[0].hp, s2.fighters[1].hp]);
                                                    if ha != hb && shown < 6 {
                                                        shown += 1;
                                                        eprintln!("DIFF {} | {} -> hp {:?} at {:?} {:?}; twin {} | {} -> hp {:?} at {:?} {:?}", marshal::session::turn_json(a0.tick, t0, e), marshal::session::turn_json(a0.tick, t1, e), ha, s1.fighters[0].pos, s1.fighters[1].pos, marshal::session::turn_json(a0.tick, &u0, e), marshal::session::turn_json(a0.tick, &u1, e), hb, s2.fighters[0].pos, s2.fighters[1].pos);
                                                    }
                                                }
                                            }
                                            // the same over two ticks when the first tick shows nothing
                                            if shown == 0 {
                                                'two: for t0 in &l0 {
                                                    for t1 in &l1 {
                                                        let (Some(u0), Some(u1)) = (over(t0), over(t1)) else { continue };
                                                        let (mut s1, mut s2) = (**a0, **b0);
                                                        e.step(&mut s1, &[*t0, *t1]);
                                                        e.step(&mut s2, &[u0, u1]);
                                                        let (mut n0, mut n1) = (Vec::new(), Vec::new());
                                                        turns(e, &s1, 0, 15, &mut n0);
                                                        turns(e, &s1, 1, 15, &mut n1);
                                                        for v0 in &n0 {
                                                            for v1 in &n1 {
                                                                let (Some(w0), Some(w1)) = (over(v0), over(v1)) else { continue };
                                                                let (mut a2, mut b2) = (s1, s2);
                                                                e.step(&mut a2, &[*v0, *v1]);
                                                                e.step(&mut b2, &[w0, w1]);
                                                                let (ha, hb) = ([a2.fighters[0].hp, a2.fighters[1].hp], [b2.fighters[0].hp, b2.fighters[1].hp]);
                                                                if ha != hb {
                                                                    shown += 1;
                                                                    let tj = |t: &RawTurn| marshal::session::turn_json(a0.tick, t, e);
                                                                    eprintln!("DIFF2 tick 1: {} | {} (twin {} | {}) -> at {:?} {:?} (twin {:?} {:?}), shots {:?} (twin {:?}); tick 2: {} | {} (twin {} | {}) -> hp {:?} at {:?} {:?}; twin hp {:?} at {:?} {:?}", tj(t0), tj(t1), tj(&u0), tj(&u1), s1.fighters[0].pos, s1.fighters[1].pos, s2.fighters[0].pos, s2.fighters[1].pos, s1.projectiles().iter().map(|p| (p.pos, p.exact_pos, p.target)).collect::<Vec<_>>(), s2.projectiles().iter().map(|p| (p.pos, p.exact_pos, p.target)).collect::<Vec<_>>(), tj(v0), tj(v1), tj(&w0), tj(&w1), ha, a2.fighters[0].pos, a2.fighters[1].pos, hb, b2.fighters[0].pos, b2.fighters[1].pos);
                                                                    if shown >= 8 {
                                                                        break 'two;
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if tally.1 + other <= 60 {
                                            eprintln!("{}", json!({ "pair": [digest_json(d0), digest_json(dg)], "worth": [w0, a.worth], "depth": a.depth, "g": stem }));
                                        }
                                        tally.2 += gap;
                                        tally.3 = tally.3.max(gap);
                                    }
                                }
                                _ => {}
                            }
                        }
                        st.log_out().expect("cannot write the store");
                        tally.0 += same;
                        tally.1 += other;
                        tally.4 += held_same;
                        tally.5 += held_diff;
                        if st.full() {
                            halt.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        rows.push(json!({ "store": { "offered": offered, "added": added, "size": st.len(), "files": st.files(), "same_worth": same, "other_worth": other, "held_same": held_same, "held_other": held_diff } }));
                    }
                    rows
                };
                let mut rows = run(full, max);
                if beside && tried < budget && rows.iter().any(|r| r["stopped"] == true) {
                    let mut q = queue.lock().unwrap();
                    if q.gpu > 0 {
                        q.given.push((j.unwrap_or(0), tried));
                        continue;
                    }
                    drop(q);
                    limit.set(budget);
                    rows = run(full, max);
                }
                let checked = if check > 0 && !full { Some(run(true, check)) } else { None };
                let line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "real_turn": marshal::session::turn_json(start.tick, &real, e), "rows": rows, "full": checked, "cpu": beside, "at": (begun.elapsed().as_secs_f64() * 10.0).round() / 10.0 });
                let mut line = line;
                line["kill"] = json!(KILL.load(std::sync::atomic::Ordering::Relaxed) != 0);
                line["dies_in"] = json!((1..=dies).find(|d| win.can_die(&start, *d)));
                if lists > 0 {
                    // all of the situation, and what there is to choose from
                    let mut state = String::new();
                    e.state_json(&start, &mut state);
                    line["state"] = serde_json::from_str(&state).expect("a state");
                    line["sight"] = json!(dist <= e.rules.sight_radius && e.map.has_line_of_sight(start.fighters[0].pos, start.fighters[1].pos));
                    line["turns"] = [x, 1 - x].map(|i| {
                        let mut l = Vec::new();
                        turns(e, &start, i, lists, &mut l);
                        // (short: move, dash, attack, target, null where there is none)
                        l.iter()
                            .map(|t| {
                                let t = marshal::session::turn_json(start.tick, t, e);
                                json!([t["move"], t["dash"], t["attack"]["name"], t["attack"]["target"]])
                            })
                            .collect::<Vec<_>>()
                    }).into();
                }
                // the text is made before the lock is taken and written in one go: formatted
                // straight into the file, a line held up every other thread
                let mut text = line.to_string();
                text.push('\n');
                let _ = out.lock().unwrap().write_all(text.as_bytes());
                }
            }
        };
        #[cfg(feature = "gpu")]
        let feeds = plan.feeders > 0;
        #[cfg(not(feature = "gpu"))]
        let feeds = false;
        // --mills N: N threads with the GPU's own solver, and --beside M that solve on the CPU
        // next to them, all on the same tables and the same store
        let mills = num("--mills", 0.0) as usize;
        if mills > 0 {
            #[cfg(not(feature = "gpu"))]
            panic!("--mills needs grow3 built with --features gpu");
            #[cfg(feature = "gpu")]
            {
                let p = marshal::mill::Plan {
                    threads: mills,
                    qos: num("--mill-qos", 9.0) as u32,
                    prove: num("--mill-prove", 0.0) != 0.0,
                    caps: num("--mill-caps", 1.0) != 0.0,
                    listers: num("--mill-listers", 2.0) as usize,
                    solves: num("--mill-solves", 8.0) as usize,
                    nodes: num("--mill-nodes", 6000.0) as usize,
                    trips: num("--mill-trips", 5.0) as usize,
                    most: num("--mill-most", 262144.0) as usize,
                    least: num("--mill-least", 65536.0) as usize,
                    misses: num("--mill-misses", 32768.0) as usize,
                    fold: num("--mill-fold", 1.0) > 0.0,
                    rounds: num("--mill-rounds", 4.0) as usize,
                    duos: num("--mill-duos", 8192.0) as usize,
                    trios: num("--mill-trios", 2048.0) as usize,
                    twos: num("--mill-twos", 1.0) > 0.0,
                    group: num("--mill-group", 8.0) as usize,
                    trust: num("--mill-trust", 1000.0),
                    first_asks: num("--mill-asks", 16.0) as usize,
                    first_paths: num("--mill-paths", 8.0) as usize,
                    tiles: num("--mill-tiles", 4.0) as u32,
                    sure: num("--mill-sure", 0.0) > 0.0,
                    holds: num("--mill-holds", 1.0) > 0.0,
                    depth: max,
                    roots: std::env::var("MILL_CELLS").is_ok(),
                    mem: num("--mill-mem", 3000.0) as usize * 1_000_000,
                    codes: num("--mill-codes", 256.0) as usize * 1_000_000,
                    slack: num("--mill-slack", 1e-7),
                    stack: plan.stack,
                };
                let one = |e: &'static Engine, s: &State, x: usize| {
                    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
                    turns(e, s, x, 1, &mut ours);
                    turns(e, s, 1 - x, 1, &mut theirs);
                    let t = OneTick::new(e).play(s, x, &mut ours, &mut theirs);
                    let (floor, ceiling) = t.bounds();
                    let v = if floor == ceiling {
                        floor as f64
                    } else {
                        let (m, rows, cols) = distinct(&t.gains(), ours.len(), theirs.len());
                        lp_game(&m, rows.len(), cols.len()).0
                    };
                    Worth { v, floor: [floor, -ceiling] }
                };
                let whole = |e: &'static Engine, s: &State, x: usize, r: u32| {
                    let (win, rules) = (Window::new(e), OneTick::new(e));
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: Some(Last { rules: &rules, games: &games }), kill: Default::default(), near, depth: r };
                    value(&mut c, s, r)
                };
                // (the same with nothing the GPU ever wrote)
                let own_games = Cache::new_ones(if num("--mill-check", 0.0) > 1.0 { 21 } else { 0 });
                let proof = |e: &'static Engine, s: &State, x: usize, r: u32| {
                    let (win, rules) = (Window::new(e), OneTick::new(e));
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: Some(Last { rules: &rules, games: &own_games }), kill: Default::default(), near: None, depth: r };
                    value(&mut c, s, r)
                };
                let groups = |e: &Engine, s: &State, i: usize, r: u32| sooner_is_better(e, s, i, r) && pads_near(e, s, i, r, PadKind::Health) == 0;
                // (--mill-lists 0: the lists as the CPU solver makes them, which takes far longer)
                let (quick, checked) = (num("--mill-lists", 1.0) > 0.0, num("--mill-check", 0.0) > 0.0);
                let took = [const { std::sync::Mutex::new(Vec::<[u32; 2]>::new()) }; 8];
                let lists = |e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>| {
                    if !quick {
                        return turns(e, s, seat, r, out);
                    }
                    let t0 = Instant::now();
                    grow3_lists::turns(e, s, seat, r, out);
                    if checked {
                        let (t1, mut same) = (Instant::now(), Vec::new());
                        turns(e, s, seat, r, &mut same);
                        took[r.min(7) as usize].lock().unwrap().push([(t1 - t0).as_nanos() as u32, t1.elapsed().as_nanos() as u32]);
                        let code = |l: &[RawTurn]| l.iter().map(|t| t.pack()).collect::<Vec<_>>();
                        assert!(code(out) == code(&same), "a list of turns made quickly is another: {r} ticks, seat {seat}, {:?}\n{:?}\n{:?}", s.fighters, code(out), code(&same));
                    }
                };
                let hooks = marshal::mill::Hooks { turns: &lists, twos: &twos, turns_key: &turns_key, groups: &groups, shot: &shot_worth, hit: &|e, s, i, r| hit_worth(e, s, i, r, max), calm: &|e, s, i, r| hit_worth(e, s, i, r, max).is_some() || pads_near(e, s, i, r, PadKind::Health) == 0, pads: &|e, s, i, r| pads_near(e, s, i, r, PadKind::Health), last: &one, whole: &whole, proof: (num("--mill-check", 0.0) > 1.0).then_some(&proof), lp: lp_game, ones: &games, near: &worths, check: num("--mill-check", 0.0) > 0.0 };
                assert!(one_on && near_bits > 0, "--mills needs --one-bits and --near-bits");
                let t0 = Instant::now();
                let r = std::thread::scope(|scope| {
                    for _ in 0..num("--beside", 0.0) as usize {
                        scope.spawn(|| {
                            marshal::feed::class_of_work(num("--beside-qos", 0.0) as u32);
                            work(None)
                        });
                    }
                    marshal::mill::run(&p, &hooks, &|pause| work(Some(Wait::Mill(pause)))).expect("the GPU's solver stopped")
                });
                let wall = t0.elapsed().as_secs_f64();
                for (k, ms, runs) in victris_gpu::last::by_kernel() {
                    eprintln!("{k:>14} {ms:9.1} ms {runs:6} runs");
                }
                let deep = json!({ "grouped": r.grouped, "kids": r.kids, "wants": r.wants, "rests": r.rests, "listers_s": r.listers_ms / 1e3, "feeder_s": r.worked_ms / 1e3, "taken_back": r.taken_back, "capped": r.capped, "passes": r.passes, "put_in": r.put_in, "idle": r.idle, "dropped": r.dropped, "held_mb": r.held >> 20, "gpu_mb": r.gpu_bytes >> 20 });
                if checked {
                    for (r, l) in took.iter().enumerate() {
                        let l = l.lock().unwrap();
                        if !l.is_empty() {
                            // (the last half of them: until then tables are made that both use)
                            let of = |k: usize| {
                                let mut v: Vec<u32> = l[l.len() / 2..].iter().map(|t| t[k]).collect();
                                v.sort();
                                format!("{:.1} us each (half of them under {:.1})", v.iter().map(|t| *t as f64).sum::<f64>() / v.len() as f64 / 1e3, v[v.len() / 2] as f64 / 1e3)
                            };
                            eprintln!("{} lists of turns for {r} ticks the same both ways, {} against {}", l.len(), of(0), of(1));
                        }
                    }
                }
                eprintln!("{}", json!({ "trios": { "cleared": [r.cleared, r.lists_gone], "lists_by_gpu": [r.lists_there, r.lists_hard, r.lists_checked], "worth": r.trios[0], "bound": r.trios[1], "hard": r.trios_hard, "there": r.trios_there / r.duo_trips.max(1), "born": r.born, "asks": r.trio_asks, "told": r.trio_told[0], "joined": r.trio_told[1], "looks": r.trio_looks, "cells": r.trio_cells, "kids": r.trio_kids, "needs": r.trio_needs, "no_slot": r.trio_waits[0], "no_page": r.trio_waits[1], "held": r.trio_held, "odd": r.trio_odd }, "tiles": { "settled": r.settled, "paths": r.paths, "few_lines": r.few_lines, "holds": r.holds, "led": [r.whys[0], r.whys[1], r.whys[2]], "trios": [r.whys[3], r.whys[4]] } }));
                eprintln!("{}", json!({ "mill": { "wall": wall, "gpu_busy": (r.lines_ms + r.ones_ms) / 1e3 / wall, "lines_ms": r.lines_ms, "ones_ms": r.ones_ms, "threads_busy": r.busy_ms / 1e3 / wall, "wait_ms": r.wait_ms, "start_ms": r.start_ms,
                    "trips": r.trips, "lines": r.lines, "cells": r.cells, "played": r.played, "left": r.left, "ones_lists": r.ones_lists, "led": r.led, "led_cells": r.led_cells, "longest": r.longest, "duos": r.duos, "duos_hard": r.duos_hard, "rounds": r.rounds, "duo_trips": r.duo_trips, "behind": r.behind, "duos_there": r.duos_there / r.duo_trips.max(1), "deep": deep, "helped": r.helped, "forgot": r.forgot, "cells_per_trip": r.cells / r.trips.max(1), "found": r.kinds[0], "no_game": r.kinds[1], "missing": r.kinds[2], "by_hand": r.kinds[3], "why": r.why, "no_room": r.kinds[4],
                    "positions": r.nodes, "games": r.games, "ones": r.ones, "ones_cpu": r.ones_cpu, "whole": r.whole, "lists": r.lists } }));
            }
        } else if feeds {
            #[cfg(feature = "gpu")]
            {
                let t0 = Instant::now();
                let r = marshal::feed::run(&plan, &|e, s, seat, l| turns(e, s, seat, 1, l), &|pause| work(Some(Wait::Feed(pause)))).expect("cannot open the GPU");
                let (t, wall) = (&r.trips, t0.elapsed().as_secs_f64());
                eprintln!("{}", json!({
                    "feed": { "wall": wall, "trips": t.trips, "games": t.games, "per_trip": t.games as f64 / t.trips.max(1) as f64, "pairs": t.pairs, "turns": t.turns, "sent_back": t.back,
                        "gpu_ms": t.gpu_ms, "gpu_busy": t.gpu_ms / 1e3 / wall, "pack_ms": t.pack_ms, "sides": t.sides, "sides_ms": t.sides_ms, "wait_ms": t.wait_ms, "feeders_idle_ms": r.feeders_idle_ms, "solvers_idle_ms": r.idle_ms, "taken_back": r.taken, "solves": r.solves }
                }));
            }
        } else {
            std::thread::scope(|scope| {
                for _ in 0..threads {
                    scope.spawn(|| work(None));
                }
            });
        }
        #[cfg(feature = "gpu")]
        if num("--wave", 0.0) > 0.0 {
            // --wave N: whole games on the GPU in waves (`mill::wave`), N positions together
            let all = std::mem::take(&mut *gathered.lock().unwrap());
            // (--mill-lists 0: the lists as the CPU solver makes them, which takes far longer)
            let (quick, checked, lists_made) = (num("--mill-lists", 1.0) > 0.0, std::env::var("WAVE_LISTS").is_ok(), std::sync::atomic::AtomicUsize::new(0));
            let size = num("--wave", 0.0) as usize;
            // (what each has to be worth, if no more than that is asked: "goal" beside a position of --positions, or WAVE_GOAL for all)
            let goal: Option<f32> = std::env::var("WAVE_GOAL").ok().map(|v| v.parse().unwrap());
            let mut goals = HashMap::new();
            for (_, j) in &given {
                if let Some(g) = j["goal"].as_f64() {
                    let k = (j["game"].as_str().unwrap_or("").to_string(), j["state"]["tick"].as_i64().unwrap(), j["us"].as_u64().unwrap() as usize);
                    assert!(goals.insert(k.clone(), g as f32).is_none_or(|v| v == g as f32), "two goals for one name: {k:?}");
                }
            }
            // (what was still open when there was no more room goes again, with the next, up to --wave-again times: then it is given up as it
            // stands, for the hard ones would gather and leave no room for the others. Where that settled none, fewer at a time)
            let goes = num("--wave-again", 1.0) as u32;
            // (--wave-stream F: the last depth goes on from solve to solve with all that is known (`Hints::stream`), and new ones come in as soon as
            // no more than that share of a batch is left, or the room is used up; --wave-keep: how much of the room what is known may take)
            let stream = num("--wave-stream", 0.0) as f32;
            let mut on = (stream > 0.0).then(|| marshal::mill::wave::Stream { share: num("--wave-keep", 0.5) as f32, ..Default::default() });
            let mut left: std::collections::VecDeque<_> = all.into_iter().map(|g| (g, (0, 0.0f32, 0u32, 0u32))).collect();
            // (--wave-ahead N, in a stream: the shorter searches of so many at once, and all of them begin from what those came to; else each batch
            // has its own, in waves with little in them. `chunk`: the number of the last ones, and of those a position was among)
            let ahead = if on.is_some() { num("--wave-ahead", 0.0) as usize } else { 0 };
            let mut chunk = 1u32;
            let shared = opt("--wave-shared");
            let mut hints = marshal::mill::wave::Hints::default();
            let mut size = size;
            // (in a stream: beside how often each has been tried there is how much of the room it seems to take. Hard ones rest on so much that few
            // of them fill it)
            let fill = num("--wave-fill", 0.4) as f32;
            let least = fill / size as f32;
            while !left.is_empty() {
                // (--wave-shared FILE: those whose names stand in it are somebody else's; the names of those drawn here go to FILE.gpu)
                if let Some(p) = &shared {
                    let theirs: std::collections::HashSet<String> = std::fs::read_to_string(p).unwrap_or_default().lines().map(|l| l.to_string()).collect();
                    left.retain(|g| g.1.0 > 0 || !theirs.contains(&g.0.0));
                    if left.is_empty() {
                        break;
                    }
                }
                let many = if on.is_some() { left.iter().scan(0.0, |w, g| { *w += g.1.1.max(least); Some(*w) }).take_while(|w| *w <= fill * 1.001).count().clamp(1, size) } else { size }.min(left.len());
                let short_ones = ahead > 0 && left.iter().take(many).any(|g| g.1.0 == 0 && g.1.2 != chunk);
                // (those that go on last)
                let (mut part, old): (Vec<_>, Vec<_>) = if short_ones {
                    chunk += 1;
                    (left.iter_mut().filter(|g| g.1.0 == 0).take(ahead).map(|g| { g.1.2 = chunk; g.clone() }).collect(), Vec::new())
                } else {
                    left.drain(..many).partition(|g| on.is_none() || g.1.0 == 0)
                };
                if let Some(p) = shared.as_ref().filter(|_| !short_ones) {
                    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{p}.gpu")).unwrap();
                    let _ = f.write_all(part.iter().map(|g| format!("{}\n", g.0.0)).collect::<String>().as_bytes());
                }
                let fresh = if ahead > 0 && !short_ones { 0 } else { part.len() };
                part.extend(old);
                let (part, seen): (Vec<_>, Vec<(u32, f32, u32, u32)>) = part.into_iter().unzip();
                let part = &part[..];
                let wins: Vec<Window> = part.iter().map(|g| Window::new(g.3)).collect();
                let rules: Vec<OneTick> = part.iter().map(|g| OneTick::new(g.3)).collect();
                let given: Vec<marshal::mill::wave::Given> = part.iter().zip(&wins).map(|(g, win)| marshal::mill::wave::Given { e: g.3, win, s: g.1.clone(), x: g.2, goal: goals.get(&(g.0.clone(), g.1.tick as i64, g.2)).copied().or(goal) }).collect();
                let ones = std::cell::RefCell::new(part.iter().zip(&wins).zip(&rules).map(|((g, win), rules)| Ctx { e: g.3, win, x: g.2, full: false, merge, waste, bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, aside: None, last: Some(Last { rules, games: &games }), kill: Default::default(), near: None, depth: 1 }).collect::<Vec<_>>());
                let last = |i: usize, s: &State| one_tick_chances(&mut ones.borrow_mut()[i], s).unwrap();
                let lists = |i: usize, s: &State, seat: usize, r: u32| {
                    let mut l = Vec::new();
                    if quick {
                        grow3_lists::turns(part[i].3, s, seat, r, &mut l);
                    } else {
                        turns(part[i].3, s, seat, r, &mut l);
                    }
                    // (WAVE_LISTS: each is made both ways)
                    if checked {
                        let mut same = Vec::new();
                        turns(part[i].3, s, seat, r, &mut same);
                        lists_made.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        assert!(l.iter().map(|t| t.pack()).eq(same.iter().map(|t| t.pack())), "a list of turns made quickly is another: {r} ticks, seat {seat}, {:?}", s.fighters);
                    }
                    l
                };
                let by = marshal::mill::wave::By { last: &last, turns: &lists, key: &|i, s, seat, r| list_key(part[i].3, s, seat, r), check: num("--wave-check", 0.0) > 0.0 };
                let m = |name: &str, v: f64| (num(name, v) * 1e6) as usize;
                let room = victris_gpu::wave::Room { nodes: m("--wave-nodes", 1.0), lasts: m("--wave-lasts", 1.0), plans: m("--wave-plans", 150.0), strips: m("--wave-strips", 0.5), asked: m("--wave-asked", 0.5), cells: m("--wave-cells", 8.0), misses: m("--wave-misses", 2.0), turns: m("--wave-turns", 20.0), todo: m("--wave-todo", 8.0), deep: max };
                eprintln!("room for the waves: {:.2} GB", room.bytes(max) as f64 / 1e9);
                // (--wave-from N: with so many ticks first, then one more at a time, each from what the last came to)
                // (--shelf FILE: what is known of positions already, and where all that is found out goes)
                let mut shelf = opt("--shelf").map(|p| marshal::mill::shelf::Shelf::open(&p).expect("the shelf"));
                if ahead == 0 {
                    hints = Default::default();
                }
                // (WAVE_AGAIN=N: the last depth N times more, each from what the one before came to: what the best of guesses would do)
                let again: u32 = std::env::var("WAVE_AGAIN").map_or(0, |v| v.parse().unwrap());
                for d in (num("--wave-from", max as f64) as u32).max(2)..=max + again {
                    if again > 0 {
                        std::env::set_var("WAVE_ROSY", if d > max { "7" } else { "1" });
                    }
                    let d = d.min(max);
                    let given = if d < max { &given[..fresh] } else { &given[..] };
                    if given.is_empty() || short_ones && d == max {
                        continue;
                    }
                    if let Some(on) = on.take_if(|_| d == max) {
                        hints.stream = Some(marshal::mill::wave::Stream { enough: if left.is_empty() { shared.is_some() as usize * part.len() / 50 } else { (stream * part.len() as f32) as usize }, thin: if left.is_empty() && shared.is_none() { 0.0 } else { num("--wave-thin", 0.0) as f32 }, hold: ahead > 0, ..on });
                    }
                    let solved = marshal::mill::wave::solve(given, d, num("--wave-eps", 0.004) as f32, num("--wave-most", 60.0) as u32, num("--wave-tries", 4.0) as u32, room, &by, &mut hints, shelf.as_mut());
                    let sound = hints.stream.as_ref().map(|s| s.sound);
                    let (goes_on, full) = hints.stream.as_ref().map_or((Vec::new(), 0.0), |s| (s.goes_on.clone(), s.full));
                    on = hints.stream.take().or(on);
                    match solved {
                        Ok((v, went)) => {
                            eprintln!("{d} ticks: {went:?}");
                            if std::env::var("VLAST_PROF").is_ok() {
                                eprintln!("  by kernel, so far: {}", victris_gpu::last::by_kernel().iter().map(|k| format!("{} {:.1} ms {} runs", k.0, k.1, k.2)).collect::<Vec<_>>().join(", "));
                            }
                            let mut f = out.lock().unwrap();
                            let near = num("--wave-eps", 0.004) as f32 * (1.0 + 0.8 * (d as f32 - 2.0)) + 1e-4;
                            // (only if that settled some: otherwise it would come to the same again)
                            let again = d == max && (went.told.full != 0 || sound == Some(true)) && {
                                let some = sound == Some(true) || v.iter().zip(given).any(|(v, g)| g.settled(v, near));
                                if !some && part.len() > 1 {
                                    size = part.len().div_ceil(2);
                                }
                                part.len() > 1 || sound == Some(true)
                            };
                            let (mut rest, mut aside) = (Vec::new(), Vec::new());
                            for (i, (((g, v), asked), &(tried, seems, of, begun))) in part.iter().zip(v).zip(given).zip(&seen).enumerate() {
                                // (there was no room for what it rests on: it begins anew, after the others)
                                if again && sound == Some(true) && !asked.settled(&v, near) && !goes_on[i] && begun < goes && !(shared.is_some() && left.is_empty()) {
                                    aside.push((g.clone(), (0, seems, of, begun + 1)));
                                    continue;
                                }
                                let last = shared.is_some() && left.is_empty();
                                // (a solve that ended so that others come in is no try, as long as some did)
                                let short = sound == Some(true) && went.short.is_none() && went.waves < 300 && !left.is_empty() && seen.iter().any(|s| s.0 == 0);
                                if again && !asked.settled(&v, near) && (tried < goes || short) && !last && (sound != Some(true) || goes_on[i]) {
                                    rest.push((g.clone(), (tried.max(1) + (!short && tried > 0) as u32, seems, of, begun)));
                                    continue;
                                }
                                if tried > 0 && d < max && on.is_none() {
                                    continue;
                                }
                                let _ = writeln!(f, "{}", json!({"g": g.0, "t": g.1.tick, "x": g.2, "d": d, "lo": v[0], "hi": v[1]}));
                            }
                            if !rest.is_empty() {
                                eprintln!("{} of {} go again", rest.len(), part.len());
                            }
                            if sound == Some(true) {
                                // (those that are set aside need as much each as those that are not, or more)
                                let each = full / rest.len().max(1) as f32;
                                rest.iter_mut().for_each(|g: &mut (_, (u32, f32, u32, u32))| g.1.1 = each);
                                aside.iter_mut().for_each(|g: &mut (_, (u32, f32, u32, u32))| g.1.1 = each.max(g.1.1));
                                if !aside.is_empty() {
                                    eprintln!("{} set aside, {:.3} of the room each", aside.len(), each);
                                }
                            }
                            rest.into_iter().rev().for_each(|g| left.push_front(g));
                            left.extend(aside);
                            // (then nothing is left of the shorter ones)
                            if went.told.full != 0 {
                                chunk += 1;
                            }
                        }
                        Err(why) => {
                            eprintln!("wave: {why}");
                            break;
                        }
                    }
                }
            }
        }
    }
    #[cfg(feature = "gpu")]
    if BENCH.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        feed_bench();
    }
    let _ = order;
    #[cfg(feature = "gpu")]
    if let Some(p) = &pool {
        let st = p.stats();
        eprintln!("gpu: {} pairs in {} tables, {} batches ({:.0} pairs a batch), {:.2} s on the GPU, {} pairs sent back to the CPU", st.pairs, st.jobs, st.batches, st.pairs as f64 / st.batches.max(1) as f64, st.gpu_ms / 1e3, st.flagged);
    }
    if GPU_CHECKED.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        eprintln!("gpu check: {} pairs played on both, {} differ", GPU_CHECKED.load(std::sync::atomic::Ordering::Relaxed), GPU_WRONG.load(std::sync::atomic::Ordering::Relaxed));
    }
    if merge_checks {
        let n: Vec<u64> = MERGED.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed)).collect();
        eprintln!("merges checked at {max} ticks: {} outcomes, {} pairs like one of them, {} unlike it but worth the same, {} WRONG", n[0], n[1], n[2], n[3]);
        return;
    }
    if list_checks > 0 {
        let n: Vec<u64> = LISTED.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed)).collect();
        eprintln!("lists checked at {max} ticks: {} positions, {} turns played, {} outcomes of their own, {} of them not on the list, {} that nothing on the list stands for", n[0], n[1], n[2], n[3], n[4]);
    }
    eprintln!("groups of shots ruled out, not ruled out, shots ruled out so, by ticks to go: {:?}", VOLLEYED.each_ref().map(|k| (3..10).map(|r| k[r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()));
    eprintln!("the same in the search for bounds: {:?}", VOLLEYED_BOUND.each_ref().map(|k| (3..10).map(|r| k[r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()));
    eprintln!("bounds taken from a position no better for the one held down, and searched, by ticks to go: {:?}", [0, 1].map(|k| (2..9).map(|r| BOUNDS_HELD[k][r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()));
    eprintln!("answered by a position no better for the one held down, by ticks to go: no more, more, searched, worths, searched: {:?}", HELD.each_ref().map(|k| (2..9).map(|r| k[r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()));
    if tie_check {
        eprintln!("turns checked with --ties 2: {} neither marked nor said to give up more than some margin, {} marked, {} said to give up more, {} both; {} played against the best mix", NEARS[0].load(std::sync::atomic::Ordering::Relaxed), NEARS[1].load(std::sync::atomic::Ordering::Relaxed), NEARS[2].load(std::sync::atomic::Ordering::Relaxed), NEARS[3].load(std::sync::atomic::Ordering::Relaxed), NEARS[4].load(std::sync::atomic::Ordering::Relaxed));
    }
    eprintln!("answers looked up with what they rest on, and without it, by ticks to go: bounds {:?}, worths {:?}", [0, 8].map(|k| (1..8).map(|r| TOLD[k + r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()), [16, 24].map(|k| (1..8).map(|r| TOLD[k + r].load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>()));
    if FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) || SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed) || WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("pairs answered by a fold and played too: {} same, {} not", FOLDED[0].load(std::sync::atomic::Ordering::Relaxed), FOLDED[1].load(std::sync::atomic::Ordering::Relaxed));
    }
    if ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        eprintln!("one-tick tables: {} pairs differ from the engine", ONE_WRONG.load(std::sync::atomic::Ordering::Relaxed));
    }
    eprintln!("games solved by the simplex {}, needed a second way {}, not right by any way {} (largest gap left {:.6} hp)", LP_COUNT[0].load(std::sync::atomic::Ordering::Relaxed), LP_COUNT[1].load(std::sync::atomic::Ordering::Relaxed), LP_COUNT[2].load(std::sync::atomic::Ordering::Relaxed), LP_WORST.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6);
    if let Some(shelf) = &shelf {
        let mut st = shelf.write().unwrap();
        if lookup == 0 {
            if store_merge > 0 { st.flush() } else { st.merge() }.expect("cannot write the store");
        }
        eprintln!("store: {} records in {} files{}", st.len(), st.files(), if st.full() { " (at its limit: the run ended there)" } else { "" });
        let t = agree.lock().unwrap();
        eprintln!("different situations with one fingerprint: same worth {}, other worth {} (mean gap {:.2} hp, largest {:.1})", t.0, t.1, if t.1 > 0 { t.2 / t.1 as f64 } else { 0.0 }, t.3);
        eprintln!("answers the store already had: same worth {}, other worth {}", t.4, t.5);
        eprintln!("turns in an answer: {:?}", MIX_SIZES.iter().map(|n| n.load(std::sync::atomic::Ordering::Relaxed)).collect::<Vec<_>>());
    }
}

