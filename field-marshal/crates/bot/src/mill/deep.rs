//! Positions three and more ticks from the end, of which only as much is worked out as it takes.
//!
//! What a left-out turn comes to has to be known no better than "no more than what we have", so
//! a position it leads to is asked for a bound (`Want::Cap`), and is done as soon as either that
//! bound or the opposite is proved. A bound needs one side's mix held against every turn of the
//! other, not the whole game. A line's moves are played before their shots, and the shots of a
//! move that is worse by more than a shot can take are never played.

use super::*;
use std::rc::Rc;

/// A cell nobody asked for, and one that is on its way.
const ON_WAY: u32 = NONE - 1;
/// How sure a bound is `d` ticks from the end.
#[inline]
fn eps(d: u32) -> f64 {
    1e-7 * (2 * d.max(2) - 3) as f64
}

/// A list of turns: every turn that is no shot first (each is a body of its own), then the shots,
/// move by move.
pub(super) struct Info {
    codes: Vec<u32>,
    bodies: u32,
    /// for every body, where its shots start and how many there are
    shots: Vec<(u32, u32)>,
    body: Vec<u32>,
}
impl Info {
    pub(super) fn of(e: &Engine, l: &mut Vec<RawTurn>) -> Info {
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
        let codes: Vec<u32> = l.iter().map(|t| t.pack().expect("a turn with a code")).collect();
        let mut shots = vec![(0, 0); bodies as usize];
        let mut body: Vec<u32> = (0..bodies).collect();
        for i in bodies as usize..codes.len() {
            let b = codes[..bodies as usize].iter().position(|c| *c == codes[i] & 255).expect("a shot's move alone");
            let s: &mut (u32, u32) = &mut shots[b];
            if s.1 == 0 {
                s.0 = i as u32;
            }
            assert_eq!(s.0 + s.1, i as u32, "a move's shots come one after another");
            s.1 += 1;
            body.push(b as u32);
        }
        Info { codes, bodies, shots, body }
    }
    pub(super) fn bodies(&self) -> u32 {
        self.bodies
    }
    fn find(&self, code: u32) -> Option<u32> {
        let at = |c: u32| self.codes.iter().position(|q| *q == c).map(|i| i as u32);
        at(code).or_else(|| at(code & 255))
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

/// A position met under others, solved or not.
pub(super) struct Kid {
    keys: [u128; 2],
    e: &'static Engine,
    w: u32,
    x: usize,
    d: u32,
    /// its worth to us: at least, at most, and about
    lo: f64,
    hi: f64,
    near: f64,
    st: Option<Box<State>>,
    node: u32,
    /// it waits to be opened
    queued: bool,
    refs: u32,
    asks: Vec<(By, Want)>,
    /// the turns that did best
    top: [u32; 2],
    /// the guess from two ticks: 0 not asked for, 1 on its way, 2 there; and who waits for it
    guess: u8,
    wait: Vec<u32>,
}
pub(super) const KID: usize = std::mem::size_of::<Kid>();
/// A position with its rules and map, the map's number with the GPU, and our seat.
type Seen = (&'static Engine, u32, usize, State);
impl Kid {
    fn see(&mut self, s: Seen) {
        (self.e, self.w, self.x) = (s.0, s.1, s.2);
        self.st = Some(Box::new(s.3));
    }
    fn exact(&self) -> bool {
        self.lo == self.hi
    }
    fn told(&self, w: Want) -> bool {
        match w {
            Want::Exact => self.exact(),
            Want::Cap(z, t) => {
                let t = t + eps(self.d);
                let (floor, cap) = if z == 0 { (self.lo, self.hi) } else { (-self.hi, -self.lo) };
                cap <= t || floor > t
            }
        }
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
    e: &'static Engine,
    w: u32,
    x: usize,
    d: u32,
    st: State,
    kid: u32,
    info: [Rc<Info>; 2],
    /// the most a shot of ours, and of theirs, adds to its move
    worth: [Option<f64>; 2],
    on: [Vec<u32>; 2],
    lines: [Vec<Vec<Small>>; 2],
    /// when it fell asleep
    since: u64,
    /// cells and answers on their way
    open: u32,
    /// left-out turns to ask for at a time
    ask: usize,
    asleep: bool,
    root: Option<Ask>,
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

    fn new_kid(&mut self, k: Kid) -> u32 {
        self.n.kids += 1;
        match self.free_kids.pop() {
            Some(i) => {
                self.kids[i as usize] = k;
                i
            }
            None => {
                self.kids.push(k);
                self.kids.len() as u32 - 1
            }
        }
    }

    /// A solve's own position. False: the GPU cannot hold it.
    pub(super) fn deep_root(&mut self, a: Ask, w: u32, keys: [u128; 2], from: [Vec<u32>; 2]) -> Option<Ask> {
        let k = self.new_kid(Kid { keys, e: a.e, w, x: a.x, d: a.r, lo: f64::NEG_INFINITY, hi: f64::INFINITY, near: 0.0, st: None, node: NONE, queued: false, refs: 0, asks: vec![(By::Root, Want::Exact)], top: [NONE; 2], guess: 2, wait: Vec::new() });
        match self.open_deep(k, &a.s, from) {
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

    fn open_deep(&mut self, k: u32, s: &State, from: [Vec<u32>; 2]) -> Option<u32> {
        let q = &self.kids[k as usize];
        let (e, w, x, d, top) = (q.e, q.w, q.x, q.d, q.top);
        let l = [self.list_of(w, e, s, x, d), self.list_of(w, e, s, 1 - x, d)];
        let n = self.slot();
        if !self.gpu.put_node(n, e, s, w, x, d - 1, l) {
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
        if self.deeps.len() <= n as usize {
            self.deeps.resize_with(n as usize + 1, || None);
        }
        self.deeps[n as usize] = Some(Box::new(Deep { e, w, x, d, st: *s, kid: k, info, worth, on, lines, since: 0, open: 0, ask: 0, asleep: false, root: None }));
        self.kids[k as usize].node = n;
        self.alive += 1;
        self.n.led[(d as usize).min(7)] += 1;
        self.ready.push(n);
        Some(n)
    }

    /// Opens positions that wait for it, the shortest first, while there is not too much to do.
    pub(super) fn open_more(&mut self) {
        loop {
            let idle = self.flying.is_empty() && self.news.is_empty() && self.pending == 0 && self.duo_kids.is_empty() && self.ready.is_empty();
            if !idle && (self.duo_kids.len() > self.p.duos || self.alive > self.p.nodes || self.held() > self.room) {
                return;
            }
            let Some(k) = self.to_open.iter_mut().find_map(|l| l.pop_front()) else { return };
            let q = &mut self.kids[k as usize];
            q.queued = false;
            let s = q.st.take().expect("its position");
            if let Some(v) = self.h.near.get(q.keys[0]) {
                self.kid_is(k, v.v, None);
                continue;
            }
            if self.open_deep(k, &s, Default::default()).is_none() {
                self.n.whole += 1;
                let q = &self.kids[k as usize];
                let (keys, v) = (q.keys, (self.h.whole)(q.e, &s, q.x, q.d));
                self.know(keys, v);
                self.kid_is(k, v, None);
            }
        }
    }

    /// The next games of two ticks for the GPU, `room` at the most.
    pub(super) fn open_duos(&mut self, room: usize) {
        while self.to_duos_new < room {
            let Some(k) = self.duo_kids.pop_front() else { return };
            let q = &mut self.kids[k as usize];
            q.queued = false;
            let s = q.st.take().expect("its position");
            let (e, w, x, keys) = (q.e, q.w, q.x, q.keys);
            if let Some(v) = self.h.near.get(keys[0]) {
                self.kid_is(k, v.v, None);
                continue;
            }
            let l = [self.list_of(w, e, &s, x, 2), self.list_of(w, e, &s, 1 - x, 2)];
            let n = self.slot();
            if !self.gpu.put_node(n, e, &s, w, x, 1, l) {
                self.free.push(n);
                self.n.whole += 1;
                let v = (self.h.whole)(e, &s, x, 2);
                self.know(keys, v);
                self.kid_is(k, v, None);
                continue;
            }
            let small = self.p.rounds > 0 && l[0].n.max(l[1].n) <= MOST_TURNS;
            self.hold(n, e, w, x, 2, keys, l, small);
            self.nodes[n as usize].as_mut().unwrap().kid = k;
            self.kids[k as usize].node = n;
            if small {
                self.gpu.put_duo(n, keys[0], keys[1]);
                self.to_duos.push(n | NEW);
                self.to_duos_new += 1;
            } else {
                self.start(n, Default::default());
            }
        }
    }

    fn tell(&mut self, by: By, from: u32) {
        match by {
            By::Node(n) => {
                let q = self.deeps[n as usize].as_mut().unwrap();
                q.open -= 1;
                if q.open == 0 {
                    self.ready.push(n);
                }
            }
            By::Guess(k) => {
                let (v, top) = (self.kids[from as usize].near, self.kids[from as usize].top);
                let q = &mut self.kids[k as usize];
                q.near = v.clamp(q.lo, q.hi);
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
    fn tell_all(&mut self, k: u32) -> bool {
        let mut i = 0;
        while i < self.kids[k as usize].asks.len() {
            let q = &mut self.kids[k as usize];
            if q.told(q.asks[i].1) {
                let by = q.asks.swap_remove(i).0;
                self.tell(by, k);
            } else {
                i += 1;
            }
        }
        !self.kids[k as usize].asks.is_empty()
    }

    /// The worth of a position is known (and in the table).
    pub(super) fn kid_is(&mut self, k: u32, v: f64, top: Option<[u32; 2]>) {
        let q = &mut self.kids[k as usize];
        (q.lo, q.hi, q.near) = (v, v, v);
        q.node = NONE;
        q.top = top.unwrap_or(q.top);
        if let (2, Some(t)) = (q.d, top) {
            if self.tops.len() > 1 << 18 {
                self.tops.clear();
            }
            self.tops.insert(q.keys[0], t);
        }
        self.tell_all(k);
        self.let_go(k);
    }

    fn let_go(&mut self, k: u32) {
        let q = &self.kids[k as usize];
        if q.refs > 0 || !q.asks.is_empty() {
            return;
        }
        if self.by_key.get(&q.keys[0]) == Some(&k) {
            self.by_key.remove(&q.keys[0]);
        }
        let n = q.node;
        self.kids[k as usize].st = None;
        if n != NONE {
            self.kids[k as usize].node = NONE;
            self.close_deep(n);
        }
        self.free_kids.push(k);
    }

    /// What the positions held here take, in bytes, about.
    pub(super) fn held(&self) -> usize {
        8 * self.cells + self.kids.len() * std::mem::size_of::<Kid>() + self.by_key.capacity() * 36 + (self.to_open.iter().map(|l| l.len()).sum::<usize>() + self.duo_kids.len()) * std::mem::size_of::<State>()
    }
    /// When there is no more room, the positions that have slept longest go: what is known of
    /// their worth stays.
    pub(super) fn make_room(&mut self) {
        while self.held() > self.room {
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
        for c in q.lines.iter().flatten().flatten().map(|c| c.get()).filter(|c| c.kid < ON_WAY) {
            self.kids[c.kid as usize].refs -= 1;
            if self.kids[c.kid as usize].refs == 0 {
                self.let_go(c.kid);
            }
        }
    }

    /// Asks something of a position. False: it is known already.
    /// (`s`: the position as who asks has it, by its map, its seat: many have one key.)
    fn ask(&mut self, by: By, k: u32, want: Want, s: impl FnOnce() -> Seen) -> bool {
        let q = &mut self.kids[k as usize];
        if q.told(want) {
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
            if q.st.is_none() {
                q.see(s());
            }
            if q.d == 2 {
                self.duo_kids.push_back(k);
            } else {
                self.to_open[(q.d as usize).min(19)].push_back(k);
            }
        }
        true
    }

    /// A first guess at a position's worth and turns, from two ticks. False: it is there.
    fn guess(&mut self, n: u32, k: u32, s: impl FnOnce() -> Seen) -> bool {
        let q = &mut self.kids[k as usize];
        if q.guess == 1 {
            q.wait.push(n);
            return true;
        }
        if q.guess == 2 || q.d < 3 {
            return false;
        }
        if q.st.is_none() {
            q.see(s());
        }
        let (e, w, x) = (q.e, q.w, q.x);
        let s = q.st.take().unwrap();
        let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
        let look = win.look(&s, 2);
        let keys = [win.key_of(&s, x, &look).0, win.key_of(&s, 1 - x, &look).0];
        if let Some(v) = self.h.near.get(keys[0]) {
            q.near = v.v;
            q.top = self.tops.get(&keys[0]).copied().unwrap_or([NONE; 2]);
            q.guess = 2;
            q.st = Some(s);
            return false;
        }
        let two = match self.by_key.get(&keys[0]) {
            Some(t) => *t,
            None => {
                let t = self.new_kid(Kid { keys, e, w, x, d: 2, lo: f64::NEG_INFINITY, hi: f64::INFINITY, near: 0.0, st: None, node: NONE, queued: false, refs: 0, asks: Vec::new(), top: [NONE; 2], guess: 2, wait: Vec::new() });
                self.by_key.insert(keys[0], t);
                t
            }
        };
        let st = *s;
        self.kids[k as usize].st = Some(s);
        let there = !self.ask(By::Guess(k), two, Want::Exact, || (e, w, x, st));
        let (v, top) = (self.kids[two as usize].near, self.kids[two as usize].top);
        let q = &mut self.kids[k as usize];
        if there {
            // (solved a moment ago, and still there)
            (q.near, q.top, q.guess) = (v, top, 2);
            return false;
        }
        q.guess = 1;
        q.wait.push(n);
        true
    }

    /// What a pair of turns leads to is known by its key: the cell gets its worth, or the
    /// position it waits for.
    pub(super) fn place(&mut self, u: Up, keys: [u128; 2], s: impl FnOnce(&Self) -> State) {
        let q = self.deeps[u.node as usize].as_ref().unwrap();
        let (e, w, x, d) = (q.e, q.w, q.x, q.d - 1);
        let mut c = Cel { v: f64::NAN, kid: NONE, g: u.g, tries: 0 };
        if let Some(k) = self.by_key.get(&keys[0]) {
            c.kid = *k;
        } else if let Some(v) = self.h.near.get(keys[0]) {
            c.v = u.g as f64 + v.v;
        } else {
            let s = s(self);
            let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
            let look = win.look(&s, 1);
            let near = match win.settled(&s, x, &look) {
                Some(v) => v as f64,
                None => self.h.ones.get(win.key_of(&s, x, &look).0).map_or(0.0, |v| v.v),
            };
            c.kid = self.new_kid(Kid { keys, e, w, x, d, lo: f64::NEG_INFINITY, hi: f64::INFINITY, near, st: None, node: NONE, queued: false, refs: 0, asks: Vec::new(), top: [NONE; 2], guess: if d > 2 { 0 } else { 2 }, wait: Vec::new() });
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
    /// The position of `u`'s node, and the pair of turns of its cell.
    pub(super) fn pair_of(&self, u: &Up) -> (&'static Engine, u32, usize, u32, State, [RawTurn; 2]) {
        let q = self.deeps[u.node as usize].as_ref().unwrap();
        (q.e, q.w, q.x, q.d - 1, q.st, pair(q, u.side as usize, u.line as usize, u.at as usize))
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
            let k = &self.kids[c.kid as usize];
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
        let mut goal = Want::Exact;
        if k.asks.iter().all(|a| !matches!(a.1, Want::Exact)) {
            goal = k.asks[0].1;
        }
        let guess = k.near;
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
                if there(&c0) && !there(&c1) && c1.kid == NONE {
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
                    self.part(n, q, 0, i, tj as u32, 1);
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
        let scans = match goal {
            Want::Exact => vec![Scan { z: 0, limit: v, good: v + eps(d) }, Scan { z: 1, limit: -v, good: -v + eps(d) }],
            Want::Cap(z, t) => {
                let (z, own) = (z as usize, if z == 0 { v } else { -v });
                let most = t + eps(d);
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
        // (how far over the limit it seems to come, side, turn, limit)
        let mut unsure: Vec<(f64, usize, u32, f64)> = Vec::new();
        let mut better = [(NONE, f64::NEG_INFINITY); 2];
        let mut caps = [f64::NEG_INFINITY; 2];
        let mut shots: Vec<(usize, u32, u32)> = Vec::new();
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
                let (from, many) = info.shots[b as usize];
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
                    let mut all = true;
                    for t in from..from + many {
                        match self.tally(q, z, &mix[1 - z], t as usize) {
                            Some(y) => see(t, y, s.limit, s.good, &mut unsure),
                            None => all = false,
                        }
                    }
                    if !all {
                        shots.push((z, from, many));
                    }
                }
                see(b, y, s.limit, s.good, &mut unsure);
            }
            caps[z] = caps[z].max(idle);
        }
        if better.iter().any(|b| b.0 != NONE) {
            for z in 0..2 {
                if better[z].0 != NONE {
                    q.on[z].push(better[z].0);
                    q.lines[z].push(vec![Small::of(NEW_CEL); q.info[1 - z].codes.len()]);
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
            if whole {
                return Step::Exact(v, gx, gy);
            }
            let k = &mut self.kids[q.kid as usize];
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
                    if c.kid < ON_WAY && self.kids[c.kid as usize].guess < 2 && !self.kids[c.kid as usize].exact() {
                        let pair = pair(q, 1 - z, *l, *t as usize);
                        let (e, w, x, st) = (q.e, q.w, q.x, &q.st);
                        q.open += self.guess(n, c.kid, || (e, w, x, after(e, st, &pair))) as u32;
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

    fn want(&mut self, n: u32, q: &mut Deep, z: usize, l: usize, t: usize, want: Want) {
        let c = q.lines[z][l][t].get();
        if c.kid >= ON_WAY {
            return;
        }
        let two = self.kids[c.kid as usize].d == 2;
        let pair = pair(q, z, l, t);
        let (e, w, x, st) = (q.e, q.w, q.x, &q.st);
        if self.ask(By::Node(n), c.kid, if two { Want::Exact } else { want }, || (e, w, x, after(e, st, &pair))) {
            q.open += 1;
            q.lines[z][l][t] = Small::of(Cel { tries: c.tries + 1, ..c });
        }
    }
}

/// The turns of a cell, by seat.
fn pair(q: &Deep, z: usize, l: usize, t: usize) -> [RawTurn; 2] {
    let mut p = [RawTurn::IDLE; 2];
    p[if z == 0 { q.x } else { 1 - q.x }] = RawTurn::unpack(q.info[z].codes[q.on[z][l] as usize]);
    p[if z == 0 { 1 - q.x } else { q.x }] = RawTurn::unpack(q.info[1 - z].codes[t]);
    p
}
fn after(e: &Engine, s: &State, pair: &[RawTurn; 2]) -> State {
    let mut s = *s;
    e.step(&mut s, pair);
    s
}
