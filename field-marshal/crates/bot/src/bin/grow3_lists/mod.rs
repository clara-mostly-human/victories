//! The lists of `every_turn`, turn for turn and in the same order, in a fraction of the time.
//!
//! Where the other fighter can be is kept as a board of bits a tick, and worked out once for
//! all moves it is the same for. What a shot can hit is a sum of random numbers, one for every
//! tick and tile on its way that the other can be on: shots with the same sum hit the same. The
//! hits themselves are only written out for shots that differ.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

/// A bit for every tile: row y, bit x.
type Board = [u32; 32];
const EMPTY: Board = [0; 32];
/// The most ticks a list looks ahead here.
const TICKS: usize = 12;

fn has(b: &Board, p: P) -> bool {
    b[p[1] as usize] >> p[0] & 1 != 0
}
fn put(b: &mut Board, p: P) {
    b[p[1] as usize] |= 1 << p[0];
}
#[inline]
fn join(a: &mut Board, b: &Board) {
    for y in 0..32 {
        a[y] |= b[y];
    }
}
#[inline]
fn both(a: &Board, b: &Board) -> Board {
    std::array::from_fn(|y| a[y] & b[y])
}
fn any(b: &Board) -> bool {
    b.iter().fold(0, |a, b| a | b) != 0
}
/// All of it one tile on in direction `d` (none may leave the board).
#[inline]
fn shifted(b: &Board, d: P) -> Board {
    let mut o = EMPTY;
    let (from, to) = if d[1] > 0 { (0, 1) } else if d[1] < 0 { (1, 0) } else { (0, 0) };
    let n = if d[1] == 0 { 32 } else { 31 };
    let (src, dst) = (&b[from..from + n], &mut o[to..to + n]);
    match d[0] {
        1 => dst.iter_mut().zip(src).for_each(|(o, b)| *o = b << 1),
        -1 => dst.iter_mut().zip(src).for_each(|(o, b)| *o = b >> 1),
        _ => dst.copy_from_slice(src),
    }
    o
}
const fn random(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ x >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ x >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ x >> 31
}
/// One for every tick and tile (tick << 10 | y << 5 | x).
static RANDOM: [u64; TICKS << 10] = {
    let mut l = [0; TICKS << 10];
    let mut i = 0;
    while i < l.len() {
        l[i] = random(i as u64);
        i += 1;
    }
    l
};
/// An odd one for every tile a shot can leave from.
const fn odd(z: usize) -> u64 {
    random(0xABCD_0000 + z as u64) | 1
}

/// `Fan`, packed: a tile as tick << 10 | y << 5 | x. Ways that begin alike are one as long as
/// they do: a tree of tiles, each with the one before it.
struct Way {
    ends: Vec<u32>,
    tiles: Vec<u16>,
    /// (the tile, the one before it), after an empty one
    tree: Vec<(u16, u16)>,
    /// where each way ends in it
    leaf: Vec<u16>,
}
impl Way {
    fn of(f: &Fan) -> Way {
        let mut o = Way { ends: vec![0], tiles: Vec::new(), tree: vec![(0, 0)], leaf: Vec::new() };
        let mut at: HashMap<(u16, u16), u16> = HashMap::new();
        for w in f.ends.windows(2) {
            let from = o.tiles.len();
            let mut last = 0;
            for t in &f.tiles[w[0] as usize..w[1] as usize] {
                let t = (t[0] as u16) << 10 | (t[2] as u16) << 5 | t[1] as u16;
                // (it can cross a tile twice in a tick, coming back from a wall)
                if o.tiles[from..].contains(&t) {
                    continue;
                }
                o.tiles.push(t);
                last = *at.entry((t, last)).or_insert_with(|| {
                    o.tree.push((t, last));
                    u16::try_from(o.tree.len() - 1).expect("a small tree")
                });
            }
            o.leaf.push(last);
            o.ends.push(o.tiles.len() as u32);
        }
        o
    }
    #[inline]
    fn way(&self, i: usize) -> &[u16] {
        &self.tiles[self.ends[i] as usize..self.ends[i + 1] as usize]
    }
}

/// `Apart`, end by end: for every aim its line from there (one after the last: none, being aimed
/// at that very tile), and which aims those are: (aim, end).
struct Split {
    aims: &'static [[i8; 2]],
    lines: Vec<Vec<u16>>,
    own: Vec<(u32, u32)>,
}
impl Split {
    fn over(l: &'static Lines, off: &[P]) -> &'static Split {
        type Kept = std::sync::RwLock<HashMap<(usize, Vec<P>), &'static Split>>;
        static ALL: OnceLock<Kept> = OnceLock::new();
        let all = ALL.get_or_init(Default::default);
        let k = (l as *const Lines as usize, off.to_vec());
        if let Some(v) = all.read().unwrap().get(&k) {
            return v;
        }
        let some = super::apart(l, off);
        let mut v = Split { aims: &some.aims, lines: vec![Vec::with_capacity(some.aims.len()); off.len()], own: Vec::new() };
        for (i, row) in some.lines.chunks_exact(off.len()).enumerate() {
            for (z, line) in row.iter().enumerate() {
                if *line == NONE {
                    v.own.push((i as u32, z as u32));
                }
                v.lines[z].push(if *line == NONE { l.first.len() as u16 } else { *line });
            }
        }
        all.write().unwrap().entry(k).or_insert_with(|| Box::leak(Box::new(v)))
    }
}

/// A fast hash for keys that are numbers.
#[derive(Default)]
struct Stir(u64);
impl std::hash::Hasher for Stir {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        b.iter().for_each(|b| self.write_u64(*b as u64));
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = random(self.0 ^ v);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}

/// What a map says, worked out once.
struct Tables {
    /// for every direction, the tiles a step in it can be made from
    open: [Board; 8],
    ways: [OnceLock<(&'static Ways, Vec<OnceLock<Way>>)>; TICKS],
    /// for every tile, those ice thrown there covers, and those ice can be thrown at from it
    ice: OnceLock<(Vec<Board>, Vec<Board>)>,
}
impl Tables {
    fn over(e: &Engine) -> &'static Tables {
        thread_local!(static LAST: std::cell::Cell<Option<(usize, &'static Tables)>> = const { std::cell::Cell::new(None) });
        static ALL: std::sync::Mutex<Vec<(usize, &'static Tables)>> = std::sync::Mutex::new(Vec::new());
        let at = e as *const Engine as usize;
        if let Some((a, t)) = LAST.get() {
            if a == at {
                return t;
            }
        }
        let mut all = ALL.lock().unwrap();
        let t = match all.iter().find(|t| t.0 == at) {
            Some(t) => t.1,
            None => {
                let mut open = [EMPTY; 8];
                for (d, b) in open.iter_mut().enumerate() {
                    for p in (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])) {
                        if !e.map.step_blocked(p, d as u8) {
                            put(b, p);
                        }
                    }
                }
                let t: &'static Tables = Box::leak(Box::new(Tables { open, ways: [const { OnceLock::new() }; TICKS], ice: OnceLock::new() }));
                all.push((at, t));
                t
            }
        };
        LAST.set(Some((at, t)));
        t
    }
    fn ways(&self, e: &Engine, gun: usize, r: u32) -> &(&'static Ways, Vec<OnceLock<Way>>) {
        self.ways[r as usize].get_or_init(|| (Ways::over(e, gun, r), (0..e.map.w * e.map.h).map(|_| OnceLock::new()).collect()))
    }
    fn ice(&self, e: &Engine, ice: usize) -> &(Vec<Board>, Vec<Board>) {
        self.ice.get_or_init(|| {
            let AttackKind::Area { range, radius, .. } = e.rules.attacks[ice].kind else { panic!("not ice") };
            let all: Vec<P> = (0..e.map.h).flat_map(|y| (0..e.map.w).map(move |x| [x, y])).collect();
            let board = |f: &dyn Fn(P) -> bool| {
                let mut b = EMPTY;
                all.iter().filter(|p| f(**p)).for_each(|p| put(&mut b, *p));
                b
            };
            let covers = all.iter().map(|q| board(&|p| e.map.in_blast(*q, radius, p))).collect();
            let far = |p: P, q: P| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
            let sees = all.iter().map(|p| board(&|q| (1..=range.min(e.rules.sight_radius)).contains(&far(*p, q)) && e.map.has_line_of_sight(*p, q))).collect();
            (covers, sees)
        })
    }
}

/// `treads`: the tiles the other can be on in each tick, and those it can step from.
struct Reach {
    /// the first-tick dashes stop here if the shooter's way crosses it
    way: Board,
    on: [Board; TICKS],
    steps: [Board; TICKS],
    /// the number of tiles in ticks and rows before
    first: [[u16; 32]; TICKS],
    many: usize,
}
/// The tiles its first-tick dashes cross.
fn first_dashes(e: &Engine, t: &Tables, a: &Aim) -> Board {
    let mut o = EMPTY;
    if a.dash == 0 {
        let mut b = EMPTY;
        put(&mut b, a.you);
        for d in 0..8 {
            let mut q = b;
            for _ in 0..e.rules.dash_distance {
                q = shifted(&both(&q, &t.open[d]), DIR_VEC[d]);
                join(&mut o, &q);
            }
        }
    }
    o
}
impl Reach {
    fn of(e: &Engine, t: &Tables, a: &Aim, way: Board) -> Reach {
        const WIDE: usize = 11;
        let last = (a.r as i32).min(WIDE as i32 - 1);
        let at = |step: i32, dash: i32| (step.clamp(0, last), dash.clamp(0, last));
        // (the tiles, by the ticks until a step and until a dash)
        let mut now: Vec<((i32, i32), Board)> = Vec::with_capacity(16);
        let mut next: Vec<((i32, i32), Board)> = Vec::with_capacity(16);
        fn add(l: &mut Vec<((i32, i32), Board)>, at: (i32, i32), b: &Board) {
            match l.iter_mut().find(|q| q.0 == at) {
                Some(q) => join(&mut q.1, b),
                None => l.push((at, *b)),
            }
        }
        let mut b = EMPTY;
        put(&mut b, a.you);
        now.push((at(a.step as i32, a.dash as i32), b));
        let mut o = Reach { way, on: [EMPTY; TICKS], steps: [EMPTY; TICKS], first: [[0; 32]; TICKS], many: 0 };
        let far = push(e);
        for k in 0..a.r as usize {
            next.clear();
            let mut here = EMPTY;
            for ((step, dash), b) in &now {
                add(&mut next, at(step - 1, dash - 1), b);
                join(&mut here, b);
                if *step == 0 {
                    join(&mut o.steps[k], b);
                    let mut to = EMPTY;
                    for d in 0..8 {
                        join(&mut to, &shifted(&both(b, &t.open[d]), DIR_VEC[d]));
                    }
                    add(&mut next, at(e.rules.move_cooldown - 1, dash - 1), &to);
                    join(&mut here, &to);
                }
                if *dash == 0 {
                    let mut ends = EMPTY;
                    for d in 0..8 {
                        let back = [-DIR_VEC[d][0], -DIR_VEC[d][1]];
                        let mut q = *b;
                        for _ in 0..e.rules.dash_distance {
                            let goes = both(&q, &t.open[d]);
                            for y in 0..32 {
                                ends[y] |= q[y] & !goes[y];
                            }
                            let to = shifted(&goes, DIR_VEC[d]);
                            // it stops early only at a wall or at the shooter
                            if k > 0 {
                                join(&mut ends, &goes);
                            } else {
                                join(&mut ends, &shifted(&both(&to, &way), back));
                            }
                            q = to;
                        }
                        join(&mut ends, &q);
                    }
                    add(&mut next, at((step - 1).max(e.rules.dash_recovery), e.rules.dash_cooldown), &ends);
                }
            }
            // pushed by the shooter's repulsor (not in the tick it fires)
            if k > 0 && a.burst[0] as usize <= k {
                for (_, b) in &mut next {
                    let was = *b;
                    for d in 0..8 {
                        let mut q = was;
                        for _ in 0..far {
                            q = shifted(&both(&q, &t.open[d]), DIR_VEC[d]);
                            join(b, &q);
                            join(&mut here, &q);
                        }
                    }
                }
            }
            o.on[k] = here;
            // (one that is ready no later in both stands for another)
            next.sort_unstable_by_key(|q| q.0 .0 + q.0 .1);
            for i in 1..next.len() {
                let (sooner, rest) = next.split_at_mut(i);
                let (step, dash) = rest[0].0;
                for s in sooner.iter().filter(|s| s.0 .0 <= step && s.0 .1 <= dash) {
                    for y in 0..32 {
                        rest[0].1[y] &= !s.1[y];
                    }
                }
            }
            next.retain(|q| any(&q.1));
            std::mem::swap(&mut now, &mut next);
        }
        for k in 0..a.r as usize {
            for y in 0..32 {
                o.first[k][y] = o.many as u16;
                o.many += o.on[k][y].count_ones() as usize;
            }
        }
        o
    }
    #[inline]
    fn meets(&self, t: u16) -> bool {
        self.on[(t >> 10) as usize][(t >> 5 & 31) as usize] >> (t & 31) & 1 != 0
    }
    /// The number of a tile it can be on, among all of them.
    #[inline]
    fn number(&self, t: u16) -> usize {
        let (k, y, x) = ((t >> 10) as usize, (t >> 5 & 31) as usize, t & 31);
        self.first[k][y] as usize + (self.on[k][y] & ((1u32 << x) - 1)).count_ones() as usize
    }
}

/// `super::leaves`, and the aims to tell apart there.
struct Leaves {
    ends: Vec<P>,
    /// (which end, where the shot leaves from)
    origins: Vec<(usize, P)>,
    some: Option<&'static Split>,
}

#[derive(Default)]
struct Room {
    leaves: HashMap<(usize, u64), Rc<Leaves>, std::hash::BuildHasherDefault<Stir>>,
    /// for every tile a shot can leave from (with where the other can be) and every line: what it
    /// hits, in one number, and how many; and where a tile's are, if there are any hits at all
    lines: Vec<(u64, u32)>,
    spots: Vec<(usize, P, Option<usize>)>,
    /// for the same lines, where their hits are in `rows`, bit by bit (0: not written out yet)
    row_of: Vec<u32>,
    rows: Vec<u64>,
    tree: Vec<(u64, u32)>,
    /// the same for all the tiles of one end, and for every aim
    sum: Vec<(u64, u32)>,
    each: Vec<(u64, u32)>,
    seen: Vec<u64>,
    used: Vec<u32>,
    kept: Vec<(u32, u32)>,
    bits: Vec<u64>,
    order: Vec<u32>,
    top: Vec<u32>,
    some: Vec<(u32, u64)>,
}
impl Room {
    /// Is it the first of its kind (since `fresh`)?
    #[inline]
    fn new_one(&mut self, h: u64) -> bool {
        let h = h | 1;
        let mask = self.seen.len() - 1;
        let mut at = (h >> 40) as usize & mask;
        loop {
            let s = &mut self.seen[at];
            if *s == h {
                return false;
            }
            if *s == 0 {
                *s = h;
                self.used.push(at as u32);
                return true;
            }
            at = (at + 1) & mask;
        }
    }
    fn fresh(&mut self, many: usize) {
        for i in self.used.drain(..) {
            self.seen[i as usize] = 0;
        }
        if self.seen.len() < 2 * many {
            self.seen = vec![0; (2 * many).next_power_of_two().max(4096)];
        }
    }
    /// The kept ones in the order they go on the list (indices into `kept`, to `top`), with
    /// their hits in `bits`, `wide` words each. `best`: those that hit most first, and none that
    /// hits only what another does.
    fn choose(&mut self, wide: usize, best: bool) {
        self.top.clear();
        if !best {
            self.top.extend(0..self.kept.len() as u32);
            return;
        }
        self.order.clear();
        self.order.extend(0..self.kept.len() as u32);
        let kept = &self.kept;
        self.order.sort_by_key(|k| std::cmp::Reverse(kept[*k as usize].1));
        for &k in &self.order {
            self.some.clear();
            let row = &self.bits[k as usize * wide..(k as usize + 1) * wide];
            self.some.extend(row.iter().enumerate().filter(|w| *w.1 != 0).map(|w| (w.0 as u32, *w.1)));
            let some = &self.some;
            let bits = &self.bits;
            if !self.top.iter().any(|t| some.iter().all(|(i, w)| w & !bits[*t as usize * wide + *i as usize] == 0)) {
                self.top.push(k);
            }
        }
    }
}

/// `every_turn`.
pub(super) fn turns(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    use std::sync::atomic::Ordering::Relaxed;
    if !EVERY.load(Relaxed) || e.map.w > 32 || e.map.h > 32 || r as usize >= TICKS {
        return super::turns(e, s, seat, r, out);
    }
    let (f, o) = (&s.fighters[seat], &s.fighters[1 - seat]);
    out.clear();
    if f.state != FState::Idle || !f.alive || !o.alive {
        out.push(RawTurn::IDLE);
        return;
    }
    let ready = |f_: fn(&AttackKind) -> bool| e.rules.attacks.iter().enumerate().find(|(i, a)| f.cd_attack[*i] == 0 && f_(&a.kind)).map(|k| k.0);
    let gun = ready(|k| matches!(k, AttackKind::Projectile { .. }));
    let ice = ready(|k| matches!(k, AttackKind::Area { .. })).filter(|_| r as i32 > e.rules.move_cooldown + 1);
    let burst = ready(|k| matches!(k, AttackKind::Burst { .. }));
    let t = Tables::over(e);
    let to = |p: P, d: usize| [p[0] + DIR_VEC[d][0], p[1] + DIR_VEC[d][1]];
    let apart = (f.pos[0] - o.pos[0]).abs().max((f.pos[1] - o.pos[1]).abs());

    let wait = |v: i32| v.clamp(0, r as i32) as u8;
    let held = if o.state == FState::Idle { 0 } else { (o.state_end - s.tick + 1).max(1) };
    let n = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let timer = [n.map_or(r as u8, |n| wait(f.cd_attack[n])), n.map_or(r as u8, |n| wait(o.cd_attack[n].max(held)))];
    let best_ice = BEST.load(Relaxed);
    let best = best_ice && (gun.is_none() || sooner_is_better(e, s, seat, r));
    let a = Aim { e: e as *const Engine as usize, start: f.pos, from: f.pos, you: o.pos, step: wait(o.cd_move.max(held)), dash: wait(o.cd_dash.max(held)), burst: [timer[0].max(1), timer[1].min(1)], dashes: false, r: r as u8, best };

    thread_local!(static ROOM: RefCell<Room> = Default::default());
    ROOM.with_borrow_mut(|room| {
        let dashes = if gun.is_some() || ice.is_some() { first_dashes(e, t, &a) } else { EMPTY };
        let mut reach: Vec<Reach> = Vec::new();
        room.lines.clear();
        room.spots.clear();
        room.row_of.clear();
        room.rows.clear();
        room.rows.push(0);
        // the moves: none, the steps, the dashes, and last the step onto the other's tile
        let onto = (0..8).find(|d| f.cd_move == 0 && has(&t.open[*d], f.pos) && to(f.pos, *d) == o.pos);
        let steps = (0..8).filter(|d| f.cd_move == 0 && has(&t.open[*d], f.pos) && Some(*d) != onto);
        let all = std::iter::once((RawTurn::IDLE, None, false)).chain(steps.map(|d| (RawTurn::step(d as u8), Some(d), false))).chain((0..8).filter(|_| f.cd_dash == 0).map(|d| (RawTurn::dash(d as u8), Some(d), true))).chain(onto.map(|d| (RawTurn::step(d as u8), Some(d), false)));
        for (mv, d, dash) in all {
            out.push(mv);
            if gun.is_some() || ice.is_some() {
                // where the shot leaves from: the tile the move ends on with the other out of the way
                let mut from = f.pos;
                let mut way = EMPTY;
                put(&mut way, from);
                for _ in 0..if dash { e.rules.dash_distance } else { d.is_some() as i32 } {
                    if !has(&t.open[d.unwrap()], from) {
                        break;
                    }
                    from = to(from, d.unwrap());
                    put(&mut way, from);
                }
                let way = both(&way, &dashes);
                let at = reach.iter().position(|q| q.way == way).unwrap_or_else(|| {
                    reach.push(Reach::of(e, t, &a, way));
                    reach.len() - 1
                });
                let l = room.leaves(e, s, seat, r, mv, d.map_or(0, |d| 1 + d + 8 * dash as usize), from, apart, &a, gun);
                if let Some(g) = gun {
                    room.shots(t.ways(e, g, r), e, (at, &reach[at]), &l, best);
                    out.extend(room.top.iter().map(|k| {
                        let d = l.some.unwrap().aims[room.kept[*k as usize].0 as usize];
                        mv.with_attack(g as u8, [from[0] + d[0] as i32, from[1] + d[1] as i32])
                    }));
                }
                if let Some(i) = ice {
                    room.throws(t.ice(e, i), e, i, r, &reach[at], &l, best_ice);
                    out.extend(room.top.iter().map(|k| {
                        let q = room.kept[*k as usize].0 as i32;
                        mv.with_attack(i as u8, [q % e.map.w, q / e.map.w])
                    }));
                }
            }
            if let Some(b) = burst.filter(|_| apart <= 3 || (dash && apart <= 3 + e.rules.dash_distance)) {
                out.push(mv.with_burst(b as u8));
            }
        }
    })
}

impl Room {
    #[allow(clippy::too_many_arguments)]
    fn leaves(&mut self, e: &Engine, s: &State, seat: usize, r: u32, mv: RawTurn, code: usize, from: P, apart: i32, a: &Aim, gun: Option<usize>) -> Rc<Leaves> {
        let some = |ends: &[P]| gun.map(|g| Split::over(Lines::over(e, g, r), &ends.iter().map(|p| [from[0] - p[0], from[1] - p[1]]).collect::<Vec<P>>()));
        // (from far away neither gets in the other's way)
        if apart > 3 + 2 * e.rules.dash_distance {
            return Rc::new(Leaves { ends: vec![from], origins: vec![(0, from)], some: some(&[from]) });
        }
        let k = [a.start[0], a.start[1], a.you[0], a.you[1], code as i32, seat as i32, (a.step == 0) as i32, (a.dash == 0) as i32, a.burst[1] as i32, gun.is_some() as i32, r as i32].iter().fold(1u64, |k, v| k << 5 | *v as u64);
        let k = (a.e, k);
        if let Some(l) = self.leaves.get(&k) {
            return l.clone();
        }
        if self.leaves.len() > 200_000 {
            self.leaves.clear();
        }
        let (ends, origins) = super::leaves_of(e, s, seat, mv, from);
        let l = Rc::new(Leaves { origins: origins.iter().map(|(end, o)| (ends.iter().position(|p| p == end).unwrap(), *o)).collect(), some: some(&ends), ends });
        self.leaves.insert(k, l.clone());
        l
    }

    /// Where what the lines from a tile hit is kept: None if none does.
    fn spot(&mut self, (which, to): (usize, &Reach), p: P, fan: &Way) -> Option<usize> {
        if let Some(q) = self.spots.iter().find(|q| q.0 == which && q.1 == p) {
            return q.2;
        }
        self.tree.clear();
        self.tree.push((0, 0));
        let mut hits = 0;
        for (t, before) in &fan.tree[1..] {
            let on = to.meets(*t);
            let b = self.tree[*before as usize];
            hits |= on as u32;
            self.tree.push((b.0 ^ RANDOM[*t as usize] & (on as u64).wrapping_neg(), b.1 + on as u32));
        }
        let at = (hits != 0).then_some(self.lines.len());
        if hits != 0 {
            let tree = &self.tree;
            self.lines.extend(fan.leaf.iter().map(|l| tree[*l as usize]));
            self.row_of.resize(self.lines.len(), 0);
        }
        self.spots.push((which, p, at));
        at
    }

    /// `aims`: which of `l.some` are worth telling apart.
    fn shots(&mut self, (ways, fans): &(&'static Ways, Vec<OnceLock<Way>>), e: &Engine, to: (usize, &Reach), l: &Leaves, best: bool) {
        let some = l.some.unwrap();
        self.kept.clear();
        self.top.clear();
        self.bits.clear();
        let fan = |p: P| fans[(p[1] * e.map.w + p[0]) as usize].get_or_init(|| Way::of(ways.from(p)));
        let lines = ways.lines.first.len();
        // the tiles from which there is something to hit: (end, tile, where in `lines`)
        let mut from: Vec<(usize, P, usize)> = Vec::with_capacity(l.origins.len());
        for (end, o) in &l.origins {
            if let Some(at) = self.spot(to, *o, fan(*o)) {
                from.push((*end, *o, at));
            }
        }
        if from.is_empty() {
            return;
        }
        let aims = some.aims.len();
        self.each.clear();
        self.each.resize(aims, (0, 0));
        for end in 0..l.ends.len() {
            self.sum.clear();
            for (z, (_, _, at)) in from.iter().enumerate().filter(|f| f.1 .0 == end) {
                let (m, row) = (odd(z), &self.lines[*at..at + lines]);
                if self.sum.is_empty() {
                    self.sum.extend(row.iter().map(|c| (c.0.wrapping_mul(m), c.1)));
                } else {
                    self.sum.iter_mut().zip(row).for_each(|(s, c)| *s = (s.0.wrapping_add(c.0.wrapping_mul(m)), s.1 + c.1));
                }
            }
            if self.sum.is_empty() {
                continue;
            }
            self.sum.push((0, 0));
            for (o, line) in self.each.iter_mut().zip(&some.lines[end]) {
                let c = self.sum[*line as usize];
                *o = (o.0.wrapping_add(c.0), o.1 + c.1);
            }
        }
        const OWN: u32 = 1 << 31;
        if l.ends.len() > 1 {
            for (i, end) in &some.own {
                let o = &mut self.each[*i as usize];
                *o = (o.0.wrapping_add(random(0x5555_0000_0000 + *end as u64)), o.1 | OWN);
            }
        }
        self.fresh(aims);
        for i in 0..aims {
            let (h, n) = self.each[i];
            // (without a hit it is the move alone, or worse)
            if n & !OWN != 0 && self.new_one(h) {
                self.kept.push((i as u32, (n & !OWN) + (n >> 31)));
            }
        }
        let words = to.1.many.div_ceil(64);
        let wide = words * from.len() + 1;
        if best {
            self.bits.resize(wide * self.kept.len(), 0);
            for (z, (end, o, at)) in from.iter().enumerate() {
                let fan = fan(*o);
                for (k, row) in self.kept.iter().zip(self.bits.chunks_exact_mut(wide)) {
                    let line = some.lines[*end][k.0 as usize] as usize;
                    if line == lines || self.lines[at + line].1 == 0 {
                        continue;
                    }
                    let was = &mut self.row_of[at + line];
                    if *was == 0 {
                        *was = self.rows.len() as u32;
                        self.rows.resize(self.rows.len() + words, 0);
                        for t in fan.way(line).iter().filter(|t| to.1.meets(**t)) {
                            let b = to.1.number(*t);
                            self.rows[*was as usize + (b >> 6)] |= 1 << (b & 63);
                        }
                    }
                    row[z * words..(z + 1) * words].copy_from_slice(&self.rows[*was as usize..*was as usize + words]);
                }
            }
            if l.ends.len() > 1 {
                for (i, end) in &some.own {
                    if let Ok(k) = self.kept.binary_search_by_key(i, |k| k.0) {
                        self.bits[(k + 1) * wide - 1] |= 1 << end;
                    }
                }
            }
        }
        self.choose(wide, best);
    }

    /// `throws`: which tiles are worth throwing ice at (`kept`: y * width + x).
    fn throws(&mut self, (covers, sees): &(Vec<Board>, Vec<Board>), e: &Engine, ice: usize, r: u32, to: &Reach, l: &Leaves, best: bool) {
        let AttackKind::Area { fuse, .. } = e.rules.attacks[ice].kind else { panic!("not ice") };
        self.kept.clear();
        self.top.clear();
        self.bits.clear();
        // (what counts, tick by tick: the tiles it can step from while the ice lies there, and
        // those it can be on when it goes off)
        let r = r as i32;
        let mut near: Vec<&Board> = (1..=fuse.min(r - 1 - e.rules.move_cooldown)).map(|k| &to.steps[k as usize]).collect();
        if fuse < r {
            near.push(&to.on[fuse as usize]);
        }
        let mut wide_near = EMPTY;
        near.iter().for_each(|b| join(&mut wide_near, b));
        if !any(&wide_near) {
            return;
        }
        let tiles = (e.map.w * e.map.h) as usize;
        self.fresh(tiles);
        let from: Vec<&Board> = l.ends.iter().map(|p| &sees[(p[1] * e.map.w + p[0]) as usize]).collect();
        // (a row: the ends it is seen from, those it is not, and what it covers; two rows with the
        // same ends seen compare by what they cover)
        let rows = near.len() * 16;
        let wide = rows + 2;
        for q in 0..tiles {
            let p = [q as i32 % e.map.w, q as i32 / e.map.w];
            if e.map.is_wall(p) {
                continue;
            }
            let c = &covers[q];
            let views = from.iter().enumerate().fold(0u64, |v, (z, b)| v | (has(b, p) as u64) << z);
            if views == 0 || !any(&both(c, &wide_near)) {
                continue;
            }
            let at = self.bits.len();
            let mut n = 0;
            let mut h = random(views);
            for b in &near {
                for y in 0..16 {
                    let w = (c[2 * y] & b[2 * y]) as u64 | ((c[2 * y + 1] & b[2 * y + 1]) as u64) << 32;
                    n += w.count_ones();
                    h = (h ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
                    self.bits.push(w);
                }
            }
            let hidden = !views & ((1 << from.len()) - 1);
            self.bits.extend([views, hidden]);
            if self.new_one(random(h)) {
                self.kept.push((q as u32, n * views.count_ones() + hidden.count_ones()));
            } else {
                self.bits.truncate(at);
            }
        }
        self.choose(wide, best);
    }
}
