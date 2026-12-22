//! A solver whose heavy work is all the GPU's.
//!
//! A position's table is worked out by whole lines (`victris_gpu::lines`): the turns in play on
//! each side against every turn of the other. Each pair is played, and what it leads to looked
//! up, on the GPU. What is not in the tables becomes a position of its own one tick shorter, or,
//! in the last tick, a game the GPU works out at once. The CPU only solves the small games
//! between the turns in play, puts back what does better, and hands lines out.
//!
//! One thread keeps many positions going, so that a trip takes the lines of thousands of them.
//! The code that asks for a position's worth stands still meanwhile, on a stack of its own
//! (`Pause::solve`).

use crate::feed::class_of_work;
use crate::flight::Rays;
use crate::onetick::{Cache, Worth};
use crate::window::Window;
use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Instant;
use victris_engine::rules::AttackKind;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};
use victris_gpu::last::LastGpu;
use victris_gpu::lines::{GWin, Line, Windows, CPU, FULL};

/// How the work is split.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// threads, each with a queue to the GPU, and macOS's class of work for them (9: the slow
    /// cores only; 0: left as it is)
    pub threads: usize,
    pub qos: u32,
    /// the most solves a thread keeps going, and the most positions under them before no more
    /// are opened
    pub solves: usize,
    pub nodes: usize,
    /// trips on their way at a time, and pairs of turns in one: at the most, and at the least
    /// while others are on their way
    pub trips: usize,
    pub most: usize,
    pub least: usize,
    /// misses a trip has room for
    pub misses: usize,
    /// bytes of a solve's stack
    pub stack: usize,
}

/// What the caller knows how to do.
pub struct Hooks<'a> {
    /// a seat's turns with so many ticks left, and all that the list depends on in one number
    pub turns: &'a (dyn Fn(&Engine, &State, usize, u32, &mut Vec<RawTurn>) + Sync),
    pub turns_key: &'a (dyn Fn(&Engine, &State, usize, u32) -> u64 + Sync),
    /// a last tick, and a longer game, worked out on the CPU
    pub last: &'a (dyn Fn(&'static Engine, &State, usize) -> Worth + Sync),
    pub whole: &'a (dyn Fn(&'static Engine, &State, usize, u32) -> f64 + Sync),
    /// a game's worth and both sides' odds
    pub lp: fn(&[f64], usize, usize) -> (f64, Vec<f64>, Vec<f64>),
    /// the worths found so far, by every thread: of last ticks, and of longer games
    pub ones: &'a Cache,
    pub near: &'a Cache,
    /// the lists the GPU keeps are made again and compared
    pub check: bool,
}

/// A position's worth and how to get it.
#[derive(Clone, Default, Debug)]
pub struct Answer {
    pub v: f64,
    pub xs: Vec<(RawTurn, f32)>,
    pub ys: Vec<(RawTurn, f32)>,
}

/// What a run came to.
#[derive(Clone, Copy, Default, Debug)]
pub struct Report {
    pub trips: u64,
    pub lines: u64,
    pub cells: u64,
    /// pairs whose worth was in the table, that took no game, that were not there, that the CPU
    /// had to play, that there was no room for
    pub kinds: [u64; 5],
    /// why the CPU had to: by the bits of the GPU's flags (`F_..` in step.metal; 10: while the key was made)
    pub why: [u64; 11],
    /// positions solved, and the small games on the way
    pub nodes: u64,
    pub games: u64,
    /// last ticks worked out by the GPU, and by the CPU
    pub ones: u64,
    pub ones_cpu: u64,
    /// positions the GPU could not hold
    pub whole: u64,
    /// lists of turns made
    pub lists: u64,
    /// time the GPU worked on lines, on last ticks, and this thread waited for it, and worked
    pub lines_ms: f64,
    pub ones_ms: f64,
    pub wait_ms: f64,
    pub busy_ms: f64,
}
impl Report {
    fn add(&mut self, o: &Report) {
        self.trips += o.trips;
        self.lines += o.lines;
        self.cells += o.cells;
        (0..5).for_each(|k| self.kinds[k] += o.kinds[k]);
        (0..11).for_each(|k| self.why[k] += o.why[k]);
        self.nodes += o.nodes;
        self.games += o.games;
        self.ones += o.ones;
        self.ones_cpu += o.ones_cpu;
        self.whole += o.whole;
        self.lists += o.lists;
        self.lines_ms += o.lines_ms;
        self.ones_ms += o.ones_ms;
        self.wait_ms += o.wait_ms;
        self.busy_ms += o.busy_ms;
    }
}

/// A position handed in by a solve that stands still until its answer is there.
struct Ask {
    e: &'static Engine,
    s: State,
    x: usize,
    r: u32,
    /// turns to start from, on each side
    from: [Vec<RawTurn>; 2],
    to: *const Cell<Option<Answer>>,
    which: u32,
}

/// A solve's way to step aside.
pub struct Pause<'a> {
    y: &'a Yielder<(), ()>,
    out: &'a RefCell<Vec<Ask>>,
    which: u32,
}
impl Pause<'_> {
    /// What `s` is worth to seat `x` over `r` ticks (two or more).
    pub fn solve(&self, e: &'static Engine, s: &State, x: usize, r: u32, from: [Vec<RawTurn>; 2]) -> Answer {
        let to = Cell::new(None);
        self.out.borrow_mut().push(Ask { e, s: *s, x, r, from, to: &to, which: self.which });
        self.y.suspend(());
        to.take().expect("an answer")
    }
}

/// Keys that are well mixed already.
#[derive(Default)]
struct Asis(u64);
impl Hasher for Asis {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u128(&mut self, v: u128) {
        self.0 = v as u64;
    }
}
type ByKey<T> = HashMap<u128, T, BuildHasherDefault<Asis>>;

/// A cell that waits for what a pair of turns is worth.
#[derive(Clone, Copy)]
struct Up {
    node: u32,
    side: u8,
    line: u16,
    at: u32,
    g: i16,
}

const NONE: u32 = u32::MAX;

/// A position being solved.
struct Node {
    e: &'static Engine,
    w: u32,
    x: usize,
    r: u32,
    /// its key from our seat, and from theirs
    key: u128,
    other: u128,
    /// our turns and theirs: where their codes are, and how many
    codes: [u32; 2],
    len: [u32; 2],
    /// the turns in play, and for each its line: NAN not known yet, INFINITY waited for
    on: [Vec<u32>; 2],
    lines: [Vec<Vec<f64>>; 2],
    /// cells not known yet
    open: u32,
    up: Vec<Up>,
    /// the solve that asked for it
    root: Option<Ask>,
}

struct World {
    e: &'static Engine,
    win: Window<'static>,
    w: Option<u32>,
}

#[derive(Clone, Copy)]
struct Sent {
    node: u32,
    side: u8,
    line: u16,
    cells: u32,
}

enum Slot {
    Free,
    Lines { asked: Vec<Sent>, cells: u32 },
    Ones { games: Vec<One>, held: Vec<bool>, up: Vec<(u32, Up)> },
}
struct One {
    /// which miss
    at: u32,
    e: &'static Engine,
    x: usize,
    key: u128,
    other: u128,
    here: i32,
}

struct Mill<'a> {
    p: Plan,
    h: &'a Hooks<'a>,
    gpu: LastGpu,
    masks: [u32; 2],
    windows: Windows,
    worlds: Vec<World>,
    nodes: Vec<Option<Box<Node>>>,
    free: Vec<u32>,
    alive: usize,
    by_key: ByKey<u32>,
    /// lists of turns with the GPU, by world and `turns_key`
    lists: HashMap<(u32, u64), [u32; 2]>,
    n_codes: usize,
    /// the turns that did best lately, by ticks left and side
    best: Vec<[u32; 2]>,
    /// lines to ask for, by ticks left
    asks: Vec<VecDeque<Sent>>,
    pending: usize,
    ready: Vec<u32>,
    slots: Vec<Slot>,
    flying: VecDeque<usize>,
    woken: Vec<u32>,
    n: Report,
    list: Vec<RawTurn>,
    codes: Vec<u32>,
    sum: Vec<f64>,
}

impl<'a> Mill<'a> {
    fn new(p: Plan, h: &'a Hooks<'a>) -> Result<Mill<'a>, String> {
        let mut gpu = LastGpu::open()?;
        let masks = gpu.look_in(h.ones.memory(), h.near.memory());
        gpu.make_room(4096, 1 << 22);
        Ok(Mill { p, h, gpu, masks, windows: Windows::default(), worlds: Vec::new(), nodes: Vec::new(), free: Vec::new(), alive: 0, by_key: Default::default(), lists: HashMap::new(), n_codes: 0, best: vec![[NONE; 2]; 20], asks: (0..20).map(|_| VecDeque::new()).collect(), pending: 0, ready: Vec::new(), slots: (0..p.trips.clamp(1, 8)).map(|_| Slot::Free).collect(), flying: VecDeque::new(), woken: Vec::new(), n: Report::default(), list: Vec::new(), codes: Vec::new(), sum: Vec::new() })
    }

    fn world(&mut self, e: &'static Engine) -> usize {
        if let Some(i) = self.worlds.iter().position(|w| std::ptr::eq(w.e, e)) {
            return i;
        }
        let win = Window::new(e);
        let w = world(&mut self.gpu, &mut self.windows, e, &win);
        self.worlds.push(World { e, win, w });
        self.worlds.len() - 1
    }

    /// A list of turns with the GPU: where, and how many.
    fn list_of(&mut self, w: u32, e: &Engine, s: &State, seat: usize, r: u32) -> [u32; 2] {
        let k = (w, (self.h.turns_key)(e, s, seat, r));
        let had = self.lists.get(&k).copied();
        if let (Some(l), false) = (had, self.h.check) {
            return l;
        }
        (self.h.turns)(e, s, seat, r, &mut self.list);
        self.codes.clear();
        self.codes.extend(self.list.iter().map(|t| t.pack().expect("a turn with a code")));
        if let Some(l) = had {
            assert_eq!(self.codes, self.gpu.codes(l[0] as usize, l[1] as usize), "a list of turns that is not what its key says: {s:?}");
            return l;
        }
        let l = [self.n_codes as u32, self.codes.len() as u32];
        self.gpu.put_codes(self.n_codes, &self.codes);
        self.n_codes += self.codes.len();
        self.lists.insert(k, l);
        self.n.lists += 1;
        l
    }

    /// Starts on a position; its number. None: the GPU cannot hold it.
    fn open(&mut self, e: &'static Engine, w: u32, s: &State, x: usize, r: u32, keys: [u128; 2]) -> Option<u32> {
        let l = [self.list_of(w, e, s, x, r), self.list_of(w, e, s, 1 - x, r)];
        let n = self.free.pop().unwrap_or_else(|| {
            self.nodes.push(None);
            self.nodes.len() as u32 - 1
        });
        if !self.gpu.put_node(n, e, s, w, x, r - 1, [l[0][0], l[1][0]]) {
            self.free.push(n);
            return None;
        }
        self.alive += 1;
        self.nodes[n as usize] = Some(Box::new(Node { e, w, x, r, key: keys[0], other: keys[1], codes: [l[0][0], l[1][0]], len: [l[0][1], l[1][1]], on: Default::default(), lines: Default::default(), open: 0, up: Vec::new(), root: None }));
        Some(n)
    }

    /// Puts a turn in play: its line is asked for.
    fn play(&mut self, n: u32, side: usize, turn: u32) {
        let q = self.nodes[n as usize].as_mut().unwrap();
        let cells = q.len[1 - side];
        q.on[side].push(turn);
        q.lines[side].push(vec![f64::NAN; cells as usize]);
        q.open += cells;
        let line = q.on[side].len() as u16 - 1;
        self.asks[(q.r as usize).min(19)].push_back(Sent { node: n, side: side as u8, line, cells });
        self.pending += cells as usize;
    }

    /// The first turns in play: those given that are on the list, else the one that did best
    /// lately.
    fn start(&mut self, n: u32, from: [Vec<u32>; 2]) {
        for side in 0..2 {
            let q = self.nodes[n as usize].as_ref().unwrap();
            let l = self.gpu.codes(q.codes[side] as usize, q.len[side] as usize);
            let find = |c: &u32| l.iter().position(|q| q == c).map(|i| i as u32);
            let mut on: Vec<u32> = from[side].iter().filter_map(find).collect();
            if on.is_empty() {
                on.push(find(&self.best[(q.r as usize).min(19)][side]).unwrap_or(0));
            }
            for t in on {
                self.play(n, side, t);
            }
        }
    }

    /// A solve's own position: always worked out, for its turns and their odds.
    fn root(&mut self, a: Ask) {
        let i = self.world(a.e);
        let q = &self.worlds[i];
        let look = q.win.look(&a.s, a.r);
        let keys = [q.win.key_of(&a.s, a.x, &look).0, q.win.key_of(&a.s, 1 - a.x, &look).0];
        let n = q.w.and_then(|w| self.open(a.e, w, &a.s, a.x, a.r, keys));
        match n {
            Some(n) => {
                let from = a.from.each_ref().map(|l| l.iter().filter_map(|t| t.pack()).collect());
                self.nodes[n as usize].as_mut().unwrap().root = Some(a);
                self.start(n, from);
            }
            None => {
                // (only its worth: a solve that needs the odds works it out itself)
                self.n.whole += 1;
                let v = (self.h.whole)(a.e, &a.s, a.x, a.r);
                // SAFETY: the solve stands still until it is woken
                unsafe { (*a.to).set(Some(Answer { v, ..Default::default() })) };
                self.woken.push(a.which);
            }
        }
    }

    /// What `s` is worth over `d` ticks goes to `up`, now or once it is known.
    fn child(&mut self, e: &'static Engine, w: u32, s: &State, x: usize, d: u32, keys: [u128; 2], up: Up) {
        if let Some(n) = self.by_key.get(&keys[0]) {
            self.nodes[*n as usize].as_mut().unwrap().up.push(up);
            return;
        }
        if let Some(k) = self.h.near.get(keys[0]) {
            return self.fill(up, k.v);
        }
        match self.open(e, w, s, x, d, keys) {
            Some(n) => {
                self.nodes[n as usize].as_mut().unwrap().up.push(up);
                self.by_key.insert(keys[0], n);
                self.start(n, Default::default());
            }
            None => {
                self.n.whole += 1;
                let v = (self.h.whole)(e, s, x, d);
                self.know(keys, v);
                self.fill(up, v);
            }
        }
    }

    fn know(&self, keys: [u128; 2], v: f64) {
        self.h.near.put(keys[0], Worth { v, floor: [0; 2] });
        self.h.near.put(keys[1], Worth { v: -v, floor: [0; 2] });
    }

    /// Writes a cell; a position with none left open can go on.
    fn fill(&mut self, u: Up, v: f64) {
        let q = self.nodes[u.node as usize].as_mut().unwrap();
        let c = &mut q.lines[u.side as usize][u.line as usize][u.at as usize];
        debug_assert!(!c.is_finite());
        *c = u.g as f64 + v;
        q.open -= 1;
        if q.open == 0 {
            self.ready.push(u.node);
        }
    }

    /// All lines of the turns in play are known: solves the game between them, and puts back on
    /// each side the turn that does best against it, or is done.
    fn go_on(&mut self, n: u32) {
        let q = self.nodes[n as usize].as_ref().unwrap();
        let (a, b) = (q.on[0].len(), q.on[1].len());
        let mut m = Vec::with_capacity(a * b);
        for l in &q.lines[0] {
            m.extend(q.on[1].iter().map(|j| l[*j as usize]));
        }
        self.n.games += 1;
        let (v, gx, gy) = (self.h.lp)(&m, a, b);
        let mut put = [None; 2];
        for z in 0..2 {
            let (odds, sign) = if z == 0 { (&gy, 1.0) } else { (&gx, -1.0) };
            let sum = &mut self.sum;
            sum.clear();
            sum.resize(q.len[z] as usize, 0.0);
            for (l, w) in q.lines[1 - z].iter().zip(odds).filter(|k| *k.1 > 1e-12) {
                let w = sign * w;
                sum.iter_mut().zip(l).for_each(|(s, c)| *s += w * c);
            }
            q.on[z].iter().for_each(|i| sum[*i as usize] = f64::NEG_INFINITY);
            let top = sum.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if top > sign * v + 1e-7 {
                put[z] = sum.iter().position(|s| *s == top).map(|i| i as u32);
            }
        }
        if put == [None; 2] {
            return self.done(n, v, &gx, &gy);
        }
        for z in 0..2 {
            if let Some(t) = put[z] {
                self.play(n, z, t);
            }
        }
    }

    fn done(&mut self, n: u32, v: f64, gx: &[f64], gy: &[f64]) {
        let q = self.nodes[n as usize].take().unwrap();
        self.n.nodes += 1;
        for (z, odds) in [gx, gy].into_iter().enumerate() {
            let top = (0..odds.len()).max_by(|a, b| odds[*a].total_cmp(&odds[*b])).unwrap();
            self.best[(q.r as usize).min(19)][z] = self.gpu.codes(q.codes[z] as usize, q.len[z] as usize)[q.on[z][top] as usize];
        }
        self.know([q.key, q.other], v);
        if let Some(a) = &q.root {
            let mix = |z: usize, odds: &[f64]| {
                let l = self.gpu.codes(q.codes[z] as usize, q.len[z] as usize);
                q.on[z].iter().zip(odds).filter(|k| *k.1 > 1e-9).map(|(i, w)| (RawTurn::unpack(l[*i as usize]), *w as f32)).collect()
            };
            let answer = Answer { v, xs: mix(0, gx), ys: mix(1, gy) };
            // SAFETY: the solve stands still until it is woken
            unsafe { (*a.to).set(Some(answer)) };
            self.woken.push(a.which);
        } else {
            self.by_key.remove(&q.key);
        }
        self.free.push(n);
        self.alive -= 1;
        for u in &q.up {
            self.fill(*u, v);
        }
    }

    /// Sends the lines asked for, the shortest games first, while slots are free.
    fn send(&mut self) -> Result<(), String> {
        while self.pending > 0 && (self.pending >= self.p.least || self.flying.is_empty()) {
            let Some(s) = self.slots.iter().position(|s| matches!(s, Slot::Free)) else { break };
            let (mut asked, mut lines, mut cells) = (Vec::new(), Vec::new(), 0u32);
            'all: for r in 0..self.asks.len() {
                // (a longer game's line opens many shorter ones: not while there are too many)
                if r > 2 && self.alive > self.p.nodes && !(asked.is_empty() && self.flying.is_empty()) {
                    break;
                }
                while let Some(l) = self.asks[r].front() {
                    if cells > 0 && cells as usize + l.cells as usize > self.p.most {
                        break 'all;
                    }
                    let l = self.asks[r].pop_front().unwrap();
                    let q = self.nodes[l.node as usize].as_ref().unwrap();
                    lines.push(Line { node: l.node, theirs: l.side == 1, turn: q.on[l.side as usize][l.line as usize], cells: l.cells });
                    cells += l.cells;
                    asked.push(l);
                }
            }
            if asked.is_empty() {
                break;
            }
            self.pending -= cells as usize;
            self.gpu.send_lines(s, &lines, self.masks, self.p.misses, false)?;
            self.n.trips += 1;
            self.n.lines += lines.len() as u64;
            self.n.cells += cells as u64;
            self.slots[s] = Slot::Lines { asked, cells };
            self.flying.push_back(s);
        }
        Ok(())
    }

    /// Waits for the trip that has been away longest, and takes what it brought.
    fn take(&mut self) -> Result<(), String> {
        let s = self.flying.pop_front().expect("a trip");
        let t0 = Instant::now();
        let ms = self.gpu.wait(s)?;
        self.n.wait_ms += t0.elapsed().as_secs_f64() * 1e3;
        match std::mem::replace(&mut self.slots[s], Slot::Free) {
            Slot::Free => unreachable!(),
            Slot::Lines { asked, cells } => {
                self.n.lines_ms += ms;
                self.lines_in(s, asked, cells)
            }
            Slot::Ones { games, held, up } => {
                self.n.ones_ms += ms;
                self.ones_in(s, games, held, up);
                Ok(())
            }
        }
    }

    fn lines_in(&mut self, s: usize, asked: Vec<Sent>, cells: u32) -> Result<(), String> {
        /// a pair the table does not have
        struct New {
            up: Up,
            miss: u32,
            keys: [u128; 2],
            side: [u64; 2],
            here: i32,
        }
        let (mut news, mut by_hand): (Vec<New>, Vec<(Up, u32)>) = Default::default();
        let mut starts = Vec::with_capacity(asked.len());
        {
            let (out, misses, of) = self.gpu.lines_back(s, cells, self.p.misses);
            let mut first = 0;
            for l in &asked {
                starts.push(first as u32);
                let q = self.nodes[l.node as usize].as_mut().unwrap();
                let line = &mut q.lines[l.side as usize][l.line as usize];
                let (mut got, mut full) = (0, false);
                for (k, (c, to)) in out[first..first + l.cells as usize].iter().zip(line.iter_mut()).enumerate() {
                    self.n.kinds[c.what as usize] += 1;
                    if !to.is_nan() {
                        continue;
                    }
                    if let Some(v) = c.worth() {
                        *to = v;
                        got += 1;
                    } else if c.what == CPU {
                        *to = f64::INFINITY;
                        (0..11).for_each(|k| self.n.why[k] += c.v >> k & 1);
                        by_hand.push((Up { node: l.node, side: l.side, line: l.line, at: k as u32, g: 0 }, 0));
                    } else if c.what == FULL {
                        full = true;
                    }
                }
                q.open -= got;
                if q.open == 0 {
                    self.ready.push(l.node);
                }
                if full {
                    self.asks[(q.r as usize).min(19)].push_back(*l);
                    self.pending += l.cells as usize;
                }
                first += l.cells as usize;
            }
            for (m, q) in misses.iter().enumerate() {
                let i = of[q.cell as usize] as usize;
                let l = &asked[i];
                let at = q.cell - starts[i];
                let to = &mut self.nodes[l.node as usize].as_mut().unwrap().lines[l.side as usize][l.line as usize][at as usize];
                if !to.is_nan() {
                    continue;
                }
                *to = f64::INFINITY;
                news.push(New { up: Up { node: l.node, side: l.side, line: l.line, at, g: out[q.cell as usize].g }, miss: m as u32, keys: [q.key(), q.other()], side: q.side, here: q.here });
            }
        }
        // last ticks: each different one once
        let (mut games, mut all, mut up): (Vec<One>, Vec<(u32, u32, usize, [u64; 2])>, Vec<(u32, Up)>) = Default::default();
        let mut met: ByKey<u32> = Default::default();
        for a in &news {
            let q = self.nodes[a.up.node as usize].as_ref().unwrap();
            let (e, w, x, r) = (q.e, q.w, q.x, q.r);
            if r == 2 {
                let g = *met.entry(a.keys[0]).or_insert_with(|| {
                    games.push(One { at: a.miss, e, x, key: a.keys[0], other: a.keys[1], here: a.here });
                    all.push((a.miss, w, x, a.side));
                    games.len() as u32 - 1
                });
                up.push((g, a.up));
            } else if let Some(n) = self.by_key.get(&a.keys[0]) {
                self.nodes[*n as usize].as_mut().unwrap().up.push(a.up);
            } else {
                let st = self.gpu.miss_state(s, a.miss as usize);
                self.child(e, w, &st, x, r - 1, a.keys, a.up);
            }
        }
        for (u, _) in by_hand {
            self.play_by_hand(u);
        }
        if !games.is_empty() {
            let mut held = Vec::new();
            let turns = self.h.turns;
            let worlds = &self.worlds;
            self.gpu.send_games(s, &all, &|w| worlds.iter().find(|q| q.w == Some(w)).unwrap().e, &|e, s, seat, l| turns(e, s, seat, 1, l), &mut held)?;
            self.n.ones += games.len() as u64;
            self.slots[s] = Slot::Ones { games, held, up };
            self.flying.push_back(s);
        }
        Ok(())
    }

    fn ones_in(&mut self, s: usize, games: Vec<One>, held: Vec<bool>, up: Vec<(u32, Up)>) {
        let got: Vec<Option<(i32, i32)>> = self.gpu.games_back(s, games.len()).collect();
        let worths: Vec<f64> = games
            .iter()
            .zip(got.iter().zip(&held))
            .map(|(g, (b, held))| {
                let w = match b.filter(|b| *held && b.0 == b.1) {
                    Some((floor, _)) => Worth { v: (floor - g.here) as f64, floor: [floor - g.here, g.here - floor] },
                    None => {
                        self.n.ones_cpu += 1;
                        (self.h.last)(g.e, &self.gpu.miss_state(s, g.at as usize), g.x)
                    }
                };
                self.h.ones.put(g.key, w);
                self.h.ones.put(g.other, Worth { v: -w.v, floor: [w.floor[1], w.floor[0]] });
                w.v
            })
            .collect();
        for (g, u) in up {
            self.fill(u, worths[g as usize]);
        }
    }

    /// A pair of turns the GPU sent back.
    fn play_by_hand(&mut self, mut u: Up) {
        let q = self.nodes[u.node as usize].as_ref().unwrap();
        let (e, w, x, d) = (q.e, q.w, q.x, q.r - 1);
        let stay = q.on[u.side as usize][u.line as usize];
        let at = if u.side == 0 { [stay, u.at] } else { [u.at, stay] };
        let mut pair = [RawTurn::IDLE; 2];
        for z in 0..2 {
            pair[if z == 0 { x } else { 1 - x }] = RawTurn::unpack(self.gpu.codes(q.codes[z] as usize, q.len[z] as usize)[at[z] as usize]);
        }
        let mut s = self.gpu.node(u.node);
        let lead = |s: &State| s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0);
        let before = lead(&s);
        e.step(&mut s, &pair);
        u.g = (lead(&s) - before) as i16;
        if s.result.is_some() {
            return self.fill(u, 0.0);
        }
        let win = &self.worlds.iter().find(|q| q.w == Some(w)).unwrap().win;
        let look = win.look(&s, d);
        if let Some(v) = win.settled(&s, x, &look) {
            return self.fill(u, v as f64);
        }
        let keys = [win.key_of(&s, x, &look).0, win.key_of(&s, 1 - x, &look).0];
        if d > 1 {
            return self.child(e, w, &s, x, d, keys, u);
        }
        let v = match self.h.ones.get(keys[0]) {
            Some(k) => k.v,
            None => {
                self.n.ones_cpu += 1;
                let k = (self.h.last)(e, &s, x);
                self.h.ones.put(keys[0], k);
                self.h.ones.put(keys[1], Worth { v: -k.v, floor: [k.floor[1], k.floor[0]] });
                k.v
            }
        };
        self.fill(u, v);
    }
}

/// Runs `work` on every solve of the plan: each call goes on taking jobs until there are none
/// left, and asks for worths through its `Pause`.
pub fn run(p: &Plan, h: &Hooks, work: &(dyn Fn(&Pause) + Sync)) -> Result<Report, String> {
    let mills: Vec<LastOnly> = (0..p.threads.max(1)).map(|_| LastOnly).collect();
    let mut sum = Report::default();
    let all: Vec<Result<Report, String>> = std::thread::scope(|scope| {
        let all: Vec<_> = mills
            .into_iter()
            .map(|_| {
                scope.spawn(move || {
                    class_of_work(p.qos);
                    one(Mill::new(*p, h)?, work)
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    for r in all {
        sum.add(&r?);
    }
    Ok(sum)
}
struct LastOnly;

fn one(mut m: Mill, work: &(dyn Fn(&Pause) + Sync)) -> Result<Report, String> {
    let t0 = Instant::now();
    let out: RefCell<Vec<Ask>> = RefCell::new(Vec::new());
    let out = &out;
    let mut all: Vec<Coroutine<(), (), (), DefaultStack>> = Vec::new();
    let (mut going, mut dry) = (0usize, false);
    loop {
        // solves that have their answer go on, and new ones start
        loop {
            let which = match m.woken.pop() {
                Some(i) => i,
                None if !dry && all.len() < m.p.solves.max(1) && m.alive <= m.p.nodes => {
                    let which = all.len() as u32;
                    let stack = DefaultStack::new(m.p.stack).map_err(|e| e.to_string())?;
                    // SAFETY: the coroutines end, or are dropped, before what they borrow does
                    all.push(unsafe { Coroutine::with_stack_unchecked(stack, move |y: &Yielder<(), ()>, ()| work(&Pause { y, out, which })) });
                    going += 1;
                    which
                }
                None => break,
            };
            if let CoroutineResult::Return(()) = all[which as usize].resume(()) {
                going -= 1;
                dry = true;
            }
            for a in out.borrow_mut().drain(..) {
                m.root(a);
            }
        }
        while let Some(n) = m.ready.pop() {
            m.go_on(n);
        }
        if !m.woken.is_empty() {
            continue;
        }
        m.send()?;
        if m.flying.is_empty() {
            if going == 0 {
                break;
            }
            return Err(format!("{going} solves wait for nothing"));
        }
        m.take()?;
    }
    m.n.busy_ms = t0.elapsed().as_secs_f64() * 1e3 - m.n.wait_ms;
    Ok(m.n)
}

/// The lines of fire the GPU has on its table go this far across and down (a thin line of a
/// long solve is told apart by an aim that far off).
const SPAN: i32 = 72;

/// The number of this engine's world with the GPU, its window put there. None: the GPU cannot
/// hold it.
pub fn world(gpu: &mut LastGpu, all: &mut Windows, e: &'static Engine, win: &Window) -> Option<u32> {
    let l = win.laid();
    let speed = l.arms[0][3];
    // (more than one gun, or a shot no table knows: the CPU's)
    let guns = e.rules.attacks.iter().filter(|a| matches!(a.kind, AttackKind::Projectile { .. })).count();
    let rays = if l.arms[0][0] < 0 { None } else { Some(Rays::of(speed)?) };
    if guns > 1 {
        return None;
    }
    let w = gpu.world(e)?;
    let heal = e.rules.pickups.as_ref().and_then(|p| p.health).map_or(0, |p| p.amount);
    let g = GWin { seed: l.seed, arms: l.arms.map(|a| [a[1], a[2], a[3]]), at: l.arms.map(|a| a[0]), fuse: l.fuse, late: l.late, slam: l.slam, heal, lo: l.lo, hi: l.hi, walls: !l.around.is_empty() as i32, speed: if rays.is_some() { speed } else { 0 }, ..Default::default() };
    static LEGS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let legs: &[u8] = rays.map_or(&[], |_| LEGS.get_or_init(|| Rays::new(speed, SPAN).bytes()));
    gpu.put_window(all, w, g, &l.around, &l.reach, legs);
    Some(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onetick::{tests::{positions, turns}, Cache, Worth};
    use victris_gpu::lines::{Line, CPU, EVEN, HIT, MISS};

    /// Whole lines from real positions, cell by cell: the tick's gain, where it leads, both
    /// keys, and what the tables say. Needs a GPU: cargo test --features gpu
    #[test]
    fn the_gpu_plays_and_looks_up_a_line_as_the_cpu_does() {
        let mut gpu = LastGpu::open().unwrap();
        let (last, near) = (Cache::new(16), Cache::new(16));
        let masks = gpu.look_in(last.memory(), near.memory());
        let mut all: Vec<(&'static Engine, victris_engine::State)> = Vec::new();
        positions(|e, s| {
            let e = match all.last() {
                Some(l) if l.0.map.name == e.map.name => l.0,
                _ => Box::leak(Box::new(e.clone())),
            };
            all.push((e, *s));
        });
        let mut windows = Windows::default();
        let (mut cells, mut kinds, mut settled, mut found) = (0u64, [0u64; 5], 0u64, 0u64);
        for (turn, part) in all.chunks(40).enumerate() {
            let x = turn % 2;
            let d = [1, 2, 3, 7][turn / 2 % 4];
            let (mut codes, mut lines, mut lists) = (Vec::new(), Vec::new(), Vec::new());
            for (n, (e, s)) in part.iter().enumerate() {
                let win = Window::new(e);
                let w = world(&mut gpu, &mut windows, e, &win).expect("a map the GPU holds");
                let l = [turns(e, s, x), turns(e, s, 1 - x)];
                let at = l.each_ref().map(|l| {
                    let at = codes.len() as u32;
                    codes.extend(l.iter().map(|t| t.pack().unwrap()));
                    at
                });
                assert!(gpu.put_node(n as u32, e, s, w, x, d, at));
                for k in 0..4usize {
                    let theirs = k % 2 == 1;
                    let own = &l[theirs as usize];
                    lines.push(Line { node: n as u32, theirs, turn: (k * 7919 % own.len()) as u32, cells: l[!theirs as usize].len() as u32 });
                }
                lists.push(l);
            }
            gpu.put_codes(0, &codes);
            // (some of the answers are put in the tables between the two)
            for keys_only in [true, false] {
                let most = 1 << 20;
                let n = gpu.send_lines(0, &lines, masks, most, keys_only).unwrap();
                gpu.wait(0).unwrap();
                let (out, misses, of) = gpu.lines_back(0, n, most);
                let mut miss_of = vec![None; n as usize];
                misses.iter().enumerate().for_each(|(m, q)| miss_of[q.cell as usize] = Some(m));
                let mut first = 0;
                for (i, l) in lines.iter().enumerate() {
                    let (e, s) = &part[l.node as usize];
                    let win = Window::new(e);
                    let lead = |s: &victris_engine::State| s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0);
                    for k in 0..l.cells as usize {
                        let c = out[first + k];
                        assert_eq!(of[first + k], i as u32);
                        let (a, b) = if l.theirs { (k, l.turn as usize) } else { (l.turn as usize, k) };
                        let mut pair = [victris_engine::turn::RawTurn::IDLE; 2];
                        pair[x] = lists[l.node as usize][0][a];
                        pair[1 - x] = lists[l.node as usize][1][b];
                        let mut st = *s;
                        e.step(&mut st, &pair);
                        cells += 1;
                        kinds[c.what as usize] += 1;
                        if c.what == CPU {
                            continue;
                        }
                        let what = format!("{} {d} ticks, seat {x}, {:?} from {:?}", e.map.name, pair, s);
                        assert_eq!(c.g as i32, lead(&st) - lead(s), "{what}");
                        if st.result.is_some() {
                            assert_eq!((c.what, c.v), (EVEN, 0), "{what}");
                            continue;
                        }
                        let look = win.look(&st, d);
                        let want = win.settled(&st, x, &look);
                        let keys = [win.key_of(&st, x, &look).0, win.key_of(&st, 1 - x, &look).0];
                        if keys_only {
                            let m = miss_of[first + k].expect("a miss");
                            let q = &misses[m];
                            assert_eq!((c.what, [q.key(), q.other()]), (MISS, keys), "{what}");
                            assert_eq!(q.here, lead(&st));
                            assert_eq!(q.side, [x, 1 - x].map(|i| victris_gpu::last::side_key(&st, i)));
                            let mut to = gpu.miss_state(0, m);
                            (to.seed, to.rng) = (st.seed, st.rng);
                            assert!(victris_gpu::same_state(&to, &st), "{what}: {to:?} for {st:?}");
                            if keys[0] % 3 == 0 {
                                let t = if d == 1 { &last } else { &near };
                                t.put(keys[0], Worth { v: (keys[0] % 1000) as f64 / 7.0, floor: [-5, 9] });
                            }
                        } else if let Some(v) = want {
                            settled += 1;
                            assert_eq!((c.what, c.v as i64), (EVEN, v as i64), "{what}");
                        } else {
                            let t = if d == 1 { &last } else { &near };
                            match t.get(keys[0]) {
                                Some(w) => {
                                    found += 1;
                                    assert_eq!((c.what, f64::from_bits(c.v), c.floor), (HIT, w.v, [-5, 9]), "{what}");
                                }
                                None => assert_eq!(c.what, MISS, "{what}"),
                            }
                        }
                    }
                    first += l.cells as usize;
                }
            }
        }
        eprintln!("{} positions, {cells} pairs: {kinds:?} (found, whole, missing, the CPU's), {settled} settled, {found} found", all.len());
        assert!(kinds[CPU as usize] * 20 < cells && settled > 1000 && found > 1000);
    }
}
