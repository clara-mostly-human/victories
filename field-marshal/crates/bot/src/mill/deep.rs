//! Positions three and more ticks from the end, of which only as much is worked out as it takes.
//!
//! What a left-out turn comes to has to be known no better than "no more than what we have", so
//! a position it leads to is asked for a bound (`Want::Cap`), and is done as soon as either that
//! bound or the opposite is proved. A bound needs one side's mix held against every turn of the
//! other, not the whole game. A line's moves are played before their shots, and the shots of a
//! move that is worse by more than a shot can take are never played.

use super::group::{self, GROUP};
use super::whys::{Far, On, Rest, Ways, LONG};
use super::*;
use std::cell::{Cell, RefCell};

use std::rc::Rc;

/// A cell nobody asked for, and one that is on its way.
const ON_WAY: u32 = NONE - 1;
/// The most games of two ticks that wait for their lists.
const AHEAD: usize = 8192;
/// How sure a bound is `d` ticks from the end, when a turn left out may be better by `slack`.
#[inline]
fn eps(slack: f64, d: u32) -> f64 {
    slack * (2 * d.max(2) - 3) as f64
}

/// A list of turns: every turn that is no shot first (each is a body of its own), then the shots,
/// move by move, and by their angle, then groups of them (`group`), move by move.
pub(super) struct Info {
    pub(super) codes: Vec<u32>,
    bodies: u32,
    /// for every body, where its shots start and how many there are, and its groups
    pub(super) shots: Vec<(u32, u32)>,
    groups: Vec<(u32, u32)>,
    /// and those of its shots that are in no group: from, up to
    alone: Vec<(u32, u32)>,
    body: Vec<u32>,
    pub(super) ways: RefCell<Ways>,
}
impl Info {
    /// `most`: the shots of a group (less than 2: there are none).
    pub(super) fn of(e: &Engine, s: &State, seat: usize, l: &mut Vec<RawTurn>, most: usize) -> Info {
        let gun = |t: &RawTurn| matches!(t.attack, victris_engine::turn::AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }));
        let mut seen = Vec::new();
        let mut out: Vec<RawTurn> = Vec::with_capacity(l.len());
        for t in l.iter().filter(|t| !gun(t)) {
            if !seen.contains(&t.pack()) {
                seen.push(t.pack());
                out.push(*t);
            }
        }
        let bodies = out.len() as u32;
        out.extend(l.iter().filter(|t| gun(t)));
        *l = out;
        let mut codes: Vec<u32> = l.iter().map(|t| t.pack().expect("a turn with a code")).collect();
        let mut shots = vec![(0, 0); bodies as usize];
        let mut body: Vec<u32> = (0..bodies).collect();
        let mut last = 0;
        for i in bodies as usize..codes.len() {
            if codes[last] != codes[i] & 255 {
                last = codes[..bodies as usize].iter().position(|c| *c == codes[i] & 255).expect("a shot's move alone");
            }
            let s: &mut (u32, u32) = &mut shots[last];
            if s.1 == 0 {
                s.0 = i as u32;
            }
            assert_eq!(s.0 + s.1, i as u32, "a move's shots come one after another");
            s.1 += 1;
            body.push(last as u32);
        }
        let mut groups = vec![(0, 0); bodies as usize];
        let mut alone: Vec<(u32, u32)> = shots.iter().map(|s| (s.0, s.0 + s.1)).collect();
        if most < 2 {
            return Info { codes, bodies, shots, groups, alone, body, ways: Default::default() };
        }
        let singles = codes.len();
        let mut by_angle: Vec<(bool, i64, u32, RawTurn)> = Vec::new();
        for b in 0..bodies as usize {
            let (from, many) = (shots[b].0 as usize, shots[b].1 as usize);
            if many < 2 {
                continue;
            }
            // (those aimed at a tile it may stand on by then come last, and are in no group)
            let way = on_way(e, s.fighters[seat].pos, &l[b]);
            let start = leaves(e, s.fighters[seat].pos, &l[b]);
            by_angle.clear();
            by_angle.extend(l[from..from + many].iter().zip(&codes[from..]).map(|(t, c)| match t.attack {
                victris_engine::turn::AttackIn::Named { target: victris_engine::turn::TargetIn::Tile(at), .. } => (way.contains(&at), order_of(angle([at[0] - start[0], at[1] - start[1]])), *c, *t),
                _ => (false, order_of(0.0), *c, *t),
            }));
            by_angle.sort_by_key(|k| (k.0, k.1, k.2));
            for (i, k) in by_angle.iter().enumerate() {
                (l[from + i], codes[from + i]) = (k.3, k.2);
            }
            groups[b].0 = codes.len() as u32;
            let mut in_one = from + many - by_angle.iter().filter(|k| k.0).count();
            for g in (from..in_one).step_by(most) {
                if in_one - g == 1 {
                    in_one -= 1;
                    break;
                }
                codes.push(group::code(codes[b], g, most.min(in_one - g)));
                body.push(b as u32);
            }
            alone[b].0 = in_one as u32;
            groups[b].1 = codes.len() as u32 - groups[b].0;
        }
        debug_assert!(codes[..singles].iter().all(|c| c & GROUP == 0));
        Info { codes, bodies, shots, groups, alone, body, ways: Default::default() }
    }
    pub(super) fn bodies(&self) -> u32 {
        self.bodies
    }
    /// The same for the GPU (`look3` in trio.metal): how many turns are single ones, the shots of
    /// a group, and for every body its shots, its groups and its shots in no group.
    pub(super) fn told(&self, singles: usize, most: u32) -> Vec<u32> {
        let each = self.shots.iter().zip(&self.groups).zip(&self.alone);
        [singles as u32, most.max(1)].into_iter().chain(each.flat_map(|((s, g), a)| [s.0, s.1, g.0, g.1, a.0, a.1])).collect()
    }
    pub(super) fn groups_there(&self) -> usize {
        self.groups.iter().map(|g| g.1 as usize).sum()
    }
    fn find(&self, code: u32) -> Option<u32> {
        let at = |c: u32| self.codes.iter().position(|q| *q == c).map(|i| i as u32);
        at(code).or_else(|| at(code & 255))
    }
}

/// Numbers in the order of `total_cmp`.
fn order_of(v: f64) -> i64 {
    let b = v.to_bits() as i64;
    b ^ (((b >> 63) as u64) >> 1) as i64
}
/// The angle of an offset (from a table: `atan2` takes longer than all else done for a shot).
fn angle(d: [i32; 2]) -> f64 {
    const FAR: i32 = 48;
    static ALL: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    if d[0].abs() > FAR || d[1].abs() > FAR {
        return (d[1] as f64).atan2(d[0] as f64);
    }
    let all = ALL.get_or_init(|| (-FAR..=FAR).flat_map(|y| (-FAR..=FAR).map(move |x| (y as f64).atan2(x as f64))).collect());
    all[((d[1] + FAR) * (2 * FAR + 1) + d[0] + FAR) as usize]
}

/// Where a move's shot is fired from, with nobody in the way.
fn leaves(e: &Engine, at: [i32; 2], t: &RawTurn) -> [i32; 2] {
    use victris_engine::geom::DIR_VEC;
    let go = |p: [i32; 2], d: u8| [p[0] + DIR_VEC[d as usize][0], p[1] + DIR_VEC[d as usize][1]];
    match (t.mv, t.dash) {
        (_, victris_engine::turn::DirIn::Dir(d)) => (0..e.rules.dash_distance).fold((at, true), |(p, on), _| if on && !e.map.step_blocked(p, d) { (go(p, d), true) } else { (p, false) }).0,
        (victris_engine::turn::DirIn::Dir(d), _) => go(at, d),
        _ => at,
    }
}

/// Every tile a move can end on, whoever is in the way.
fn on_way(e: &Engine, at: [i32; 2], t: &RawTurn) -> Vec<[i32; 2]> {
    use victris_engine::geom::DIR_VEC;
    let far = |d: u8, n: i32| (0..=n).map(|k| [at[0] + k * DIR_VEC[d as usize][0], at[1] + k * DIR_VEC[d as usize][1]]).collect();
    match (t.mv, t.dash) {
        (_, victris_engine::turn::DirIn::Dir(d)) => far(d, e.rules.dash_distance),
        (victris_engine::turn::DirIn::Dir(d), _) => far(d, 1),
        _ => vec![at],
    }
}

/// What is asked of a position: its worth, or whether it is worth more than so much to side `z`
/// (0 us, 1 them).
#[derive(Clone, Copy, Debug)]
pub(super) enum Want {
    Exact,
    Cap(u8, f64),
}
/// Who asked.
#[derive(Clone, Copy, Debug)]
pub(super) enum By {
    Node(u32),
    /// a longer game of the same position, for a first guess
    Guess(u32),
    Root,
}

/// Those who asked something of a position: hardly ever more than one.
#[derive(Default)]
pub(super) struct Asks {
    one: Option<(By, Want)>,
    more: Vec<(By, Want)>,
}
impl Asks {
    fn push(&mut self, a: (By, Want)) {
        match self.one {
            None => self.one = Some(a),
            Some(_) => self.more.push(a),
        }
    }
    fn at(&self, i: usize) -> Option<&(By, Want)> {
        if i == 0 { self.one.as_ref() } else { self.more.get(i - 1) }
    }
    fn remove(&mut self, i: usize) -> By {
        if i == 0 { std::mem::replace(&mut self.one, self.more.pop()).unwrap().0 } else { self.more.swap_remove(i - 1).0 }
    }
    fn is_empty(&self) -> bool {
        self.one.is_none()
    }
}

/// How to get to a position: a longer game being worked on (it waits for it), and the turns, by
/// seat, as codes.
type From = (u32, [u32; 2]);

/// What a position is worth to us: at least, at most, and about.
#[derive(Clone, Copy, Debug)]
pub(super) struct Worthy {
    pub(super) lo: f64,
    pub(super) hi: f64,
    pub(super) near: f64,
}
impl Worthy {
    fn about(near: f64) -> Worthy {
        Worthy { lo: f64::NEG_INFINITY, hi: f64::INFINITY, near }
    }
    fn is(v: f64) -> Worthy {
        Worthy { lo: v, hi: v, near: v }
    }
    fn exact(&self) -> bool {
        self.lo == self.hi
    }
    /// Is that the answer, `d` ticks from the end?
    fn told(&self, slack: f64, d: u32, w: Want) -> bool {
        match w {
            Want::Exact => self.exact(),
            Want::Cap(z, t) => {
                let t = t + eps(slack, d);
                let (floor, cap) = if z == 0 { (self.lo, self.hi) } else { (-self.hi, -self.lo) };
                cap <= t || floor > t
            }
        }
    }
}

/// A position met under others, solved or not (what is known of its worth: `Mill::known`).
pub(super) struct Kid {
    pub(super) keys: [u128; 2],
    pub(super) d: u32,
    from: From,
    pub(super) node: u32,
    /// it waits to be opened
    queued: bool,
    refs: u32,
    pub(super) asks: Asks,
    /// the turns that did best
    pub(super) top: [u32; 2],
    /// the guess from two ticks: 0 not asked for, 1 on its way, 2 there; and who waits for it
    guess: u8,
    wait: Vec<u32>,
    /// which picture its key is of, for a game of two ticks
    pic: Option<u32>,
}
pub(super) const KID: usize = std::mem::size_of::<Kid>() + std::mem::size_of::<Worthy>();
/// A position with its rules and map, the map's number with the GPU, and our seat.
pub(super) type Seen = (&'static Engine, u32, usize, State);
impl Kid {
    pub(super) fn key(&self) -> u128 {
        self.keys[0]
    }
    fn new(keys: [u128; 2], d: u32, guess: u8) -> Kid {
        Kid { keys, d, from: (NONE, [0; 2]), node: NONE, queued: false, refs: 0, asks: Asks::default(), top: [NONE; 2], guess, wait: Vec::new(), pic: None }
    }
}

#[derive(Clone, Copy)]
struct Cel {
    /// its worth with the tick's gain, where the pair settles it
    v: f64,
    kid: u32,
    g: i16,
    tries: u8,
}
const NEW_CEL: Cel = Cel { v: f64::NAN, kid: NONE, g: 0, tries: 0 };
/// A cell in 8 bytes: its worth, or, as a number that is none, the rest.
#[derive(Clone, Copy)]
struct Small(u64);
const NO_WORTH: u64 = 0xFFF8 << 48;
impl Small {
    #[inline]
    fn of(c: Cel) -> Small {
        if c.v.is_nan() {
            Small(NO_WORTH | (c.tries.min(3) as u64) << 48 | (c.g as u16 as u64) << 32 | c.kid as u64)
        } else {
            Small(c.v.to_bits())
        }
    }
    #[inline]
    fn get(self) -> Cel {
        if self.0 & NO_WORTH == NO_WORTH {
            Cel { v: f64::NAN, kid: self.0 as u32, g: (self.0 >> 32) as i16, tries: (self.0 >> 48 & 3) as u8 }
        } else {
            Cel { v: f64::from_bits(self.0), ..NEW_CEL }
        }
    }
}

/// A position being worked on, or asleep until more is asked of it.
pub(super) struct Deep {
    pub(super) e: &'static Engine,
    pub(super) w: u32,
    pub(super) x: usize,
    pub(super) d: u32,
    pub(super) st: State,
    kid: u32,
    pub(super) info: [Rc<Info>; 2],
    /// the most a shot of ours, and of theirs, adds to its move, and one that is in the air already
    worth: [Option<f64>; 2],
    pub(super) hit: [Option<f64>; 2],
    calm: [bool; 2],
    pub(super) far: [Far; 2],
    on: [Vec<u32>; 2],
    lines: [Vec<Vec<Small>>; 2],
    /// for every line, where the other side's moves leave the two (`whys::spot`)
    pub(super) spots: [Vec<Vec<Cell<u64>>>; 2],
    /// the same for shots, by the other's turn and their own
    pub(super) shots: [RefCell<HashMap<(u32, u32), u64>>; 2],
    /// no shot waits for another of the same path any more
    each: bool,
    /// when it fell asleep
    since: u64,
    /// cells and answers on their way
    open: u32,
    /// left-out turns to ask for at a time
    ask: usize,
    asleep: bool,
    root: Option<Ask>,
    /// the turns that did best in the last game under it, for one of three ticks
    under: [u32; 2],
}

impl Deep {
    /// The position a cell waits for or got its worth from, and the tick's gain.
    pub(super) fn cell(&self, z: usize, l: usize, t: usize) -> Option<(u32, i16)> {
        let c = self.lines[z][l][t].get();
        (c.kid < ON_WAY).then_some((c.kid, c.g))
    }
    /// The turn a line holds, as a code.
    pub(super) fn turn(&self, z: usize, l: usize) -> u32 {
        self.info[z].codes[self.on[z][l] as usize]
    }
    pub(super) fn key(&self, m: &Mill) -> u128 {
        m.kids[self.kid as usize].keys[0]
    }
}

enum Step {
    Wait,
    Again,
    Rest,
    Exact(f64, Vec<f64>, Vec<f64>),
}

/// What a left-out turn comes to against a mix, to its own side: at least, at most, about.
#[derive(Clone, Copy)]
struct Tally {
    floor: f64,
    cap: f64,
    near: f64,
}

/// One side's turns held against the other's mix: they should come to no more than `limit`, and
/// are done with when it is proved that they come to no more than `good`.
struct Scan {
    z: usize,
    limit: f64,
    good: f64,
}

impl<'a> Mill<'a> {
    pub(super) fn is_deep(&self, n: u32) -> bool {
        self.deeps.get(n as usize).is_some_and(|q| q.is_some())
    }
    pub(super) fn ticks(&self, n: u32) -> usize {
        self.deeps[n as usize].as_ref().unwrap().d as usize
    }

    /// The first body of a run of a side's turns, and how many bodies they are on.
    pub(super) fn bodies_of(&self, n: u32, z: usize, from: u32, cells: u32) -> (u32, u32) {
        let info = &self.deeps[n as usize].as_ref().unwrap().info[z];
        let (first, last) = (info.body[from as usize], info.body[(from + cells - 1) as usize]);
        (first, last - first + 1)
    }

    /// Positions being worked on, by ticks left, and those asleep.
    pub(super) fn by_ticks(&self) -> [usize; 8] {
        let mut n = [0; 8];
        for q in self.deeps.iter().flatten() {
            n[if q.asleep { 0 } else { (q.d as usize).min(7) }] += 1;
        }
        n
    }

    fn new_kid(&mut self, k: Kid, w: Worthy) -> u32 {
        self.n.kids += 1;
        match self.free_kids.pop() {
            Some(i) => {
                self.kids[i as usize] = k;
                self.known[i as usize] = w;
                i
            }
            None => {
                self.kids.push(k);
                self.known.push(w);
                self.kids.len() as u32 - 1
            }
        }
    }

    /// A solve's own position. False: the GPU cannot hold it.
    pub(super) fn deep_root(&mut self, a: Ask, w: u32, keys: [u128; 2], from: [Vec<u32>; 2]) -> Option<Ask> {
        let k = self.new_kid(Kid::new(keys, a.r, 2), Worthy::about(0.0));
        self.kids[k as usize].asks.push((By::Root, Want::Exact));
        match self.open_deep(k, &(a.e, w, a.x, a.s), from) {
            Some(n) => {
                self.deeps[n as usize].as_mut().unwrap().root = Some(a);
                None
            }
            None => {
                self.free_kids.push(k);
                Some(a)
            }
        }
    }

    fn open_deep(&mut self, k: u32, (e, w, x, s): &Seen, from: [Vec<u32>; 2]) -> Option<u32> {
        let q = &self.kids[k as usize];
        let (e, w, x, d, top) = (*e, *w, *x, q.d, q.top);
        let l = [self.list_of(w, e, s, x, d), self.list_of(w, e, s, 1 - x, d)];
        let n = self.slot();
        if !self.gpu.put_node(n, e, s, w, x, d - 1, l, true) {
            self.free.push(n);
            return None;
        }
        let info = l.map(|l| self.infos[&l.at].clone());
        let mut on: [Vec<u32>; 2] = Default::default();
        for z in 0..2 {
            on[z] = from[z].iter().filter_map(|c| info[z].find(*c)).collect();
            on[z].dedup();
            if on[z].is_empty() {
                let t = [top[z], self.best[(d as usize).min(19)][z]].into_iter().filter(|c| *c != NONE).find_map(|c| info[z].find(c));
                on[z].push(t.unwrap_or(0));
            }
        }
        let lines = [0, 1].map(|z| on[z].iter().map(|_| vec![Small::of(NEW_CEL); info[1 - z].codes.len()]).collect());
        self.cells += (0..2).map(|z| on[z].len() * info[1 - z].codes.len()).sum::<usize>();
        let worth = [(self.h.shot)(e, s, x, d), (self.h.shot)(e, s, 1 - x, d)];
        let hit = [(self.h.hit)(e, s, x, d), (self.h.hit)(e, s, 1 - x, d)];
        let win = &self.worlds.iter().find(|p| p.w == Some(w)).unwrap().win;
        let look = win.look(s, d);
        let far = [1 - x, x].map(|i| (s.fighters[i].pos, std::array::from_fn(|t| Window::reach(&look, i, t + 1))));
        let calm = [x, 1 - x].map(|i| (self.h.calm)(e, s, i, d));
        let spots = [0, 1].map(|z| on[z].iter().map(|_| vec![Cell::new(0); info[1 - z].bodies as usize]).collect());
        if self.deeps.len() <= n as usize {
            self.deeps.resize_with(n as usize + 1, || None);
        }
        self.deeps[n as usize] = Some(Box::new(Deep { e, w, x, d, st: *s, kid: k, info, worth, hit, calm, far, on, lines, spots, shots: Default::default(), each: false, since: 0, open: 0, ask: 0, asleep: false, root: None, under: self.best[2] }));
        self.kids[k as usize].node = n;
        self.alive += 1;
        self.n.led[(d as usize).min(7)] += 1;
        self.ready.push(n);
        Some(n)
    }

    /// The position the turns of `f` lead to.
    fn see(&self, f: From) -> Seen {
        let q = self.deeps[f.0 as usize].as_ref().expect("a game that waits");
        (q.e, q.w, q.x, self.after(q, f.1).0)
    }

    /// Opens positions that wait for it, the shortest first, while there is not too much to do.
    pub(super) fn open_more(&mut self) {
        self.lists_in();
        self.more_roots();
        // (those whose lists were asked for, when some have come)
        for _ in 0..if std::mem::take(&mut self.came[1]) { self.ahead[1].len() } else { 0 } {
            let (k, s) = self.ahead[1].pop_front().unwrap();
            if self.ask_lists(&s, self.kids[k as usize].d) {
                self.open_long(k, &s);
            } else {
                self.ahead[1].push_back((k, s));
            }
        }
        loop {
            let idle = self.flying.is_empty() && self.news.is_empty() && self.pending == 0 && self.duo_kids.is_empty() && self.ready.is_empty() && self.free_trios.len() == self.trios.len() && self.ahead.iter().all(|l| l.is_empty()) && self.roots.is_empty();
            if !idle && (self.duo_kids.len() > self.p.duos || self.alive + self.ahead[1].len() > self.p.nodes || self.held() > self.room) {
                break;
            }
            // (those of three ticks wait for room with the GPU, longer ones that lead to more of them too)
            if !self.trios.is_empty() && self.free_trios.len() <= self.ahead[1].len() {
                break;
            }
            let Some(k) = self.to_open.iter_mut().find_map(|l| l.pop_front()) else { break };
            let q = &mut self.kids[k as usize];
            let from = q.from;
            if let Some(v) = self.h.near.get(q.keys[0]) {
                q.queued = false;
                self.kid_is(k, v.v, None);
                continue;
            }
            let (d, s) = (q.d, self.see(from));
            if self.by_hold(k, &s) {
                self.kids[k as usize].queued = false;
                self.let_go(k);
                continue;
            }
            if self.ask_lists(&s, d) {
                self.open_long(k, &s);
            } else {
                self.ahead[1].push_back((k, Box::new(s)));
            }
        }
        self.send_jobs();
    }
    fn open_long(&mut self, k: u32, s: &Seen) {
        self.kids[k as usize].queued = false;
        if self.kids[k as usize].d == 3 && self.open_trio(k, s) {
            return;
        }
        self.open_led(k, s);
    }
    /// The same for one that is led from here.
    pub(super) fn open_led(&mut self, k: u32, s: &Seen) {
        if self.open_deep(k, s, Default::default()).is_none() {
            self.n.whole += 1;
            let q = &self.kids[k as usize];
            let (keys, v) = (q.keys, (self.h.whole)(s.0, &s.3, s.2, q.d));
            self.know(keys, v);
            self.kid_is(k, v, None);
        }
    }

    /// Are both sides' lists of a position with the GPU? Those that are not are asked for. (With
    /// no helpers they are made when needed.)
    pub(super) fn ask_lists(&mut self, (e, w, x, s): &Seen, r: u32) -> bool {
        if self.desk.is_none() {
            return true;
        }
        let mut all = true;
        for seat in [*x, 1 - *x] {
            let (key, most) = self.list_key(*w, e, s, seat, r);
            if !self.lists.contains_key(&key) {
                all = false;
                if self.asked.insert(key) {
                    self.jobs.push(desk::Job { key, e, s: *s, seat, r, most });
                }
            }
        }
        all
    }
    pub(super) fn send_jobs(&mut self) {
        if let Some(d) = self.desk {
            d.ask(std::mem::take(&mut self.jobs));
        }
    }
    /// The lists that were made.
    pub(super) fn lists_in(&mut self) {
        let Some(d) = self.desk else { return };
        for m in d.take() {
            self.asked.remove(&m.key);
            self.came = [true; 3];
            if !self.lists.contains_key(&m.key) {
                self.keep_list(m.key, m.e, &m.turns, m.info);
            }
        }
    }

    /// The next games of two ticks for the GPU, `room` at the most.
    pub(super) fn open_duos(&mut self, room: usize) {
        self.lists_in();
        let pages = 12 * self.p.duos;
        while self.to_duos_new < room && self.duo_pages < pages {
            let Some(n) = self.later.pop() else { break };
            self.duo_pages += LastGpu::duo_needs(&self.gpu.node_of(n).2);
            self.begin_duo(n);
            self.to_duos_new += 1;
        }
        for _ in 0..if std::mem::take(&mut self.came[0]) { self.ahead[0].len() } else { 0 } {
            if self.to_duos_new >= room || self.duo_pages >= pages {
                self.came[0] = true;
                break;
            }
            let (k, s) = self.ahead[0].pop_front().unwrap();
            if self.ask_lists(&s, 2) {
                self.open_duo(k, &s);
            } else {
                self.ahead[0].push_back((k, s));
            }
        }
        while self.to_duos_new < room && self.ahead[0].len() < AHEAD && self.duo_pages < pages {
            let Some(k) = self.duo_kids.pop_front() else { break };
            let q = &mut self.kids[k as usize];
            let (from, keys) = (q.from, q.keys);
            if let Some(v) = self.h.near.get(keys[0]) {
                q.queued = false;
                self.kid_is(k, v.v, None);
                continue;
            }
            let s = self.see(from);
            if self.ask_lists(&s, 2) {
                self.open_duo(k, &s);
            } else {
                self.ahead[0].push_back((k, Box::new(s)));
            }
        }
        self.send_jobs();
    }
    fn open_duo(&mut self, k: u32, (e, w, x, s): &Seen) {
        let (e, w, x) = (*e, *w, *x);
        let q = &mut self.kids[k as usize];
        q.queued = false;
        let keys = q.keys;
        {
            let l = [self.list_of(w, e, s, x, 2), self.list_of(w, e, s, 1 - x, 2)];
            let n = self.slot();
            let small = self.p.rounds > 0 && l[0].n.max(l[1].n) <= MOST_TURNS;
            // (of a small one the GPU works out the shots' tiles)
            if !self.gpu.put_node(n, e, s, w, x, 1, l, !small) {
                self.free.push(n);
                self.n.whole += 1;
                let v = (self.h.whole)(e, s, x, 2);
                self.know(keys, v);
                self.kid_is(k, v, None);
                return;
            }
            self.kids[k as usize].node = n;
            self.kids[k as usize].pic = (self.p.tiles > 0).then(|| self.picture(w, s, x, 2) as u32);
            if self.duo_of.len() <= n as usize {
                self.duo_of.resize(n as usize + 1, NONE);
            }
            self.duo_of[n as usize] = k;
            if small {
                self.alive += 1;
                self.duo_pages += LastGpu::duo_needs(&l);
                self.begin_duo(n);
                self.to_duos_new += 1;
            } else {
                self.hold(n, e, w, x, 2, keys, l);
                self.nodes[n as usize].as_mut().unwrap().kid = k;
                self.start(n, Default::default());
            }
        }
    }
    /// A game of two ticks goes with the next trip, for the most that is asked of it.
    fn begin_duo(&mut self, n: u32) {
        let q = &self.kids[self.duo_of[n as usize] as usize];
        let mut top = q.top;
        if top == [NONE; 2] {
            top = self.deeps.get(q.from.0 as usize).and_then(|d| d.as_ref()).map_or(top, |d| d.under);
        }
        self.gpu.put_duo(n, q.keys[0], q.keys[1], top, match goal(&q.asks) {
            Want::Exact => None,
            Want::Cap(z, t) => Some((z, t)),
        }, q.pic);
        self.to_duos.push(n | NEW);
    }
    /// (MILL_DUMP=file: every worth and bound found, by key, to compare two runs)
    pub(super) fn write_down(&self, k: u32, lo: f64, hi: f64) {
        type Out = Option<std::sync::Mutex<std::io::BufWriter<std::fs::File>>>;
        static TO: std::sync::OnceLock<Out> = std::sync::OnceLock::new();
        let to = TO.get_or_init(|| std::env::var("MILL_DUMP").ok().map(|p| std::sync::Mutex::new(std::io::BufWriter::new(std::fs::File::create(p).unwrap()))));
        if let Some(to) = to {
            let q = &self.kids[k as usize];
            use std::io::Write;
            writeln!(to.lock().unwrap(), "{:032x} {:032x} {} {lo:.7} {hi:.7}", q.keys[0], q.keys[1], q.d).unwrap();
        }
    }
    /// Works a game of two ticks out on the CPU: is its worth where the GPU says?
    pub(super) fn prove_duo(&self, k: u32, (lo, hi): (f64, f64), d: &victris_gpu::duo::Done) {
        use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static SEEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
        let (Some(proof), q) = (self.h.proof, &self.kids[k as usize]) else { return };
        let (e, _, x, s) = self.see(q.from);
        let v = proof(e, &s, x, 2);
        let n = SEEN[0].fetch_add(1, Relaxed);
        if v < lo - 2e-5 || v > hi + 2e-5 {
            let bad = SEEN[1].fetch_add(1, Relaxed);
            if bad < 20 {
                eprintln!("DUO {n} ({bad} wrong before it): {v:.6} here, the GPU says {lo:.6} to {hi:.6}, asked {:?}, its turns {:x?}, seat {x}, from the pair {:x?}: {s:?}", goal(&q.asks), d.top, q.from.1);
            }
        }
        if n % 50_000 == 49_999 {
            eprintln!("{} games of two ticks looked at again, {} differ", n + 1, SEEN[1].load(Relaxed));
        }
    }
    /// What was asked first of a game of two ticks is settled. If more is asked of it, it begins
    /// again.
    pub(super) fn duo_bound(&mut self, n: u32, lo: f64, hi: f64, near: f64, top: [u32; 2]) {
        let k = self.duo_of[n as usize];
        self.n.capped[0] += 1;
        let w = &mut self.known[k as usize];
        (w.lo, w.hi) = (w.lo.max(lo), w.hi.min(hi));
        if w.lo > w.hi {
            // (the last digits)
            let v = (w.lo + w.hi) * 0.5;
            (w.lo, w.hi) = (v, v);
        }
        w.near = near.clamp(w.lo, w.hi);
        let (lo, hi) = (w.lo, w.hi);
        self.write_down(k, lo, hi);
        let q = &mut self.kids[k as usize];
        q.top = top;
        let key = q.keys[0];
        self.bounds[key as usize & (BOUNDS - 1)] = (key, lo, hi);
        if self.tell_all(k) {
            self.n.capped[1] += 1;
            self.duos += 1;
            self.begin_duo(n);
            return;
        }
        self.duo_pages -= LastGpu::duo_needs(&self.gpu.node_of(n).2);
        self.free.push(n);
        self.alive -= 1;
        self.kids[k as usize].node = NONE;
        self.let_go(k);
    }
    /// The games of two ticks have all pages and every one waits for more: some start again later.
    pub(super) fn some_back(&mut self) {
        let l = self.gpu.take_back(4 * self.p.duos);
        self.to_duos.retain(|e| e & NEW != 0 || !l.contains(&(e & 0xFF_FFFF)));
        self.n.taken_back += l.len() as u64;
        for n in l {
            if self.duo_of.get(n as usize).is_none_or(|k| *k == NONE) {
                // (one the GPU began itself)
                self.parked_pages.push_back(n);
                continue;
            }
            self.duo_pages -= LastGpu::duo_needs(&self.gpu.node_of(n).2);
            self.duos -= 1;
            self.later.push(n);
        }
    }
    /// A game of two ticks the GPU gave back: its lines are asked for from here.
    pub(super) fn duo_by_lines(&mut self, n: u32) {
        let (w, x, l) = self.gpu.node_of(n);
        self.duo_pages -= LastGpu::duo_needs(&l);
        let k = self.duo_of[n as usize];
        if self.h.check {
            eprintln!("BY LINES {:032x} known {:?} lists {l:?} asked {:?}", self.kids[k as usize].keys[0], self.known[k as usize], goal(&self.kids[k as usize].asks));
        }
        let e = self.worlds.iter().find(|q| q.w == Some(w)).unwrap().e;
        self.alive -= 1;
        self.hold(n, e, w, x, 2, self.kids[k as usize].keys, l);
        self.nodes[n as usize].as_mut().unwrap().kid = k;
        self.start(n, Default::default());
    }

    fn tell(&mut self, by: By, from: u32) {
        match by {
            By::Node(n) => {
                let top = self.kids[from as usize].top;
                let q = self.deeps[n as usize].as_mut().unwrap();
                if self.kids[from as usize].d == 2 {
                    q.under = top;
                }
                q.open -= 1;
                if q.open == 0 {
                    self.ready.push(n);
                }
            }
            By::Guess(k) => {
                let (v, top) = (self.known[from as usize].near, self.kids[from as usize].top);
                let w = &mut self.known[k as usize];
                w.near = v.clamp(w.lo, w.hi);
                let q = &mut self.kids[k as usize];
                q.top = top;
                q.guess = 2;
                for n in std::mem::take(&mut q.wait) {
                    self.tell(By::Node(n), k);
                }
            }
            By::Root => {}
        }
    }

    /// Those who asked for what is known by now are told. Is anything still asked?
    pub(super) fn tell_all(&mut self, k: u32) -> bool {
        let mut i = 0;
        while let Some(a) = self.kids[k as usize].asks.at(i) {
            if self.known[k as usize].told(self.p.slack, self.kids[k as usize].d, a.1) {
                let by = self.kids[k as usize].asks.remove(i);
                self.tell(by, k);
            } else {
                i += 1;
            }
        }
        !self.kids[k as usize].asks.is_empty()
    }

    /// The worth of a position is known (and in the table).
    pub(super) fn kid_is(&mut self, k: u32, v: f64, top: Option<[u32; 2]>) {
        self.write_down(k, v, v);
        let q = &mut self.kids[k as usize];
        self.known[k as usize] = Worthy::is(v);
        q.node = NONE;
        q.top = top.unwrap_or(q.top);
        if let (2, Some(t)) = (q.d, top) {
            self.tops[q.keys[0] as usize & (TOPS - 1)] = ((q.keys[0] >> 64) as u64, t);
        }
        self.tell_all(k);
        self.let_go(k);
    }

    #[inline]
    pub(super) fn soon_kid(&self, k: u32) {
        let at = &self.kids[k as usize] as *const Kid as *const u8;
        soon(at);
        soon(at.wrapping_add(64));
        soon(at.wrapping_add(128));
    }

    pub(super) fn let_go(&mut self, k: u32) {
        let q = &self.kids[k as usize];
        if q.refs > 0 || !q.asks.is_empty() {
            return;
        }
        self.by_key.remove(q.keys[0], k);
        let n = q.node;
        if n != NONE {
            self.kids[k as usize].node = NONE;
            self.close_deep(n);
        }
        self.free_kids.push(k);
    }

    /// What the positions held here take, in bytes, about.
    pub(super) fn held(&self) -> usize {
        8 * self.cells + self.kids.len() * KID + self.by_key.bytes()
    }
    /// When there is no more room, the positions that have slept longest go: what is known of
    /// their worth stays.
    pub(super) fn make_room(&mut self) {
        while self.held() > self.room || self.nodes.len() - self.free.len() > NODES / 8 * 5 {
            let Some((n, since)) = self.sleepers.pop_front() else { return };
            if let Some(q) = self.deeps[n as usize].as_ref().filter(|q| q.asleep && q.since == since) {
                let k = q.kid;
                self.kids[k as usize].node = NONE;
                self.close_deep(n);
                self.n.dropped += 1;
            }
        }
    }

    /// Forgets a position's lines.
    fn close_deep(&mut self, n: u32) {
        let q = self.deeps[n as usize].take().unwrap();
        self.free.push(n);
        self.alive -= !q.asleep as usize;
        self.cells -= q.lines.iter().flatten().map(|l| l.len()).sum::<usize>();
        let kids: Vec<u32> = q.lines.iter().flatten().flatten().map(|c| c.get().kid).filter(|k| *k < ON_WAY).collect();
        for (i, k) in kids.iter().enumerate() {
            if let Some(k) = kids.get(i + 16) {
                self.soon_kid(*k);
            }
            if let Some(k) = kids.get(i + 8).map(|k| &self.kids[*k as usize]).filter(|k| k.refs == 1) {
                self.by_key.soon(k.keys[0]);
            }
            self.kids[*k as usize].refs -= 1;
            if self.kids[*k as usize].refs == 0 {
                self.let_go(*k);
            }
        }
    }

    /// Asks something of a position. False: it is known already.
    /// (`from`: the position as who asks has it, by its map, its seat: many have one key.)
    fn ask(&mut self, by: By, k: u32, want: Want, from: From) -> bool {
        let q = &mut self.kids[k as usize];
        if self.known[k as usize].told(self.p.slack, q.d, want) {
            return false;
        }
        q.asks.push((by, want));
        match want {
            Want::Exact => self.n.wants[0] += 1,
            _ => self.n.wants[1] += 1,
        }
        if q.node != NONE {
            if let Some(d) = self.deeps.get_mut(q.node as usize).and_then(|d| d.as_mut()).filter(|d| d.asleep) {
                d.asleep = false;
                self.alive += 1;
                self.ready.push(q.node);
            }
        } else if !q.queued {
            q.queued = true;
            q.from = from;
            if q.d == 2 {
                self.duo_kids.push_back(k);
            } else {
                self.to_open[(q.d as usize).min(19)].push_back(k);
            }
        }
        true
    }

    /// A first guess at a position's worth and turns, from two ticks. False: it is there.
    fn guess(&mut self, n: u32, k: u32, from: From, s: impl FnOnce(&Self) -> Seen) -> bool {
        let q = &mut self.kids[k as usize];
        if q.guess == 1 {
            q.wait.push(n);
            return true;
        }
        if q.guess == 2 || q.d < 3 {
            return false;
        }
        let (_, w, x, s) = s(self);
        let q = &mut self.kids[k as usize];
        let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
        let look = win.look(&s, 2);
        let keys = [win.key_of(&s, x, &look).0, win.key_of(&s, 1 - x, &look).0];
        if let Some(v) = self.h.near.get(keys[0]) {
            self.known[k as usize].near = v.v;
            q.top = Some(self.tops[keys[0] as usize & (TOPS - 1)]).filter(|t| t.0 == (keys[0] >> 64) as u64).map_or([NONE; 2], |t| t.1);
            q.guess = 2;
            return false;
        }
        let two = match self.by_key.get(keys[0], |k| self.kids[k as usize].keys[0] == keys[0]) {
            Some(t) => t,
            None => {
                let t = self.new_kid(Kid::new(keys, 2, 2), Worthy::about(0.0));
                self.by_key.insert(keys[0], t);
                t
            }
        };
        let there = !self.ask(By::Guess(k), two, Want::Exact, from);
        let (v, top) = (self.known[two as usize].near, self.kids[two as usize].top);
        let q = &mut self.kids[k as usize];
        if there {
            // (solved a moment ago, and still there)
            self.known[k as usize].near = v;
            (q.top, q.guess) = (top, 2);
            return false;
        }
        q.guess = 1;
        q.wait.push(n);
        true
    }

    /// What a pair of turns leads to is known by its key: the cell gets its worth, or the
    /// position it waits for.
    /// (`near`: about what that is worth)
    /// (`known`: exactly that; `spot`: where it leaves the two)
    pub(super) fn place(&mut self, u: Up, keys: [u128; 2], known: Option<f64>, spot: u64, near: impl FnOnce(&Self) -> f64) {
        let q = self.deeps[u.node as usize].as_ref().unwrap();
        let d = q.d - 1;
        // (the positions the moves alone lead to are kept with their worth, for what that rests on)
        let body = self.p.tiles > 0 && u.at < q.info[1 - u.side as usize].bodies;
        if body {
            q.spots[u.side as usize][u.line as usize][u.at as usize].set(spot);
        }
        let mut c = Cel { v: f64::NAN, kid: NONE, g: u.g, tries: 0 };
        if let Some(k) = self.by_key.get(keys[0], |k| self.kids[k as usize].keys[0] == keys[0]) {
            c.kid = k;
        } else if let Some(v) = known.or_else(|| self.h.near.get(keys[0]).map(|v| v.v)) {
            if body {
                c.kid = self.new_kid(Kid::new(keys, d, 2), Worthy::is(v));
                self.by_key.insert(keys[0], c.kid);
            } else {
                c.v = u.g as f64 + v;
            }
        } else {
            let near = near(self);
            let (key, lo, hi) = self.bounds[keys[0] as usize & (BOUNDS - 1)];
            let w = if d == 2 && key == keys[0] { Worthy { lo, hi, near: near.clamp(lo, hi) } } else { Worthy::about(near) };
            c.kid = self.new_kid(Kid::new(keys, d, if d > 2 { 0 } else { 2 }), w);
            self.by_key.insert(keys[0], c.kid);
        }
        if c.kid != NONE {
            self.kids[c.kid as usize].refs += 1;
        }
        self.put(u, c);
    }

    fn put(&mut self, u: Up, c: Cel) {
        let q = self.deeps[u.node as usize].as_mut().unwrap();
        let to = &mut q.lines[u.side as usize][u.line as usize][u.at as usize];
        assert_eq!(to.get().kid, ON_WAY, "a cell that came twice");
        *to = Small::of(c);
        q.open -= 1;
        if q.open == 0 {
            self.ready.push(u.node);
        }
    }
    /// The same for a pair that settles it.
    pub(super) fn put_worth(&mut self, u: Up, v: f64) {
        self.put(u, Cel { v, ..NEW_CEL });
    }
    pub(super) fn waits(&self, u: &Up) -> bool {
        self.deeps[u.node as usize].as_ref().unwrap().lines[u.side as usize][u.line as usize][u.at as usize].get().kid == ON_WAY
    }
    /// The position of `u`'s node and the one its cell's pair of turns leads to. The last: None,
    /// or what the cell is worth when the pair has a group of more shots than there is room for.
    pub(super) fn pair_of(&self, u: &Up) -> (&'static Engine, u32, usize, u32, State, State, Option<f64>) {
        let q = self.deeps[u.node as usize].as_ref().unwrap();
        let pair = pair(q, u.side as usize, u.line as usize, u.at as usize);
        let (s, says) = self.after(q, pair);
        (q.e, q.w, q.x, q.d - 1, q.st, s, (!says).then_some(if u.side == 1 { f64::INFINITY } else { f64::NEG_INFINITY }))
    }
    /// The position move `b` leads to against line `l` of side `o`.
    pub(super) fn after_body(&self, q: &Deep, o: usize, l: usize, b: u32) -> State {
        self.after(q, pair(q, o, l, b as usize)).0
    }
    /// The most a turn comes to against line `l` of the other side, to its own.
    pub(super) fn cap_of(&self, q: &Deep, z: usize, l: usize, t: u32) -> f64 {
        self.view(&q.lines[1 - z][l][t as usize].get(), z).cap
    }
    /// The most a turn comes to against a mix, to its own side.
    pub(super) fn most_of(&self, q: &Deep, z: usize, mix: &[(usize, f64)], t: usize) -> f64 {
        self.tally(q, z, mix, t).map_or(f64::INFINITY, |y| y.cap)
    }
    /// The position a pair of turns, by seat, leads to.
    fn after(&self, q: &Deep, pair: [u32; 2]) -> (State, bool) {
        let win = &self.worlds.iter().find(|w| w.w == Some(q.w)).unwrap().win;
        let l = |i: usize| &q.info[(i != q.x) as usize].codes[..];
        group::after(q.e, win, &q.st, pair, [l(0), l(1)], q.d - 1)
    }

    /// Goes on with a position whose cells and answers are all there.
    pub(super) fn deep_on(&mut self, n: u32) {
        let mut q = self.deeps[n as usize].take().unwrap();
        let end = loop {
            self.n.passes += 1;
            match self.pass(n, &mut q) {
                Step::Again => {}
                s => break s,
            }
        };
        let k = q.kid;
        match end {
            Step::Again => unreachable!(),
            Step::Wait => {
                debug_assert!(q.open > 0);
                self.deeps[n as usize] = Some(q);
            }
            Step::Rest => {
                self.n.rests += 1;
                let w = &self.known[k as usize];
                self.write_down(k, w.lo, w.hi);
                // (a game of three ticks is quick to take up again: all under it is in the table)
                let stays = q.d > 3;
                self.kids[k as usize].top = [0, 1].map(|z| q.info[z].codes[*q.on[z].last().unwrap() as usize]);
                q.asleep = stays;
                if stays {
                    self.clock += 1;
                    q.since = self.clock;
                    self.sleepers.push_back((n, q.since));
                }
                self.deeps[n as usize] = Some(q);
                if stays {
                    self.alive -= 1;
                } else {
                    self.kids[k as usize].node = NONE;
                    self.close_deep(n);
                }
            }
            Step::Exact(v, gx, gy) => {
                self.n.nodes += 1;
                let mut top = [NONE; 2];
                for (z, odds) in [&gx, &gy].into_iter().enumerate() {
                    let t = (0..odds.len()).max_by(|a, b| odds[*a].total_cmp(&odds[*b])).unwrap();
                    top[z] = q.info[z].codes[q.on[z][t] as usize];
                    self.best[(q.d as usize).min(19)][z] = top[z];
                }
                self.know(self.kids[k as usize].keys, v);
                if self.p.roots && q.d > 3 {
                    self.tell_cells(&q, &gx, &gy);
                }
                if let Some(a) = q.root.take() {
                    let mix = |z: usize, odds: &[f64]| q.on[z].iter().zip(odds).filter(|k| *k.1 > 1e-9).map(|(i, w)| (RawTurn::unpack(q.info[z].codes[*i as usize]), *w as f32)).collect();
                    let answer = Answer { v, xs: mix(0, &gx), ys: mix(1, &gy) };
                    // SAFETY: the solve stands still until it is woken
                    unsafe { (*a.to).set(Some(answer)) };
                    self.woken.push(a.which);
                }
                self.deeps[n as usize] = Some(q);
                self.kids[k as usize].node = NONE;
                self.close_deep(n);
                self.kid_is(k, v, Some(top));
            }
        }
    }

    /// What was asked for of a game that is done, by kind of turn: bare moves, frost, repulsor, shots, groups.
    fn tell_cells(&self, q: &Deep, gx: &[f64], gy: &[f64]) {
        for z in 0..2 {
            let info = &q.info[1 - z];
            let kind = |t: usize| {
                let c = info.codes[t];
                if t >= info.groups.iter().map(|g| g.0).min().unwrap_or(NONE) as usize && c >> 31 != 0 {
                    return 4;
                }
                match (c >> 8 & 7 >= 2).then(|| &q.e.rules.attacks[(c >> 11 & 3) as usize].kind) {
                    None => 0,
                    Some(AttackKind::Projectile { .. }) => 3,
                    Some(AttackKind::Burst { .. }) => 2,
                    Some(_) => 1,
                }
            };
            let (mut all, mut asked, mut kids) = ([0; 5], [0; 5], [const { std::collections::BTreeSet::new() }; 5]);
            for t in 0..info.codes.len() {
                all[kind(t)] += 1;
                for l in &q.lines[z] {
                    let c = l[t].get();
                    if c.kid != NONE || !c.v.is_nan() {
                        asked[kind(t)] += 1;
                        if c.kid < ON_WAY {
                            kids[kind(t)].insert(c.kid);
                        }
                    }
                }
            }
            if q.d > 4 {
                eprintln!("WHYS duos {:?} trios {:?} {:?}", self.gpu.whys_two(), self.why_not, self.gpu.why_not());
                for b in 0..info.bodies {
                    let r: Vec<_> = (0..q.lines[z].len()).map(|l| self.rest(q, 1 - z, l, b).map(|r| (r.most, r.pushed, r.on[..q.d as usize].iter().map(|m| m.count_ones()).collect::<Vec<_>>()))).collect();
                    eprintln!("RESTS side {} body {b} {:?}: {r:?}", 1 - z, RawTurn::unpack(info.codes[b as usize]));
                }
            }
            eprintln!("CELLS d {} side {} has {all:?} turns (bodies {}), against {} lines asked {asked:?}, positions {:?}, mix {:?}", q.d, 1 - z, info.bodies, q.lines[z].len(), kids.map(|k| k.len()), if z == 0 { gx } else { gy }.iter().filter(|w| **w > 1e-9).count());
        }
    }

    /// Asks for cells of a line: `cells` turns from `from` on.
    fn part(&mut self, n: u32, q: &mut Deep, z: usize, l: usize, from: u32, cells: u32) {
        let info = &q.info[1 - z];
        let (first, last) = (info.body[from as usize], info.body[(from + cells - 1) as usize]);
        let mut new = 0;
        for c in &mut q.lines[z][l][from as usize..(from + cells) as usize] {
            if c.get().kid == NONE && c.get().v.is_nan() {
                *c = Small::of(Cel { kid: ON_WAY, ..NEW_CEL });
                new += 1;
            }
        }
        if new == 0 {
            return;
        }
        q.open += new;
        self.asks[(q.d as usize).min(19)].push_back(Sent { node: n, side: z as u8, line: l as u16, cells, turn: q.on[z][l], from, from_body: first, bodies: last - first + 1 });
        self.pending += cells as usize;
    }

    #[inline]
    fn view(&self, c: &Cel, z: usize) -> Tally {
        let (lo, hi, near) = if c.kid < ON_WAY {
            let k = &self.known[c.kid as usize];
            let g = c.g as f64;
            (g + k.lo, g + k.hi, g + k.near.clamp(k.lo, k.hi))
        } else {
            (c.v, c.v, c.v)
        };
        if z == 0 {
            Tally { floor: lo, cap: hi, near }
        } else {
            Tally { floor: -hi, cap: -lo, near: -near }
        }
    }

    /// Turn `t` of side `z` against the other side's mix; None: not every cell is there.
    fn tally(&self, q: &Deep, z: usize, mix: &[(usize, f64)], t: usize) -> Option<Tally> {
        let mut s = Tally { floor: 0.0, cap: 0.0, near: 0.0 };
        for (l, w) in mix {
            let c = &q.lines[1 - z][*l][t].get();
            if c.v.is_nan() && c.kid >= ON_WAY {
                return None;
            }
            let v = self.view(c, z);
            s.floor += w * v.floor;
            s.cap += w * v.cap;
            s.near += w * v.near;
        }
        Some(s)
    }

    fn pass(&mut self, n: u32, q: &mut Deep) -> Step {
        if !self.tell_all(q.kid) {
            return Step::Rest;
        }
        let k = &self.kids[q.kid as usize];
        let goal = goal(&k.asks);
        let guess = self.known[q.kid as usize].near;
        let (a, b) = (q.on[0].len(), q.on[1].len());
        // the first time: the moves of the other side against the turns in play
        let new = |c: Small| c.get().kid == NONE && c.get().v.is_nan();
        if a == 1 && b == 1 && new(q.lines[0][0][0]) && new(q.lines[1][0][0]) {
            let held = match goal {
                Want::Exact => 2,
                Want::Cap(z, t) => {
                    let own = if z == 0 { guess } else { -guess };
                    if own <= t { 1 - z as usize } else { z as usize }
                }
            };
            for z in 0..2 {
                if held == 2 || held == z {
                    self.part(n, q, z, 0, 0, q.info[1 - z].bodies);
                }
            }
        }
        // the game between the turns in play
        for i in 0..a {
            for j in 0..b {
                let (ti, tj) = (q.on[0][i] as usize, q.on[1][j] as usize);
                let (c0, c1) = (q.lines[0][i][tj].get(), q.lines[1][j][ti].get());
                let there = |c: &Cel| !c.v.is_nan() || c.kid < ON_WAY;
                // (a move alone is played as one, even when what the pair is worth is known: only then the position it
                // leads to is kept, `place`)
                let alone = [ti < q.info[0].bodies as usize, tj < q.info[1].bodies as usize];
                let tiles = self.p.tiles > 0;
                if tiles && alone[0] && !alone[1] && !c0.v.is_nan() && !there(&c1) && c1.kid == NONE {
                    self.part(n, q, 1, j, ti as u32, 1);
                } else if tiles && alone[1] && !alone[0] && !c1.v.is_nan() && !there(&c0) && c0.kid == NONE {
                    self.part(n, q, 0, i, tj as u32, 1);
                } else if there(&c0) && !there(&c1) && c1.kid == NONE {
                    q.lines[1][j][ti] = Small::of(c0);
                    if c0.kid < ON_WAY {
                        self.kids[c0.kid as usize].refs += 1;
                    }
                } else if there(&c1) && !there(&c0) && c0.kid == NONE {
                    q.lines[0][i][tj] = Small::of(c1);
                    if c1.kid < ON_WAY {
                        self.kids[c1.kid as usize].refs += 1;
                    }
                } else if c0.kid == NONE && c1.kid == NONE && !there(&c0) {
                    if alone[0] && !alone[1] {
                        self.part(n, q, 1, j, ti as u32, 1);
                    } else {
                        self.part(n, q, 0, i, tj as u32, 1);
                    }
                }
            }
        }
        if q.open > 0 {
            return Step::Wait;
        }
        let mut m = Vec::with_capacity(a * b);
        for i in 0..a {
            for j in 0..b {
                m.push(self.view(&q.lines[0][i][q.on[1][j] as usize].get(), 0).near);
            }
        }
        self.n.games += 1;
        let (v, gx, gy) = if a * b == 1 { (m[0], vec![1.0], vec![1.0]) } else { (self.h.lp)(&m, a, b) };
        let mix = [&gx, &gy].map(|g| g.iter().copied().enumerate().filter(|k| k.1 > 1e-12).collect::<Vec<(usize, f64)>>());
        let whole = matches!(goal, Want::Exact);
        if whole || mix[0].len() * mix[1].len() > 1 {
            for (i, _) in &mix[0] {
                for (j, _) in &mix[1] {
                    self.want(n, q, 0, *i, q.on[1][*j] as usize, Want::Exact);
                }
            }
            if q.open > 0 {
                return Step::Wait;
            }
        }
        let d = q.d;
        let eps = eps(self.p.slack, d);
        let scans = match goal {
            Want::Exact => vec![Scan { z: 0, limit: v, good: v + eps }, Scan { z: 1, limit: -v, good: -v + eps }],
            Want::Cap(z, t) => {
                let (z, own) = (z as usize, if z == 0 { v } else { -v });
                let most = t + eps;
                if own <= most {
                    vec![Scan { z, limit: t, good: most }]
                } else {
                    // (it is worth more: enough to show a little of that)
                    let up = most + ((own - most) * 0.5).min(0.05);
                    vec![Scan { z: 1 - z, limit: -up, good: -most - 1e-12 }]
                }
            }
        };
        // every line held has the other side's moves, and its turns in play
        for s in &scans {
            for (l, _) in &mix[1 - s.z] {
                self.part(n, q, 1 - s.z, *l, 0, q.info[s.z].bodies);
                for i in 0..q.on[s.z].len() {
                    let t = q.on[s.z][i];
                    self.part(n, q, 1 - s.z, *l, t, 1);
                }
            }
        }
        if q.open > 0 {
            return Step::Wait;
        }
        // (what is known of the positions they lead to is read ahead)
        for s in &scans {
            for (l, _) in &mix[1 - s.z] {
                q.lines[1 - s.z][*l].iter().map(|c| c.get().kid).filter(|k| *k < ON_WAY).for_each(|k| soon(&self.known[k as usize]));
            }
        }
        // (how far over the limit it seems to come, side, turn, limit)
        let mut unsure: Vec<(f64, usize, u32, f64)> = Vec::new();
        let mut better = [(NONE, f64::NEG_INFINITY); 2];
        let mut caps = [f64::NEG_INFINITY; 2];
        let mut shots: Vec<(usize, u32, u32)> = Vec::new();
        let mut grouped = [0u64; 3];
        let (mut need, mut settled, mut later, mut by_path) = (Vec::new(), 0, 0, 0);
        // the most that shots still to be looked at come to against each line, for all that is known of others
        let mut most_of: HashMap<(usize, u32), Vec<f64>> = HashMap::new();
        for s in &scans {
            let z = s.z;
            let info = q.info[z].clone();
            let on = &q.on[z];
            let mut idle = f64::NEG_INFINITY;
            let mut see = |t: u32, y: Tally, limit: f64, good: f64, unsure: &mut Vec<(f64, usize, u32, f64)>| {
                if y.cap <= good {
                    caps[z] = caps[z].max(y.cap);
                } else if y.floor > s.good && !on.contains(&t) {
                    if y.near > better[z].1 {
                        better[z] = (t, y.near);
                    }
                } else if y.cap - y.floor < 1e-12 && on.contains(&t) {
                    // (in play, and right but for the last digits)
                    caps[z] = caps[z].max(y.cap);
                } else {
                    unsure.push((y.near - limit, z, t, limit));
                }
            };
            for b in 0..info.bodies {
                let y = self.tally(q, z, &mix[1 - z], b as usize).unwrap();
                let (_, many) = info.shots[b as usize];
                if many > 0 {
                    let more = q.worth[z].unwrap_or(f64::INFINITY);
                    if y.cap + more <= s.good {
                        idle = idle.max(y.cap + more);
                        self.n.idle += many as u64;
                        continue;
                    }
                    if y.near + more <= s.limit && y.floor + more <= s.good {
                        see(b, y, s.limit - more, s.good - more, &mut unsure);
                        continue;
                    }
                    let (first, groups) = info.groups[b as usize];
                    let from0 = info.shots[b as usize].0;
                    let open = y.cap > s.good && !(on.contains(&b) && y.cap - y.floor < 1e-12);
                    let mut waits = 0;
                    if self.p.tiles > 0 {
                        let (most, n, [wait, same]) = self.needed(q, z, &mix[1 - z], b, s.good, open, &mut need, &mut most_of);
                        if self.p.roots && q.d > 4 && n > 0 {
                            let r: Vec<_> = mix[1 - z].iter().map(|(l, w)| self.rest(q, z, *l, b).map(|r| (*w, r.most, r.on[..q.d as usize].iter().map(|m| m.count_ones()).collect::<Vec<_>>()))).collect();
                            eprintln!("NEED side {z} body {b}: {n} of {many}, cap {:.3} near {:.3} good {:.3} limit {:.3} open {open} {r:?}", y.cap, y.near, s.good, s.limit);
                        }
                        idle = idle.max(most);
                        settled += (many as usize - n - wait) as u64;
                        later += wait;
                        waits = wait;
                        by_path += same as u64;
                        if n == 0 {
                            see(b, y, s.limit, s.good, &mut unsure);
                            continue;
                        }
                    } else {
                        need.clear();
                        need.resize(many as usize, true);
                    }
                    // groups first: those that may come to more are looked at shot by shot
                    let (mut all, mut one_by_one) = (true, Vec::new());
                    for g in first..first + groups {
                        let (f, k) = group::shots(info.codes[g as usize]);
                        let members = f as u32..(f + k) as u32;
                        let left = members.clone().filter(|t| need[(t - from0) as usize]).count();
                        if left == 0 {
                            continue;
                        }
                        if left <= self.p.tiles as usize || waits > 0 || on.iter().any(|t| members.contains(t)) {
                            one_by_one.push(members);
                            continue;
                        }
                        match self.tally(q, z, &mix[1 - z], g as usize) {
                            None => all = false,
                            Some(y) if y.cap <= s.good => {
                                idle = idle.max(y.cap);
                                grouped[0] += k as u64;
                                if self.p.prove {
                                    self.disprove(q, z, &mix[1 - z], g, members.clone(), s.good);
                                    one_by_one.push(members);
                                }
                            }
                            Some(y) if y.near <= s.limit + self.p.trust && y.floor <= s.good => {
                                grouped[1] += 1;
                                unsure.push((y.near - s.limit, z, g, s.limit));
                            }
                            Some(_) => {
                                grouped[2] += 1;
                                one_by_one.push(members);
                            }
                        }
                    }
                    if !all {
                        shots.push((z, first, groups));
                    }
                    let alone = info.alone[b as usize];
                    if alone.0 < alone.1 {
                        one_by_one.push(alone.0..alone.1);
                    }
                    for l in one_by_one {
                    // (what is not there: next to each other in one run, over small gaps too)
                    let mut run: Option<(u32, u32)> = None;
                    for t in l {
                        if !need[(t - from0) as usize] {
                            continue;
                        }
                        match self.tally(q, z, &mix[1 - z], t as usize) {
                            Some(y) => see(t, y, s.limit, s.good, &mut unsure),
                            None => match &mut run {
                                Some(r) if t - r.1 <= 3 => r.1 = t,
                                r => {
                                    if let Some(r) = r.replace((t, t)) {
                                        shots.push((z, r.0, r.1 - r.0 + 1));
                                    }
                                }
                            },
                        }
                    }
                    if let Some(r) = run {
                        shots.push((z, r.0, r.1 - r.0 + 1));
                    }
                    }
                }
                see(b, y, s.limit, s.good, &mut unsure);
            }
            caps[z] = caps[z].max(idle);
        }
        (0..3).for_each(|k| self.n.grouped[k] += grouped[k]);
        self.n.settled += settled;
        self.n.paths[0] += by_path;
        self.n.paths[1] += later as u64;
        if better.iter().any(|b| b.0 != NONE) {
            for z in 0..2 {
                if better[z].0 != NONE {
                    q.on[z].push(better[z].0);
                    q.lines[z].push(vec![Small::of(NEW_CEL); q.info[1 - z].codes.len()]);
                    q.spots[z].push(vec![Cell::new(0); q.info[1 - z].bodies as usize]);
                    self.cells += q.info[1 - z].codes.len();
                    self.n.put_in += 1;
                }
            }
            q.ask = 0;
            return Step::Again;
        }
        for (z, from, many) in shots {
            for (l, _) in &mix[1 - z] {
                self.part(n, q, 1 - z, *l, from, many);
            }
        }
        if unsure.is_empty() {
            if q.open > 0 {
                return Step::Wait;
            }
            if later > 0 {
                // (what they waited for is as good as settled: now each for itself)
                q.each = true;
                self.n.paths[2] += 1;
                return Step::Again;
            }
            if self.p.tiles > 0 && q.root.is_none() {
                for s in &scans {
                    let most = if whole { [v, -v][s.z] } else { caps[s.z] };
                    self.keep_why(q, s.z, &mix[1 - s.z], most, eps + 1e-9);
                }
            }
            if whole {
                return Step::Exact(v, gx, gy);
            }
            let k = &mut self.known[q.kid as usize];
            if scans[0].z == 0 {
                k.hi = k.hi.min(caps[0]);
            } else {
                k.lo = k.lo.max(-caps[1]);
            }
            if k.lo > k.hi {
                // (the last digits)
                let v = (k.lo + k.hi) * 0.5;
                (k.lo, k.hi) = (v, v);
            }
            return Step::Again;
        }
        // a first guess at what they lead to, where there is none
        if d > 3 {
            for (_, z, t, _) in &unsure {
                for (l, _) in &mix[1 - z] {
                    let c = q.lines[1 - z][*l][*t as usize].get();
                    if c.kid < ON_WAY && self.kids[c.kid as usize].guess < 2 && !self.known[c.kid as usize].exact() {
                        let pair = pair(q, 1 - z, *l, *t as usize);
                        let to = |m: &Self| (q.e, q.w, q.x, m.after(q, pair).0);
                        let more = self.guess(n, c.kid, (n, pair), to) as u32;
                        q.open += more;
                    }
                }
            }
            if q.open > 0 {
                return Step::Wait;
            }
        }
        unsure.sort_by(|a, b| b.0.total_cmp(&a.0));
        q.ask = if q.ask == 0 { self.p.first_asks } else { q.ask * 4 };
        for (_, z, t, limit) in unsure.into_iter().take(q.ask) {
            // as few lines as it takes: what is known of the others may do
            if let Some(most) = most_of.get(&(z, t)) {
                let mut by: Vec<_> = mix[1 - z].iter().zip(most).map(|((l, w), most)| {
                    let y = self.view(&q.lines[1 - z][*l][t as usize].get(), z);
                    (w * (most - y.near).max(0.0), *l, *w, y)
                }).collect();
                by.sort_by(|a, b| b.0.total_cmp(&a.0));
                let mut sum: f64 = mix[1 - z].iter().zip(most).map(|((_, w), most)| w * most).sum();
                let (mut n_lines, mut open) = (0, 0.0);
                while n_lines < by.len() && sum > limit - 1e-9 && by[n_lines].0 > 0.0 {
                    sum -= by[n_lines].0;
                    open += by[n_lines].2;
                    n_lines += 1;
                }
                if sum <= limit && n_lines > 0 && n_lines < by.len() {
                    let was = q.open;
                    for (_, l, _, y) in &by[..n_lines] {
                        let c = q.lines[1 - z][*l][t as usize].get();
                        if y.cap - y.floor > 0.0 {
                            let g = if z == 0 { c.g as f64 } else { -c.g as f64 };
                            let want = if c.tries < 2 { Want::Cap(z as u8, y.near + (limit - sum) / open - g) } else { Want::Exact };
                            self.want(n, q, 1 - z, *l, t as usize, want);
                        }
                    }
                    if q.open > was {
                        self.n.few_lines[0] += n_lines as u64;
                        self.n.few_lines[1] += by.len() as u64;
                        continue;
                    }
                }
            }
            // what is left up to the limit is shared out over what is not known yet
            let (mut open, mut sum) = (0.0, 0.0);
            for (l, w) in &mix[1 - z] {
                let y = self.view(&q.lines[1 - z][*l][t as usize].get(), z);
                sum += w * y.near;
                if y.cap - y.floor > 0.0 {
                    open += w;
                }
            }
            let more = (limit - sum) / open;
            let was = q.open;
            for (l, _) in &mix[1 - z] {
                let c = q.lines[1 - z][*l][t as usize].get();
                let y = self.view(&c, z);
                if y.cap - y.floor > 0.0 {
                    let g = if z == 0 { c.g as f64 } else { -c.g as f64 };
                    let want = if c.tries < 2 { Want::Cap(z as u8, y.near + more - g) } else { Want::Exact };
                    self.want(n, q, 1 - z, *l, t as usize, want);
                }
            }
            if q.open == was {
                // (all of that is known and it settles nothing)
                for (l, _) in &mix[1 - z] {
                    self.want(n, q, 1 - z, *l, t as usize, Want::Exact);
                }
            }
        }
        if q.open == 0 {
            return Step::Again;
        }
        Step::Wait
    }

    /// Which shots of move `b` can come to more than `good` for all that is known of the move alone: not those that
    /// touch none of the tiles its answers rest on, nor those that touch the same tiles in the same ticks as another
    /// shot of the move that is settled, of all its own answer rests on. The most the others come to, how many are
    /// left, and how many wait for such a one. (`open`: the move itself is not settled yet; until then all wait for it.)
    fn needed(&self, q: &Deep, z: usize, mix: &[(usize, f64)], b: u32, good: f64, open: bool, need: &mut Vec<bool>, most_of: &mut HashMap<(usize, u32), Vec<f64>>) -> (f64, usize, [usize; 2]) {
        let info = &q.info[z];
        let (first, many) = info.shots[b as usize];
        need.clear();
        need.resize(many as usize, true);
        let rests: Vec<_> = mix.iter().map(|(l, _)| self.rest(q, z, *l, b).filter(|r| !r.pushed).map(|r| (self.ways(q, z, b, r.from), r))).collect();
        let ticks = (q.d as usize).min(LONG);
        let (mut most, mut n) = (f64::NEG_INFINITY, many as usize);
        let paths = !open && !q.each && rests.iter().all(|r| r.is_some());
        let mut vals: Vec<f64> = Vec::new();
        let (mut done, mut left): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        for i in 0..many as usize {
            let (mut sum, mut own_way) = (0.0, false);
            for ((l, w), r) in mix.iter().zip(&rests) {
                // (what it is known to come to)
                let c = q.lines[1 - z][*l][first as usize + i].get();
                let own = if c.v.is_nan() && c.kid >= ON_WAY { f64::INFINITY } else { self.view(&c, z).cap };
                let val = match r {
                    Some((ways, r)) if (0..ticks).all(|t| ways[i].on[t] & r.on[t] == 0) => r.most.min(own),
                    _ => {
                        // (nor more than its move does with one hit more)
                        own_way = true;
                        own.min(self.view(&q.lines[1 - z][*l][b as usize].get(), z).cap + q.worth[z].unwrap_or(f64::INFINITY))
                    }
                };
                sum += w * val;
                vals.push(val);
            }
            if sum <= good {
                most = most.max(sum);
                if own_way {
                    done.push(i);
                }
            } else if paths {
                left.push(i);
                continue;
            } else if !open {
                continue;
            }
            if self.p.prove {
                // (looked at all the same: does it come to more?)
                if let Some(y) = self.tally(q, z, mix, first as usize + i).filter(|y| y.floor > sum + 1e-5) {
                    if let Some(proof) = self.h.proof {
                        for ((l, w), r) in mix.iter().zip(&rests) {
                            let t = first as usize + i;
                            let says = [b as usize, t].map(|t| {
                                let s = self.after(q, pair(q, 1 - z, *l, t)).0;
                                let c = q.lines[1 - z][*l][t].get();
                                (proof(q.e, &s, q.x, q.d - 1), if c.kid < ON_WAY { Some(self.known[c.kid as usize]) } else { None }, c.v, c.g, s.fighters.map(|f| (f.pos, f.hp)), s.fighters.map(|f| (f.state, f.state_end, f.cd_move, f.cd_dash, f.cd_attack)), s.projectiles().len())
                            });
                            eprintln!("LINE {w:.4} {:?}\n  bare {:?}\n  shot {:?}\n  tiles {:x?} ways {:x?}", RawTurn::unpack(q.turn(1 - z, *l)), says[0], says[1], r.as_ref().map(|r| (r.1.most, r.1.from, r.1.on)), r.as_ref().map(|r| r.0[i].on));
                        }
                    }
                    eprintln!("TILES d {} side {z} at {:x}: a shot of move {b} comes to {:.6} at least, {sum:.6} by its tiles; good {good:.6}, {:?}\n {:?} of {:?}", q.d, q.key(self) as u32, y.floor, q.st, RawTurn::unpack(info.codes[first as usize + i]), mix.iter().map(|m| (RawTurn::unpack(q.turn(1 - z, m.0)), m.1)).collect::<Vec<_>>());
                }
                continue;
            }
            need[i] = false;
            n -= 1;
        }
        let (mut wait, mut by_path) = (0, 0);
        if paths && !left.is_empty() {
            // by what they touch of the tiles of the move alone: one of each kind is looked at first
            let touch = |i: usize| -> Option<Vec<u32>> {
                let mut k = Vec::new();
                for r in &rests {
                    let (ways, r) = r.as_ref().unwrap();
                    k.extend(ways[i].touch(&r.on)?);
                    k.push(!0);
                }
                Some(k)
            };
            let mut kinds: HashMap<Vec<u32>, (usize, bool)> = HashMap::new();
            let left: Vec<_> = left.into_iter().filter_map(|i| Some((i, touch(i)?, self.tally(q, z, mix, first as usize + i)))).collect();
            left.iter().for_each(|l| kinds.entry(l.1.clone()).or_default().0 += 1);
            // (those whose cells are there come first, for the others may wait for them, then those that stand for most)
            let mut left: Vec<_> = left.into_iter().map(|(i, k, y)| ((y.is_none(), usize::MAX - kinds[&k].0), i, k, y)).collect();
            left.sort_by_key(|l| l.0);
            let mut free = (2 * done.len()).max(self.p.first_paths);
            // what the settled ones rest on, by line: the most, the tiles and those of them that the shot touches
            // (of one that is not settled yet too: against one line it can be known)
            done.extend(left.iter().filter(|l| !l.0.0).map(|l| l.1));
            done.retain(|a| rests.iter().all(|r| r.as_ref().unwrap().0[*a].known()));
            let proofs: Vec<Vec<(usize, Rest, On)>> = mix.iter().zip(&rests).map(|((l, _), r)| {
                let ways = &r.as_ref().unwrap().0;
                let of = |a: &usize| {
                    let r = self.rest(q, z, *l, first + *a as u32).filter(|r| !r.pushed)?;
                    let on = std::array::from_fn(|t| ways[*a].on[t] & r.on[t]);
                    Some((*a, r, on))
                };
                done.iter().filter_map(of).collect()
            }).collect();
            // (a few at first, then as many again and again: what one rests on settles many)
            for (_, i, k, known) in left {
                let (mut sum, mut each) = (0.0, Vec::with_capacity(mix.len()));
                for (j, (_, w)) in mix.iter().enumerate() {
                    let mut val = vals[i * mix.len() + j];
                    let ways = &rests[j].as_ref().unwrap().0;
                    let mine = &ways[i];
                    for (a, p, on) in &proofs[j] {
                        // (without a shot its gun stays ready: what a move with a shot comes to says nothing of it)
                        if p.most >= val || !mine.fires() {
                            continue;
                        }
                        // (a hit less is never better, but where the game ends before the one who fires is healed.
                        // The tiles hold all where a hit ends it before the last tick)
                        let now: On = std::array::from_fn(|t| mine.on[t] & p.on[t]);
                        if q.calm[z] && now == [0; LONG] || now == *on && mine.touch(&p.on).unwrap().eq(ways[*a].touch(&p.on).unwrap()) {
                            val = p.most;
                        }
                    }
                    sum += w * val;
                    each.push(val);
                }
                let kind = kinds.get_mut(&k).unwrap();
                if sum <= good {
                    if self.p.prove && known.is_some_and(|y| y.floor > sum + 1e-5) {
                        eprintln!("PATHS d {} side {z} at {:x}: a shot of move {b} comes to {:.6} at least, {sum:.6} by another's tiles; good {good:.6}, {:?}\n {:?} of {:?}", q.d, q.key(self) as u32, known.unwrap().floor, q.st, RawTurn::unpack(info.codes[first as usize + i]), mix.iter().map(|m| (RawTurn::unpack(q.turn(1 - z, m.0)), m.1)).collect::<Vec<_>>());
                    }
                    if let (true, Some(proof)) = (self.p.sure, self.h.proof) {
                        // (is that so for each line, worked out on the CPU?)
                        for (j, (l, _)) in mix.iter().enumerate() {
                            let t = first + i as u32;
                            let s = self.after_body(q, 1 - z, *l, t);
                            let c = s.fighters[q.x].hp.max(0) - s.fighters[1 - q.x].hp.max(0) - q.st.fighters[q.x].hp.max(0) + q.st.fighters[1 - q.x].hp.max(0);
                            let v = proof(q.e, &s, q.x, q.d - 1) + c as f64;
                            let v = if z == 0 { v } else { -v };
                            if v > each[j] + 1e-4 {
                                let by = proofs[j].iter().filter(|p| p.1.most <= each[j] + 1e-9 && p.1.most < vals[i * mix.len() + j]).map(|p| {
                                    let w = &rests[j].as_ref().unwrap().0[p.0];
                                    (RawTurn::unpack(info.codes[first as usize + p.0]), p.1.most, p.1.from, p.1.on, w.on, w.fires())
                                }).next();
                                let r = &rests[j].as_ref().unwrap();
                                eprintln!("SURE d {} side {z} line {:?}: shot {:?} comes to {v:.5}, said {:.5} (by its own {:.5}); its way {:x?} fires {}, bare {:.5} from {:?} on {:x?}\n by {by:x?}\n calm {:?} {:?}", q.d, RawTurn::unpack(q.turn(1 - z, *l)), RawTurn::unpack(info.codes[t as usize]), each[j], vals[i * mix.len() + j], r.0[i].on, r.0[i].fires(), r.1.most, r.1.from, r.1.on, q.calm, q.st);
                            }
                        }
                    }
                    most = most.max(sum);
                    by_path += 1;
                    if self.p.prove {
                        continue;
                    }
                } else if known.is_some() || !kind.1 && free > 0 {
                    free = free.saturating_sub(1);
                    kind.1 = true;
                    most_of.insert((z, first + i as u32), each);
                    continue;
                } else {
                    if self.p.prove {
                        continue;
                    }
                    wait += 1;
                }
                need[i] = false;
                n -= 1;
            }
        }
        (most, n, [wait, by_path])
    }

    /// A group came to no more than `good`: is one of its shots known to come to more? Told, with
    /// the pair of turns where they part.
    fn disprove(&self, q: &Deep, z: usize, mix: &[(usize, f64)], g: u32, members: std::ops::Range<u32>, good: f64) {
        for t in members {
            let Some(y) = self.tally(q, z, mix, t as usize).filter(|y| y.floor > good) else { continue };
            eprintln!("SHOT d {} side {z} at {:x}: {:.6} to {:.6}, good {good:.6}, its group {:?}", q.d, self.kids[q.kid as usize].keys[0] as u32, y.floor, y.cap, self.tally(q, z, mix, g as usize).map(|y| (y.floor, y.cap)));
            for (l, w) in mix {
                let [a, b] = [g, t].map(|t| q.lines[1 - z][*l][t as usize].get());
                let (ya, yb) = (self.view(&a, z), self.view(&b, z));
                if yb.floor > ya.cap + 1e-6 {
                    let [pa, pb] = [g, t].map(|t| pair(q, 1 - z, *l, t as usize));
                    eprintln!("GROUP d {} side {z} weight {w:.3}: the group at most {:.4}, its shot at least {:.4}; the shot {:?} against {:?}", q.d, ya.cap, yb.floor, RawTurn::unpack(q.info[z].codes[t as usize]), RawTurn::unpack(q.info[1 - z].codes[q.on[1 - z][*l] as usize]));
                    eprintln!(" from {:?}\n group {pa:x?} after {:?}\n shot {pb:x?} after {:?}", q.st, self.after(q, pa).0, self.after(q, pb).0);
                    return;
                }
            }
        }
    }

    fn want(&mut self, n: u32, q: &mut Deep, z: usize, l: usize, t: usize, want: Want) {
        let c = q.lines[z][l][t].get();
        if c.kid >= ON_WAY {
            return;
        }
        let two = self.kids[c.kid as usize].d == 2 && !self.p.caps;
        if self.ask(By::Node(n), c.kid, if two { Want::Exact } else { want }, (n, pair(q, z, l, t))) {
            q.open += 1;
            q.lines[z][l][t] = Small::of(Cel { tries: c.tries + 1, ..c });
        }
    }
}

/// The most that is asked of a position: its worth if anybody wants that.
pub(super) fn goal(asks: &Asks) -> Want {
    if (0..).map_while(|i| asks.at(i)).any(|a| matches!(a.1, Want::Exact)) { Want::Exact } else { asks.at(0).map_or(Want::Exact, |a| a.1) }
}

/// The turns of a cell, by seat, as codes.
fn pair(q: &Deep, z: usize, l: usize, t: usize) -> [u32; 2] {
    let mut p = [0; 2];
    p[if z == 0 { q.x } else { 1 - q.x }] = q.info[z].codes[q.on[z][l] as usize];
    p[if z == 0 { 1 - q.x } else { q.x }] = q.info[1 - z].codes[t];
    p
}
