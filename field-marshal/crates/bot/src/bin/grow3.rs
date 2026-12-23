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
//! --volleys R, --volleys-bound R: with `R` ticks to go or more, in games and in the search for
//!   bounds, shots of a move are ruled out several at a time: with all of them in the air a
//!   fighter gets no less than with any one (`Kids::volleys`). 0 (default): never. It was a gain
//!   from 6 ticks on before what is shown for one shot settled the others in one go; since then
//!   it costs 4% (36 fights at 7 ticks, up to five times the work in one of them).
//! --limits 1 (default): to rule a left-out turn out it is first asked only whether the next
//!   situation is worth more than a limit to one side (`limit`), before it is solved in full.
//! --guess R, --first R, --lazy R: in what order a game is solved with `R` ticks to go or more
//!   (see there); the worths are the same.
//! --ties 1: also every turn that makes sure of the worth by itself, for both, as places in the
//!   turn list for that many ticks (2: some of them are checked with `gives_up`).
//!   --values 12: what the best turn with each move gives up against the other's best mix, up to that
//!     many hp: a line { "values": ticks solved, "ours", "theirs", "secs" } with 17 entries a side,
//!     waiting, the steps, the dashes (`shotmask::slot`): [ticks, hp, `RawTurn::pack`]; [ticks, hp]:
//!     that much or more; [ticks]: no such move in the list (it can't be made, or does what another
//!     does); null: no time. For laying what a shot costs (`shotmask::costs`) on an answer without it.
//!     A tick more costs several times as much, so they are worked out for --values-less 3 ticks less,
//!     then two, one, and all, for as long as --values-share 0.25 of the solve's time allows, and each
//!     move has the most ticks that were finished. --values-all 0: only turns with no attack or one
//!     of the best mixes' (faster), --values-check 1: against every turn played out
//!     (0 is told against the one best mix found: another best mix can punish the move. Above 0 the move is in no best mix.)
//!     --values-worst 1: the moves that give up 0 there are asked again, against a best mix that punishes them (`punished`): then 0
//!     means that a best mix uses the move, and above 0 is the least it gives up. The line gets "worst": true. On 27 positions at 5
//!     ticks it ruled out 189 moves instead of 161 and took five times as long for the values: not worth it for a fill.
//!   --within 1,2: with it, for each of these margins in hp, the turns that by themselves make
//!   sure of the worth less that much (`within_us`, `within_them`: a list for every margin), and
//!   those that get no less than that against the other's best mix (`gives_us`, `gives_them`). So
//!   a turn on the first list gives up no more than the margin, and one not on the second more.
//! --lists R: every line also gets the whole situation and all turns of both for R ticks (with
//!   --max 0 nothing is solved).
//! --memory MB: a position is given up, with the answers it has so far, when the program has grown
//!   by so much since it was begun (--entries counts the main tables only). 0 (default): no limit.
//! --next 1: with the deepest answer also the positions its first turns lead to, for both fighters:
//!   what a side makes sure of there and with which turn (`next_turns`); and `stands_on`: by tick
//!   the tiles where a shot would touch the plan of either side. --next-check N: one in N of those
//!   positions is solved again and held against what is written.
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
use marshal::endworth;
use marshal::onetick::{Slab, NO, Cache, OneTick, Worth};
use victris_engine::geom::P;
use victris_engine::map::{MapData, PadKind, MAX_PADS};
use marshal::store::{self, Answer, Store, Sym};
use marshal::window::{counts, loses, Window, KILL};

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
    let (ends, raw) = (endworth::on(), RAW_KEYS.load(std::sync::atomic::Ordering::Relaxed));
    let mut cds = [[0i16; NCD]; 2];
    for (i, f) in s.fighters.iter().enumerate() {
        let cd = |v: i32| v.clamp(0, ri) as i16;
        let until = |v: i32| (v - s.tick).clamp(-1, ri + 1);
        let power = if f.power_until == victris_engine::state::NO_BUFF { -2 } else if ends { f.power_until - s.tick } else { until(f.power_until) };
        for v in [f.pos[0], f.pos[1], f.hp, f.state as i32, until(f.state_end), f.ticks_outside, f.invulnerable as i32, f.alive as i32, power] {
            h.add(v as i64);
        }
        // (where the pads count at the end, a fighter that can step or dash soon after is
        // sooner at them)
        cds[i][0] = if ends { f.cd_move.max(0) as i16 } else { cd(f.cd_move) };
        cds[i][1] = if ends { f.cd_dash.clamp(0, ri + endworth::DASH_SOON) as i16 } else { cd(f.cd_dash) };
        if raw {
            cds[i] = [f.cd_move, f.cd_dash, f.cd_shout, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], 0, 0].map(|v| v as i16);
            continue;
        }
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
        h.add(if raw { p.respawn_tick as i64 } else if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(-1, ri + if ends { endworth::LATE } else { 2 }) as i64 });
    }
    (h.out(), cds)
}

/// --raw-keys 1: the situations of one solve are told apart by every timer as it is, whether it can
/// matter or not (a check, with --one-tick 0 and --merge 0)
static RAW_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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

/// Aims are offsets up to this from the tile a move should end on. (Far ones matter for a move that
/// can end on two tiles: some pairs of lines from the two only come with a target that far. More
/// than 123 does not fit where turns are kept.)
const REACH: i32 = 120;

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
    /// how many there are in `on`, and all of those
    n: usize,
    any: Tiles,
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
        let mut any = [0; 7];
        on.iter().for_each(|l| join(&mut any, l));
        let g = std::rc::Rc::new(Ground { on, steps, n, any });
        if k.len() >= room(16384) {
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
struct Shelf<K = Aim, H = Asis>(std::sync::RwLock<(HashMap<K, (u32, u32), std::hash::BuildHasherDefault<H>>, Vec<[i8; 2]>)>);

impl<K, H: Default> Default for Shelf<K, H> {
    fn default() -> Self {
        Shelf(Default::default())
    }
}

impl<K: Copy + Eq + std::hash::Hash, H: std::hash::Hasher + Default> Shelf<K, H> {
    fn get(&self, a: &K) -> Option<Vec<[i8; 2]>> {
        let q = self.0.read().unwrap();
        q.0.get(a).map(|(from, n)| q.1[*from as usize..(*from + *n) as usize].to_vec())
    }

    /// `v` for each of `all`; with `most` of them it starts again.
    fn put(&self, all: &[K], v: &[[i8; 2]], most: usize) {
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
    fn same(&self, a: K, like: &K) -> Option<Vec<[i8; 2]>> {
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
    let left = if alone(e, &a) { None } else { Some(leaves(e, &a, s, seat, mv)) };
    let one = ([a.from], [(a.from, a.from)]);
    let (ends, origins) = left.as_ref().map_or((&one.0[..], &one.1[..]), |l| (&l.0[..], &l.1[..]));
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
    let words = ground.n.div_ceil(64).max(1);
    // (the last word: from which of the tiles the move can end on it is no shot at all, being
    // aimed at that very tile, and the gun stays ready)
    let wide = words * origins.len() + 1;
    let fans: Vec<(usize, &Fan)> = origins.iter().map(|(end, o)| (ends.iter().position(|p| p == end).unwrap(), ways.from(*o))).collect();
    // for every line from each of the tiles a shot can leave from, the tiles it crosses as bits
    // (from every tile the other can be on to the lines that cross it), a digest of them and
    // how many they are: many aims are the same line
    let (tiles, lines) = ((e.map.w * e.map.h) as usize, ways.lines.first.len());
    // (that is all the list hangs on: on another part of the map, or with the other's timers
    // different, it is often the same)
    let blend = |h: (u64, u64), w: u64| ((h.0 ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29), (h.1.rotate_left(31) ^ w).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let mut h = blend((1, a.best as u64), some as *const Apart as u64);
    h = fans.iter().fold(blend(h, ways as *const Ways as u64), |h, (end, _)| blend(h, *end as u64));
    for (_, f) in &fans {
        // (which tile and tick it is changes nothing: a sum over them)
        let mut sum = (0u64, 0u64);
        for t in spots(&ground.any) {
            let told = &f.told[t * a.r as usize..(t + 1) * a.r as usize];
            for (l, _) in told.iter().zip(&ground.on).filter(|(l, on)| **l != 0 && on[t >> 6] >> (t & 63) & 1 != 0) {
                let v = (*l as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let v = (v ^ v >> 32).wrapping_mul(0xD6E8_FEB8_6659_FD93);
                sum.0 = sum.0.wrapping_add(v ^ v >> 32);
                sum.1 = sum.1.wrapping_add((v ^ v >> 29).wrapping_mul(0xC2B2_AE3D_27D4_EB4F).rotate_left(31));
            }
        }
        h = blend(blend(h, sum.0), sum.1);
    }
    let same = (h.0 as u128) << 64 | h.1 as u128;
    static LIKE: [std::sync::OnceLock<Shelf<u128, Asis128>>; 64] = [const { std::sync::OnceLock::new() }; 64];
    let like = LIKE[(h.1 >> 58) as usize].get_or_init(Default::default);
    let mine: Vec<Aim> = [Some(a), plain].into_iter().flatten().collect();
    let had = like.get(&same);
    if let (Some(v), false) = (&had, SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
        shelf.put(&mine, v, room(14_000));
        return v.clone();
    }
    let mut all = vec![0u64; fans.len() * lines * words];
    for ((_, fan), all) in fans.iter().zip(all.chunks_exact_mut(lines * words)) {
        let mut b = 0usize;
        for (k, on) in ground.on.iter().enumerate() {
            for t in spots(on) {
                let at = k * tiles + t;
                for line in &fan.by[fan.starts[at] as usize..fan.starts[at + 1] as usize] {
                    all[*line as usize * words + (b >> 6)] |= 1 << (b & 63);
                }
                b += 1;
            }
        }
    }
    let mix = |h: (u64, u64), w: (u64, u64)| ((h.0 ^ w.0).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29), (h.1.rotate_left(31) ^ w.1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let told: Vec<((u64, u64), u32)> = all.chunks_exact(words).map(|l| if l.iter().all(|w| *w == 0) { ((0, 0), 0) } else { (l.iter().fold((1, 2), |h, w| mix(h, (*w, *w))), l.iter().map(|w| w.count_ones()).sum()) }).collect();
    // for every aim kept: which one, how many tiles it crosses, and them as bits in `bits`
    let width = some.aims.len().min(224);
    let mut kept: Vec<(u32, u32)> = Vec::with_capacity(width);
    let mut bits: Vec<u64> = Vec::with_capacity(width * wide);
    let mut seen: std::collections::HashSet<u128, std::hash::BuildHasherDefault<Asis128>> = std::collections::HashSet::with_capacity_and_hasher(width, Default::default());
    for (i, of) in some.lines.chunks_exact(ends.len()).enumerate() {
        let (mut h, mut many, mut dry) = ((1u64, 2u64), 0, 0u64);
        for (z, (end, _)) in fans.iter().enumerate() {
            if of[*end] == NONE {
                dry |= 1 << end;
                h = mix(h, (0, 0));
                continue;
            }
            let (on, n) = told[z * lines + of[*end] as usize];
            many += n;
            h = mix(h, on);
        }
        // (without a hit it is the move alone, or worse)
        if many == 0 {
            continue;
        }
        h = mix(h, (dry, dry));
        if seen.insert((h.0 as u128) << 64 | h.1 as u128) {
            kept.push((i as u32, many + dry.count_ones()));
            for (z, (end, _)) in fans.iter().enumerate() {
                if of[*end] == NONE {
                    bits.extend(std::iter::repeat_n(0, words));
                } else {
                    let at = (z * lines + of[*end] as usize) * words;
                    bits.extend_from_slice(&all[at..at + words]);
                }
            }
            bits.push(dry);
        }
    }
    let mut order: Vec<usize> = (0..kept.len()).collect();
    if a.best {
        order.sort_by_key(|k| std::cmp::Reverse(kept[*k].1));
        let row = |k: usize| &bits[k * wide..(k + 1) * wide];
        // (all the words of a row in one: what is not in that is not in the row)
        let mut top: Vec<(u64, usize)> = Vec::with_capacity(order.len());
        for k in order {
            let one = row(k).iter().fold(0, |a, w| a | w);
            if !top.iter().any(|(all, t)| one & !all == 0 && row(*t).iter().zip(row(k)).all(|(t, k)| k & !t == 0)) {
                top.push((one, k));
            }
        }
        order = top.into_iter().map(|k| k.1).collect();
    }
    let v: Vec<[i8; 2]> = order.into_iter().map(|k| some.aims[kept[k].0 as usize]).collect();
    if let Some(had) = had {
        if FOLDED[(had != v) as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && had != v {
            eprintln!("SHOTS WRONG from another place, at tick {}: {}", s.tick, short_state(s));
        }
    }
    shelf.put(&mine, &v, room(14_000));
    like.put(&[same], &v, room(14_000));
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
    shelf.put(&[a], &v, room(100_000));
    v
}

/// Is the other too far to get in the way or next to the tile the move ends on?
fn alone(e: &Engine, a: &Aim) -> bool {
    let reach = if a.dash == 0 { e.rules.dash_distance } else { (a.step == 0) as i32 };
    let mut t = a.start;
    loop {
        if cheb(t, a.you) <= reach + 1 {
            return false;
        }
        if t == a.from {
            return true;
        }
        t = [t[0] + (a.from[0] - t[0]).signum(), t[1] + (a.from[1] - t[1]).signum()];
    }
}

/// Where the turn `mv` can end before any push (`from`, with the other out of its way, first),
/// and where a shot fired with it then leaves from: that tile, or where the other's repulsor puts
/// the shooter. Found by playing every move of the other with the engine.
fn leaves(e: &Engine, a: &Aim, s: &State, seat: usize, mv: RawTurn) -> std::rc::Rc<Leaves> {
    if alone(e, a) {
        return std::rc::Rc::new((vec![a.from], vec![(a.from, a.from)]));
    }
    // (it hangs on where both are and what the other can do in this one tick; kept by thread)
    thread_local!(static KEPT: std::cell::RefCell<ByAim<std::rc::Rc<Leaves>>> = Default::default());
    let a = Aim { step: a.step.min(1), dash: a.dash.min(1), burst: [0, a.burst[1].min(1)], r: 0, best: false, ..*a };
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if k.len() >= room(65536) {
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

/// The farthest fighter `i` can be from its tile after `r` ticks.
fn reach(e: &Engine, s: &State, i: usize, r: u32) -> i32 {
    let (f, r) = (&s.fighters[i], r as i32);
    let steps = if f.cd_move >= r { 0 } else { 1 + (r - 1 - f.cd_move.max(0)) / e.rules.move_cooldown.max(1) };
    let dash = if f.cd_dash < r { e.rules.dash_distance } else { 0 };
    let pushed = e.rules.attacks.iter().enumerate().any(|(n, a)| matches!(a.kind, AttackKind::Burst { .. }) && s.fighters[1 - i].cd_attack[n] < r);
    steps + dash + if pushed { push(e) } else { 0 }
}

/// How many pads of a kind fighter `i` can get to within `r` ticks that are stocked by then.
fn pads_near(e: &Engine, s: &State, i: usize, r: u32, kind: PadKind) -> i32 {
    if e.rules.pickups.is_none() {
        return 0;
    }
    let (f, far) = (&s.fighters[i], reach(e, s, i, r));
    let r = r as i32;
    e.map.pads.iter().zip(&s.pads).filter(|(p, q)| p.kind == kind && (q.available || q.respawn_tick <= s.tick + r) && (p.pos[0] - f.pos[0]).abs().max((p.pos[1] - f.pos[1]).abs()) <= far).count() as i32
}

/// What the end counts by the place of the fighters (`endworth::matters`) with `r` ticks to go.
fn places(e: &Engine, s: &State, r: u32) -> endworth::Counts {
    if endworth::on() { endworth::matters(e, s, r, [0, 1].map(|i| reach(e, s, i, r))) } else { Default::default() }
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

/// A fighter's turns, and each of them without its shot.
struct Listed {
    turns: Vec<RawTurn>,
    /// for each turn: which body, and the tile aimed at
    of: Vec<(u16, Option<P>)>,
    /// the turns without the shot
    bodies: Vec<RawTurn>,
    /// for each body: the same move without the repulsor or the ice
    bare: Vec<u16>,
    /// for each body the turn that is it and no shot, plus one (0: not on the list)
    alone: Vec<u16>,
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
        let mut alone = vec![0u16; bodies.len()];
        for (i, (b, aim)) in of.iter().enumerate().rev() {
            if aim.is_none() {
                alone[*b as usize] = i as u16 + 1;
            }
        }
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
        Listed { turns, of, bodies, bare, alone, arm, shots, ices, place }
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
        // (the shorter ones, near the end, are the many)
        if l.len() >= room([32768, 8192, 4096][(r as usize).clamp(1, 3) - 1]) {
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
        if l.len() >= room(32768) {
            l.clear();
        }
        say(l.entry(k).or_insert(make()))
    })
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
        if l.len() >= room(8192) {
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
pub fn lp_game(m: &[f64], nr: usize, nc: usize) -> (f64, Vec<f64>, Vec<f64>) {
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
    // (the simplex keeps a row for each of our turns: with more of ours than of theirs the game is
    // solved from the other side, in fewer and safer steps)
    let turned = nr > nc;
    let game: std::borrow::Cow<[f64]> = if turned { (0..nr * nc).map(|k| -m[(k % nr) * nc + k / nr]).collect::<Vec<_>>().into() } else { m.into() };
    let (rows, cols) = if turned { (nc, nr) } else { (nr, nc) };
    // (worths in hundredths of an hp with a kill at 130 hp: entries of 1 to 26,000, too wide for the limits in the
    // simplex. So that game is solved with entries from 1 to 2.)
    let least = game.iter().copied().fold(f64::INFINITY, f64::min);
    let wide = game.iter().copied().fold(f64::NEG_INFINITY, f64::max) - least;
    let small: Vec<f64> = game.iter().map(|v| (v - least) / wide).collect();
    for (way, (bland, nudge, small_way)) in [(false, false, false), (false, false, true), (true, false, true), (true, false, false), (false, true, true), (true, true, true)].into_iter().skip(endworth::on() as usize).enumerate() {
        let (v, x, y) = if small_way {
            let (v, x, y) = simplex(&small, rows, cols, bland, nudge);
            (v * wide + least, x, y)
        } else {
            simplex(&game, rows, cols, bland, nudge)
        };
        let (v, x, y) = if turned { (-v, y, x) } else { (v, x, y) };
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
    /// all that is settled on the way (`Settled`), for a bot that keeps what it works out
    met: Option<Vec<Settled>>,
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
    if spent(c) {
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
    step_on(c, &mut st, ours, theirs);
    st
}

// Situations no longer needed, by thread. Each is far larger than what else is kept of a pair of
// turns, and millions are made: they are written over instead of being given back and asked for.
thread_local!(static ROOM: std::cell::RefCell<Vec<std::rc::Rc<State>>> = const { std::cell::RefCell::new(Vec::new()) });

/// `s`, in a place of its own.
fn placed(s: &State) -> std::rc::Rc<State> {
    match ROOM.with(|l| l.borrow_mut().pop()) {
        Some(mut st) => {
            *std::rc::Rc::get_mut(&mut st).unwrap() = *s;
            st
        }
        None => std::rc::Rc::new(*s),
    }
}

/// Its place is free, unless it is used elsewhere.
fn unplaced(st: std::rc::Rc<State>) {
    if std::rc::Rc::strong_count(&st) == 1 {
        ROOM.with(|l| {
            let mut l = l.borrow_mut();
            if l.len() < 1024 {
                l.push(st);
            }
        });
    }
}

/// `step` where the situation stands.
fn step_on(c: &mut Ctx, st: &mut State, ours: RawTurn, theirs: RawTurn) {
    let mut pair = [RawTurn::IDLE; 2];
    pair[c.x] = ours;
    pair[1 - c.x] = theirs;
    c.e.step(st, &pair);
    stepped(c);
}

/// `--memory`: megabytes a position may take. 0: no limit.
static MEMORY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The least memory the program was seen to take since the last position was begun, in megabytes.
static MEMORY_BASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
/// The lists that are kept to be looked up again (`Shelf`, `slab_of`, and those of every thread) hold a
/// `1 << LESS`th of what they may: full, they come to about 2 GB, which a program that lives beside others does not have.
static LESS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn room(most: usize) -> usize {
    most >> LESS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The megabytes of memory this program takes now; 0 where the system does not say.
fn memory_now() -> u64 {
    let pages = std::fs::read_to_string("/proc/self/statm").ok().and_then(|v| v.split(' ').nth(1)?.parse::<u64>().ok());
    pages.unwrap_or(0) * 4096 >> 20
}

/// Is the time of this position used up, or its room? `--entries` counts the answers of the main
/// tables only. What the others hold (`Why`, `Hold`, limits) can come to more than that, which
/// `--memory` sees.
fn spent(c: &Ctx) -> bool {
    if c.t0.elapsed().as_secs_f64() > c.budget || c.memo.len() + c.pure[0].len() + c.pure[1].len() > c.max_entries {
        return true;
    }
    let most = MEMORY.load(std::sync::atomic::Ordering::Relaxed);
    if most == 0 {
        return false;
    }
    let now = memory_now();
    now > most + MEMORY_BASE.fetch_min(now, std::sync::atomic::Ordering::Relaxed).min(now)
}

/// A pair of turns more was played: every so often, is there time and room left?
#[inline]
fn stepped(c: &mut Ctx) {
    c.n.steps += 1;
    if c.n.steps & 0x3FFF == 0 && spent(c) {
        c.stop = true;
    }
}

const INF: i32 = 1_000_000;

/// What a solve settled on its way, over `r` ticks from `s`.
struct Settled {
    s: State,
    r: u8,
    kind: Kind,
    /// the fighter `v` is for
    a: u8,
    v: f64,
    /// by fighter: the turns that show it, with their odds
    mix: [Vec<(RawTurn, f32)>; 2],
    /// by fighter: where a shot of its own would matter (`Why::hit`), each as the tick times 512 and the tile's number. A fighter's are
    /// what "it gets no more than this" rests on.
    tiles: [Vec<u16>; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// `v` is the worth to `a` when both choose without seeing the other's turn
    Worth,
    /// `a` gets no more than `v`: the other's turns see to it
    AtMost,
    /// `a` cannot guarantee more than `v` when the other answers knowing its turns; no limit on what it is worth
    Floor,
}

/// Positions with fewer ticks to go are not handed over: two ticks are solved in a tenth of a millisecond, no longer than an answer
/// takes to be looked up on a disk, and are five in six of all.
static MET_LEAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(3);

/// Hands `Settled` over to a bot that keeps it. `mix`, by side: ours first; `why`, by side.
fn meet(c: &mut Ctx, s: &State, r: u32, (kind, a, v): (Kind, usize, f64), mix: [&[(RawTurn, f32)]; 2], why: [Option<&Why>; 2]) {
    let (x, checks) = (c.x, c.kill.checks || r < MET_LEAST.load(std::sync::atomic::Ordering::Relaxed));
    let Some(l) = c.met.as_mut().filter(|_| !checks) else { return };
    let tiles = |w: Option<&Why>| {
        let mut l = Vec::new();
        for (k, on) in w.iter().flat_map(|w| w.hit.iter().enumerate()) {
            for (i, word) in on.iter().enumerate() {
                let mut word = *word;
                while word != 0 {
                    l.push((k << 9 | i << 6 | word.trailing_zeros() as usize) as u16);
                    word &= word - 1;
                }
            }
        }
        l
    };
    let by = |z: usize| if x == 0 { z } else { 1 - z };
    l.push(Settled { s: *s, r: r as u8, kind, a: a as u8, v, mix: [0, 1].map(|f| mix[by(f)].to_vec()), tiles: [0, 1].map(|f| tiles(why[by(f)])) });
}

/// --deeper N: inside a solve a stored answer of up to `N` ticks serves where fewer are asked, the
/// deepest first (default 0: only one of just as many ticks, so that the store changes no worth).
/// Every line of a solve then no longer ends at the same tick.
static DEEPER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The store's record of `s` for `seat` solved `r` ticks deep (with --deeper: or deeper), and the
/// picture it was made in.
fn on_shelf(c: &mut Ctx, s: &State, seat: usize, r: u32) -> Option<(Answer, Sym)> {
    if r < c.keep_min {
        return None;
    }
    let st = c.shelf?.read().unwrap();
    // (the position to be solved itself is asked for tick by tick)
    let most = if r < c.depth { DEEPER.load(std::sync::atomic::Ordering::Relaxed).max(r) } else { r };
    for d in (r..=most).rev() {
        let (k, sym) = c.win.key(s, seat, d);
        if let Some(a) = st.get(k).filter(|a| a.depth as u32 == d && !a.cut) {
            c.store_hits += 1;
            return Some((a, sym));
        }
    }
    None
}

/// The store's answer for this situation solved `r` ticks deep, when it has one: nothing is solved
/// again. Our mix comes from our side's record, theirs from their side's (if stored).
fn stored(c: &mut Ctx, s: &State, r: u32) -> Option<Node> {
    if r < c.keep_min || (c.shelf.is_none() && !c.fold) {
        return None;
    }
    if c.fold {
        let (k, sym) = c.win.key(s, c.x, r);
        let (k2, sym2) = c.win.key(s, 1 - c.x, r);
        let ok = |a: &Answer| a.depth as u32 == r && !a.cut;
        if let Some(a) = c.fresh.get(&k).filter(|a| ok(a)) {
            let ys = c.fresh.get(&k2).filter(|b| ok(b)).map(|b| b.mix(s.fighters[1 - c.x].pos, sym2)).unwrap_or_default();
            c.fold_hits += 1;
            return Some(Node { v: a.worth as f64, xs: a.mix(s.fighters[c.x].pos, sym), ys });
        }
    }
    let (a, sym) = on_shelf(c, s, c.x, r)?;
    let ys = on_shelf(c, s, 1 - c.x, r).filter(|b| b.0.depth == a.depth).map(|(b, sym)| b.mix(s.fighters[1 - c.x].pos, sym)).unwrap_or_default();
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

/// The game of one tick from `s`, looked up, or worked out once. None when this solve does not
/// look its last tick up.
fn one_tick(c: &mut Ctx, s: &State) -> Option<Worth> {
    let l = c.last?;
    if s.result.is_some() {
        return Some(Worth { v: 0.0, floor: [0, 0] });
    }
    if endworth::on() {
        return one_tick_on(c, s).map(|w| w.0);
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
    let check = ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed);
    let by_slab = one_tick_by_slab(c, s);
    if let (Some((w, _)), false) = (by_slab, check) {
        l.games.put(k, w);
        l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -w.v, floor: [w.floor[1], w.floor[0]] });
        return Some(w);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let (g, steps) = l.rules.table(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    if ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        for (q, had) in g.iter().enumerate() {
            let st = step(c, s, ours[q / nc], theirs[q % nc]);
            let is = endworth::gain(c.e, s, &st, 1, c.x);
            if is != *had && ONE_WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                eprintln!("ONE TICK WRONG: {had} v {} for {:?} {:?} at tick {}: {:?}", is, ours[q / nc], theirs[q % nc], s.tick, s);
            }
        }
    }
    let floor = (0..nr).map(|i| g[i * nc..(i + 1) * nc].iter().copied().min().unwrap()).max().unwrap();
    let ceiling = (0..nc).map(|j| (0..nr).map(|i| g[i * nc + j]).max().unwrap()).min().unwrap();
    let v = if floor == ceiling {
        floor as f64
    } else {
        // equal rows and equal columns once
        let mut seen = std::collections::HashSet::new();
        let rows: Vec<usize> = (0..nr).filter(|i| seen.insert(g[i * nc..(i + 1) * nc].to_vec())).collect();
        seen.clear();
        let cols: Vec<usize> = (0..nc).filter(|j| seen.insert(rows.iter().map(|i| g[i * nc + j]).collect())).collect();
        let m: Vec<f64> = rows.iter().flat_map(|&i| cols.iter().map(move |j| (i, *j))).map(|(i, j)| g[i * nc + j] as f64).collect();
        lp_game(&m, rows.len(), cols.len()).0
    };
    let w = Worth { v, floor: [floor, -ceiling] };
    if let Some((q, _)) = by_slab {
        slab_check(s, w, q);
    }
    l.games.put(k, w);
    // the same game seen from the other side
    l.games.put(c.win.key_of(s, 1 - c.x, &look).0, Worth { v: -v, floor: [-ceiling, floor] });
    // the stop check `step` would have made
    let before = c.n.steps;
    c.n.steps += steps;
    if before >> 14 != c.n.steps >> 14 && spent(c) {
        c.stop = true;
    }
    Some(w)
}

/// `one_tick_on` from the slab of `s` and what the shots in the air add to it. None: something
/// a slab has no room for, or a repulsor that kills by itself one it could push onto a pad
/// (all else hits after every pad of the tick is taken).
fn one_tick_by_slab(c: &mut Ctx, s: &State) -> Option<(Worth, [u128; 2])> {
    if !ONE_BY_SLAB.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let rules = c.last?.rules;
    let who = [c.x, 1 - c.x];
    let hp = who.map(|i| s.fighters[i].hp);
    if (0..2).any(|z| hp[z] <= brittle(c, s, who[z])) {
        return None;
    }
    let slab = slab_of(c, s, c.x);
    if slab.bad {
        return None;
    }
    let [na, nb] = slab.bodies;
    // what each side loses to the shots in the air, by pair of bodies
    let mut air = [vec![0i32; na * nb], vec![0i32; na * nb]];
    for p in s.projectiles() {
        let z = (p.owner as usize != c.x) as usize;
        let on = rules.crosses(p, s.fighters[who[1 - z]].pos);
        if on & slab.all[1 - z] == 0 {
            continue;
        }
        let takes = [false, true].map(|power| rules.hit(p.damage, power));
        for ((v, at), power) in air[1 - z].iter_mut().zip(&slab.at[1 - z]).zip(&slab.powered[z]) {
            if on >> at & 1 != 0 {
                *v += takes[*power as usize];
            }
        }
    }
    if endworth::on() {
        return Some(one_tick_with_ends(&slab, &air, hp));
    }
    // what side 1 loses to each of side 0's turns, by its body, and side 0 to each of side 1's
    let mut lost: Vec<i32> = Vec::with_capacity(slab.lost.len());
    let mut most = vec![i32::MIN; na * nb];
    for (a, l) in slab.rows.iter().zip(slab.lost.chunks_exact(nb)) {
        let from = *a as usize * nb;
        for (b, v) in l.iter().enumerate() {
            let v = loses(*v as i32 + air[1][from + b], hp[1]);
            lost.push(v);
            most[from + b] = most[from + b].max(v);
        }
    }
    let mut took: Vec<i32> = Vec::with_capacity(slab.took.len());
    for (b, l) in slab.cols.iter().zip(slab.took.chunks_exact(na)) {
        for (a, v) in l.iter().enumerate() {
            took.push(loses(*v as i32 + air[0][a * nb + *b as usize], hp[0]));
        }
    }
    let low: Vec<i32> = slab.rows.iter().zip(lost.chunks_exact(nb)).map(|(a, l)| {
        let from = *a as usize * nb;
        (0..nb).map(|b| l[b] - loses(slab.loses[from + b] as i32 + air[0][from + b], hp[0])).min().unwrap()
    }).collect();
    let high: Vec<i32> = slab.cols.iter().zip(took.chunks_exact(na)).map(|(b, l)| (0..na).map(|a| most[a * nb + *b as usize] - l[a]).max().unwrap()).collect();
    let (floor, ceiling) = (*low.iter().max().unwrap(), *high.iter().min().unwrap());
    // every tile a side can be on with a turn, whatever the other does
    let bit = |v: u8| if v == marshal::onetick::NO { 0 } else { 1u128 << v };
    let mut on = [vec![0u128; na], vec![0u128; nb]];
    for a in 0..na {
        for b in 0..nb {
            on[0][a] |= bit(slab.at[0][a * nb + b]);
            on[1][b] |= bit(slab.at[1][a * nb + b]);
        }
    }
    let rows_on = |i: usize| on[0][slab.rows[i] as usize];
    let cols_on = |j: usize| on[1][slab.cols[j] as usize];
    let (v, on) = if floor == ceiling {
        let a = (0..low.len()).filter(|i| low[*i] == floor).map(rows_on).min_by_key(|t| t.count_ones()).unwrap();
        let b = (0..high.len()).filter(|j| high[*j] == ceiling).map(cols_on).min_by_key(|t| t.count_ones()).unwrap();
        (floor as f64, [a, b])
    } else {
        let gain = |i: usize, j: usize| lost[i * nb + slab.cols[j] as usize] - took[j * na + slab.rows[i] as usize];
        // the turns no better than another against any that is left go, twice each side (of
        // those alike the one on the fewest tiles stays: the less an answer rests on, the more
        // often it holds again)
        let (mut rows, mut cols): (Vec<usize>, Vec<usize>) = ((0..low.len()).collect(), (0..high.len()).collect());
        rows.sort_by_key(|i| rows_on(*i).count_ones());
        cols.sort_by_key(|j| cols_on(*j).count_ones());
        for _ in 0..2 {
            let mut kept: Vec<usize> = Vec::with_capacity(rows.len());
            for i in rows {
                if !kept.iter().any(|k| cols.iter().all(|j| gain(*k, *j) >= gain(i, *j))) {
                    kept.retain(|k| !cols.iter().all(|j| gain(*k, *j) <= gain(i, *j)));
                    kept.push(i);
                }
            }
            rows = kept;
            let mut kept: Vec<usize> = Vec::with_capacity(cols.len());
            for j in cols {
                if !kept.iter().any(|k| rows.iter().all(|i| gain(*i, *k) <= gain(*i, j))) {
                    kept.retain(|k| !rows.iter().all(|i| gain(*i, *k) >= gain(*i, j)));
                    kept.push(j);
                }
            }
            cols = kept;
        }
        let m: Vec<f64> = rows.iter().flat_map(|i| cols.iter().map(move |j| (*i, *j))).map(|(i, j)| gain(i, j) as f64).collect();
        let (v, xs, ys) = lp_game(&m, rows.len(), cols.len());
        let a = rows.iter().zip(&xs).filter(|k| *k.1 > 1e-12).fold(0, |a, k| a | rows_on(*k.0));
        let b = cols.iter().zip(&ys).filter(|k| *k.1 > 1e-12).fold(0, |a, k| a | cols_on(*k.0));
        (v, [a, b])
    };
    Some((Worth { v, floor: [floor, -ceiling] }, on))
}

/// Up to how many hp a push in the last tick can kill fighter `i` on its way to a pad, which would
/// have healed it with more or given its shots their power: a slab knows only what both come to
/// together. 0: no such pad.
fn brittle(c: &Ctx, s: &State, i: usize) -> i32 {
    if [PadKind::Health, PadKind::Power].iter().all(|kind| pads_near(c.e, s, i, 1, *kind) == 0) {
        return 0;
    }
    let rules = c.last.unwrap().rules;
    let mine = c.e.rules.attacks.iter().zip(&s.fighters[1 - i].cd_attack).filter(|(a, cd)| matches!(a.kind, AttackKind::Burst { .. }) && **cd <= 0);
    mine.map(|(a, _)| rules.hit(a.damage, true) + rules.hit(c.e.rules.fighter_collision_damage, true)).max().unwrap_or(0)
}

/// `one_tick_by_slab` where more than hp counts at the end. `air`: what each side loses to the shots in
/// the air, by pair of bodies.
fn one_tick_with_ends(slab: &Slab, air: &[Vec<i32>; 2], hp: [i32; 2]) -> (Worth, [u128; 2]) {
    let ([na, nb], unit) = (slab.bodies, endworth::unit());
    let (nr, nc) = (slab.rows.len(), slab.cols.len());
    let mut g: Vec<i32> = Vec::with_capacity(nr * nc);
    // for the row at hand, by the other's body
    let mut mine = vec![Left::default(); nb];
    let share = |k: usize| slab.ends.as_ref().map_or(endworth::Share::default(), |q| q.pads[k]);
    let cost = |j: usize, a: usize| slab.ends.as_ref().map_or(0, |q| q.cols[j * na + a] as i32);
    // while nobody dies, what a pair gives is a sum: what the column makes of the row's body, and
    // what the row makes of the column's
    let (mut of, mut theirs, mut ours, mut dies) = (usize::MAX, vec![0; nc], vec![0; nb], false);
    for (i, a) in slab.rows.iter().enumerate() {
        let a = *a as usize;
        let from = a * nb;
        if a != of {
            (of, dies) = (a, false);
            for (j, b) in slab.cols.iter().enumerate() {
                let k = from + *b as usize;
                let left = hp[0] - (slab.took[j * na + a] as i32 + air[0][k]);
                dies |= left <= 0;
                theirs[j] = unit * left + cost(j, a) + endworth::healed(share(k).heals[0], endworth::room(left));
            }
        }
        let mut falls = dies;
        for (b, l) in mine.iter_mut().enumerate() {
            let (spent, share) = (slab.ends.as_ref().map_or(0, |q| q.rows[i * nb + b] as i32), share(from + b));
            *l = Left { lost: slab.lost[i * nb + b] as i32 + air[1][from + b], more: share.power - spent, heals: share.heals };
            falls |= l.lost >= hp[1];
            ours[b] = unit * (l.lost - hp[0]) + l.more - endworth::healed(l.heals[1], endworth::room(hp[1] - l.lost));
        }
        if !falls {
            g.extend(slab.cols.iter().zip(&theirs).map(|(b, v)| v + ours[*b as usize]));
            continue;
        }
        for (j, b) in slab.cols.iter().enumerate() {
            let q = &mine[*b as usize];
            let took = slab.took[j * na + a] as i32 + air[0][from + *b as usize];
            g.push(Left { more: q.more + cost(j, a), ..*q }.worth(took, hp, unit));
        }
    }
    let low: Vec<i32> = g.chunks_exact(nc).map(|l| *l.iter().min().unwrap()).collect();
    let floor = *low.iter().max().unwrap();
    let mut high = vec![i32::MIN; nc];
    g.chunks_exact(nc).for_each(|l| l.iter().zip(&mut high).for_each(|(v, h)| *h = (*h).max(*v)));
    let ceiling = *high.iter().min().unwrap();
    let bit = |v: u8| if v == NO { 0 } else { 1u128 << v };
    let row_on = |i: usize| (0..nb).fold(0, |a, b| a | bit(slab.at[0][slab.rows[i] as usize * nb + b]));
    let col_on = |j: usize| (0..na).fold(0, |b, a| b | bit(slab.at[1][a * nb + slab.cols[j] as usize]));
    if floor == ceiling {
        // of the turns that do, the one that can be on the fewest tiles
        let a = (0..nr).filter(|i| low[*i] == floor).map(row_on).min_by_key(|t| t.count_ones()).unwrap();
        let b = (0..nc).filter(|j| high[*j] == ceiling).map(col_on).min_by_key(|t| t.count_ones()).unwrap();
        return (Worth { v: floor as f64, floor: [floor, -ceiling] }, [a, b]);
    }
    let (v, xs, ys) = undominated(&g, nr, nc);
    let a = xs.iter().fold(0, |a, i| a | row_on(*i));
    let b = ys.iter().fold(0, |b, j| b | col_on(*j));
    (Worth { v, floor: [floor, -ceiling] }, [a, b])
}

/// The end of a last tick for side 0, but for what it loses in it.
#[derive(Clone, Copy, Default)]
struct Left {
    /// the hp side 1 loses
    lost: i32,
    /// what the end brings side 0 whatever hp are left, and by hp
    more: i32,
    heals: [i32; 2],
}

impl Left {
    /// What the tick is worth to side 0 when it loses `took` of its hp, in `endworth::unit`s. When one
    /// dies the game is over, and nothing but that counts.
    #[inline]
    fn worth(&self, took: i32, hp: [i32; 2], unit: i32) -> i32 {
        let hurt = unit * (loses(self.lost, hp[1]) - loses(took, hp[0]));
        let left = [hp[0] - took, hp[1] - self.lost];
        let more = endworth::Share { power: self.more, heals: self.heals }.with(left.map(endworth::room));
        if left[0] > 0 && left[1] > 0 { hurt + more } else { hurt }
    }
}

/// --one-by-slab 0: every one-tick game is worked out from the lists of turns
static ONE_BY_SLAB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// `one_tick`, and for `c.x` and the other the tiles (`Slab::spot`) they are on when the other
/// can get no more, and when `c.x` can get no more: a shot of the other's in the air that
/// crosses none of the first, and one of `c.x`'s that crosses none of the second, change
/// nothing.
fn one_tick_on(c: &mut Ctx, s: &State) -> Option<(Worth, [u128; 2])> {
    let had = one_tick_found(c, s);
    if let (Some((w, _)), true, None) = (had, ONE_KEYS.load(std::sync::atomic::Ordering::Relaxed), s.result) {
        // (looked up or settled: worked out again from the lists of turns)
        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
        turns(c.e, s, c.x, 1, &mut ours);
        turns(c.e, s, 1 - c.x, 1, &mut theirs);
        let (nr, nc) = (ours.len(), theirs.len());
        let mut m = Vec::with_capacity(nr * nc);
        for o in &ours {
            for t in &theirs {
                let mut st = s.clone();
                step_on(c, &mut st, *o, *t);
                m.push(endworth::gain(c.e, s, &st, 1, c.x));
            }
        }
        let v = undominated(&m, nr, nc).0;
        ONE_SEEN[((v - w.v).abs() > 1e-6) as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if (v - w.v).abs() > 1e-6 && ONE_SEEN[1].load(std::sync::atomic::Ordering::Relaxed) < 4 {
            let look = c.win.look(s, 1);
            eprintln!("ONE TICK KEY WRONG: {} v {v}, settled {:?}, places {:?}: {s:?}", w.v, c.win.settled_on(s, c.x, &look), places(c.e, s, 1));
        }
    }
    had
}

/// --one-keys 1: every game of the last tick that is looked up is worked out again from the turns
static ONE_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ONE_SEEN: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// `one_tick_on`, but for the check
fn one_tick_found(c: &mut Ctx, s: &State) -> Option<(Worth, [u128; 2])> {
    let l = c.last?;
    if s.result.is_some() {
        return Some((Worth { v: 0.0, floor: [0, 0] }, [0, 0]));
    }
    c.n.ones += 1;
    let look = c.win.look(s, 1);
    let who = [c.x, 1 - c.x];
    if let Some((v, on)) = c.win.settled_on(s, c.x, &look) {
        let spot = |i: usize| on[i].map_or(0, |p| marshal::onetick::Slab::spot(s.fighters[i].pos, p).map_or(u128::MAX, |b| 1 << b));
        let v = v * endworth::unit();
        return Some((Worth { v: v as f64, floor: [v, -v] }, who.map(spot)));
    }
    let (k, sym) = c.win.key_of(s, c.x, &look);
    // (the tiles are kept beside the worth, by the turns there are too (`Why::key`) and the place)
    let here = |x: usize, sym: Sym| [x, 1 - x].iter().fold(2 | (sym.id() as u64) << 8, |h, i| h << 16 | (s.fighters[*i].pos[0] as u64) << 8 | s.fighters[*i].pos[1] as u64);
    let own = Why::key(k, s, c.x, here(c.x, sym), 1);
    let aside = |k: u128, z: usize| k ^ [0x5851_F42D_4C95_7F2D_1405_7B7E_F767_814F_u128, 0x2545_F491_4F6C_DD1D_9FB2_1C65_1E98_DF25][z];
    let tiles = |k: u128, z: usize| l.games.bits(aside(k, z)).map(|(a, b)| (a as u128) << 64 | b as u128);
    if let (Some(w), Some(a), Some(b)) = (l.games.get(k), tiles(own, 0), tiles(own, 1)) {
        return Some((w, [a, b]));
    }
    c.n.ones_new += 1;
    let check = ONE_CHECK.load(std::sync::atomic::Ordering::Relaxed);
    let by_slab = one_tick_by_slab(c, s);
    let keep = |w: Worth, on: [u128; 2]| {
        l.games.put(k, w);
        // the same game seen from the other side
        let (o, back) = c.win.key_of(s, 1 - c.x, &look);
        l.games.put(o, Worth { v: -w.v, floor: [w.floor[1], w.floor[0]] });
        for z in 0..2 {
            for (k, z, on) in [(own, z, on[z]), (Why::key(o, s, 1 - c.x, here(1 - c.x, back), 1), 1 - z, on[z])] {
                l.games.put_bits(aside(k, z), (on >> 64) as u64, on as u64);
            }
        }
        Some((w, on))
    };
    if let (Some((w, on)), false) = (by_slab, check) {
        return keep(w, on);
    }
    let (mut ours, mut theirs) = (Vec::with_capacity(256), Vec::with_capacity(256));
    turns(c.e, s, c.x, 1, &mut ours);
    turns(c.e, s, 1 - c.x, 1, &mut theirs);
    let (g, ends, steps) = l.rules.table_on(s, c.x, &mut ours, &mut theirs);
    let (nr, nc) = (ours.len(), theirs.len());
    let low: Vec<i32> = (0..nr).map(|i| g[i * nc..(i + 1) * nc].iter().copied().min().unwrap()).collect();
    let high: Vec<i32> = (0..nc).map(|j| (0..nr).map(|i| g[i * nc + j]).max().unwrap()).collect();
    let (floor, ceiling) = (*low.iter().max().unwrap(), *high.iter().min().unwrap());
    let (v, on) = if endworth::on() {
        let (v, xs, ys) = undominated(&g, nr, nc);
        let a = xs.iter().fold(0, |a, i| a | ends.on(0, *i));
        let b = ys.iter().fold(0, |b, j| b | ends.on(1, *j));
        (v, [a, b])
    } else if floor == ceiling {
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
    if let Some((q, _)) = by_slab {
        slab_check(s, w, q);
    }
    keep(w, on);
    let before = c.n.steps;
    c.n.steps += steps;
    if before >> 14 != c.n.steps >> 14 && spent(c) {
        c.stop = true;
    }
    Some((w, on))
}

/// Whether `a` is as high as `b` all along.
#[inline]
fn no_less(a: &[i32], b: &[i32]) -> bool {
    a.chunks(16).zip(b.chunks(16)).all(|(a, b)| a.iter().zip(b).fold(true, |y, (a, b)| y & (a >= b)))
}

/// The worth of the game `g` (`nc` columns), and the rows and the columns each side holds it with:
/// the lines no better than another against any that is left go first, twice each side.
fn undominated(g: &[i32], nr: usize, nc: usize) -> (f64, Vec<usize>, Vec<usize>) {
    // (by columns too, so that lines of both kinds lie in one piece; a side's lines are held
    // against one another where the other's left lines are)
    let (mut rows, mut cols): (Vec<usize>, Vec<usize>) = ((0..nr).collect(), (0..nc).collect());
    // the best on the whole first: one of those rules most others out
    let by_row: Vec<i64> = g.chunks_exact(nc).map(|l| l.iter().map(|v| *v as i64).sum()).collect();
    let mut by_col = vec![0i64; nc];
    g.chunks_exact(nc).for_each(|l| l.iter().zip(&mut by_col).for_each(|(v, s)| *s += *v as i64));
    rows.sort_by_key(|i| -by_row[*i]);
    cols.sort_by_key(|j| by_col[*j]);
    let mut m: Vec<i32> = rows.iter().flat_map(|i| cols.iter().map(move |j| g[i * nc + j])).collect();
    loop {
        let before = (rows.len(), cols.len());
        for _ in 0..2 {
            // the rows of `m`, then its columns as the rows of it turned over
            let w = cols.len();
            let mut kept: Vec<usize> = Vec::with_capacity(rows.len());
            for i in 0..rows.len() {
                let l = &m[i * w..(i + 1) * w];
                if kept.iter().any(|k| no_less(&m[k * w..(k + 1) * w], l)) {
                    continue;
                }
                kept.retain(|k| !no_less(l, &m[k * w..(k + 1) * w]));
                kept.push(i);
            }
            m = (0..w).flat_map(|j| kept.iter().map(|i| -m[i * w + j]).collect::<Vec<i32>>()).collect();
            rows = kept.into_iter().map(|i| rows[i]).collect();
            std::mem::swap(&mut rows, &mut cols);
        }
        if rows.len() == 1 || cols.len() == 1 || (rows.len(), cols.len()) == before {
            break;
        }
    }
    let (nr, nc) = (rows.len(), cols.len());
    if nr == 1 {
        let j = (0..nc).min_by_key(|j| m[*j]).unwrap();
        return (m[j] as f64, rows, vec![cols[j]]);
    }
    if nc == 1 {
        let i = (0..nr).max_by_key(|i| m[*i]).unwrap();
        return (m[i] as f64, vec![rows[i]], cols);
    }
    let m: Vec<f64> = m.iter().map(|v| *v as f64).collect();
    let (v, xs, ys) = lp_game(&m, nr, nc);
    (v, rows.iter().zip(&xs).filter(|k| *k.1 > 1e-12).map(|k| *k.0).collect(), cols.iter().zip(&ys).filter(|k| *k.1 > 1e-12).map(|k| *k.0).collect())
}

/// (with --one-check 1) the game of one tick from the lists of turns, `w`, and by the slab
fn slab_check(s: &State, w: Worth, q: Worth) {
    let wrong = (w.v - q.v).abs() > 1e-6 || w.floor != q.floor;
    if ONE_SLABS[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 && wrong {
        eprintln!("ONE TICK WRONG: {q:?} by the slab, {w:?} by itself at tick {}: {s:?}", s.tick);
    }
}
static ONE_SLABS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// --one-check 1: every one-tick table is also played pair by pair by the engine
static ONE_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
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
    pure_seen(c, seat, s, r, alpha, beta, None)
}

/// `pure`; `seen`: what was made of `s` when it was asked about before.
fn pure_seen(c: &mut Ctx, seat: usize, s: &State, r: u32, alpha: i32, beta: i32, mut seen: Option<&mut Seen>) -> i32 {
    if r == 0 || s.result.is_some() || c.stop {
        return 0;
    }
    if r == 1 {
        if let Some(w) = one_tick(c, s) {
            return w.floor[(seat != c.x) as usize];
        }
    }
    let k = match &mut seen {
        Some(q) => *q.spot[seat].get_or_insert_with(|| Spot::of(c, seat, s, r)),
        None => Spot::of(c, seat, s, r),
    };
    let mut hint = None;
    c.kill.why = None;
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
    } else if let Some((a, _)) = on_shelf(c, s, seat, r) {
        // (what the fighter can guarantee is no more than the worth, and the worth no less than what
        // it can: so both kinds of bound may take the worth in its place, a whole number below it)
        let v = (a.worth as f64 + 1e-7).floor() as i32;
        k.keep(c, seat, s, PEntry { v, flag: 0, best: None });
        return v;
    }
    if whys && c.kill.uses_holds() {
        return pure_held(c, seat, s, r, k, hint, alpha, seen);
    }
    pure_search(c, seat, s, r, k, hint, alpha, beta)
}

/// `pure` for "more than `alpha`, or not", by what is known of situations no worse for the one
/// it holds down.
#[allow(clippy::too_many_arguments)]
fn pure_held(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32, seen: Option<&mut Seen>) -> i32 {
    let on = match seen {
        Some(q) => q.on.get_or_insert_with(|| Stand::at(c, s, r, key(s, r))).clone(),
        None => Stand::at(c, s, r, key(s, r)),
    };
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
            c.kill.why = Some(why);
            k.keep(c, seat, s, PEntry { v, flag: if at_least { 1 } else { 2 }, best: hint });
            return v;
        }
    }
    if c.kill.peek {
        c.kill.unknown = true;
        return alpha + 1;
    }
    BOUNDS_HELD[1][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let v = pure_search(c, seat, s, r, k, hint, alpha, alpha + 1);
    if let Some(why) = c.kill.why.clone().filter(|_| !c.stop) {
        let (a, most, kind) = if v > alpha { (1 - seat, -v as f64, Kind::AtMost) } else { (seat, v as f64, Kind::Floor) };
        if kind == Kind::AtMost {
            hold_check(c, s, r, a, most, "a bound");
        }
        if c.met.is_some() {
            // (the turn of the one who guarantees that much; against a floor each turn has an answer of its own)
            let best: Vec<(RawTurn, f32)> = k.bound(c, seat, s).filter(|_| kind == Kind::AtMost).and_then(|e| e.best).map(|t| (t, 1.0)).into_iter().collect();
            let (mut mix, mut rests): ([&[(RawTurn, f32)]; 2], [Option<&Why>; 2]) = ([&[]; 2], [None; 2]);
            (mix[(seat != c.x) as usize], rests[(a != c.x) as usize]) = (&best, Some(&*why));
            meet(c, s, r, (kind, a, most), mix, rests);
        }
        c.kill.hold(&c.e.map, &on, a, most, kind == Kind::Floor, why);
    }
    v
}

/// How often `pure_held` found an answer, and how often not, by ticks to go.
static BOUNDS_HELD: [[std::sync::atomic::AtomicU64; 16]; 2] = [const { [const { std::sync::atomic::AtomicU64::new(0) }; 16] }; 2];

fn pure_search(c: &mut Ctx, seat: usize, s: &State, r: u32, k: Spot, hint: Option<RawTurn>, alpha: i32, beta: i32) -> i32 {
    c.n.pure_nodes += 1;
    c.kill.why = None;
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
                v = v.min(endworth::gain(c.e, s, &st, r, seat));
            }
        }
        kids.clear();
        by_lead.clear();
        if r > 1 {
            for t in &theirs {
                let st = if seat == c.x { step(c, s, m, *t) } else { step(c, s, *t, m) };
                by_lead.push((endworth::gain(c.e, s, &st, r, seat), kids.len() as u32));
                kids.push(st);
            }
            // lowest lead first, equal leads in the turns' order
            by_lead.sort();
        }
        seen.clear();
        for &(d, at) in &by_lead {
            let st = &kids[at as usize];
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
    c.kill.why = None;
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
    /// what each of `bases` leads to, where that is kept (`play`)
    led: Vec<Option<std::rc::Rc<State>>>,
    gun: usize,
    got: HashMap<u64, (i32, Worth), std::hash::BuildHasherDefault<Asis>>,
    r: u32,
    /// two ticks from the end: the last-tick games solved, and which of them come of the same
    /// two bodies with the shots doing the same in this tick (`Fold::game`)
    games: Vec<Game>,
    alike: HashMap<u64, Vec<u32>, std::hash::BuildHasherDefault<Asis>>,
    /// the moves of a side whose shots have been told of a game against a turn of the other's
    /// (`Fold::spread`)
    told: std::collections::HashSet<u64, std::hash::BuildHasherDefault<Asis>>,
    /// where both are before the tick, once a game was looked at
    from: Option<[P; 2]>,
    /// whether the end counts by their place (`places`)
    place: bool,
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

impl Drop for Fold {
    fn drop(&mut self) {
        self.led.drain(..).flatten().for_each(unplaced);
    }
}

impl Fold {
    fn new(c: &Ctx, side: [std::rc::Rc<Listed>; 2], r: u32) -> Fold {
        let gun = c.e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(usize::MAX);
        let n = side[0].bodies.len() * side[1].bodies.len();
        Fold { side, ways: (gun != usize::MAX).then(|| Ways::over(c.e, gun, r)), r, base: vec![0; n], bases: Vec::with_capacity(64), led: Vec::new(), gun, got: Default::default(), games: Vec::new(), alike: Default::default(), told: Default::default(), from: None, place: false }
    }

    /// Where the bodies `a` of the fighter `c.x` and `b` of the other end.
    fn base(&mut self, c: &mut Ctx, s: &State, a: usize, b: usize) -> Base {
        let n = a * self.side[1].bodies.len() + b;
        if self.base[n] > 0 {
            return self.bases[self.base[n] as usize - 1];
        }
        let mut st = placed(s);
        step_on(c, std::rc::Rc::get_mut(&mut st).unwrap(), self.side[0].bodies[a], self.side[1].bodies[b]);
        let q = self.base_of(c, &st, a, b);
        self.led.resize(self.bases.len() - 1, None);
        self.led.push(Some(st));
        q
    }

    /// What the pair `i`, `j` leads to. Its moves alone are played by now, as a rule: then they
    /// are not played again, and a shot that hits nobody in this tick is added to that.
    fn play(&mut self, c: &mut Ctx, s: &State, ours: RawTurn, theirs: RawTurn, i: usize, j: usize) -> std::rc::Rc<State> {
        let ((a, aim), (b, bim)) = (self.side[0].of[i], self.side[1].of[j]);
        let (a, b) = (a as usize, b as usize);
        let n = self.base[a * self.side[1].bodies.len() + b] as usize;
        if let Some(st) = self.led.get(n.wrapping_sub(1)).cloned().flatten() {
            if aim.is_none() && bim.is_none() {
                return st;
            }
            if let Some(st) = self.shoot(c, s, &st, a, b, [aim, bim]) {
                if FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                    // (which of a shot and a throw has the lower number does not matter)
                    let plain = |mut s: State| {
                        s.projectiles.iter_mut().for_each(|p| p.id = 0);
                        s.areas.iter_mut().for_each(|p| p.id = 0);
                        s
                    };
                    let wrong = plain(*st) != plain(step(c, s, ours, theirs));
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("SHOT WRONG for {ours:?} {theirs:?} at tick {}: {s:?}", s.tick);
                    }
                }
                return st;
            }
        }
        let mut st = placed(s);
        step_on(c, std::rc::Rc::get_mut(&mut st).unwrap(), ours, theirs);
        st
    }

    /// `st`, what the bodies `a` and `b` lead to, with the shots at `aims` fired as well. None:
    /// one of them does something in this very tick, or is no shot.
    fn shoot(&mut self, c: &mut Ctx, s: &State, st: &State, a: usize, b: usize, aims: [Option<P>; 2]) -> Option<std::rc::Rc<State>> {
        let q = self.base(c, s, a, b);
        if q.over {
            return None;
        }
        // the aim is set where the move ended, before any push
        let (ra, rb) = (self.side[0].bare[a] as usize, self.side[1].bare[b] as usize);
        let moved = if (ra, rb) == (a, b) { q.at } else { self.base(c, s, ra, rb).at };
        let mut st = placed(st);
        let on = std::rc::Rc::get_mut(&mut st).unwrap();
        for i in 0..2 {
            let z = (i != c.x) as usize;
            let (Some(aim), f) = (aims[z], &s.fighters[i]) else { continue };
            let dir = [aim[0] - moved[z][0], aim[1] - moved[z][1]];
            if f.state != FState::Idle || f.cd_attack[self.gun] > 0 || !victris_engine::step::shot_after(&c.e.rules, &c.e.map, on, i, self.gun as u8, dir, q.dash[1 - z]) {
                unplaced(st);
                return None;
            }
        }
        Some(st)
    }

    /// `base`, when that is known: `what`.
    fn base_is(&mut self, a: usize, b: usize, what: impl FnOnce() -> Base) {
        let n = a * self.side[1].bodies.len() + b;
        if self.base[n] == 0 {
            self.bases.push(what());
            self.base[n] = self.bases.len() as u32;
        }
    }

    /// `base`, when the two are played already: they lead to `st`.
    fn base_of(&mut self, c: &Ctx, st: &State, a: usize, b: usize) -> Base {
        let n = a * self.side[1].bodies.len() + b;
        if self.base[n] > 0 {
            return self.bases[self.base[n] as usize - 1];
        }
        let (x, o) = (c.x, 1 - c.x);
        let q = Base {
            at: [st.fighters[x].pos, st.fighters[o].pos],
            dash: [matches!(self.side[0].bodies[a].dash, DirIn::Dir(_)), matches!(self.side[1].bodies[b].dash, DirIn::Dir(_))],
            far: [x, o].map(|i| std::array::from_fn(|k| if k + 1 < self.r as usize { strays(c.e, st, i, k as i32) as i8 } else { 0 })),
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
        let st = self.play(c, s, ours[i], theirs[j], i, j);
        let w = (endworth::gain(c.e, s, &st, self.r, c.x), one_tick(c, &st).unwrap_or(Worth { v: 0.0, floor: [0, 0] }));
        if let Some(q) = had {
            let wrong = q.0 != w.0 || (q.1.v - w.1.v).abs() > 1e-9 || q.1.floor != w.1.floor;
            if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                eprintln!("FOLD WRONG: {q:?} v {w:?} for {:?} {:?} at tick {}: {:?}", ours[i], theirs[j], s.tick, s);
            }
        }
        if self.got.capacity() == 0 {
            self.got.reserve(512);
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
        if self.from.is_none() {
            self.from = Some([c.x, 1 - c.x].map(|i| s.fighters[i].pos));
            self.place = places(c.e, s, self.r).any;
        }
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
                let (g, v) = (endworth::gain(c.e, s, &st, self.r, c.x), one_tick(c, &st).map_or(0.0, |w| w.v));
                let wrong = !c.stop && (g != k.g || (v - k.v).abs() > 1e-7);
                if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                    eprintln!("GAME WRONG: {k:?} for shots over {on:?}, by itself {g} {v}: {:?} {:?} at {s:?}", ours[i], theirs[j]);
                }
            }
            return n as usize;
        }
        let st = self.play(c, s, ours[i], theirs[j], i, j);
        let g = endworth::gain(c.e, s, &st, self.r, c.x);
        if first && on != [0; 2] && st.result.is_none() {
            // without this tick's shots
            let mut bare = *st;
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
        if let (true, Some(at)) = (self.place, self.from) {
            // (a slowed step is a longer wait at the end)
            Why::add(&mut to.slow[0], w, at[z]);
            Why::add(&mut to.slow[1], w, q.at[z]);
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
    /// `pure` shall only say what is known already (`PEEK`); `unknown`: it had nothing to say, and
    /// what it returned means nothing
    peek: bool,
    unknown: bool,
    of: [[[Vec<RawTurn>; 2]; 2]; LONG + 1],
    why: Option<std::rc::Rc<Why>>,
    /// that, for the situations met before: by situation and seat, for "no more than" the first
    /// number and for "at least" the second
    kept: HashMap<u128, [Option<Noted<std::rc::Rc<Why>>>; 2], std::hash::BuildHasherDefault<Asis128>>,
    /// what the worth `value` has just given rests on, when that is known: that `c.x` can get no
    /// more (the other's tiles), and that the other can get no more (`c.x`'s tiles)
    whole: Option<Whole>,
    worths: HashMap<u128, Noted<Whole>, std::hash::BuildHasherDefault<Asis128>>,
    /// by ticks to go: what `limit` was asked, how often it held, and how often it was passed over
    tries: [[u32; 3]; LONG + 1],
    /// the same for groups of shots (`Kids::volleys`), in the search for bounds and in games
    groups: [[[u32; 3]; LONG + 1]; 2],
    /// what has been shown one fighter can get at most, by where both are and whose it is
    holds: HashMap<u128, Holds, std::hash::BuildHasherDefault<Asis128>>,
    n_holds: usize,
    /// by ticks to go, the situation last looked at so
    stands: [Option<(u128, std::rc::Rc<Stand>)>; LONG + 1],
    /// (with --why-check 1) an answer is being checked: solved without `holds` and `guess`
    checks: bool,
    /// turns of both that the next situation solved may start from
    seed: Option<std::rc::Rc<[Vec<RawTurn>; 2]>>,
    /// whether the last `limit` showed that the fighter gets more than was asked
    more: bool,
    /// by ticks to go and seat: the turns the last games were solved with
    used: [[Used; 2]; LONG + 1],
    /// what `limit` has found, by situation
    limits: HashMap<u128, Limit, std::hash::BuildHasherDefault<Asis128>>,
    /// the pairs of moves played two ticks from the end, by `Floor::key`
    floors: HashMap<u128, std::rc::Rc<std::cell::RefCell<Floor>>, std::hash::BuildHasherDefault<Asis128>>,
}

/// The turns games were solved with, those that count most first: each time one does it is worth 2%
/// more than the time before. Aims are kept from where the other stands.
#[derive(Default)]
struct Used {
    of: Vec<(f64, RawTurn)>,
    now: f64,
}

impl Used {
    fn from(t: &RawTurn, foe: P, back: bool) -> RawTurn {
        let mut t = *t;
        if let AttackIn::Named { target: TargetIn::Tile(p), .. } = &mut t.attack {
            *p = if back { [p[0] + foe[0], p[1] + foe[1]] } else { [p[0] - foe[0], p[1] - foe[1]] };
        }
        t
    }

    fn note<'a>(&mut self, turns: impl Iterator<Item = &'a RawTurn>, foe: P) {
        if self.now > 1e9 || self.now == 0.0 {
            self.of.iter_mut().for_each(|k| k.0 /= self.now);
            self.now = 1.0;
        }
        self.now *= 1.02;
        for t in turns {
            let t = Used::from(t, foe, false);
            let mut i = self.of.iter().position(|k| k.1 == t).unwrap_or_else(|| {
                self.of.truncate(63);
                self.of.push((0.0, t));
                self.of.len() - 1
            });
            self.of[i].0 += self.now;
            while i > 0 && self.of[i - 1].0 < self.of[i].0 {
                self.of.swap(i - 1, i);
                i -= 1;
            }
        }
    }

    /// The places in the list `l` of the first `n` that are there and not in `on` yet, added to it.
    fn add(&self, l: &Listed, foe: P, n: usize, on: &mut Vec<usize>) {
        let more = on.len() + n;
        for (_, t) in &self.of {
            if on.len() >= more {
                break;
            }
            on.extend(l.find(&Used::from(t, foe, true)).filter(|i| !on.contains(i)));
        }
    }
}

/// "This fighter gets no more than `v`", shown by a way for the other to play. It holds in every
/// situation where both stand on the same tiles and the one held down has no more than here, and
/// the other no less: weapons, steps and dashes ready no sooner for the one and no later for the
/// other, and in the air on the tiles that way of playing leads over no more against it.
struct Hold {
    why: std::rc::Rc<Why>,
    /// what the one held down has in the air on the tiles of `why`
    against: Vec<u64>,
    /// what the other has in the air that can meet the one held down
    with: Vec<u64>,
    /// can the other die of it
    dies: bool,
}

/// `Hold`s in the order they were shown. Most are passed over by the first two numbers, which are
/// kept together for that: `v`, and `Stand::wait` for the one held down.
#[derive(Default)]
struct Holds {
    first: Vec<(f64, [u8; 16])>,
    rest: Vec<Hold>,
    /// what is in the air was held against them before, mostly: see `Met`
    met: std::cell::RefCell<Met>,
}

/// For each shot or frost (`Air::ids`) that was held against some `Hold`s its place in `rows`:
/// 64 `Hold`s at a time, those it was held against and those of them it is too much for.
#[derive(Default)]
struct Met {
    at: HashMap<u64, u32, std::hash::BuildHasherDefault<Asis>>,
    rows: Vec<Vec<[u64; 2]>>,
}

/// A situation as `Hold`s are held against it.
struct Stand {
    /// where both are, and all else that has to be the same
    id: u128,
    /// for each fighter held down: how long it need not wait for each thing, and how long the
    /// other has to. No number may be larger than the `Hold`'s.
    wait: [[u8; 16]; 2],
    /// the same for a `Hold` shown here: what cannot matter here holds for anything
    most: [[u8; 16]; 2],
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
        let (e, d, ends) = (c.e, r as i32, endworth::on());
        /// their places in `wait`, after those of the step, the dash and the attacks
        const PLACE: usize = 5;
        const HEALTH: usize = 6;
        const ROOM: usize = 7;
        let place = places(e, s, r);
        let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
        h.add(r as i64 | (s.tick as i64) << 8);
        let (mut wait, mut most) = ([[0u8; 16]; 2], [[0u8; 16]; 2]);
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
                // (at the end who can step or dash soon after is sooner at the pads: where those
                // cannot matter any wait that lasts as long is one)
                let l = if ends && n < 2 { d + endworth::DASH_SOON } else { d };
                let v = (*v).clamp(0, l);
                let past = v >= d && !place.any;
                (wait[i][n], most[i][n]) = if past { (0, (l - d) as u8) } else { ((l - v) as u8, (l - v) as u8) };
                (wait[1 - i][n + 8], most[1 - i][n + 8]) = if past { (d as u8, l as u8) } else { (v as u8, v as u8) };
            }
            if ends {
                // the hp a health pad can still give it, and the power-up a new one replaces
                let room = endworth::room(f.hp) as u8;
                (wait[i][ROOM], most[i][ROOM]) = if place.health { (room, room) } else { (0, u8::MAX) };
                (wait[1 - i][ROOM + 8], most[1 - i][ROOM + 8]) = if place.health { (u8::MAX - room, u8::MAX - room) } else { (0, u8::MAX) };
                (wait[i][PLACE], most[i][PLACE]) = (place.any as u8, place.any as u8);
                (wait[i][HEALTH], most[i][HEALTH]) = (place.health as u8, place.health as u8);
                h.add(if pads_near(e, s, i, r, PadKind::Power) > 0 { f.power_until as i64 } else { 0 });
            }
        }
        for p in &s.pads {
            h.add(if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(0, d + if ends { endworth::LATE } else { 1 }) as i64 + 1 });
        }
        let air = [0, 1].map(|i| Air::of(c.win, s, i, r));
        let all = [0, 1].map(|i| air[i].with(None));
        let meets = [0, 1].map(|i| {
            if air[i].shots.is_empty() && air[i].frost.is_empty() {
                return Vec::new();
            }
            let far: [i32; LONG + 2] = std::array::from_fn(|k| if k <= r as usize { strays(e, s, 1 - i, k as i32) } else { 0 });
            air[i].with(Some((s.fighters[1 - i].pos, &far)))
        });
        // (a game that ends sooner also spares what would still have been used up)
        Stand { id: h.out(), wait, most, air, all, meets, dies, heals: heals.map(|n| n > 0 || ends) }
    }

    /// Where `Hold`s for fighter `a` are kept; `floor`: those that say only that it cannot
    /// guarantee more when the other answers knowing its turns.
    fn key(&self, a: usize, floor: bool) -> u128 {
        self.id ^ ((a as u128) << 1 | floor as u128 | 1 << 2).wrapping_mul(0x9E37_79B9_7F4A_7C15_F39C_C060_5CED_C835)
    }
}

/// The shots and the frost one fighter has in the air, for `Why`s to be held against.
struct Air {
    /// for each shot its damage, and where in `on` the tiles it crosses end (they begin where
    /// those of the one before end)
    shots: Vec<(i32, u32)>,
    /// `Air::spot` of each tick and tile
    on: Vec<u32>,
    frost: Vec<Frost>,
    /// a number for each shot, then for each frost: all it is and does
    ids: Vec<u64>,
}

/// Frost on the ground: it slows whoever steps off one of its tiles up to the tick it goes off,
/// and in that tick hits whoever is on one at the end of it and is not dashing: just what a shot
/// does that crosses them all in that tick.
struct Frost {
    at: P,
    radius: i32,
    /// the tiles it is on
    on: &'static Tiles,
    slow: i32,
    /// it goes off in the `goes`-th tick from the situation on (0: the one about to be played)
    goes: usize,
    damage: i32,
}

impl Frost {
    /// The tiles a blast at `at` reaches, worked out once.
    fn tiles(map: &victris_engine::map::MapData, at: P, radius: i32) -> &'static Tiles {
        type Blasts = Vec<((usize, i32), &'static [std::sync::OnceLock<Tiles>])>;
        static ALL: std::sync::RwLock<Blasts> = std::sync::RwLock::new(Vec::new());
        let k = (map as *const victris_engine::map::MapData as usize, radius);
        let had = ALL.read().unwrap().iter().find(|b| b.0 == k).map(|b| b.1);
        let of = had.unwrap_or_else(|| {
            let mut all = ALL.write().unwrap();
            if let Some(b) = all.iter().find(|b| b.0 == k) {
                return b.1;
            }
            let of = Vec::leak((0..map.w * map.h).map(|_| std::sync::OnceLock::new()).collect());
            all.push((k, of));
            of
        });
        of[(at[1] * map.w + at[0]) as usize].get_or_init(|| {
            let mut on = Tiles::default();
            for y in (at[1] - radius).max(0)..=(at[1] + radius).min(map.h - 1) {
                for x in (at[0] - radius).max(0)..=(at[0] + radius).min(map.w - 1) {
                    if map.in_blast(at, radius, [x, y]) {
                        Why::add(&mut on, map.w, [x, y]);
                    }
                }
            }
            on
        })
    }

    /// The tiles of `why` it touches: tick by tick those it slows on, and those it hits on.
    fn touches(&self, map: &victris_engine::map::MapData, why: &Why, mut see: impl FnMut(bool, usize, P)) {
        let mut look = |hits: bool, k: usize, on: &Tiles| {
            for (n, (a, b)) in on.iter().zip(self.on).enumerate() {
                let mut v = a & b;
                while v != 0 {
                    let t = (n * 64) as i32 + v.trailing_zeros() as i32;
                    see(hits, k, [t % map.w, t / map.w]);
                    v &= v - 1;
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
        self.touches(map, why, |hits, k, p| h = Air::add(h, Air::spot(k | (hits as usize) << 6, p)));
        h
    }
}

/// A shot or frost sent off in a tick, by what it does after it: the tiles a shot crosses, with
/// the ticks since.
enum Sent {
    Shot(&'static [[u8; 3]]),
    Frost(Frost),
}

impl Sent {
    /// A number for what it does on the tiles of `why`, which is of the tick after: 0 for nothing.
    fn does(&self, map: &victris_engine::map::MapData, why: &Why) -> u64 {
        match self {
            Sent::Frost(f) => f.does(map, why),
            Sent::Shot(way) => way
                .iter()
                .filter(|t| Why::has(&why.hit[t[0] as usize - 1], map.w, [t[1] as i32, t[2] as i32]))
                .fold(0, |h, t| (h ^ ((t[2] as u64) << 8 | t[1] as u64 | (t[0] as u64 + 1) << 16)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)),
        }
    }
}

impl Air {
    fn of(win: &Window, s: &State, whose: usize, r: u32) -> Air {
        let n = s.projectiles().iter().filter(|p| p.owner as usize == whose).count();
        let (mut shots, mut on) = (Vec::with_capacity(n), Vec::with_capacity(16 * n));
        for p in s.projectiles().iter().filter(|p| p.owner as usize == whose) {
            win.flight(p, r as i32, |k, t| on.push(Air::spot(k as usize, t)));
            shots.push((p.damage, on.len() as u32));
        }
        let frost = s
            .areas()
            .iter()
            .filter(|a| a.owner as usize == whose)
            .map(|a| Frost { at: a.pos, radius: a.radius, on: Frost::tiles(&win.e.map, a.pos, a.radius), slow: a.slow, goes: (a.explodes_tick - s.tick).clamp(0, r as i32) as usize, damage: a.damage })
            .filter(|a| a.slow > 0 || a.goes < r as usize)
            .collect();
        let mut v = Air { shots, on, frost, ids: Vec::new() };
        v.ids = v.flights().map(|(hurts, on)| {
            let h = on.iter().fold(0, |h, v| Air::add(h, *v));
            (h ^ hurts as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ h >> 31
        }).chain(v.frost.iter().map(|f| {
            let h = (f.at[0] as u64 | (f.at[1] as u64) << 8 | (f.radius as u64) << 16 | (f.slow as u64) << 24 | (f.goes as u64) << 32 | 1 << 40).wrapping_mul(0x1656_67B1_9E37_79F9);
            (h ^ f.damage as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ h >> 31
        })).collect();
        v
    }

    /// The tile `t` in tick `k` as a number.
    #[inline]
    fn spot(k: usize, t: P) -> u32 {
        (t[1] as u32) << 8 | t[0] as u32 | (k as u32 + 1) << 16
    }

    #[inline]
    fn add(h: u64, spot: u32) -> u64 {
        (h ^ spot as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23)
    }

    /// Each shot's damage and tiles.
    fn flights(&self) -> impl Iterator<Item = (i32, &[u32])> {
        let mut from = 0;
        self.shots.iter().map(move |(hurts, to)| {
            let on = &self.on[from..*to as usize];
            from = *to as usize;
            (*hurts, on)
        })
    }

    /// How the `i`-th of it (as in `ids`) touches the tiles of `why`, as a number: 0 not at all.
    fn touch(&self, map: &victris_engine::map::MapData, why: &Why, i: usize) -> u64 {
        if let Some((hurts, to)) = self.shots.get(i) {
            let from = if i == 0 { 0 } else { self.shots[i - 1].1 as usize };
            let mut h = 0;
            for v in &self.on[from..*to as usize] {
                let at = (v >> 8 & 255) as usize * map.w as usize + (v & 255) as usize;
                if why.hit.get((v >> 16) as usize - 1).is_some_and(|w| w[at >> 6] >> (at & 63) & 1 != 0) {
                    h = Air::add(h, *v);
                }
            }
            return if h == 0 { 0 } else { (h ^ *hurts as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ h >> 31 };
        }
        let f = &self.frost[i - self.shots.len()];
        let h = f.does(map, why);
        let goes = if f.goes < why.hit.len() { f.damage as u64 + 1 } else { 0 };
        if h == 0 { 0 } else { (h ^ f.slow as u64 ^ goes << 8).wrapping_mul(0x1656_67B1_9E37_79F9) ^ h >> 29 }
    }

    /// What of it touches the tiles of `why`, and how: a number for each that does, in order, in
    /// `to`.
    fn against<'t>(&self, map: &victris_engine::map::MapData, why: &Why, to: &'t mut Touched) -> &'t [u64] {
        let mut n = 0;
        for i in 0..self.ids.len() {
            let v = self.touch(map, why, i);
            if v != 0 {
                to[n] = v;
                n += 1;
            }
        }
        let l = &mut to[..n];
        if n > 1 {
            l.sort_unstable();
        }
        l
    }

    /// A number for each of them; with `near` only for those that can meet a fighter on that
    /// tile, which in tick `k` is no farther from there than that says.
    fn with(&self, near: Option<(P, &[i32; LONG + 2])>) -> Vec<u64> {
        let shots = self.flights().map(|(_, on)| {
            near.is_none_or(|(you, far)| on.iter().any(|v| ((v & 255) as i32 - you[0]).abs().max((v >> 8 & 255) as i32 - you[1]).max(you[1] - (v >> 8 & 255) as i32) <= far[(v >> 16) as usize - 1]))
        });
        let frost = self.frost.iter().map(|f| near.is_none_or(|(you, far)| (f.at[0] - you[0]).abs().max((f.at[1] - you[1]).abs()) <= f.radius + far[f.goes]));
        let mut all: Vec<u64> = self.ids.iter().zip(shots.chain(frost)).filter(|k| k.1).map(|k| *k.0).collect();
        all.sort_unstable();
        all
    }
}

/// Up to this many `Hold`s in one place what is in the air is held against them each time.
const FEW: usize = 8;

/// Room for a number for everything one fighter can have in the air.
type Touched = [u64; victris_engine::state::MAX_PROJECTILES + victris_engine::state::MAX_AREAS];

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
            let air = &on.air[a];
            // (few are not worth remembering)
            let few = l.first.len() < FEW;
            let Met { at, rows } = &mut *l.met.borrow_mut();
            let mut mine = [0u32; std::mem::size_of::<Touched>() / 8];
            if !few {
                for (id, n) in air.ids.iter().zip(&mut mine) {
                    *n = *at.entry(*id).or_insert_with(|| {
                        rows.push(Vec::new());
                        rows.len() as u32 - 1
                    });
                    rows[*n as usize].resize(l.first.len().div_ceil(64), [0; 2]);
                }
            }
            let mine = &mine[..if few { 0 } else { air.ids.len() }];
            for (w, first) in l.first.chunks(64).enumerate() {
                let out = mine.iter().fold(0, |o, n| o | rows[*n as usize][w][1]);
                let mut left = !out & (u64::MAX >> (64 - first.len()));
                while left != 0 {
                    let b = left.trailing_zeros() as usize;
                    left &= left - 1;
                    let (v, wait) = &first[b];
                    if *v > need || !on.wait[a].iter().zip(wait).fold(true, |y, (n, h)| y & (n <= h)) {
                        continue;
                    }
                    let q = &l.rest[w * 64 + b];
                    // (more in the air against `a` can end the game sooner, and with it what the
                    // other would still have got from a pad)
                    if !within(&q.with, &on.all[o]) || on.dies[a] && on.heals[o] && !within(&on.meets[o], &q.with) {
                        continue;
                    }
                    let much = |i: usize| {
                        let t = air.touch(map, &q.why, i);
                        t != 0 && !q.against.contains(&t)
                    };
                    if mine.iter().enumerate().any(|(i, n)| {
                        let row = &mut rows[*n as usize][w];
                        if row[0] >> b & 1 != 0 {
                            return false;
                        }
                        let much = much(i);
                        row[0] |= 1 << b;
                        row[1] |= (much as u64) << b;
                        much
                    }) || few && (0..air.ids.len()).any(much) {
                        continue;
                    }
                    let mut now = Touched::default();
                    let now = air.against(map, &q.why, &mut now);
                    if now == q.against || within(now, &q.against) && !(q.dies && on.heals[a]) {
                        found = Some((*v, q.why.clone()));
                        if !least {
                            return found;
                        }
                        need = *v - 1e-9;
                    }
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
        let against = on.air[a].against(map, &why, &mut Touched::default()).to_vec();
        let l = self.holds.entry(on.key(a, floor)).or_default();
        l.first.push((v, on.most[a]));
        l.rest.push(Hold { why, against, with: on.meets[1 - a].clone(), dies: on.dies[1 - a] });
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

    /// By tick, the numbers (y times the map's width plus x) of the tiles where a shot would matter,
    /// and of those from which a step is made that a frost could slow.
    fn json(&self) -> serde_json::Value {
        let l = |on: &[Tiles]| on.iter().map(|t| (0..448).filter(|n| t[n >> 6] >> (n & 63) & 1 != 0).collect::<Vec<usize>>()).collect::<Vec<_>>();
        json!({ "hit": l(&self.hit), "slow": l(&self.slow) })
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
            let (from, to) = ((f[0] - far).max(0), (f[0] + far).min(e.map.w - 1));
            // (a row of tiles at a time: it lies in one word or in two)
            let row = (1u128 << (to - from + 1)) - 1;
            for y in (f[1] - far).max(0)..=(f[1] + far).min(e.map.h - 1) {
                let n = (y * e.map.w + from) as usize;
                let l = row << (n & 63);
                v.hit[k][n >> 6] |= l as u64;
                if (l >> 64) as u64 != 0 {
                    v.hit[k][(n >> 6) + 1] |= (l >> 64) as u64;
                }
            }
            if k + 1 < r as usize {
                v.slow[k + 1] = v.hit[k];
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

    /// Where it is kept: by what matters in the situation (`k`, seen from fighter `x`), and by all
    /// that decides when the fighters can go. Two situations can be worth the same because a dash or
    /// a step does not matter in either, and yet only in one of them is the turn there is one: what
    /// an answer rests on is the turns it was found with. `kind`: of what.
    fn key(k: u128, s: &State, x: usize, kind: u64, r: u32) -> u128 {
        let mut h = [kind, 0x9E37_79B9_7F4A_7C15];
        let mut add = |v: u64| {
            h[0] = (h[0] ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
            h[1] = (h[1].rotate_left(31) ^ v.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
        };
        let d = r as i32;
        for f in [&s.fighters[x], &s.fighters[1 - x]] {
            let busy = if f.state == FState::Idle { 0 } else { (f.state_end - s.tick + 1).clamp(0, d) + 1 };
            // (an attack that cannot reach the other in these ticks is not in `k`, and moves
            // nobody; one that can is)
            add([f.cd_move, f.cd_dash].iter().fold(busy as u64, |v, t| v << 8 | (*t).clamp(0, d) as u64));
        }
        k ^ ((h[0] as u128) << 64 | h[1] as u128)
    }

    /// The same in another place, where the two stand to each other as in the first when each is seen
    /// in its picture. None when one of the tiles is not on the map there.
    fn moved(&self, map: &MapData, from: Place, to: Place) -> Option<Why> {
        let sym = |id: u8| marshal::store::SYMS.iter().find(|q| q.id() == id);
        let (a, b) = (sym(from.1)?, sym(to.1)?.back());
        let (from, to) = (from.0[0], to.0[0]);
        let put = |l: &Vec<Tiles>| -> Option<Vec<Tiles>> {
            let mut out = vec![[0; 7]; l.len()];
            for (out, l) in out.iter_mut().zip(l) {
                for n in spots(l) {
                    let p = [n as i32 % map.w - from[0], n as i32 / map.w - from[1]];
                    let p = b.v(a.v(p));
                    let p = [p[0] + to[0], p[1] + to[1]];
                    if p[0] < 0 || p[1] < 0 || p[0] >= map.w || p[1] >= map.h {
                        return None;
                    }
                    Why::add(out, map.w, p);
                }
            }
            Some(out)
        };
        Some(Why { hit: put(&self.hit)?, slow: put(&self.slow)? })
    }
}

/// Where the two stand, the one it is seen from first, and the picture that is seen in
/// (`Window::key`).
type Place = ([P; 2], u8);

/// What an answer rests on, and the place it was found in.
struct Noted<T> {
    v: i32,
    why: T,
    at: Place,
}

/// The place of `s`, seen from fighter `x` in the picture `sym`.
fn place(s: &State, x: usize, sym: u8) -> Place {
    ([s.fighters[x].pos, s.fighters[1 - x].pos], sym)
}

impl<T> Noted<T> {
    /// Whether it can be brought over to `s`, seen from fighter `x` in a picture with the same key:
    /// the key holds how the two stand to each other and what lies around them only where they can
    /// come to do with each other.
    fn fits(&self, win: &Window, s: &State, r: u32, at: Place) -> bool {
        self.at == at || MOVE_WHYS.load(std::sync::atomic::Ordering::Relaxed) && win.look(s, r).touch()
    }
}

/// --move-whys 0: what an answer rests on is only used again in the place it was found in
static MOVE_WHYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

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
        let Some(why) = self.why.clone() else { return };
        let at = place(s, seat, k.1);
        self.kept.entry(Why::key(k.0, s, seat, 0, r)).or_default()[at_least as usize] = Some(Noted { v, why, at });
    }

    /// `whole` for the situation `s`, just solved, seen from fighter `x`.
    fn note_whole(&mut self, k: (u128, u8), s: &State, x: usize, r: u32, whole: Whole) {
        if self.worths.len() >= WHYS_KEPT.load(std::sync::atomic::Ordering::Relaxed) {
            self.worths.clear();
        }
        self.worths.insert(Why::key(k.0, s, x, 1, r), Noted { v: 0, why: whole, at: place(s, x, k.1) });
    }

    fn recall_whole(&self, win: &Window, k: (u128, u8), s: &State, x: usize, r: u32) -> Option<Whole> {
        let at = place(s, x, k.1);
        let had = self.worths.get(&Why::key(k.0, s, x, 1, r)).filter(|q| q.fits(win, s, r, at))?;
        if had.at == at {
            return Some(had.why.clone());
        }
        let [a, b] = [0, 1].map(|z| had.why[z].moved(&win.e.map, had.at, at));
        Some(std::rc::Rc::new([a?, b?]))
    }

    /// `why` for an answer looked up: `seat` can guarantee at least `v`, or no more than that.
    fn recall(&mut self, win: &Window, k: (u128, u8), s: &State, seat: usize, r: u32, v: i32, at_least: bool) -> bool {
        let who = if at_least { seat } else { 1 - seat };
        if k.0 == win.quiet(s, r) {
            // (nothing can happen: each may as well stay)
            self.why = Some(std::rc::Rc::new(Why::still(win.e, s, who, r)));
            return true;
        }
        let at = place(s, seat, k.1);
        let had = self.kept.get(&Why::key(k.0, s, seat, 0, r)).and_then(|q| q[at_least as usize].as_ref());
        let had = had.filter(|q| (if at_least { q.v >= v } else { q.v <= v }) && q.fits(win, s, r, at));
        let had = had.and_then(|q| if q.at == at { Some(q.why.clone()) } else { q.why.moved(&win.e.map, q.at, at).map(std::rc::Rc::new) });
        TOLD[(had.is_none() as usize) * 8 + (r as usize).min(7)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let known = had.is_some();
        self.why = Some(had.unwrap_or_else(|| std::rc::Rc::new(Why::anywhere(win.e, s, who, r))));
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
    /// how far the guesses were off, by the ticks they were made with
    above: [Above; LONG + 1],
    /// by whose turns are put in order and the other's turn: the place in `list` each of them
    /// leads to, plus one (0: not looked up yet)
    row: [HashMap<usize, Vec<u32>>; 2],
    /// how often the guesses were looked at: each is made once a look
    looks: u32,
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
/// the place in `Kids::bases` of why; by the other's turns, those asked about only, in blocks of
/// `BLOCK` of its own: few turns out of a thousand are often all that is shown.
#[derive(Default)]
struct Most {
    /// how many blocks its turns take
    n: usize,
    /// for each of the other's turns: where its part of `at` begins, plus one (0: none yet)
    rows: Vec<u32>,
    /// for each block of a row its place in `of` (0: the one with nothing shown)
    at: Vec<u32>,
    of: Vec<[(f64, u32); BLOCK]>,
}

/// (tables no longer used, so that new ones need no new memory)
type Shells = (Vec<u32>, Vec<u32>, Vec<[(f64, u32); BLOCK]>);
thread_local!(static SHELLS: std::cell::RefCell<Vec<Shells>> = const { std::cell::RefCell::new(Vec::new()) });

impl Most {
    #[inline]
    fn get(&self, q: usize, o: usize) -> (f64, u32) {
        match self.rows.get(o) {
            Some(k) if *k > 0 => self.of[self.at[*k as usize - 1 + q / BLOCK] as usize][q % BLOCK],
            _ => (f64::INFINITY, 0),
        }
    }

    /// The row of the other's turn `o`. `n`, `m`: how many turns the side and the other have.
    fn row(&mut self, n: usize, m: usize, o: usize) -> usize {
        if self.rows.is_empty() {
            (self.rows, self.at, self.of) = SHELLS.with(|s| s.borrow_mut().pop()).unwrap_or_default();
            self.n = n.div_ceil(BLOCK);
            self.rows.resize(m, 0);
            self.of.push([(f64::INFINITY, 0); BLOCK]);
        }
        if self.rows[o] == 0 {
            self.rows[o] = self.at.len() as u32 + 1;
            self.at.resize(self.at.len() + self.n, 0);
        }
        self.rows[o] as usize - 1
    }

    /// What is kept for the turn `q` in a `row`, to be written.
    #[inline]
    fn slot(&mut self, row: usize, q: usize) -> &mut (f64, u32) {
        let at = &mut self.at[row + q / BLOCK];
        if *at == 0 {
            *at = self.of.len() as u32;
            self.of.push([(f64::INFINITY, 0); BLOCK]);
        }
        &mut self.of[*at as usize][q % BLOCK]
    }
}

impl Drop for Most {
    fn drop(&mut self) {
        if self.rows.is_empty() || self.of.capacity() > 1 << 14 {
            return;
        }
        let mut kept = (std::mem::take(&mut self.rows), std::mem::take(&mut self.at), std::mem::take(&mut self.of));
        (kept.0.clear(), kept.1.clear(), kept.2.clear());
        // (none is left to keep it in when the thread ends)
        let _ = SHELLS.try_with(|s| {
            let mut s = s.borrow_mut();
            if s.len() < 64 {
                s.push(kept);
            }
        });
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

/// Where the bounds of a situation are kept, by seat, and what `Hold`s are held against: made
/// when first asked for, for one number of ticks.
#[derive(Default)]
struct Seen {
    spot: [Option<Spot>; 2],
    on: Option<std::rc::Rc<Stand>>,
}

struct Kid {
    st: std::rc::Rc<State>,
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
    /// for each side, what it was shown to get more than
    over: [f64; 2],
    /// what its worth rests on, when that is known, and its key
    whole: Option<Whole>,
    key: Option<(u128, u8)>,
    /// its keys for fewer ticks, by ticks (0: not made yet)
    keys: Vec<u128>,
    /// what the bound search makes of it first
    seen: Seen,
    /// is the game over
    over_now: bool,
    /// what it seemed worth, with how many ticks, and when it was looked at (`Kids::looks`)
    seemed: (f64, u32, u32),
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

impl Drop for Kids {
    fn drop(&mut self) {
        self.list.drain(..).for_each(|k| unplaced(k.st));
    }
}

/// By how much the situations solved so far came out above what they had seemed worth to `c.x`:
/// sum and number of all, of those after a move of one side (by whose), and after both moves.
#[derive(Default)]
struct Above {
    all: (f64, f64),
    one: [HashMap<u16, (f64, f64)>; 2],
    both: HashMap<(u16, u16), (f64, f64)>,
}

impl Above {
    fn add(&mut self, m: (u16, u16), by: f64) {
        let [ours, theirs] = &mut self.one;
        for k in [&mut self.all, ours.entry(m.0).or_default(), theirs.entry(m.1).or_default(), self.both.entry(m).or_default()] {
            k.0 += by;
            k.1 += 1.0;
        }
    }

    /// What to expect after the moves `m`: the average, moved by those of each move and of both
    /// the further the more of them there are.
    fn at(&self, m: (u16, u16)) -> f64 {
        if self.all.1 == 0.0 {
            return 0.0;
        }
        let beyond = |k: Option<&(f64, f64)>, v: f64| k.map_or(0.0, |k| (k.0 - k.1 * v) / (k.1 + 1.0));
        let all = self.all.0 / (self.all.1 + 1.0);
        let one = all + beyond(self.one[0].get(&m.0), all) + beyond(self.one[1].get(&m.1), all);
        one + beyond(self.both.get(&m), one)
    }
}

impl Kids {
    fn new(c: &Ctx, s: &State, side: [std::rc::Rc<Listed>; 2], r: u32) -> Kids {
        let fold = Fold::new(c, side, r);
        let calm = [c.x, 1 - c.x].map(|a| c.kill.uses_holds() && (pads_near(c.e, s, a, r, PadKind::Health) == 0 && !endworth::on() || s.fighters[1 - a].hp > harm(c.e, s, a, r).1));
        Kids { row: Default::default(), looks: 0, calm, fold, got: HashMap::with_capacity_and_hasher(56, Default::default()), list: Vec::with_capacity(32), shown: Default::default(), tops: Default::default(), starts: Default::default(), most: Default::default(), bases: Vec::new(), added: None, said: None, above: Default::default() }
    }

    fn basis(&mut self, b: Basis) -> u32 {
        self.bases.push(b);
        self.bases.len() as u32 - 1
    }

    /// Side `z` gets no more than `v` with its turn `q` against `o`, by `bases[why]`. `kind`: see
    /// `most`.
    fn at_most(&mut self, kind: usize, z: usize, q: usize, o: usize, v: f64, why: u32) {
        let (n, m) = (self.fold.side[z].turns.len(), self.fold.side[1 - z].turns.len());
        let l = &mut self.most[kind][z];
        if v < l.get(q, o).0 {
            let row = l.row(n, m, o);
            *l.slot(row, q) = (v, why);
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
        let l = &mut self.most[kind][z];
        let row = l.row(side.turns.len(), self.fold.side[1 - z].turns.len(), o);
        let check = WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed);
        let mut told = Vec::new();
        for (k, aim) in shots {
            if v < l.get(*k as usize, o).0 && touch.misses(ways, moved, *aim) {
                *l.slot(row, *k as usize) = (v, why);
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
                    let (st, g) = (self.list[n].st.clone(), self.list[n].g as f64 * if z == 0 { 1.0 } else { -1.0 });
                    let w = g + by_itself(c, &st, self.fold.r - 1, if z == 0 { c.x } else { 1 - c.x });
                    let wrong = !c.stop && w > v + 1e-6;
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("MOST WRONG with {} ticks to go: no more than {v}, {w} by itself: {:?} {:?} at {}", self.fold.r, lists[0][i], lists[1][j], short_state(s));
                    }
                }
            }
        }
    }

    /// The most any turn of side `z` but `own` was shown to get against the mix `on`, when none is
    /// left that gets more than `need` or that this does not know of, else `need`; and `to` anew:
    /// what that rests on.
    #[allow(clippy::too_many_arguments)]
    fn tight(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, own: &[usize], on: &[(f64, usize)], need: f64, to: &mut Why) -> Option<f64> {
        let l: Vec<usize> = (0..lists[z].len()).filter(|q| !own.contains(q)).collect();
        let v = l.iter().map(|q| self.mix(z, *q, on)).fold(f64::NEG_INFINITY, f64::max);
        if v > need + 1e-9 {
            return None;
        }
        to.clear();
        self.rests(c, s, lists, z, &l, on, to);
        Some(v)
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
        self.sent(c, s, z, i, j).map(|q| q.does(&c.e.map, why))
    }

    /// The shot or the frost itself, for `does` on one `Why` after the other.
    fn sent(&mut self, c: &mut Ctx, s: &State, z: usize, i: usize, j: usize) -> Option<Sent> {
        let ((a, aim), (b, bim)) = (self.fold.side[0].of[i], self.fold.side[1].of[j]);
        let (a, b) = (a as usize, b as usize);
        let q = self.fold.base(c, s, a, b);
        if q.over {
            return None;
        }
        let t = if z == 0 { i } else { j };
        // (where the move ended, before any push)
        let (ra, rb) = (self.fold.side[0].bare[a] as usize, self.fold.side[1].bare[b] as usize);
        if self.fold.side[z].arm[t].1 == 2 {
            let AttackIn::Named { attack, target: TargetIn::Tile(at) } = self.fold.side[z].bodies[if z == 0 { a } else { b }].attack else { return None };
            let AttackKind::Area { fuse, radius, range, slow } = c.e.rules.attacks[attack as usize].kind else { return None };
            if fuse < 1 {
                return None;
            }
            // thrown from where the move ended: where the rules refuse that there is no frost,
            // and it is still ready
            let from = if (ra, rb) == (a, b) { q.at[z] } else { self.fold.base(c, s, ra, rb).at[z] };
            let far = (from[0] - at[0]).abs().max((from[1] - at[1]).abs());
            if far == 0 || far > range.min(c.e.rules.sight_radius) || c.e.map.is_wall(at) || !c.e.map.has_line_of_sight(from, at) {
                return None;
            }
            // (a `Why` is of the tick after this one on)
            return Some(Sent::Frost(Frost { at, radius, on: Frost::tiles(&c.e.map, at, radius), slow, goes: fuse as usize - 1, damage: 0 }));
        }
        let aim = if z == 0 { aim } else { bim }?;
        let moved = if (ra, rb) == (a, b) { q.at[z] } else { self.fold.base(c, s, ra, rb).at[z] };
        let dir = [aim[0] - moved[0], aim[1] - moved[1]];
        let ways = self.fold.ways.filter(|w| dir[0].abs().max(dir[1].abs()) <= w.lines.wide)?;
        let line = ways.lines.of[ways.lines.at(dir)];
        if line == NONE {
            return None;
        }
        let way = ways.from(q.at[z]).way(line);
        let now = way.iter().take_while(|t| t[0] == 0).count();
        if !q.dash[1 - z] && way[..now].iter().any(|t| [t[1] as i32, t[2] as i32] == q.at[1 - z]) {
            return None;
        }
        Some(Sent::Shot(&way[now..]))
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
            let (mut st, gain) = (*self.list[n].st, sign * self.list[n].g as f64);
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
                    let st = self.list[n].st.clone();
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
        let st = self.list[n].st.clone();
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
                let mut sent = None;
                let had = l.iter().find(|q| q.seat == seat && q.at_least == at_least && (if at_least { q.v >= beta } else { q.v <= alpha }) && { let now = sent.get_or_insert_with(|| self.sent(c, s, z, i, j)).as_ref().map(|k| k.does(&c.e.map, &q.why)); self.fits(z, now, q.on) }).map(|q| (q.v, q.why.clone()));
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
                        let peek = std::mem::take(&mut c.kill.peek);
                        let w = d + pure(c, seat, &self.list[n].st, self.fold.r - 1, v - d - at_least as i32, v - d + !at_least as i32);
                        c.kill.peek = peek;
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
        c.kill.why = None;
        let v = d + self.bound(c, seat, n, alpha - d, beta - d);
        if c.stop || !on || c.kill.unknown {
            return v;
        }
        let at_least = v >= beta;
        let st = &self.list[n].st;
        // (known without a search: from the bounds kept with it, or the game is over)
        let why = c.kill.why.take().unwrap_or_else(|| {
            if st.result.is_some() {
                std::rc::Rc::new(Why::of(r))
            } else if let Some(w) = &self.list[n].why[seat][at_least as usize] {
                w.clone()
            } else {
                std::rc::Rc::new(Why::anywhere(c.e, st, if at_least { seat } else { 1 - seat }, r))
            }
        });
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
        let mut sent = None;
        let had = l.iter().any(|q| q.seat == seat && q.at_least == at_least && (if at_least { -q.v } else { q.v }) as f64 <= need && { let now = sent.get_or_insert_with(|| self.sent(c, s, z, i, j)).as_ref().map(|k| k.does(&c.e.map, &q.why)); self.fits(z, now, q.on) });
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
            let (g, over, other) = (had.g, had.st.result.is_some(), had.st.clone());
            let mut wrong = endworth::gain(c.e, s, &st, r + 1, c.x) != g || st.result.is_some() != over;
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
        let st = self.fold.play(c, s, ours[i], theirs[j], i, j);
        let g = endworth::gain(c.e, s, &st, self.fold.r, c.x);
        let over = st.result.is_some();
        let (least, most) = if over { ([0; 2], [0; 2]) } else { ([-INF; 2], [INF; 2]) };
        self.list.push(Kid { st, moves: (self.fold.side[0].arm[i].0, self.fold.side[1].arm[j].0), g, worth: if over { 0.0 } else { f64::NAN }, near: if over { 0.0 } else { f64::NAN }, asked: over, least, most, why: Default::default(), over: [f64::NEG_INFINITY; 2], whole: None, key: None, keys: Vec::new(), seen: Seen::default(), over_now: over, seemed: (0.0, 0, 0) });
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
        let v = pure_seen(c, seat, &k.st, self.fold.r - 1, alpha, beta, Some(&mut k.seen));
        if c.kill.unknown {
            return v;
        }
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
    /// as is known, else with the few that are quickly solved (`--seems`); and with how many.
    fn seems(&mut self, c: &mut Ctx, n: usize) -> (f64, u32) {
        let r = self.fold.r;
        let k = &mut self.list[n];
        if k.st.result.is_some() {
            return (0.0, r - 1);
        }
        let quick = r.saturating_sub(SEEMS.load(std::sync::atomic::Ordering::Relaxed)).max(1);
        for d in (quick + 1..r.saturating_sub(1)).rev() {
            if let Some(w) = c.near.and_then(|t| t.worths.get(k.key_for(c.win, c.x, d))) {
                return (w.v, d);
            }
        }
        if quick > 1 {
            let had = (c.kill.whole.take(), c.kill.seed.take());
            let v = value(c, &self.list[n].st, quick);
            (c.kill.whole, c.kill.seed) = had;
            return (v, quick);
        }
        (self.near(c, n), 1)
    }

    /// The guesses are looked at once more.
    fn look(&mut self) -> u32 {
        self.looks += 1;
        self.looks
    }

    /// `seems`, made again when that was before the look `now`.
    #[inline]
    fn seemed(&mut self, c: &mut Ctx, n: usize, now: u32) -> (f64, u32) {
        let (v, d, at) = self.list[n].seemed;
        if at == now {
            return (v, d);
        }
        let (v, d) = self.seems(c, n);
        self.list[n].seemed = (v, d, now);
        (v, d)
    }

    /// What the pair `i`, `j`, which leads to the situation `n`, can be expected to be worth to
    /// `c.x`, the tick's gain included: what it seems (in the look `now`), moved by how far that
    /// was off for those solved so far, and no more or less than was shown of it. Only a guess:
    /// which turns are tried first and which pairs are worked out hang on it, never a worth.
    /// `off`: by the ticks it seems so with, the moves last asked for and how far off after those.
    #[inline]
    fn expect(&mut self, c: &mut Ctx, i: usize, j: usize, n: usize, now: u32, off: &mut [((u16, u16), f64); LONG + 1]) -> f64 {
        let g = self.list[n].g as f64;
        if self.list[n].over_now {
            return g;
        }
        let (v, d) = self.seemed(c, n, now);
        let k = &self.list[n];
        let off = &mut off[d as usize];
        if off.0 != k.moves {
            *off = (k.moves, self.above[d as usize].at(k.moves));
        }
        let v = g + v + off.1;
        // (one shown to get more than so much mostly gets a good deal more)
        let lo = (g + k.least[c.x] as f64).max(-self.most[0][1].get(j, i).0).max(g + k.over[0] + 2.0);
        let hi = (g - k.least[1 - c.x] as f64).min(self.most[0][0].get(i, j).0).min(g - k.over[1] - 2.0);
        v.min(hi).max(lo)
    }

    /// Side `z`'s turns against the other's mix, by what they seem worth: with a tick less than
    /// is asked here where that is known, else with one tick.
    fn likely(&mut self, c: &mut Ctx, s: &State, lists: [&[RawTurn]; 2], z: usize, met: &[(f64, usize)]) -> Vec<usize> {
        let n = lists[z].len();
        let pair = |q: usize, o: usize| if z == 0 { (q, o) } else { (o, q) };
        // (a mix changes little from one look to the next: most of these are known)
        let mut rows: Vec<Vec<u32>> = met.iter().map(|(_, o)| self.row[z].remove(o).unwrap_or_default()).collect();
        if rows.iter().any(|l| l.is_empty()) {
            rows.iter_mut().filter(|l| l.is_empty()).for_each(|l| l.resize(n, 0));
            for q in 0..n {
                for (l, (_, o)) in rows.iter_mut().zip(met).filter(|l| l.0[q] == 0) {
                    let (i, j) = pair(q, *o);
                    l[q] = self.at(c, s, lists[0], lists[1], i, j) as u32 + 1;
                }
            }
        }
        let now = self.look();
        let mut l: Vec<(f64, usize)> = (0..n).map(|q| (-0.0, q)).collect();
        for (row, (w, o)) in rows.iter().zip(met) {
            let mut off = [((u16::MAX, u16::MAX), 0.0); LONG + 1];
            for (k, n) in l.iter_mut().zip(row) {
                let (i, j) = pair(k.1, *o);
                k.0 += w * self.expect(c, i, j, *n as usize - 1, now, &mut off);
            }
        }
        for (row, (_, o)) in rows.into_iter().zip(met) {
            self.row[z].insert(*o, row);
        }
        if z == 0 {
            l.iter_mut().for_each(|k| k.0 = -k.0);
        }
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
                let (key, sym) = k.seen.spot[c.x].get_or_insert_with(|| Spot::of(c, c.x, &k.st, r)).id();
                k.key = Some((key, sym));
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
            // (nearer the end a guess is off as often one way as the other)
            if self.fold.r >= ORDER.load(std::sync::atomic::Ordering::Relaxed) {
                let (w, d) = self.seems(c, n);
                self.above[d as usize].add(self.list[n].moves, v - w);
            }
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
            k.whole = k.key.and_then(|q| if q.0 == c.win.quiet(&k.st, r) { Some(std::rc::Rc::new([1 - c.x, c.x].map(|i| Why::still(c.e, &k.st, i, r)))) } else { c.kill.recall_whole(c.win, q, &k.st, c.x, r) });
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
        let mut sent = None;
        if let Some(l) = self.tops.remove(&f) {
            // (the least first)
            for t in l.iter().take_while(|t| t.v <= enough) {
                let now = sent.get_or_insert_with(|| self.sent(c, s, z, i, j)).as_ref().map(|k| k.does(&c.e.map, &t.whole[z]));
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
                let now = sent.get_or_insert_with(|| self.sent(c, s, z, i, j)).as_ref().map(|k| k.does(&c.e.map, &q.why));
                if self.fits(z, now, q.on) {
                    found = Some((-q.v as f64, Reason::Bound(q.why.clone())));
                }
            }
            self.shown.insert(f, l);
        }
        if let (Some((v, reason)), true) = (&found, self.fold.r as i32 >= WHY_FROM.load(std::sync::atomic::Ordering::Relaxed) && WHY_CHECK.load(std::sync::atomic::Ordering::Relaxed)) {
            let n = self.at(c, s, lists[0], lists[1], i, j);
            let st = self.list[n].st.clone();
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
static VOLLEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
/// --volleys-bound R: the same in the search for bounds
static VOLLEYS_BOUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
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
    /// for each of these lists its number among all there are (0: empty), by tile and then tick
    told: Vec<u32>,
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

    fn from(&'static self, p: P) -> &'static Fan {
        let e = self.e;
        self.of[(p[1] * e.map.w + p[0]) as usize].get_or_init(|| {
            let mut f = Fan { ends: vec![0], tiles: Vec::new(), starts: Vec::new(), by: Vec::new(), told: Vec::new() };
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
            static LISTS: std::sync::Mutex<Option<HashMap<Vec<u16>, u32>>> = std::sync::Mutex::new(None);
            let mut lists = LISTS.lock().unwrap();
            let lists = lists.get_or_insert_with(Default::default);
            f.told = vec![0; on.len()];
            for (at, l) in on.iter().enumerate().filter(|l| !l.1.is_empty()) {
                let next = lists.len() as u32 + 1;
                f.told[at % tiles * self.ticks as usize + at / tiles] = match lists.get(l) {
                    Some(n) => *n,
                    None => *lists.entry(l.clone()).or_insert(next),
                };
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
    if all.len() >= room(4000) {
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

/// A pair of bodies two ticks from the end with nothing in the air, side 0 being the fighter
/// that shows its turns. What flies takes hp and moves nobody, so situations that differ only in
/// that, and in hp that are enough either way, share these (`Floor`).
struct Bare {
    fighters: [victris_engine::state::Fighter; 2],
    pads: [victris_engine::state::Pad; MAX_PADS],
    areas: [victris_engine::state::Area; victris_engine::state::MAX_AREAS],
    n_areas: u8,
    zone_radius: i32,
    /// `Base` of it, by side
    at: [P; 2],
    dash: [bool; 2],
    far: [i8; 2],
    /// the hp each side loses in this tick, and what it uses up (`endworth`), to side 0
    lost: [i32; 2],
    spent: i32,
    /// whether each side's shots from before are powered when they hit in this tick
    power: [bool; 2],
    /// whether a pad may heal it in the last tick
    heals: [bool; 2],
    /// a fighter is dead after it, or the game is over
    over: bool,
    /// see `brittle`
    brittle: [i32; 2],
    /// `Duel::slab`, by the hp of each side that matter to it (0: they do not) and who has fired
    slabs: std::cell::RefCell<Vec<([i32; 2], usize, std::sync::Arc<Slab>)>>,
}

impl Bare {
    /// The situation after it, but for what is in the air, with these hp by side.
    fn state(&self, s: &State, seat: usize, hp: [i32; 2]) -> State {
        let mut st = *s;
        st.tick += 1;
        st.n_projectiles = 0;
        (st.fighters, st.pads, st.areas, st.n_areas, st.zone_radius) = (self.fighters, self.pads, self.areas, self.n_areas, self.zone_radius);
        (st.fighters[seat].hp, st.fighters[1 - seat].hp) = (hp[0], hp[1]);
        st
    }

    /// `Duel::slab` for `fired`, with these hp. `own`: whose hp matter to it.
    #[allow(clippy::too_many_arguments)]
    fn slab(&self, c: &mut Ctx, s: &State, seat: usize, hp: [i32; 2], own: [bool; 2], gun: usize, fired: usize) -> std::sync::Arc<Slab> {
        let k = [0, 1].map(|z| if own[z] { hp[z] } else { 0 });
        if let Some(q) = self.slabs.borrow().iter().find(|q| q.0 == k && q.1 == fired) {
            return q.2.clone();
        }
        let mut st = self.state(s, seat, hp);
        for (z, i) in [seat, 1 - seat].into_iter().enumerate() {
            if fired >> z & 1 != 0 {
                st.fighters[i].cd_attack[gun] = c.e.rules.attacks[gun].cooldown;
            }
        }
        let v = slab_of(c, &st, seat);
        self.slabs.borrow_mut().push((k, fired, v.clone()));
        v
    }
}

/// The pairs of moves played so far from one situation two ticks from the end, nothing in the
/// air, for one fighter that shows its turns.
struct Floor {
    listed: [std::rc::Rc<Listed>; 2],
    /// for every pair of bodies its place in `all`, plus one (0: not played)
    met: Vec<u16>,
    all: Vec<std::rc::Rc<Bare>>,
}

/// How many `Floor`s a thread keeps.
const FLOORS: usize = 4096;

impl Floor {
    /// All that decides what the pairs of moves of `s` come to but for what is in the air. The hp
    /// only of a fighter that a pad can heal to the full in this tick, or that can lose it all
    /// without what is in the air.
    fn key(e: &Engine, s: &State, seat: usize) -> u128 {
        let mut h = Hsh(0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);
        let place = places(e, s, 2).any;
        h.add(s.tick as i64 | (seat as i64) << 32 | (s.zone_radius as i64) << 40 | (place as i64) << 48);
        let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        for (i, f) in s.fighters.iter().enumerate() {
            let hp = if f.hp <= harm(e, s, 1 - i, 1).1 || f.hp + 2 * heal > e.rules.max_hp && pads_near(e, s, i, 2, PadKind::Health) > 0 { f.hp + 1 } else { 0 };
            let mut wait = 0;
            for v in [f.cd_move, f.cd_dash].iter().chain(&f.cd_attack[..e.rules.attacks.len()]) {
                wait = wait << 2 | (*v).clamp(0, 2) as i64;
            }
            h.add(f.pos[0] as i64 | (f.pos[1] as i64) << 8 | (hp as i64) << 16 | (f.alive as i64) << 32 | (f.invulnerable as i64) << 33 | (f.state as i64) << 40);
            h.add(wait | (f.ticks_outside as i64) << 32);
            if place {
                h.add(f.cd_move.max(0) as i64 | (f.cd_dash.clamp(0, 2 + endworth::DASH_SOON) as i64) << 32);
            }
            h.add(f.power_until as u32 as i64 | (if f.state == FState::Idle { 0 } else { f.state_end as i64 }) << 32);
        }
        for p in &s.pads[..e.map.pads.len()] {
            h.add(if p.available { 0 } else { (p.respawn_tick - s.tick).clamp(0, if endworth::on() { 2 + endworth::LATE } else { 3 }) as i64 + 1 });
        }
        for a in s.areas() {
            h.add(a.pos[0] as i64 | (a.pos[1] as i64) << 8 | (a.radius as i64) << 16 | (a.damage as i64) << 24 | (a.slow as i64) << 40 | (a.owner as i64) << 48);
            h.add(a.explodes_tick as i64);
        }
        h.out()
    }
}

/// A shot in the air from before, two ticks from the end: whose it is (by side), what it takes
/// unpowered and powered, and the tiles it crosses with nobody in its way: in this tick or not.
struct Flying {
    z: usize,
    takes: [i32; 2],
    on: Vec<(bool, P)>,
}

/// A pair of bodies two ticks from the end, side 0 being the fighter that shows its turns.
struct Duel {
    /// the situation after them, played for this one alone
    st: Option<Box<State>>,
    /// or as others have it too
    ground: Option<std::rc::Rc<Bare>>,
    /// neither: every pair of turns with these bodies is played (the game ends)
    known: bool,
    /// its last tick, by who has fired in this one (1: side 0, 2: side 1) and has no gun left
    slab: [Option<std::sync::Arc<Slab>>; 4],
    /// side 0's gain in this tick without this tick's shots, and what its moves use up
    /// (`endworth`)
    gain: i32,
    spent: i32,
    /// where both are after it
    at: [P; 2],
    /// the hp left after it, and whether a pad may heal one to the full in the last tick
    hp: [i32; 2],
    own: [bool; 2],
    /// whether its slab does not know the last tick if one is hit by a shot in this one
    wary: [bool; 2],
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
    duels: Vec<Duel>,
    /// for every pair of bodies its place in `duels`, plus one (0: not met yet)
    met: Vec<u16>,
    t: i32,
    /// what one hit of the gun takes, by a fighter without power and with it
    hit: [i32; 2],
    gun: usize,
    /// what "no more than" and "at least" rest on (`Why`), when that is asked
    rests: Option<[Why; 2]>,
    /// for a pair `over` has found not to be over: the tiles of the last tick it rests on
    at: Option<u128>,
    floor: Option<std::rc::Rc<std::cell::RefCell<Floor>>>,
    /// what is in the air, once asked
    flying: Option<Vec<Flying>>,
    /// whether the end counts by their place (`places`)
    place: bool,
    /// `answer` is only asked for the turn: what it rests on is not gathered
    quiet: bool,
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
    /// asked for with `open` 2: the most side 0 is sure of in all of the two ticks
    most: i32,
}

/// What `Brink::needs` is asked with `open` 2: not a row against the threshold, but how much the
/// best of them is sure of as things are.
const SURE: usize = 2;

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

impl Duel {
    /// A shot of side `z` in the air crosses the tiles `on` in the last tick (`Slab::spot`).
    fn fly(&mut self, slab: &Slab, z: usize, on: u128, takes: [i32; 2]) {
        if on == 0 || slab.at[1 - z].iter().all(|at| on >> at & 1 == 0) {
            return;
        }
        let l = &mut self.air[1 - z];
        l.resize(slab.at[0].len(), 0);
        for (n, l) in l.iter_mut().enumerate() {
            if on >> slab.at[1 - z][n] & 1 != 0 {
                *l += takes[slab.powered[z][n] as usize] as i16;
            }
        }
    }
}

impl Brink<'_> {
    /// the side in `fold`'s lists of side `z` here (there `c.x` comes first)
    fn side(&self, c: &Ctx, z: usize) -> usize {
        if self.seat == c.x { z } else { 1 - z }
    }

    fn duel(&mut self, c: &mut Ctx, a: usize, b: usize) -> usize {
        let at = a * self.listed[1].bodies.len() + b;
        if self.met[at] > 0 {
            return self.met[at] as usize - 1;
        }
        c.n.duels += 1;
        let d = match self.shared(c, a, b) {
            Some(d) => {
                if FOLD_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
                    let q = self.alone(c, a, b);
                    let same = |k: usize| {
                        let (p, q) = (d.slab[k].as_ref().unwrap(), q.slab[k].as_ref().unwrap());
                        p.at == q.at && p.powered == q.powered && p.loses == q.loses && p.rows == q.rows && p.lost == q.lost && p.bad == q.bad
                    };
                    let wrong = !q.known || d.gain != q.gain || d.at != q.at || d.hp != q.hp || d.own != q.own || d.air != q.air || !same(0);
                    if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
                        eprintln!("GROUND WRONG for {:?} {:?}: {:?} v {:?} at {:?}", self.listed[0].bodies[a], self.listed[1].bodies[b], (d.gain, d.at, d.hp, d.own, &d.air), (q.known, q.gain, q.at, q.hp, q.own, &q.air), self.s);
                    }
                }
                d
            }
            None => self.alone(c, a, b),
        };
        self.duels.push(d);
        self.met[at] = self.duels.len() as u16;
        self.duels.len() - 1
    }

    /// What the bodies `a`, `b` come to with nothing in the air.
    fn ground(&mut self, c: &mut Ctx, a: usize, b: usize) -> std::rc::Rc<Bare> {
        let (s, seat) = (self.s, self.seat);
        let floor = self.floor.get_or_insert_with(|| {
            let k = Floor::key(c.e, s, seat);
            // (the same moves, by the same numbers)
            if let Some(f) = c.kill.floors.get(&k).filter(|f| f.borrow().listed.iter().zip(&self.listed).all(|(p, q)| std::rc::Rc::ptr_eq(p, q) || p.bodies == q.bodies)) {
                return f.clone();
            }
            if c.kill.floors.len() >= FLOORS {
                c.kill.floors.clear();
            }
            let f = std::rc::Rc::new(std::cell::RefCell::new(Floor { listed: self.listed.clone(), met: vec![0; self.met.len()], all: Vec::with_capacity(16) }));
            c.kill.floors.insert(k, f.clone());
            f
        });
        let mut f = floor.borrow_mut();
        let at = a * self.listed[1].bodies.len() + b;
        if f.met[at] > 0 {
            return f.all[f.met[at] as usize - 1].clone();
        }
        let (ta, tb) = (self.listed[0].bodies[a], self.listed[1].bodies[b]);
        let mut st = *s;
        st.n_projectiles = 0;
        if seat == c.x { step_on(c, &mut st, ta, tb) } else { step_on(c, &mut st, tb, ta) };
        let who = [seat, 1 - seat];
        let brittle = who.map(|i| brittle(c, &st, i));
        let g = std::rc::Rc::new(Bare {
            fighters: st.fighters,
            pads: st.pads,
            areas: st.areas,
            n_areas: st.n_areas,
            zone_radius: st.zone_radius,
            at: who.map(|i| st.fighters[i].pos),
            dash: [&ta, &tb].map(|t| matches!(t.dash, DirIn::Dir(_))),
            far: who.map(|i| strays(c.e, &st, i, 0) as i8),
            lost: who.map(|i| s.fighters[i].hp - st.fighters[i].hp),
            spent: if endworth::on() { endworth::left_over(s, &st, 2, seat) } else { 0 },
            power: who.map(|i| [s, &st].iter().any(|s| s.fighters[i].power_until != victris_engine::state::NO_BUFF)),
            heals: who.map(|i| { st.fighters[i].hp = c.e.rules.max_hp; c.last.unwrap().rules.own_hp(&st, i) }),
            over: st.result.is_some(),
            brittle,
            slabs: Default::default(),
        });
        f.all.push(g.clone());
        f.met[at] = f.all.len() as u16;
        g
    }

    /// The pair of bodies from what is known of it with nothing in the air. None: the game is
    /// over after it, or this does not know.
    fn shared(&mut self, c: &mut Ctx, a: usize, b: usize) -> Option<Duel> {
        let g = self.ground(c, a, b);
        if g.over {
            return None;
        }
        let rules = c.last.unwrap().rules;
        if self.flying.is_none() {
            self.flying = Some(self.s.projectiles().iter().map(|p| {
                let mut on = Vec::with_capacity(24);
                c.win.flight(p, 2, |k, t| on.push((k == 0, t)));
                Flying { z: (p.owner as usize != self.seat) as usize, takes: [false, true].map(|power| rules.hit(p.damage, power)), on }
            }).collect());
        }
        let who = [self.seat, 1 - self.seat];
        let mut hp = [0, 1].map(|z| self.s.fighters[who[z]].hp - g.lost[z]);
        // for each shot that flies on, the tiles it crosses in the last tick
        let mut on = [0u128; victris_engine::state::MAX_PROJECTILES];
        for (p, on) in self.flying.as_ref().unwrap().iter().zip(&mut on) {
            let you = g.at[1 - p.z];
            if !g.dash[1 - p.z] && p.on.iter().any(|t| t.0 && t.1 == you) {
                hp[1 - p.z] -= p.takes[g.power[p.z] as usize];
                continue;
            }
            for n in p.on.iter().filter(|t| !t.0).filter_map(|t| Slab::spot(you, t.1)) {
                *on |= 1 << n;
            }
        }
        if hp[0] <= g.brittle[0] || hp[1] <= g.brittle[1] {
            return None;
        }
        // what else is asked of these moves is asked of where they lead
        let (fa, fb, z) = if self.seat == c.x { (a, b, [0, 1]) } else { (b, a, [1, 0]) };
        self.fold.base_is(fa, fb, || Base { at: z.map(|z| g.at[z]), dash: z.map(|z| g.dash[z]), far: z.map(|z| { let mut far = [0; LONG]; far[0] = g.far[z]; far }), over: false });
        let here = lead(self.s, self.seat);
        let mut d = Duel { st: None, ground: None, known: false, slab: Default::default(), gain: counts(hp[0]) - counts(hp[1]) - here, spent: g.spent, at: g.at, hp, own: [false; 2], wary: [false; 2], air: Default::default(), now: [None; 2] };
        let heal = c.e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |h| h.amount);
        let own = [0, 1].map(|z| g.heals[z] && hp[z] + heal > c.e.rules.max_hp);
        let slab = g.slab(c, self.s, self.seat, hp, own, self.gun, 0);
        if !slab.bad {
            d.own = own;
            d.wary = [0, 1].map(|z| own[z] || hp[z] - self.hit[1] <= g.brittle[z]);
            for (p, on) in self.flying.as_ref().unwrap().iter().zip(on) {
                d.fly(&slab, p.z, on, p.takes);
            }
            d.slab[0] = Some(slab);
            d.known = true;
            d.ground = Some(g);
        }
        Some(d)
    }

    /// The pair of bodies played as it is.
    fn alone(&mut self, c: &mut Ctx, a: usize, b: usize) -> Duel {
        let (x, o) = (self.seat, 1 - self.seat);
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (ta, tb) = (self.fold.side[za].bodies[a], self.fold.side[zb].bodies[b]);
        let mut st = Box::new(*self.s);
        let (fa, fb, first, second) = if x == c.x { (a, b, ta, tb) } else { (b, a, tb, ta) };
        step_on(c, &mut st, first, second);
        self.fold.base_of(c, &st, fa, fb);
        let gain = lead(&st, x) - lead(self.s, x);
        let mut d = Duel { st: None, ground: None, known: false, slab: Default::default(), gain, spent: if endworth::on() { endworth::left_over(self.s, &st, 2, x) } else { 0 }, at: [st.fighters[x].pos, st.fighters[o].pos], hp: [st.fighters[x].hp, st.fighters[o].hp], own: [false; 2], wary: [false; 2], air: Default::default(), now: [None; 2] };
        if st.result.is_none() {
            let rules = c.last.unwrap().rules;
            let slab = slab_of(c, &st, x);
            let brittle = [x, o].map(|i| brittle(c, &st, i));
            if !slab.bad && (0..2).all(|z| d.hp[z] > brittle[z]) {
                d.own = [rules.own_hp(&st, x), rules.own_hp(&st, o)];
                d.wary = [0, 1].map(|z| d.own[z] || d.hp[z] - self.hit[1] <= brittle[z]);
                for p in st.projectiles() {
                    // the shot of side `z`
                    let z = (p.owner as usize != x) as usize;
                    let on = rules.crosses(p, st.fighters[if z == 0 { o } else { x }].pos);
                    d.fly(&slab, z, on, [false, true].map(|power| rules.hit(p.damage, power)));
                }
                d.slab[0] = Some(slab);
                d.st = Some(st);
                d.known = true;
            }
        }
        d
    }

    /// The last tick after the pair `n` and these shots of this tick.
    fn slab(&mut self, c: &mut Ctx, n: usize, fired: usize) {
        let d = &mut self.duels[n];
        if d.slab[fired].is_none() {
            if let Some(g) = &d.ground {
                d.slab[fired] = Some(g.slab(c, self.s, self.seat, d.hp, d.own, self.gun, fired));
                return;
            }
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
        let moved = if (ra, rb) == (fa, fb) { q.at[y] } else { let (a, b) = if self.seat == c.x { (ra, rb) } else { (rb, ra) }; self.ground(c, a, b).at[z] };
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
        if let Some(v) = self.duels[n].now[z] {
            return v;
        }
        let (mut t, other) = ([self.l[0][i], self.l[1][j]], 1 - z);
        t[other] = if t[other].attack == AttackIn::None || !shoots(c.e, &t[other]) { t[other] } else { RawTurn { attack: AttackIn::None, ..t[other] } };
        let st = if self.seat == c.x { step(c, self.s, t[0], t[1]) } else { step(c, self.s, t[1], t[0]) };
        let d = &mut self.duels[n];
        let v = d.hp[other] - st.fighters[if other == 0 { self.seat } else { 1 - self.seat }].hp;
        d.now[z] = Some(v);
        v
    }

    /// The rows of the pair `n` that are over `t` in the last tick with the shots `add` in the
    /// air besides those from before (side 0's, side 1's). `fired`: see `Duel::slab`. `hits`:
    /// what each side has lost to the other's shot in this tick. `open` 0: over it once side 0's
    /// own shot crosses all the tiles given; 1: until side 1's shot crosses one of them; `SURE`.
    fn needs(&mut self, c: &mut Ctx, n: usize, fired: usize, hits: [i32; 2], add: [u128; 2], open: usize) -> Needs {
        c.n.needs += 1;
        self.slab(c, n, fired);
        if endworth::on() {
            return self.needs_with_ends(c, n, fired, hits, add, open);
        }
        let d = &self.duels[n];
        let s = d.slab[fired].as_ref().unwrap();
        let hp = [d.hp[0] - hits[0], d.hp[1] - hits[1]];
        if hp[0] <= 0 || hp[1] <= 0 {
            // (the game is over)
            let v = d.gain - loses(hits[0], d.hp[0]) + loses(hits[1], d.hp[1]);
            return Needs { rows: Vec::new(), more: 0, stays: v > self.t, most: v };
        }
        let before = d.gain - hits[0] + hits[1];
        let t = self.t - before;
        let mut most = -INF;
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
            if open == SURE {
                let mut low = INF;
                for b in 0..nb {
                    low = low.min(loses(g[b] as i32 + theirs[b], hp[1]) - mine[b]);
                    if low <= most {
                        continue 'rows;
                    }
                }
                most = low;
                continue;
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
                return Needs { rows: Vec::new(), more: twice, stays: true, most };
            }
            if open == 1 {
                more_on |= twice;
            }
            if !all.iter().any(|m| m & !need == 0) {
                all.retain(|m| need & !m != 0);
                all.push(need);
            }
        }
        Needs { rows: all, more: more_on, stays: false, most: before + most }
    }

    /// `needs` where more than hp counts at the end (`endworth`).
    fn needs_with_ends(&self, c: &Ctx, n: usize, fired: usize, hits: [i32; 2], add: [u128; 2], open: usize) -> Needs {
        let unit = endworth::unit();
        let d = &self.duels[n];
        let s = d.slab[fired].as_ref().unwrap();
        let hp = [d.hp[0] - hits[0], d.hp[1] - hits[1]];
        if hp[0] <= 0 || hp[1] <= 0 {
            // (the game is over: nothing but that counts)
            let v = unit * (d.gain - loses(hits[0], d.hp[0]) + loses(hits[1], d.hp[1]));
            return Needs { rows: Vec::new(), more: 0, stays: v > self.t, most: v };
        }
        let shot = endworth::costs(1 + self.gun, c.e.rules.attacks[self.gun].cooldown, 2);
        let before = unit * (d.gain - hits[0] + hits[1]) + d.spent - (fired as i32 & 1) * shot + (fired as i32 >> 1) * shot;
        let t = self.t - before;
        let mut most = -INF;
        let nb = s.bodies[1];
        let mut all: Vec<u128> = Vec::new();
        let mut more_on = 0u128;
        let mut now = usize::MAX;
        /// for the body of side 0 at hand against one of the other's: what side 0 has at the end
        /// after losing what it does, when the other lives, and when it dies
        #[derive(Clone, Copy, Default)]
        struct Mine {
            lives: i32,
            dies: i32,
            /// it is dead itself
            over: bool,
        }
        const DEAD: i32 = i32::MAX / 4;
        // as things are, with one more shot on it, and dead
        let mut mine = [[Mine::default(); 3]; 64];
        // the hp the other loses to shots without this turn's, and with one more
        let mut theirs = [[0i32; 2]; 64];
        let mut shares = [endworth::Share::default(); 64];
        let worth = |m: &Mine, q: &endworth::Share, cost: i32, lost: i32| -> i32 {
            if lost >= hp[1] {
                unit * loses(lost, hp[1]) + m.dies
            } else if m.over {
                unit * lost + m.lives
            } else {
                unit * lost + m.lives + q.power - endworth::healed(q.heals[1], endworth::room(hp[1] - lost)) - cost
            }
        };
        'rows: for (r, (a, g)) in s.rows.iter().zip(s.lost.chunks_exact(nb)).enumerate() {
            let from = *a as usize * nb;
            if now != from {
                now = from;
                for b in 0..nb {
                    let k = from + b;
                    let (bare, fires, share) = s.ends.as_ref().map_or((s.loses[k], 0, endworth::Share::default()), |q| (q.bare[k], q.fires[k] as i32, q.pads[k]));
                    let mut v = d.air[0].get(k).map_or(0, |v| *v as i32);
                    let took = self.hit[s.powered[1][k] as usize];
                    if add[1] >> s.at[0][k] & 1 != 0 {
                        v += took;
                    }
                    let at = |v: i32| -> Mine {
                        // (the other fires if that is better for it: a hit is worth more than the shot, as a rule)
                        let left = |v: i32, cost: i32| if v >= hp[0] { DEAD } else { endworth::healed(share.heals[0], endworth::room(hp[0] - v)) - unit * v + cost };
                        let (with, without) = (v + s.loses[k] as i32, v + bare as i32);
                        let dies = -unit * loses(with, hp[0]);
                        let (x, y) = (left(with, fires), left(without, 0));
                        if x == DEAD || y == DEAD { Mine { lives: -unit * loses(hp[0], hp[0]), dies, over: true } } else { Mine { lives: x.min(y), dies, over: false } }
                    };
                    let dead = -unit * loses(hp[0], hp[0]);
                    mine[b] = [at(v), at(v + took), Mine { lives: dead, dies: dead, over: true }];
                    let mut v = d.air[1].get(k).map_or(0, |v| *v as i32);
                    let takes = self.hit[s.powered[0][k] as usize];
                    if add[0] >> s.at[1][k] & 1 != 0 {
                        v += takes;
                    }
                    theirs[b] = [v, v + takes];
                    shares[b] = share;
                }
            }
            let costs = s.ends.as_ref().map(|q| &q.rows[r * nb..(r + 1) * nb]);
            if open == SURE {
                let mut low = INF;
                for b in 0..nb {
                    low = low.min(worth(&mine[b][0], &shares[b], costs.map_or(0, |c| c[b] as i32), g[b] as i32 + theirs[b][0]));
                    if low <= most {
                        continue 'rows;
                    }
                }
                most = low;
                continue;
            }
            let (mut need, mut twice) = (0u128, 0u128);
            for b in 0..nb {
                let (m, q, g) = (&mine[b], &shares[b], g[b] as i32);
                let cost = costs.map_or(0, |c| c[b] as i32);
                let v = worth(&m[0], q, cost, g + theirs[b][0]);
                if open == 0 {
                    if v <= t {
                        let you = s.at[1][from + b];
                        if you == NO || worth(&m[0], q, cost, hp[1]) <= t {
                            continue 'rows;
                        }
                        if worth(&m[0], q, cost, g + theirs[b][1]) <= t {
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
                    if me != NO && worth(&m[2], q, cost, g + theirs[b][0]) <= t {
                        if worth(&m[1], q, cost, g + theirs[b][0]) <= t {
                            need |= 1 << me;
                        } else {
                            twice |= 1 << me;
                        }
                    }
                }
            }
            if need == 0 {
                return Needs { rows: Vec::new(), more: twice, stays: true, most };
            }
            if open == 1 {
                more_on |= twice;
            }
            if !all.iter().any(|m| m & !need == 0) {
                all.retain(|m| need & !m != 0);
                all.push(need);
            }
        }
        Needs { rows: all, more: more_on, stays: false, most: before + most }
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
        let d = &self.duels[self.met[a * self.listed[1].bodies.len() + b] as usize - 1];
        let (w, h) = (c.e.map.w, c.e.map.h);
        let to = &mut rests[kind];
        if !matches!(body.dash, DirIn::Dir(_)) {
            Why::add(&mut to.hit[0], w, d.at[z]);
        }
        if self.place {
            // (a slowed step is a longer wait at the end)
            Why::add(&mut to.slow[0], w, self.s.fighters[i].pos);
            Why::add(&mut to.slow[1], w, d.at[z]);
        }
        match at {
            Some(mut on) => {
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
            None => {
                let far = match (&d.ground, &d.st) {
                    (Some(g), _) => g.far[z] as i32,
                    (_, Some(st)) => strays(c.e, st, i, 0),
                    _ => marshal::onetick::SLAB_FAR,
                };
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
        self.plays(c, i, j) > self.t
    }

    /// What side 0 is sure of after that pair, played.
    fn plays(&mut self, c: &mut Ctx, i: usize, j: usize) -> i32 {
        c.n.slab_played += 1;
        if self.seat == c.x {
            let (g, w) = self.fold.cell(c, self.s, self.l[0], self.l[1], i, j);
            g + w.floor[0]
        } else {
            let (g, w) = self.fold.cell(c, self.s, self.l[1], self.l[0], j, i);
            w.floor[1] - g
        }
    }

    /// What side 0 is sure of with its turn `i` against the turn `j`: `over` by how much.
    fn sure(&mut self, c: &mut Ctx, i: usize, j: usize) -> i32 {
        let ((a, aim), (b, bim)) = (self.fold.side[self.side(c, 0)].of[i], self.fold.side[self.side(c, 1)].of[j]);
        let (a, b) = (a as usize, b as usize);
        let n = self.duel(c, a, b);
        if !self.duels[n].known {
            return self.plays(c, i, j);
        }
        let mut does = |z: usize, p: Option<P>| p.map_or(Does::Never, |p| self.does(c, z, a, b, p));
        let shots = [does(0, aim), does(1, bim)];
        let fired = (0..2).map(|z| (!matches!(shots[z], Does::Never) as usize) << z).sum();
        let wary = self.duels[n].wary;
        let (mut hits, mut add) = ([0, 0], [0, 0]);
        for (z, shot) in shots.into_iter().enumerate() {
            match shot {
                Does::Odd => return self.plays(c, i, j),
                Does::Now if wary[1 - z] => return self.plays(c, i, j),
                Does::Now => hits[1 - z] = self.now(c, n, z, i, j),
                Does::Later(on) => add[z] = on,
                Does::Never => {}
            }
        }
        self.needs(c, n, fired, hits, add, SURE).most
    }

    /// Is side 0's turn `i` (its body, and what it aims at) over `t` against the turn `j`?
    /// `kept`: the rows for this body and `j` when side 0's shot flies on.
    fn over(&mut self, c: &mut Ctx, i: usize, j: usize, kept: &mut Vec<(u32, u32, bool, Needs)>) -> bool {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let ((a, aim), (b, bim)) = (self.fold.side[za].of[i], self.fold.side[zb].of[j]);
        let n = self.duel(c, a as usize, b as usize);
        self.at = None;
        if !self.duels[n].known {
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
        let wary = self.duels[n].wary;
        let (mut hits, mut add) = ([0, 0], [0, 0]);
        match yours {
            Does::Odd => return self.played(c, i, j),
            Does::Now if wary[0] => return self.played(c, i, j),
            Does::Now => hits[0] = self.now(c, n, 1, i, j),
            Does::Later(on) => add[1] = on,
            Does::Never => {}
        }
        match mine {
            Does::Odd | Does::Never => self.played(c, i, j),
            Does::Now if wary[1] => self.played(c, i, j),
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
        self.duels[n].slab.iter().flatten().next().map_or(u128::MAX, |s| s.all[z])
    }

    /// The first turn of the other that keeps side 0's turn `i` at `t` or under, if there is one.
    fn answer(&mut self, c: &mut Ctx, i: usize) -> Option<usize> {
        let (za, zb) = (self.side(c, 0), self.side(c, 1));
        let (a, aim) = self.fold.side[za].of[i];
        let a = a as usize;
        if let Some(rests) = &mut self.rests {
            rests[1].clear();
        }
        for b in 0..self.listed[1].bodies.len() {
            // (its turn without a shot, which is on every list)
            let bare = (self.fold.side[zb].alone[b] as usize).checked_sub(1);
            let n = self.duel(c, a, b);
            let side = self.listed[1].clone();
            let shots = &side.shots[b];
            let slab = self.duels[n].known;
            let mine = if slab { aim.map_or(Does::Never, |p| self.does(c, 0, a, b, p)) } else { Does::Odd };
            let fired = !matches!(mine, Does::Never) as usize;
            let wary = self.duels[n].wary;
            // the tiles of side 0 in the last tick on which its turn's rows must not be hit
            // once more (None: not known)
            let mut on_me = (!self.quiet).then_some(0u128);
            let known = slab && !matches!(mine, Does::Odd) && !(matches!(mine, Does::Now) && wary[1]);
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
                                    hurt = Some(if wary[0] {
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
            if !self.quiet {
                self.rest(c, 1, a, b, on_me);
            }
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
    let mut b = Brink { seat, s, l: [&mine, &theirs], fold, listed: side.clone(), duels: Vec::with_capacity(16), met: vec![0; side[0].bodies.len() * side[1].bodies.len()], t: alpha, hit, gun, rests: WHYS.load(std::sync::atomic::Ordering::Relaxed).then(|| [Why::of(2), Why::of(2)]), at: None, floor: None, flying: None, place: places(c.e, s, 2).any, quiet: false };
    let firm = FIRM.load(std::sync::atomic::Ordering::Relaxed);
    b.quiet = firm;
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
    // what no turn so far gets more than
    let mut most = if firm { -INF } else { alpha };
    'mine: for (n, i) in first.iter().copied().chain(0..mine.len()).enumerate() {
        if n >= first.len() && first.contains(&i) || n < first.len() && first[..n].contains(&i) {
            continue;
        }
        b.t = most;
        for q in 0..down.len() {
            if !b.over(c, i, down[q], &mut kept) {
                b.rest_on(c, i, down[q]);
                if q > 0 {
                    down[..=q].rotate_right(1);
                }
                continue 'mine;
            }
        }
        if firm {
            // over what the turns before are held to: by the least that one of these leaves it
            let sure = (0..down.len()).map(|q| (b.sure(c, i, down[q]), q)).min();
            if let Some((v, q)) = sure.filter(|k| k.0 <= alpha) {
                (most, b.t) = (v, v);
                kept.clear();
                let over = b.over(c, i, down[q], &mut kept);
                assert!(!over || c.stop, "over what it is sure of");
                b.rest_on(c, i, down[q]);
                down[..=q].rotate_right(1);
                continue 'mine;
            }
            b.t = alpha;
        }
        match b.answer(c, i) {
            Some(j) => {
                if firm && !c.stop {
                    most = most.max(b.sure(c, i, j));
                    b.t = most;
                    kept.clear();
                }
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
    // how much that turn is sure of: more often than not a good deal more than was asked, and what
    // is asked next is another limit
    let mut least = alpha + 1;
    if let (Some(i), true) = (best, firm) {
        b.quiet = false;
        least = down.iter().chain([&0]).map(|j| b.sure(c, i, *j)).min().unwrap();
        loop {
            b.t = least - 1;
            let Some(j) = b.answer(c, i).filter(|_| !c.stop) else { break };
            least = b.sure(c, i, j);
            assert!(least <= b.t || c.stop, "an answer that does not hold it");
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
    let (v, flag) = if best.is_some() { (least, 1) } else { (most, 2) };
    if SLAB_CHECK.load(std::sync::atomic::Ordering::Relaxed) {
        let had = c.kill[2][seat].clone();
        let t = v - best.is_some() as i32;
        let w = pure_two(c, seat, s, k, hint, t, t + 1);
        c.kill[2][seat] = had;
        let wrong = !c.stop && (w > t) != best.is_some();
        if FOLDED[wrong as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 && wrong {
            eprintln!("SLAB WRONG: over {alpha}? {:?} v {w} for fighter {} at {:?}", best.map(|i| mine[i]), seat + 1, s);
        }
    }
    k.keep(c, seat, s, PEntry { v, flag, best: best.map(|i| mine[i]) });
    if let Some([no_more, at_least]) = b.rests {
        c.kill.why = Some(std::rc::Rc::new(if best.is_some() { at_least } else { no_more }));
        c.kill.note(k.id(), s, seat, 2, v, best.is_some());
    }
    v
}

/// --firm 0: a bound two ticks from the end only says whether it is over what was asked, not by
/// how much
static FIRM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// --peek R (4): with `R` ticks to go or more, before an answer to a turn is searched, all answers
/// but shots are gone through for one that is known to do (0: never). `PEEKED`: turns looked at so,
/// and those answered by it.
static PEEK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);
static PEEKED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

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
            rests[1].clear();
            kids.added.as_mut().unwrap()[1].clear();
        }
        if whys && known_theirs > 0 && r >= PEEK.load(std::sync::atomic::Ordering::Relaxed) && c.kill.uses_holds() {
            // an answer that is known to do before one that has to be searched (shots only if
            // they were met lately: there are too many of them)
            c.kill.peek = true;
            for i in 0..on_theirs.len() {
                if i >= known_theirs && kids.fold.side[ours as usize].arm[on_theirs[i] as usize].1 != 0 {
                    continue;
                }
                c.kill.unknown = false;
                let w = ask!(m, on_theirs[i], a, a + 1);
                if !c.kill.unknown && w <= a {
                    PEEKED[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    v = w;
                    by = Some(i);
                    break;
                }
            }
            (c.kill.peek, c.kill.unknown) = (false, false);
            PEEKED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        for i in 0..if by.is_none() { known_theirs } else { 0 } {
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
        c.kill.why = Some(std::rc::Rc::new(if best >= beta { at_least } else { no_more }));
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
    (s.fighters[1 - i].hp > most).then_some((shot * endworth::unit()) as f64)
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
            let g = endworth::gain(c.e, s, &st, r, c.x);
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
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Try {
    Bounds,
    Limits,
    /// (by how much it is better does not matter)
    Beats,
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
            None => open.push((w, n, 0.0, (i, j))),
        }
    }
    // (what the last one left may come to at most is what is left: no guess is needed)
    if open.len() > 1 {
        for (_, n, near, _) in &mut open {
            *near = sign * (kids.list[*n].g as f64 + kids.near(c, *n));
        }
    }
    open.sort_by(|a, b| b.0.total_cmp(&a.0));
    // is `sum` what the turn gets from the cells behind it, and not only the most it can get
    let mut exact = true;
    // (one the bounds do not settle is put off once: what the others leave over may do for it)
    let mut off: Vec<(usize, i32)> = Vec::new();
    let put_off = how >= Try::Beats && kids.fold.r >= DEFER.load(std::sync::atomic::Ordering::Relaxed);
    let mut i = 0;
    while i < open.len() {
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
            i += 1;
            continue;
        }
        if whys {
            let (q, o) = if z == 0 { cell } else { (cell.1, cell.0) };
            let (v, why) = kids.most[0][z].get(q, o);
            if v <= near + more {
                kids.add(c, s, lists, z, q, o, why, &mut rests[1]);
                exact = false;
                sum += w * v;
                i += 1;
                continue;
            }
            if let Some((v, why)) = kids.top(c, s, lists, z, cell.0, cell.1, near + more) {
                kids.under(c, s, lists, 1 - p, cell.0, cell.1, why.why(), &mut rests[1]);
                kids.keep(z, cell.0, cell.1, v, Basis::Shown(why));
                exact = false;
                sum += w * v;
                i += 1;
                continue;
            }
        }
        let t = (near - g as f64 + more).floor() as i32;
        // ceiling <= t  <=>  what the other can guarantee >= -t
        let had = off.iter().find(|k| k.0 == n).map(|k| k.1);
        if had.is_none_or(|had| t > had) {
            let low = kids.ask(c, s, lists, 1 - p, cell.0, cell.1, -t - 1 - g, -t - g, whys.then_some(&mut *rests)) + g;
            if c.stop {
                return None;
            }
            if low >= -t {
                c.n.guessed += had.is_some() as u64;
                exact = false;
                sum += w * (g - low) as f64;
                if let (true, Some(why)) = (whys, kids.said.take()) {
                    kids.keep(z, cell.0, cell.1, (g - low) as f64, Basis::Shown(Reason::Bound(why)));
                }
                i += 1;
                continue;
            }
        }
        if put_off && had.is_none() && i + 1 < open.len() {
            off.push((n, t));
            open[i..].rotate_left(1);
            continue;
        }
        if how == Try::Bounds {
            return Some(f64::NAN);
        }
        if whys && kids.fold.r > 2 && LIMITS.load(std::sync::atomic::Ordering::Relaxed) {
            // no more than leaves the row where it has to stay?
            let t = near + more - g as f64;
            let st = kids.list[n].st.clone();
            c.kill.seed = kids.start(n);
            // the last cell left, the others known: more than `t` here is more than `need` in all
            let sure = how == Try::Beats && i + 1 == open.len() && exact;
            let had = limit(c, &st, kids.fold.r - 1, p, t, how >= Try::Beats && !sure);
            if c.stop {
                return None;
            }
            if let Some(q) = c.kill.limits.get(&key(&st, kids.fold.r - 1)) {
                kids.starts.insert(kids.list[n].moves, std::rc::Rc::new(q.with.clone()));
            }
            if had.is_none() && c.kill.more {
                let k = &mut kids.list[n];
                k.over[z] = k.over[z].max(t);
                if sure {
                    c.n.tested += 1;
                    return Some(need + 1e-6);
                }
            }
            if let Some((v, whole)) = had {
                kids.under(c, s, lists, 1 - p, cell.0, cell.1, &whole[z], &mut rests[1]);
                kids.told(c, s, z, cell.0, cell.1, g as f64 + v, whole.clone());
                kids.keep(z, cell.0, cell.1, g as f64 + v, Basis::Shown(Reason::Whole(whole, z)));
                exact = false;
                sum += w * (g as f64 + v);
                i += 1;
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
        i += 1;
    }
    // (a limit that held is what was left of `need`: added up again it can come out a hair over)
    if sum <= need + 1e-9 {
        c.n.cut += 1;
        return None;
    }
    if how < Try::Beats {
        return Some(f64::NAN);
    }
    c.n.tested += 1;
    if how == Try::Beats {
        return Some(need + 1e-6);
    }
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
    let firm = whys && FIRM.load(std::sync::atomic::Ordering::Relaxed);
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
    let first_from = FIRST.load(std::sync::atomic::Ordering::Relaxed);
    let lazy = kids.is_some() && r >= LAZY.load(std::sync::atomic::Ordering::Relaxed);
    if lazy {
        // more to begin with costs next to nothing
        for (seat, l, on) in [(c.x, &ours, &mut rr), (1 - c.x, &theirs, &mut cc)] {
            for t in c.kill[(r as usize).min(LONG)][seat][0].iter().take(MORE.load(std::sync::atomic::Ordering::Relaxed) as usize) {
                on.extend(l.iter().position(|q| q == t).filter(|i| !on.contains(i)));
            }
        }
        // and those the last games were solved with
        let n = USED.load(std::sync::atomic::Ordering::Relaxed) as usize;
        if ask.is_none() {
            for (seat, l, on) in [(c.x, &side[0], &mut rr), (1 - c.x, &side[1], &mut cc)] {
                c.kill.used[(r as usize).min(LONG)][seat].add(l, s.fighters[1 - seat].pos, n, on);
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
                if beats_kids(c, s, lists, kids, if z == 0 { c.x } else { 1 - c.x }, &on, need, if r >= PLAIN_BOUNDS.load(std::sync::atomic::Ordering::Relaxed) { Try::Bounds } else { Try::Limits }, &mut rests[z]).is_some() {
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
                let most = kids.tight(c, s, lists, z, &[], &[(1.0, against)], if firm { need } else { f64::NEG_INFINITY }, &mut rests[z][1]);
                if most.is_none() {
                    kids.rests(c, s, lists, z, &held, &[(1.0, against)], &mut rests[z][1]);
                }
                let most = most.unwrap_or(need);
                let (own, others) = (lists[z], lists[1 - z]);
                let with = [(own[met[(z != zs) as usize][0]], 1.0), (others[against], 1.0)];
                let (xs, ys) = if z == 0 { (vec![with[0]], vec![with[1]]) } else { (vec![with[1]], vec![with[0]]) };
                let [[_, a], [_, b]] = rests;
                c.kill.whole = Some(std::rc::Rc::new([a, b]));
                c.n.plainly += 1;
                return Some((Node { v: if z == 0 { most } else { -most }, xs, ys }, if z == zs { Asked::NoMore } else { Asked::More }));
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
        let now = kids.as_mut().map_or(0, |k| k.look());
        let mut off = [((u16::MAX, u16::MAX), 0.0); LONG + 1];
        for (a, i) in rr.iter().enumerate() {
            for (b, j) in cc.iter().enumerate() {
                if lazy && cell.get(i * nc + j).is_nan() {
                    let k = kids.as_mut().unwrap();
                    let n = k.at(c, s, &ours, &theirs, *i, *j);
                    if k.known(c, n).is_none() {
                        m[a * cc.len() + b] = k.expect(c, *i, *j, n, now, &mut off);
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
                    // (the first that does better is put back, and what it leads to is only
                    // worked out as far as the game then asks for it. Not for one that is in the
                    // game already: that would leave it as it is)
                    let how = if lazy && r >= first_from && !own.contains(&q) { Try::Beats } else { Try::Worths };
                    let u = beats_kids(c, s, [&ours, &theirs], kids, if z == 0 { c.x } else { 1 - c.x }, &on, best[z].1, how, &mut rests[z]);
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
                    if r >= first_from {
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
            // (asked about one side: the most it was shown to get, not only that it is no more than so much)
            let mut most = None;
            if let (Some(z), true) = (only, firm) {
                let (n, own, other, odds) = if z == 0 { (nr, &rr, &cc, &gy) } else { (nc, &cc, &rr, &gx) };
                let on: Vec<(f64, usize)> = other.iter().zip(odds).filter(|k| *k.1 > 1e-12).map(|(o, w)| (*w, *o)).collect();
                let sign = if z == 0 { 1.0 } else { -1.0 };
                let has = sign * gv;
                most = if let Some(k) = kids.as_mut() {
                    let own: Vec<usize> = own.iter().copied().filter(|q| !vague(z, *q)).collect();
                    k.tight(c, s, [&ours, &theirs], z, &own, &on, best[z].1, &mut rests[z][1]).map(|v| v.max(has))
                } else {
                    let v = (0..n).map(|q| on.iter().map(|(w, o)| w * sign * cell.get(if z == 0 { q * nc + o } else { o * nc + q })).sum::<f64>()).fold(has, |a, v| if v.is_nan() { v } else { a.max(v) });
                    (v <= best[z].1 + 1e-9).then_some(v)
                };
            }
            for (z, (l, on)) in held.iter().enumerate().filter(|k| !k.1.0.is_empty() && most.is_none()) {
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
            let v = only.filter(|_| firm).map_or(gv, |z| most.unwrap_or(best[z].1) * if z == 0 { 1.0 } else { -1.0 });
            let said = match (ask, only) {
                (Some((seat, _)), Some(o)) => if o == (seat != c.x) as usize { Asked::NoMore } else { Asked::More },
                _ => Asked::Worth,
            };
            return Some((Node { v, xs, ys }, said));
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
        let why = c.kill.why.take().unwrap_or_else(|| std::rc::Rc::new(Why::anywhere(c.e, s, 1 - who, r)));
        (v as f64, why)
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

impl Limit {
    fn new() -> Limit {
        Limit { most: [(f64::INFINITY, None), (f64::INFINITY, None)], over: [f64::NEG_INFINITY; 2], with: Default::default(), held: Default::default() }
    }
}

/// --order R: with `R` ticks to go or more the turns left out are tried in the order of what they
/// seem worth
static ORDER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// --first R: with `R` ticks to go or more the first turn found to do better is put back, not the
/// best of them all (default 4; 0: never)
static FIRST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(4);

/// --least P: `limit` is asked where at least `P` in 100 of the last ones held
static LEAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(35);

/// --limits 0: a turn left out that the bounds cannot rule out is always solved in full
static LIMITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// --plain-bounds R: with `R` ticks to go or more one turn a side answers `limit` only as far as the
/// bounds show it (default 5; 0: never). Else each pair they do not settle asks `limit` in turn,
/// which does the same a tick lower, and so on down.
static PLAIN_BOUNDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// Whether fighter `seat` gets no more than `t` from `s` over `r` ticks when both choose without
/// seeing the other's turn: then the most it can get as far as shown, and what that rests on.
/// That takes much less than the worth: it is enough to try the turns of one side.
fn limit(c: &mut Ctx, s: &State, r: u32, seat: usize, t: f64, must: bool) -> Option<(f64, Whole)> {
    let seed = c.kill.seed.take();
    let k = key(s, r);
    let z = (seat != c.x) as usize;
    c.kill.more = false;
    if let Some(q) = c.kill.limits.get(&k) {
        if q.most[z].0 <= t {
            return q.most[z].1.clone().map(|w| (q.most[z].0, w));
        }
        if q.over[z] >= t {
            c.kill.more = true;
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
            c.kill.more = true;
            return None;
        }
        HELD[2][r as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if r < c.depth {
        if let Some((a, _)) = on_shelf(c, s, seat, r) {
            let v = a.worth as f64;
            if v > t {
                c.kill.more = true;
                return None;
            }
            let mut whole: [Why; 2] = Default::default();
            whole[z] = Why::anywhere(c.e, s, 1 - seat, r);
            return Some((v, std::rc::Rc::new(whole)));
        }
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
    let firm = FIRM.load(std::sync::atomic::Ordering::Relaxed);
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
        let v = if firm { v.min(if a == c.x { n.v } else { -n.v }) } else { v };
        if !w[z].hit.is_empty() {
            hold_check(c, s, r, a, v, "a limit");
            c.kill.hold(&c.e.map, on, a, v, false, std::rc::Rc::new(w[z].clone()));
            // (the turns that hold it down are the other's)
            let (mut mix, mut why): ([&[(RawTurn, f32)]; 2], [Option<&Why>; 2]) = ([&[]; 2], [None; 2]);
            (mix[1 - z], why[z]) = (if z == 0 { &n.ys } else { &n.xs }, Some(&w[z]));
            meet(c, s, r, (Kind::AtMost, a, v), mix, why);
        }
    }
    // (what `seat` gets at most, or at least)
    let v = if seat == c.x { n.v } else { -n.v };
    let q = c.kill.limits.entry(k).or_insert_with(Limit::new);
    q.with = [n.xs.iter().map(|k| k.0).collect(), n.ys.iter().map(|k| k.0).collect()];
    if said == Asked::More {
        q.over[z] = q.over[z].max(if firm { t.max(v - 1e-7) } else { t });
        c.kill.more = true;
        return None;
    }
    c.kill.more = false;
    c.n.limited += 1;
    c.kill.tries[(r as usize).min(LONG)][1] += 1;
    let whole = whole?;
    let v = if firm { t.min(v) } else { t };
    q.most[z] = (v, Some(whole.clone()));
    q.held[z] = if z == 0 { n.ys } else { n.xs };
    Some((v, whole))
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
    let had = (c.kill.whole.take(), c.kill.why.clone(), std::mem::replace(&mut c.kill.checks, true), std::mem::take(&mut c.kill.peek));
    let v = value(c, s, r);
    (c.kill.whole, c.kill.why, c.kill.checks, c.kill.peek) = had;
    if a == c.x { v } else { -v }
}

/// Whether fighter `a` can guarantee more than `v` when the other answers knowing its turns, for a
/// check: more than `v`, or no more. Without the bounds found before: some of those say what it
/// gets at least when both choose unseen, which can be more than it can guarantee so.
fn floor_by_itself(c: &mut Ctx, s: &State, r: u32, a: usize, v: i32) -> i32 {
    let had = (c.kill.why.clone(), std::mem::replace(&mut c.kill.checks, true), std::mem::take(&mut c.pure), c.near.take(), std::mem::take(&mut c.kill.peek));
    let w = pure(c, a, s, r, v, v + 1);
    (c.kill.why, c.kill.checks, c.pure, c.near, c.kill.peek) = had;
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

/// --defer R: with `R` ticks to go or more a pair the bounds do not settle waits for the others
/// the turn is played against (default 3; 0: never)
static DEFER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(3);

/// --used N: and with up to `N` that the last games with as many ticks to go were solved with
/// (default 6)
static USED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(6);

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
                    c.kill.note_whole((k, sym.id()), s, c.x, r, whole.clone());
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
        if r >= 3 {
            for (seat, l) in [(c.x, &n.xs), (1 - c.x, &n.ys)] {
                c.kill.used[(r as usize).min(LONG)][seat].note(l.iter().map(|k| &k.0), s.fighters[1 - seat].pos);
            }
        }
        let whole = c.kill.whole.take();
        if let (Some((k, sym)), Some(w)) = (id, &whole) {
            c.kill.note_whole((k, sym.id()), s, c.x, r, w.clone());
        }
        if let (Some(on), Some(w)) = (&on, &whole) {
            for (a, z, v) in [(c.x, 0, v), (1 - c.x, 1, -v)] {
                if !w[z].hit.is_empty() {
                    c.kill.hold(&c.e.map, on, a, v, false, std::rc::Rc::new(w[z].clone()));
                }
            }
        }
        if let Some(w) = whole.as_ref().filter(|w| !w[0].hit.is_empty() && !w[1].hit.is_empty()) {
            meet(c, s, r, (Kind::Worth, c.x, v), [&n.xs, &n.ys], [Some(&w[0]), Some(&w[1])]);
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
    let mut pairs: Vec<Pair> = Vec::with_capacity(nr * nc);
    if !gpu_pairs(c, s, r, &ours, &theirs, &mut pairs) {
        for o in &ours {
            for t in &theirs {
                let st = step(c, s, *o, *t);
                let (kb, cds) = parts(&st, r - 1);
                pairs.push(Pair { k: kb, g: endworth::gain(c.e, s, &st, r, c.x), c: cds });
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

/// What fighter `seat` does at `s` with `r` ticks to go, as far as an answer already worked out
/// needed to know it: its turns with their odds, the worth they are sure of (to it), and
/// whether that is all the position is worth, so that they are its best way of playing.
fn known_turn(c: &Ctx, s: &State, r: u32, seat: usize) -> Option<(Vec<(RawTurn, f32)>, f64, bool)> {
    let k = key(s, r);
    if let Some(n) = c.memo.get(&k) {
        let (mix, v) = if seat == c.x { (&n.xs, n.v) } else { (&n.ys, -n.v) };
        if !mix.is_empty() {
            return Some((mix.clone(), v, true));
        }
    }
    if let Some(q) = c.kill.limits.get(&k) {
        let z = (seat != c.x) as usize;
        if q.most[1 - z].0.is_finite() && !q.held[1 - z].is_empty() {
            return Some((q.held[1 - z].clone(), -q.most[1 - z].0, false));
        }
    }
    let e = Spot::of(c, seat, s, r).bound(c, seat, s)?;
    if e.flag == 2 {
        return None;
    }
    Some((vec![(e.best?, 1.0)], e.v as f64, false))
}

/// How often a turn is played, as it is written out: five places, for with a kill at stake three cost a tenth of an hp.
fn odds(p: f32) -> f64 {
    (p as f64 * 1e5).round() / 1e5
}

/// --next 1: the positions of the next tick, whatever the other does while a fighter plays its
/// best way of `s`, where the search has found out what to do there: a row for each fighter
/// with, a position, its fingerprint for the ticks left, the worth, whether that is all of its
/// worth (1) or what the turns are sure of (0), then the turns as the store packs them, each
/// with its odds. `check`: one in so many is solved afresh and compared.
fn next_turns(c: &mut Ctx, s: &State, r: u32, check: u64) -> Vec<serde_json::Value> {
    let mut rows = Vec::new();
    for seat in [c.x, 1 - c.x] {
        let Some((mix, _, true)) = known_turn(c, s, r, seat) else { continue };
        let mut theirs = Vec::with_capacity(1024);
        turns(c.e, s, 1 - seat, r, &mut theirs);
        let mut at: HashMap<u128, Option<usize>> = HashMap::new();
        let mut found: Vec<(u128, f64, bool, Answer)> = Vec::new();
        for (m, _) in &mix {
            for t in &theirs {
                let st = if seat == c.x { step(c, s, *m, *t) } else { step(c, s, *t, *m) };
                if st.result.is_some() {
                    continue;
                }
                let (k, sym) = c.win.key(&st, seat, r - 1);
                let had = at.get(&k).copied().flatten();
                if had.is_some_and(|i| found[i].2) {
                    continue;
                }
                let new = known_turn(c, &st, r - 1, seat).filter(|n| n.2 || had.is_none_or(|i| n.1 > found[i].1));
                let answer = new.and_then(|(l, v, whole)| Some((k, v, whole, Answer::of(r - 1, v, &l, st.fighters[seat].pos, sym)?)));
                let Some(answer) = answer else {
                    at.entry(k).or_insert(None);
                    continue;
                };
                if check > 0 && (k as u64) % check == 0 {
                    check_next(c, &st, r - 1, seat, &answer.3, answer.2);
                }
                match had {
                    Some(i) => found[i] = answer,
                    None => {
                        at.insert(k, Some(found.len()));
                        found.push(answer);
                    }
                }
            }
        }
        let list: Vec<serde_json::Value> = found
            .iter()
            .map(|(k, v, whole, a)| {
                let mut l = vec![json!(format!("{k:032x}")), json!((v / endworth::unit() as f64 * 1000.0).round() / 1000.0), json!(*whole as u8)];
                for (t, p) in &a.moves {
                    l.push(json!(t));
                    l.push(json!(odds(*p)));
                }
                json!(l)
            })
            .collect();
        rows.push(json!({ "next": r - 1, "seat": seat, "of": at.len(), "turns": list }));
    }
    rows
}

/// A next position's answer against a search of that position alone: the worth said, and what
/// each of its turns gives up.
fn check_next(c: &Ctx, s: &State, r: u32, seat: usize, a: &Answer, whole: bool) {
    let mut o = Ctx { e: c.e, win: c.win, x: seat, full: false, merge: c.merge, waste: c.waste, bound: c.bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: c.budget, max_entries: c.max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, met: None, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last: c.last, kill: Default::default(), near: None, depth: r };
    let v = value(&mut o, s, r);
    if o.stop {
        eprintln!("NEXT not checked: out of time");
        return;
    }
    let sym = c.win.key(s, seat, r).1;
    let gives: Vec<Option<f64>> = a.moves.iter().map(|m| gives_up(&mut o, s, r, store::unpack(m.0, s.fighters[seat].pos, sym), v)).collect();
    let said = a.worth as f64;
    let least = if whole { 0.0 } else { v - said };
    let bad = said > v + 1e-3 || (whole && said < v - 1e-3) || (a.moves.len() == 1 || whole) && gives.iter().flatten().any(|g| *g > least + 0.05);
    eprintln!("NEXT {} {} worth {v:.3}, said {said:.3}, turns give up {gives:.3?}", if bad { "WRONG" } else { "right" }, if whole { "whole" } else { "sure" });
}

/// The moves of a turn, attack aside: waiting, the eight steps, the eight dashes.
const MOVES: usize = 17;

/// A turn's move: 0 waiting, 1 to 8 a step, 9 to 16 a dash, by direction (as in shotmask.rs).
fn slot(t: &RawTurn) -> usize {
    match (t.mv, t.dash) {
        (DirIn::None, DirIn::Dir(d)) => 9 + d as usize,
        (DirIn::Dir(d), DirIn::None) => 1 + d as usize,
        _ => 0,
    }
}

/// What a move gives up (`by_move`).
#[derive(Clone, Copy, Debug)]
enum Gives {
    /// the best turn with it, and what that gives up
    Turn(f64, RawTurn),
    /// every turn with it gives up this much or more
    More(f64),
    /// no turn with it is in the list: it can't be made, or does what another does
    None,
    /// not worked out in the time there was
    Late,
}

/// For both sides (ours first), for each of the `MOVES` what the best turn with it gives up at `s` over `r` ticks, against
/// the other's best mix, up to `most`. The other keeps to that mix: a turn that gives up nothing by itself may not be
/// what to play every time. `v`: the worth of `s`. `every`: of all turns with a move, else of those with no attack, with an
/// attack that a best mix for some number of ticks up to `r` uses (at most 3), and the turns of those mixes.
/// `worst`: a move that gives up nothing against that mix is asked for again by `punished`.
fn by_move(c: &mut Ctx, s: &State, r: u32, v: f64, most: f64, every: bool, worst: bool) -> [[Gives; MOVES]; 2] {
    let side = [listed(c.e, s, c.x, r), listed(c.e, s, 1 - c.x, r)];
    let lists = [&side[0].turns[..], &side[1].turns[..]];
    let mut kids = Kids::new(c, s, side.clone(), r);
    // the turns of the best mixes, those for the most ticks first
    let mut known: [Vec<(RawTurn, f32)>; 2] = Default::default();
    let mut deep: [Vec<(RawTurn, f32)>; 2] = Default::default();
    for d in (1..=r).rev() {
        let Some(n) = c.memo.get(&key(s, d)) else { continue };
        for (z, l) in [&n.xs, &n.ys].into_iter().enumerate() {
            let mut l: Vec<_> = l.iter().filter(|t| t.1 > 1e-6).copied().collect();
            l.sort_by(|a, b| b.1.total_cmp(&a.1));
            if d == r {
                deep[z] = l.clone();
            }
            known[z].extend(l);
        }
    }
    [0, 1].map(|z| {
        let me = if z == 0 { c.x } else { 1 - c.x };
        let worth = if z == 0 { v } else { -v };
        let mix: Vec<(f64, usize)> = deep[1 - z].iter().filter_map(|t| lists[1 - z].iter().position(|q| *q == t.0).map(|i| (t.1 as f64, i))).collect();
        let all: f64 = mix.iter().map(|k| k.0).sum();
        if (all - 1.0).abs() > 1e-3 {
            return [Gives::Late; MOVES];
        }
        let mut arms = Vec::new();
        for t in &known[z] {
            if t.0.attack != RawTurn::IDLE.attack && arms.len() < 3 && !arms.contains(&t.0.attack) {
                arms.push(t.0.attack);
            }
        }
        // those that do best most likely come first: they rule the others out
        let rank = |t: &RawTurn| match known[z].iter().position(|k| k.0 == *t) {
            Some(i) => i,
            None if t.attack == RawTurn::IDLE.attack => 1000,
            None => arms.iter().position(|a| *a == t.attack).map_or(usize::MAX, |i| 1001 + i),
        };
        let mut out = [Gives::None; MOVES];
        let mut by: [Vec<(usize, usize)>; MOVES] = Default::default();
        for (q, t) in lists[z].iter().enumerate() {
            out[slot(t)] = Gives::More(most);
            let at = rank(t);
            if every || at < usize::MAX {
                by[slot(t)].push((at, q));
            }
        }
        for (l, out) in by.iter_mut().zip(&mut out) {
            l.sort();
            for (_, q) in l {
                if deep[z].iter().any(|k| k.0 == lists[z][*q]) {
                    *out = Gives::Turn(0.0, lists[z][*q]);
                    break;
                }
                let least = match out {
                    Gives::Turn(g, _) => *g,
                    _ => most,
                };
                let on: Vec<(f64, usize, usize)> = mix.iter().map(|(w, a)| if z == 0 { (w / all, *q, *a) } else { (w / all, *a, *q) }).collect();
                let mut rests = [Why::of(r), Why::of(r)];
                // (no turn gets more than the worth against that mix: one that is shown to get no less gives up nothing,
                // which is asked first because it is much cheaper than what a turn gets, and so often so)
                let same = mix.len() == 1 && beats_kids(c, s, lists, &mut kids, me, &on, worth - SAME, Try::Beats, &mut rests).is_some();
                if same && !c.stop {
                    *out = Gives::Turn(0.0, lists[z][*q]);
                    break;
                }
                let gets = if c.stop { None } else { beats_kids(c, s, lists, &mut kids, me, &on, worth - least + SAME, Try::Worths, &mut rests) };
                if c.stop || c.t0.elapsed().as_secs_f64() > c.budget {
                    c.stop = true;
                    // (also with a number from an earlier turn of it: a later one may give up less)
                    *out = Gives::Late;
                    break;
                }
                if let Some(u) = gets.filter(|u| worth - u < least) {
                    *out = Gives::Turn((worth - u).max(0.0), lists[z][*q]);
                }
            }
        }
        if worst {
            // (those the best mix has are in one of its best mixes, those above 0 in none)
            let ask: Vec<usize> = (0..MOVES).filter(|m| matches!(out[*m], Gives::Turn(g, _) if g <= SAME) && !deep[z].iter().any(|k| slot(&k.0) == *m)).collect();
            let place = |l: &[RawTurn], t: &RawTurn| l.iter().position(|q| q == t);
            let sets = [z, 1 - z].map(|k| deep[k].iter().filter_map(|t| place(lists[k], &t.0)).collect::<Vec<_>>());
            let with: Vec<(Vec<usize>, usize)> = ask
                .iter()
                .map(|m| {
                    let all: Vec<usize> = (0..lists[z].len()).filter(|q| slot(&lists[z][*q]) == *m).collect();
                    let first = if let Gives::Turn(_, t) = out[*m] { place(lists[z], &t) } else { None };
                    (all.clone(), first.unwrap_or(all[0]))
                })
                .collect();
            let had = punished(c, s, r, worth, lists, &mut kids, z, sets, &with);
            for (m, had) in ask.iter().zip(had) {
                out[*m] = match had {
                    Some((u, _)) if u >= most => Gives::More(most),
                    Some((u, q)) => Gives::Turn(u, lists[z][q]),
                    None => Gives::Late,
                };
            }
        }
        out
    })
}

/// How often `punished` makes the moves be played: at first, and when that is too often for the other to keep to a best mix.
const PARTS: [f64; 3] = [1.0 / 64.0, 1.0 / 1024.0, 1.0 / 16384.0];
/// How closely it looks, in hp, and from how much on a move is said to give up something.
const CLOSE: f64 = 0.02;
const LOSES: f64 = 0.05;

/// For each move of side `z` in `with` (its turns, and one of them that gives up nothing against the other's best mix found): what
/// it gives up at least against a best mix of the other's that punishes the moves, and the turn with it that gives up the least
/// there. 0: a best mix of its own uses the move. None: no time.
///
/// The game again where the side plays the moves asked about `often` in all, each as often as the others and with the attack it
/// likes, and as it likes else: that costs it `often` times what they give up on average, as long as the other does not leave its
/// best mixes for it (looked at in the end). Those shown to give up something are left out and the rest is asked again, until they
/// give up nothing together: then all of them are in best mixes. Turns are added on both sides until none does better, and ruled
/// out by bounds. (Unlike `gives_up`, which prices each turn alone.)
#[allow(clippy::too_many_arguments)]
fn punished(c: &mut Ctx, s: &State, r: u32, worth: f64, lists: [&[RawTurn]; 2], kids: &mut Kids, z: usize, sets: [Vec<usize>; 2], with: &[(Vec<usize>, usize)]) -> Vec<Option<(f64, usize)>> {
    let (me, other) = if z == 0 { (c.x, 1 - c.x) } else { (1 - c.x, c.x) };
    let sign = if z == 0 { 1.0 } else { -1.0 };
    let pair = |q: usize, o: usize| if z == 0 { (q, o) } else { (o, q) };
    let [mut own, mut theirs] = sets;
    let mut tried: Vec<Vec<usize>> = with.iter().map(|w| vec![w.1]).collect();
    let mut cell: HashMap<(usize, usize), f64> = HashMap::new();
    let mut rests = [Why::of(r), Why::of(r)];
    let late = |c: &mut Ctx| {
        c.stop |= c.t0.elapsed().as_secs_f64() > c.budget;
        c.stop
    };
    let unit = endworth::unit() as f64;
    let mut said: Vec<Option<(f64, usize)>> = vec![None; with.len()];
    let mut left: Vec<usize> = (0..with.len()).collect();
    let mut at = 0;
    // one turn for each move left
    let mut picks: Vec<Vec<usize>> = Vec::new();
    while !left.is_empty() {
        let (often, close) = (PARTS[at], CLOSE * unit / left.len() as f64);
        let each = often / left.len() as f64;
        if picks.is_empty() {
            picks.push(left.iter().map(|m| tried[*m][0]).collect());
        }
        for &o in &theirs {
            for &q in own.iter().chain(left.iter().flat_map(|m| &tried[*m])) {
                if let std::collections::hash_map::Entry::Vacant(e) = cell.entry((q, o)) {
                    let (i, j) = pair(q, o);
                    let n = kids.at(c, s, lists[0], lists[1], i, j);
                    let v = kids.worth(c, n);
                    if late(c) {
                        return said;
                    }
                    e.insert(sign * (kids.list[n].g as f64 + v));
                }
            }
        }
        // the game over the turns so far: for the moves, more ways to pick a turn for each until none does better
        let (gv, gx, gy) = loop {
            let mut m = Vec::with_capacity(own.len() * picks.len() * theirs.len());
            for q in &own {
                for p in &picks {
                    m.extend(theirs.iter().map(|o| (1.0 - often) * cell[&(*q, *o)] + each * p.iter().map(|t| cell[&(*t, *o)]).sum::<f64>()));
                }
            }
            let (gv, gx, gy) = lp_game(&m, own.len() * picks.len(), theirs.len());
            let gets = |q: usize| -> f64 { theirs.iter().zip(&gy).map(|(o, w)| w * cell[&(q, *o)]).sum() };
            let of = |p: &[usize]| p.iter().map(|q| gets(*q)).sum::<f64>();
            let best: Vec<usize> = left.iter().map(|m| *tried[*m].iter().max_by(|a, b| gets(**a).total_cmp(&gets(**b))).unwrap()).collect();
            if of(&best) <= picks.iter().map(|p| of(p)).fold(f64::MIN, f64::max) + close / 4.0 || picks.contains(&best) {
                break (gv, gx, gy);
            }
            picks.push(best);
        };
        // what theirs find against its mix
        let mut mine: Vec<(f64, usize)> = Vec::new();
        for (a, w) in gx.iter().enumerate().filter(|k| *k.1 > 1e-12) {
            for (q, w) in std::iter::once((own[a / picks.len()], w * (1.0 - often))).chain(picks[a % picks.len()].iter().map(|q| (*q, w * each))) {
                match mine.iter_mut().find(|k| k.1 == q) {
                    Some(k) => k.0 += w,
                    None => mine.push((w, q)),
                }
            }
        }
        let (mut found, mut need) = (None, -gv + often * close);
        for o in (0..lists[1 - z].len()).filter(|o| !theirs.contains(o)) {
            let on: Vec<(f64, usize, usize)> = mine.iter().map(|(w, q)| (*w, pair(*q, o).0, pair(*q, o).1)).collect();
            let u = beats_kids(c, s, lists, kids, other, &on, need, Try::Worths, &mut rests);
            if late(c) {
                return said;
            }
            if let Some(u) = u {
                (found, need) = (Some(o), u);
            }
        }
        if let Some(o) = found {
            theirs.push(o);
            continue;
        }
        // (they lose no more than that in the end: more turns of its own can only help it)
        if (worth - gv) / each <= LOSES * unit {
            for m in left {
                said[m] = Some((0.0, tried[m][0]));
            }
            return said;
        }
        // what its own find against theirs
        let gets = |q: usize| -> f64 { theirs.iter().zip(&gy).map(|(o, w)| w * cell[&(q, *o)]).sum() };
        let of = |l: &[usize]| l.iter().map(|q| (gets(*q), *q)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        let against: Vec<(f64, usize)> = theirs.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(o, w)| (*w, *o)).collect();
        let whole = of(&own).0;
        let part: Vec<(f64, usize)> = left.iter().map(|m| of(&tried[*m])).collect();
        let all: Vec<usize> = (0..lists[z].len()).collect();
        let mut more = false;
        let mut look = |c: &mut Ctx, kids: &mut Kids, l: &[usize], set: &mut Vec<usize>, mut need: f64| {
            let mut found = None;
            for &q in l.iter().filter(|q| !set.contains(q)) {
                let on: Vec<(f64, usize, usize)> = against.iter().map(|(w, o)| (*w, pair(q, *o).0, pair(q, *o).1)).collect();
                let u = beats_kids(c, s, lists, kids, me, &on, need, Try::Worths, &mut rests);
                if late(c) {
                    return false;
                }
                if let Some(u) = u {
                    (found, need) = (Some(q), u);
                }
            }
            set.extend(found);
            found.is_some()
        };
        for (m, part) in left.iter().zip(&part) {
            more |= look(c, kids, &with[*m].0, &mut tried[*m], part.0 + close);
        }
        more |= look(c, kids, &all, &mut own, whole + often * close);
        if c.stop {
            return said;
        }
        if more {
            continue;
        }
        if whole > worth + close / 2.0 && at + 1 < PARTS.len() {
            at += 1;
            continue;
        }
        // those that lose against this best mix are done, the others are asked about without them
        let loses = |k: usize| worth - part[k].0;
        let done: Vec<usize> = (0..left.len()).filter(|k| whole <= worth + close / 2.0 && loses(*k) > LOSES * unit).collect();
        for k in &done {
            said[left[*k]] = Some((loses(*k), part[*k].1));
        }
        if done.is_empty() {
            for m in left {
                said[m] = Some((0.0, tried[m][0]));
            }
            return said;
        }
        left = (0..left.len()).filter(|k| !done.contains(k)).map(|k| left[k]).collect();
        picks.clear();
    }
    said
}

/// `by_move` against every turn of the lists played out against the other's best mix.
fn check_by_move(c: &mut Ctx, s: &State, r: u32, v: f64, most: f64, every: bool, said: &[[Gives; MOVES]; 2]) {
    let Some((xs, ys)) = c.memo.get(&key(s, r)).map(|n| (n.xs.clone(), n.ys.clone())) else { return };
    for z in 0..2 {
        let mut l = Vec::new();
        turns(c.e, s, if z == 0 { c.x } else { 1 - c.x }, r, &mut l);
        let mix = if z == 0 { &ys } else { &xs };
        let all: f64 = mix.iter().map(|k| k.1 as f64).sum();
        let mut least = [f64::INFINITY; MOVES];
        for t in &l {
            let mut u = 0.0;
            for (o, w) in mix {
                let st = if z == 0 { step(c, s, *t, *o) } else { step(c, s, *o, *t) };
                u += *w as f64 / all * (endworth::gain(c.e, s, &st, r, c.x) as f64 + value(c, &st, r - 1));
            }
            let g = if z == 0 { v - u } else { u - v };
            least[slot(t)] = least[slot(t)].min(g);
            if let Gives::Turn(said, q) = said[z][slot(t)] {
                if q == *t && (said - g).abs() > 1e-3 {
                    eprintln!("BY MOVE WRONG: side {z} {t:?} gives up {g}, said {said}");
                }
            }
        }
        for (m, g) in least.iter().enumerate() {
            let right = match said[z][m] {
                Gives::Turn(u, _) => (u - g).abs() < 1e-3 || !every && u > *g,
                Gives::More(u) => *g > u - 1e-3 || !every,
                Gives::None => g.is_infinite(),
                Gives::Late => true,
            };
            let short = !every && matches!(said[z][m], Gives::Turn(..) | Gives::More(_)) && g.min(most) < match said[z][m] { Gives::Turn(u, _) => u, _ => most } - 0.05;
            eprintln!("BY MOVE {} side {z} move {m}: {g:.3}, said {:?}", if !right { "WRONG" } else if short { "short" } else { "right" }, said[z][m]);
        }
    }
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
    let mut cell = Cells::new(nr * nc);
    macro_rules! at {
        ($i:expr, $j:expr) => {{
            let (i, j) = ($i, $j);
            if cell.get(i * nc + j).is_nan() {
                let st = step(c, s, ours[i], theirs[j]);
                let v = endworth::gain(c.e, s, &st, r, c.x) as f64 + value(c, &st, r - 1);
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
    let total: f64 = mix.iter().map(|m| m.1 as f64).sum();
    let mut worst = f64::INFINITY;
    for t in &theirs {
        let mut u = 0.0;
        for (m, p) in mix {
            let st = step(c, s, *m, *t);
            u += (*p as f64 / total) * (endworth::gain(c.e, s, &st, r, c.x) as f64 + value(c, &st, r - 1));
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
    let mut c = Ctx { e, win: &win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, met: None, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last: None, kill: Default::default(), near: None, depth: 0 };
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
            let is = (endworth::gain(c.e, s, &st, r, c.x), st.result.is_some());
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
                    (endworth::gain(e, s, &st, r, seat), if st.result.is_some() { 0 } else { c.win.key(&st, seat, r - 1).0 })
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
            endworth::gain(e, s, &st, r, seat) as f64 + if seat == c.x { v } else { -v }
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
    KILL.store(num("--win", 130.0) as i32, std::sync::atomic::Ordering::Relaxed);
    // --left DASH,FROST,GUN,PUSH,POWER and --pads-left PERCENT: what counts at the end besides the
    // hp (`endworth`), in hundredths of an hp for each tick of wait or of power-up left. --unit N:
    // all that is rounded to so many parts of an hp
    RAW_KEYS.store(num("--raw-keys", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // (a death has to count for more than all the end can bring)
    assert!(opt("--left").is_none() && opt("--pads-left").is_none() || num("--win", 130.0) >= 60.0, "--left and --pads-left need --win");
    let left: Vec<i32> = opt("--left").map_or(vec![0; 5], |l| l.split(',').map(|v| v.parse().expect("--left DASH,FROST,GUN,PUSH,POWER")).collect());
    endworth::set(left.try_into().expect("--left DASH,FROST,GUN,PUSH,POWER"), num("--pads-left", 0.0) as i32, num("--unit", 100.0) as i32);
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
    // --situations FILE.jsonl (in place of --list and --ticks): one position a line, whole: `state`
    // as `Engine::state_json` writes it, `map`, `x` (the seat, 0 or 1) and `g`, a name for it, as
    // the bot's list of misses has them (tools/grow3/misslist.py puts the lines in order). Each
    // line of --out has its `state` again. With `ask`, a list of turns of x (the ones a network
    // likes best: the `asks` program), the row `asked` of the deepest solve says what each gives up,
    // most liked first: 0 is as good as the best. A few questions to a solve whose tables are still
    // warm, where --ties 1 asks about every turn of both.
    let given: Vec<serde_json::Value> = opt("--situations").map(|p| std::fs::read_to_string(&p).expect("cannot read --situations").lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default();
    let list = if given.is_empty() { opt("--list").expect("--list FILES.txt") } else { String::new() };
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
    // --growth N: a depth is not begun when N times what the one before it took is more than the
    // time left (each takes 8 to 10 times the last)
    let growth = num("--growth", 0.0);
    let max_entries = num("--entries", 6_000_000.0) as usize;
    let threads = num("--threads", 1.0) as usize;
    // --memory MB: a position is given up when the program has grown by so much since it was begun
    // (with several threads by so much for each)
    MEMORY.store(num("--memory", 0.0) as u64 * threads.max(1) as u64, std::sync::atomic::Ordering::Relaxed);
    let maxdist = num("--maxdist", 99.0) as i32;
    let no_shots = num("--no-shots", 0.0) > 0.0;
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
    let games = Cache::new(if one_on { num("--one-bits", 22.0) as u32 } else { 0 });
    // --near-bits N: 1 << N worths and as many bounds of situations two or more ticks from the
    // end, shared by all threads, 32 bytes each (0: every solve keeps its own)
    let near_bits = if one_on { num("--near-bits", 21.0) as u32 } else { 0 };
    let (worths, bounds) = (Cache::new(near_bits), Cache::new(near_bits));
    let near = (near_bits > 0).then_some(Near { worths: &worths, bounds: &bounds });
    ONE_BY_SLAB.store(num("--one-by-slab", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    ONE_CHECK.store(num("--one-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    ONE_KEYS.store(num("--one-keys", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    // --fold 1: inside one solve too, situations with one fingerprint are solved once.
    let fold = num("--fold", 0.0) > 0.0;
    // --all-ticks STEP: no --ticks file; every STEP-th tick of each game in --list where the
    // fighters are within --maxdist is solved, the game's last tick first (so a solve finds the
    // ticks after it already in the store).
    let all_ticks = num("--all-ticks", 0.0) as i32;
    DEEPER.store(num("--deeper", 0.0) as u32, std::sync::atomic::Ordering::Relaxed);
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
    let by_moves = num("--values", 0.0);
    let (by_moves_less, by_moves_share) = (num("--values-less", 3.0) as u32, num("--values-share", 0.25));
    let (by_moves_all, by_moves_check, by_moves_worst) = (num("--values-all", 1.0) > 0.0, num("--values-check", 0.0) > 0.0, num("--values-worst", 0.0) > 0.0);
    let tie_check = num("--ties", 0.0) > 1.0;
    let within: Vec<f64> = opt("--within").map(|l| l.split(',').map(|v| v.parse().expect("--within")).collect()).unwrap_or_default();
    // (in what the worths of a solve are in: `endworth::unit`)
    let margins: Vec<f64> = std::iter::once(0.0).chain(within.iter().map(|m| m * endworth::unit() as f64)).collect();
    assert!(margins.windows(2).all(|w| w[0] < w[1]), "--within: from the least on");
    // --lists R: every line also gets the whole situation and all turns of both for R ticks
    let lists = num("--lists", 0.0) as u32;
    ORDER.store(num("--order", 5.0) as u32, std::sync::atomic::Ordering::Relaxed);
    LEAST.store(num("--least", 35.0) as u32, std::sync::atomic::Ordering::Relaxed);
    FIRST.store(match num("--first", 4.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    LAZY.store(match num("--lazy", 3.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    MORE.store(num("--more", 3.0) as u32, std::sync::atomic::Ordering::Relaxed);
    HOLDS.store(num("--holds", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    VOLLEYS.store(match num("--volleys", 0.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    VOLLEYS_BOUND.store(match num("--volleys-bound", 0.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    SEED.store(num("--seed", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    ALSO.store(num("--also", 3.0) as usize, std::sync::atomic::Ordering::Relaxed);
    WIDE.store(num("--wide", 2.0) as i32, std::sync::atomic::Ordering::Relaxed);
    OFTEN.store(num("--often", 60.0) as u32, std::sync::atomic::Ordering::Relaxed);
    SMALLEST.store(num("--smallest", 2.0) as usize, std::sync::atomic::Ordering::Relaxed);
    SWEEP.store(num("--sweep", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    GUESS.store(match num("--guess", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    PLAIN_BOUNDS.store(match num("--plain-bounds", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    DEFER.store(match num("--defer", 3.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    USED.store(num("--used", 6.0) as u32, std::sync::atomic::Ordering::Relaxed);
    SEEMS.store(match num("--seems", 9.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    PEEK.store(match num("--peek", 4.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    MOVE_WHYS.store(num("--move-whys", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    FIRM.store(num("--firm", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    BY_TURNS.store(match num("--by-turns", 5.0) as u32 { 0 => u32::MAX, r => r }, std::sync::atomic::Ordering::Relaxed);
    LIMITS.store(num("--limits", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    AGAIN.store(num("--again", 3.0) as usize, std::sync::atomic::Ordering::Relaxed);
    WHY_FROM.store(num("--why-from", 0.0) as i32, std::sync::atomic::Ordering::Relaxed);
    WHY_CHECK.store(num("--why-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    SLAB_CHECK.store(num("--slab-check", 0.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    GROUPS.store(num("--groups", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    BEST.store(num("--best", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    EVERY.store(num("--every", 1.0) > 0.0, std::sync::atomic::Ordering::Relaxed);
    let grade = num("--grade", 0.0) as i32;
    let (with_next, next_check) = (num("--next", 0.0) > 0.0, num("--next-check", 0.0) as u64);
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
    let ticks_text = if all_ticks > 0 || !given.is_empty() { String::new() } else { std::fs::read_to_string(&ticks_path).expect("cannot read --ticks (or give --all-ticks STEP)") };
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
    let files: Vec<String> = if given.is_empty() { std::fs::read_to_string(&list).expect("cannot read the list") } else { String::new() }.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let mut jobs: Vec<(String, i32)> = Vec::new();
    for f in &files {
        let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if all_ticks > 0 {
            jobs.push((f.clone(), -1));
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
    jobs.extend((0..given.len()).map(|i| (String::new(), i as i32)));
    jobs.truncate(limit);
    let out = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(&out_path).expect("cannot write --out"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((path, tick)) = jobs.get(j) else { break };
                let whole = given.get(*tick as usize).filter(|_| path.is_empty());
                let (r, x, stem) = if let Some(v) = whole {
                    let engine = victris_engine::Engine::shipped(v["map"].as_str().unwrap_or_default());
                    let r = victris_engine::replay::Replay { engine, seed: 1, bots: Vec::new(), ticks: Vec::new(), result: None };
                    (r, v["x"].as_u64().unwrap_or(0) as usize & 1, v["g"].as_str().unwrap_or("?").to_string())
                } else {
                    let Ok(text) = std::fs::read_to_string(path) else { continue };
                    let Ok(r) = parse_replay(&text) else { continue };
                    if r.bots.len() < 2 {
                        continue;
                    }
                    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let seat = seats.get(&(stem.clone(), *tick)).copied();
                    let Some(x) = seat.or_else(|| (0..2).find(|&x| named(&vs, &r.bots[1 - x]))) else { continue };
                    (r, x, stem)
                };
                let e = kept_engine(&r.engine);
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
                let rules = OneTick::new(e);
                let win = Window::new(e);
                let last = one_on.then_some(Last { rules: &rules, games: &games });
                let mut s = e.new_match(r.seed);
                let apart = |s: &State| {
                    let (pa, pb) = (s.fighters[x].pos, s.fighters[1 - x].pos);
                    (pa[0] - pb[0]).abs().max((pa[1] - pb[1]).abs())
                };
                let mut found: Vec<(State, [RawTurn; 2])> = Vec::new();
                for t in r.ticks.iter() {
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
                if let Some(v) = whole {
                    let Some(s) = marshal::situation::from_json(e, &v["state"]) else {
                        eprintln!("{stem}: a situation that cannot be read");
                        continue;
                    };
                    found.push((s, [RawTurn::IDLE; 2]));
                }
                // --state FILE: the first situation printed there (`State { .. }`, as a check that
                // fails prints it) in place of the game's own, on this game's map
                if let Some(p) = opt("--state") {
                    let text = std::fs::read_to_string(&p).expect("cannot read --state");
                    found = vec![(printed(&text, s), [RawTurn::IDLE; 2])];
                }
                // --no-shots 1: each position is solved as if no shot were in the air (frost on its way
                // stays): one answer for every pattern of shots, which `shotmask` lays over it. Its
                // line says `"no_shots": true`
                if no_shots {
                    found.iter_mut().for_each(|(s, _)| s.n_projectiles = 0);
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
                for (start, both) in found {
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
                        let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, met: None, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last: None, kill: Default::default(), near: None, depth: 0 };
                        let v = value(&mut c, &start, d);
                        let mix = a.mix(start.fighters[x].pos, sym);
                        let held = if c.stop { None } else { holds(&mut c, &start, d, &mix) };
                        let now: Vec<(RawTurn, f32)> = c.memo.get(&key(&start, d)).map(|n| n.xs.clone()).unwrap_or_default();
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), odds(k.1)])).collect::<Vec<_>>();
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
                    let mut c = Ctx { e, win: &win, x, full: false, merge, waste, bound, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: usize::MAX, stop: false, keep: None, keep_min: 0, keep_states: false, met: None, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: max };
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
                let run = |full: bool, max: u32| -> Vec<serde_json::Value> {
                    MEMORY_BASE.store(memory_now(), std::sync::atomic::Ordering::Relaxed);
                    let mut c = Ctx { e, win: &win, x, full, merge, waste, bound: bound && !full, plain: plain && !full, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: if shelf.is_some() && !full { Some(Vec::new()) } else { None }, keep_min: store_min, keep_states: pairs_full, met: None, shelf: if stack && !full { shelf.as_ref() } else { None }, store_hits: 0, fold: fold && !full, fresh: HashMap::new(), fold_hits: 0, gpu: link, last, kill: Default::default(), near: if full { None } else { near }, depth: 0 };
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
                        let show = |l: &Vec<(RawTurn, f32)>| l.iter().map(|k| json!([marshal::session::turn_json(start.tick, &k.0, e), odds(k.1)])).collect::<Vec<_>>();
                        let played = node.map(|n| n.xs.iter().find(|k| k.0 == real).map(|k| k.1).unwrap_or(0.0));
                        rows.push(json!({
                            "d": d, "worth": (v / endworth::unit() as f64 * 1000.0).round() / 1000.0, "secs": now - last.0,
                            "nodes": n.nodes - p.nodes, "hits": n.hits - p.hits, "steps": n.steps - p.steps, "kids": n.kids - p.kids, "lps": n.lps - p.lps,
                            "rows": (n.rows - p.rows) as f64 / nd, "cols": (n.cols - p.cols) as f64 / nd,
                            "rows_merged": (n.rows_merged - p.rows_merged) as f64 / nd, "cols_merged": (n.cols_merged - p.cols_merged) as f64 / nd,
                            "rows_used": (n.rows_used - p.rows_used) as f64 / nd, "cols_used": (n.cols_used - p.cols_used) as f64 / nd,
                            "put_back": n.put_back - p.put_back, "idle": n.idle - p.idle, "entries": c.memo.len(), "cut": n.cut - p.cut, "tested": n.tested - p.tested, "plain": n.plain - p.plain, "pure_nodes": n.pure_nodes - p.pure_nodes, "shared": n.shared - p.shared, "store_hits": c.store_hits, "fold_hits": c.fold_hits, "gpu": n.gpu - p.gpu, "gpu_flagged": n.gpu_flagged - p.gpu_flagged, "gpu_unfit": n.gpu_unfit - p.gpu_unfit, "ones": n.ones - p.ones, "ones_new": n.ones_new - p.ones_new, "slabs": [n.quick - p.quick, n.slabs_new - p.slabs_new, n.duels - p.duels, n.needs - p.needs, n.slab_played - p.slab_played, n.alike - p.alike, n.topped - p.topped, n.limits - p.limits, n.limited - p.limited, n.plainly - p.plainly, n.guesses - p.guesses, n.guessed - p.guessed, n.swept - p.swept],
                            "ours": node.map(|n| show(&n.xs)), "theirs": node.map(|n| show(&n.ys)), "real_share": played,
                        }));
                        took = now - last.0;
                        last = (now, c.n.clone());
                        if with_next && d == max && d > 1 && !full {
                            // for each fighter, by tick, the tiles its best way of playing leads
                            // over: as long as nothing more of the other's flies there, the worth
                            // is the same
                            if let Some(w) = &c.kill.whole {
                                rows.push(json!({ "stands_on": d, "ours": w[1].json(), "theirs": w[0].json() }));
                            }
                            rows.extend(next_turns(&mut c, &start, d, next_check));
                        }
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
                                            gets += *w as f64 * (endworth::gain(c.e, &start, &st, d, x) as f64 + value(&mut c, &st, d - 1));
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
                        if let (Some(l), true) = (whole.and_then(|v| v["ask"].as_array()), d == max && !full) {
                            c.t0 = Instant::now();
                            let mut gives = Vec::new();
                            for t in l {
                                let Some(u) = gives_up(&mut c, &start, d, RawTurn::from_json(Some(t), &e.rules), v) else { break };
                                gives.push(json!([t, (u / endworth::unit() as f64 * 1000.0).round() / 1000.0]));
                            }
                            c.stop = false;
                            rows.push(json!({ "asked": d, "ours": gives, "asked_secs": c.t0.elapsed().as_secs_f64() }));
                        }
                        // --grade N: what the turns both really played give up, at the deepest
                        if grade > 0 && start.tick % grade == 0 && d == max && d > 1 && !full {
                            let us = gives_up(&mut c, &start, d, both[x], v);
                            let mut o = Ctx { e, win: &win, x: 1 - x, full, merge, waste, bound, plain, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries, stop: false, keep: None, keep_min: 0, keep_states: false, met: None, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: link, last: ends, kill: Default::default(), near, depth: d };
                            let w = value(&mut o, &start, d);
                            let them = if o.stop { None } else { gives_up(&mut o, &start, d, both[1 - x], w) };
                            let hp = |v: f64| v / endworth::unit() as f64;
                            let (us, them) = (us.map(hp), them.map(hp));
                            // a real turn that does better than the best one is a turn the lists lack
                            for (who, u, t) in [(x, us, both[x]), (1 - x, them, both[1 - x])] {
                                if u.is_some_and(|u| u < -0.05) {
                                    eprintln!("GRADE ALARM: {stem} tick {} fighter {}: {:?} beats the best turn by {:.3} hp", start.tick, who + 1, t, -u.unwrap() * SHARE);
                                }
                            }
                            rows.push(json!({ "grade": d, "us": us, "them": them, "their_worth": hp(w), "sight": dist <= e.rules.sight_radius && e.map.has_line_of_sight(start.fighters[0].pos, start.fighters[1].pos), "their_turn": marshal::session::turn_json(start.tick, &both[1 - x], e) }));
                        }
                    }
                    // --values HP: what each move gives up over the most ticks it was solved for
                    let solved = rows.iter().rev().find_map(|q| q["ours"].as_array().and(q["d"].as_u64())).unwrap_or(0) as u32;
                    if by_moves > 0.0 && !full && solved > 1 {
                        let unit = endworth::unit() as f64;
                        let took = last.0;
                        let was = std::mem::replace(&mut c.budget, by_moves_share * took + 0.02);
                        (c.t0, c.stop) = (Instant::now(), false);
                        // (a tick more costs several times as much: the ones before cost little, and stay where the time is up)
                        let mut said = [[(Gives::Late, 0); MOVES]; 2];
                        let mut by = Vec::new();
                        for d in 2.max(solved.saturating_sub(by_moves_less))..=solved {
                            let Some(v) = c.memo.get(&key(&start, d)).map(|n| n.v) else { continue };
                            let now = by_move(&mut c, &start, d, v, by_moves * unit, by_moves_all, by_moves_worst);
                            by.push(c.t0.elapsed().as_secs_f64());
                            for (old, new) in said.iter_mut().flatten().zip(now.iter().flatten()) {
                                if !matches!(new, Gives::Late) {
                                    *old = (*new, d);
                                }
                            }
                            if c.stop {
                                break;
                            }
                            if by_moves_check {
                                let t0 = c.t0;
                                let own = std::mem::replace(&mut c.budget, was);
                                c.t0 = Instant::now();
                                check_by_move(&mut c, &start, d, v, by_moves * unit, by_moves_all, &now);
                                (c.stop, c.budget) = (false, own + t0.elapsed().as_secs_f64() - by[by.len() - 1]);
                                c.t0 = t0;
                            }
                        }
                        let secs = c.t0.elapsed().as_secs_f64();
                        (c.stop, c.budget) = (false, was);
                        let [us, them] = said.map(|l| {
                            json!(l.map(|(g, d)| match g {
                                Gives::Turn(u, t) => json!([d, (u / unit * 1000.0).round() / 1000.0, t.pack()]),
                                Gives::More(u) => json!([d, u / unit]),
                                Gives::None => json!([d]),
                                Gives::Late => json!(null),
                            }))
                        });
                        let mut row = json!({ "values": solved, "ours": us, "theirs": them, "secs": secs, "by": by });
                        if by_moves_worst {
                            row["worst"] = json!(true);
                        }
                        rows.push(row);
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
                let rows = run(full, max);
                let checked = if check > 0 && !full { Some(run(true, check)) } else { None };
                let line = json!({ "g": stem, "t": start.tick, "x": x, "hp": [start.fighters[x].hp, start.fighters[1 - x].hp], "dist": dist, "real_turn": marshal::session::turn_json(start.tick, &real, e), "rows": rows, "full": checked });
                let mut line = line;
                if let Some(v) = whole {
                    line["state"] = v["state"].clone();
                    line["map"] = v["map"].clone();
                }
                if no_shots {
                    line["no_shots"] = json!(true);
                }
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
            });
        }
    });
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
    eprintln!("turns looked at for an answer known to do, and answered so: {:?}", PEEKED);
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
        let n = [0, 1].map(|i: usize| ONE_SLABS[i].load(std::sync::atomic::Ordering::Relaxed));
        eprintln!("one-tick games by slab: {} right, {} wrong", n[0], n[1]);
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

