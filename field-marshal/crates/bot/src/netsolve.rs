//! The live solve: the next one to five ticks as a game in which neither fighter sees the
//! other's turn, with the network judging the positions they end in.
//!
//! For a position the store does not have. It is solved a tick at a time, each time with more to
//! choose from, until the time is up; the deepest solve that finished is the answer:
//!   1 tick  the turns the network likes best, then every turn of both, shots ahead of the other
//!           included;
//!   2 ticks the turns the network likes best and those that did best a tick shallower, first
//!           a few of them, then more;
//!   3 ticks the same again;
//!   4 and 5 ticks where that leaves time (few turns to choose from, or most positions met before).
//! Inside, a position's turns are the `inner` ones the network likes best. Every such game is
//! solved for its true odds (`lp_game`), and only the pairs of turns its solution hangs on are
//! played: from the best guess of both, whatever does better against the other's mix is put in
//! until nothing does. A position met again is not read again.

use crate::storeplay::solver::lp_game;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::pvnet::{class_of, encode, turns_full, Inputs, Pass, PvNet};
use victris_engine::pvsearch::same_position;
use victris_engine::geom::DIR_VEC;
use victris_engine::rules::AttackKind;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};

/// A better answer that wins less than this (of -1 lost to 1 won) is not looked for.
pub(crate) const NEAR: f64 = 0.002;
/// Positions read together.
const TOGETHER: usize = 16;
const PARTS: usize = 64;

/// A map by `same_position`, which is a good hash already.
type ByPlace<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<AsItIs>>;
#[derive(Default)]
pub(crate) struct AsItIs(u64);
impl std::hash::Hasher for AsItIs {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        b.iter().for_each(|b| self.write_u64(*b as u64));
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(23) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}

/// How wide each solve is: ticks, turns of each fighter now, turns of each fighter inside.
pub const STAGES: [(u32, usize, usize); 15] = [
    (1, 16, 0), (1, 0, 0), (2, 8, 6), (2, 16, 8), (2, 24, 12), (3, 6, 5), (3, 8, 6), (3, 12, 8), (3, 16, 10), (3, 24, 12),
    (4, 12, 5), (4, 16, 6), (4, 24, 8), (5, 12, 4), (5, 16, 5),
];

pub struct Asked<'a> {
    /// the turns to choose from (those the store says are equally good); None: all
    pub among: Option<&'a [RawTurn]>,
    pub until: Instant,
    pub threads: usize,
    /// ticks at most
    pub most: u32,
}

#[derive(Clone, Debug)]
pub struct Solve {
    pub depth: u32,
    /// how many of each fighter's turns were weighed at the first tick
    pub wide: usize,
    /// for the fighter asked about, from -1 (loses) to 1 (wins)
    pub worth: f64,
    pub mix: Vec<(RawTurn, f32)>,
    /// each of its turns looked at, with its worth against the other's mix, best first
    pub rated: Vec<(RawTurn, f64)>,
    /// the same for the other fighter's turns, for that fighter
    pub theirs: Vec<(RawTurn, f32)>,
    pub their_rated: Vec<(RawTurn, f64)>,
    /// positions the network read
    pub reads: u64,
    pub secs: f64,
    /// seconds from the start at which this answer stood
    pub at: f64,
}

pub(crate) struct Kit<'a> {
    e: &'a Engine,
    net: &'a PvNet,
    /// the fighter asked about
    x: usize,
    corner: u8,
    until: Instant,
    stop: AtomicBool,
    reads: AtomicU64,
    ends: Vec<Mutex<ByPlace<u64, f32>>>,
    games: Vec<Mutex<ByPlace<(u64, u32, usize), f32>>>,
}

/// What one thread writes into.
pub(crate) struct Desk {
    x: Vec<[Inputs; 2]>,
    p: Vec<[Pass; 2]>,
    turns: Vec<RawTurn>,
}

impl Desk {
    pub(crate) fn new() -> Desk {
        Desk { x: (0..TOGETHER).map(|_| Default::default()).collect(), p: (0..TOGETHER).map(|_| Default::default()).collect(), turns: Vec::with_capacity(256) }
    }
}

/// The game `m` of `nr` by `nc` turns, of which `fill` works out the pairs asked for (false: time
/// is up). Gives its worth and both mixes over the turns that take part.
pub(crate) fn play(nr: usize, nc: usize, start: (Vec<usize>, Vec<usize>), near: f64, m: &mut [f64], mut fill: impl FnMut(&[(usize, usize)], &mut [f64]) -> bool) -> Option<(f64, Vec<(usize, f64)>, Vec<(usize, f64)>)> {
    let (mut rr, mut cc) = start;
    let mut want: Vec<(usize, usize)> = Vec::new();
    let mut done = (Vec::new(), Vec::new());
    loop {
        // every answer of the one to the turns the other may play
        want.clear();
        let has = |m: &[f64], i: usize, j: usize| !m[i * nc + j].is_nan();
        for i in rr.iter().filter(|i| !done.0.contains(*i)) {
            want.extend((0..nc).filter(|j| !has(m, *i, *j)).map(|j| (*i, j)));
        }
        for j in cc.iter().filter(|j| !done.1.contains(*j)) {
            want.extend((0..nr).filter(|i| !has(m, *i, *j) && !rr.contains(i)).map(|i| (i, *j)));
        }
        if !want.is_empty() && !fill(&want, m) {
            return None;
        }
        done = (rr.clone(), cc.clone());
        let small: Vec<f64> = rr.iter().flat_map(|i| cc.iter().map(|j| m[i * nc + j]).collect::<Vec<_>>()).collect();
        let (v, gx, gy) = lp_game(&small, rr.len(), cc.len());
        let (mut a, mut b) = ((None, v + near), (None, v - near));
        for i in 0..nr {
            let u: f64 = cc.iter().zip(&gy).map(|(j, w)| w * m[i * nc + j]).sum();
            if u > a.1 && !rr.contains(&i) {
                a = (Some(i), u);
            }
        }
        for j in 0..nc {
            let u: f64 = rr.iter().zip(&gx).map(|(i, w)| w * m[i * nc + j]).sum();
            if u < b.1 && !cc.contains(&j) {
                b = (Some(j), u);
            }
        }
        if a.0.is_none() && b.0.is_none() {
            let mix = |l: &[usize], g: &[f64]| l.iter().copied().zip(g.iter().copied()).filter(|k| k.1 > 1e-9).collect();
            return Some((v, mix(&rr, &gx), mix(&cc, &gy)));
        }
        rr.extend(a.0);
        cc.extend(b.0);
    }
}

impl<'a> Kit<'a> {
    pub(crate) fn new(e: &'a Engine, net: &'a PvNet, x: usize, until: Instant) -> Kit<'a> {
        let walls = (0..e.map.w * e.map.h).any(|i| e.map.is_wall([i % e.map.w, i / e.map.w]));
        Kit {
            e,
            net,
            x,
            corner: if walls { 2 } else { 0 },
            until,
            stop: AtomicBool::new(false),
            reads: AtomicU64::new(0),
            ends: (0..PARTS).map(|_| Default::default()).collect(),
            games: (0..PARTS).map(|_| Default::default()).collect(),
        }
    }

    pub(crate) fn late(&self) -> bool {
        if !self.stop.load(Relaxed) && Instant::now() >= self.until {
            self.stop.store(true, Relaxed);
        }
        self.stop.load(Relaxed)
    }

    /// Positions the network read.
    pub(crate) fn reads(&self) -> u64 {
        self.reads.load(Relaxed)
    }

    /// For the fighter asked about.
    pub(crate) fn over(&self, s: &State) -> Option<f64> {
        s.result.map(|r| r.winner.map_or(0.0, |w| if w as usize == self.x + 1 { 1.0 } else { -1.0 }))
    }

    pub(crate) fn after(&self, s: &State, a: RawTurn, b: RawTurn) -> State {
        let mut st = *s;
        let mut pair = [RawTurn::IDLE; 2];
        (pair[self.x], pair[1 - self.x]) = (a, b);
        self.e.step(&mut st, &pair);
        st
    }

    /// The network's judgement of these positions, for the fighter asked about.
    pub(crate) fn judge(&self, d: &mut Desk, all: &[State], out: &mut Vec<f64>) {
        out.clear();
        out.resize(all.len(), f64::NAN);
        let sign = if self.x == 0 { 1.0 } else { -1.0 };
        let mut wait: Vec<(usize, u64)> = Vec::with_capacity(TOGETHER);
        for i in 0..=all.len() {
            if let Some(s) = all.get(i) {
                if let Some(v) = self.over(s) {
                    out[i] = v;
                    continue;
                }
                let k = same_position(s);
                if let Some(v) = self.ends[k as usize % PARTS].lock().unwrap().get(&k) {
                    out[i] = sign * *v as f64;
                    continue;
                }
                for f in 0..2 {
                    encode(self.e, s, f, &mut d.x[wait.len()][f]);
                }
                wait.push((i, k));
                if wait.len() < TOGETHER {
                    continue;
                }
            }
            if wait.is_empty() {
                continue;
            }
            if self.net.h1 % 128 == 0 && self.net.h2 % 128 == 0 {
                let views: Vec<&[Inputs; 2]> = d.x[..wait.len()].iter().collect();
                self.net.hidden_many(&views, &mut d.p[..wait.len()]);
            } else {
                // (what reads many at once with AVX-512 is for those sizes only)
                d.x.iter().zip(&mut d.p).take(wait.len()).for_each(|(x, p)| self.net.hidden_two(x, p));
            }
            self.reads.fetch_add(wait.len() as u64, Relaxed);
            for ((i, k), p) in wait.drain(..).zip(&d.p) {
                let v0 = ((p[0].g - p[1].g) * 0.5).tanh();
                self.ends[k as usize % PARTS].lock().unwrap().insert(k, v0);
                out[i] = sign * v0 as f64;
            }
        }
    }

    /// Both fighters' turns at `s` with the network's number for each, the ones it likes best
    /// first: ours, theirs. `led`: with shots ahead of the other.
    pub(crate) fn lists(&self, d: &mut Desk, s: &State, led: bool) -> [Vec<(RawTurn, f32)>; 2] {
        [self.x, 1 - self.x].map(|f| {
            let mut all = std::mem::take(&mut d.turns);
            turns_full(self.e, s, f, &[None; 3], self.corner, &mut all);
            if led && all.len() > 1 {
                // each shot at the other also at the tiles it can step to
                let at = s.fighters[1 - f].pos;
                for t in all.clone() {
                    let AttackIn::Named { attack, target: TargetIn::Tile(p) } = t.attack else { continue };
                    if p != at || !matches!(self.e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }) {
                        continue;
                    }
                    all.extend(DIR_VEC.iter().map(|v| [at[0] + v[0], at[1] + v[1]]).filter(|q| !self.e.map.is_wall(*q) && *q != s.fighters[f].pos).map(|q| t.with_attack(attack, q)));
                }
            }
            let mut l: Vec<(RawTurn, f32)> = all.iter().map(|t| (*t, 0.0)).collect();
            if l.len() > 1 {
                let [x, _] = &mut d.x[0];
                let [p, _] = &mut d.p[0];
                encode(self.e, s, f, x);
                self.net.forward(x, p);
                let mut same = [0u16; 256];
                for t in &all {
                    same[class_of(t) & 255] += 1;
                }
                for (t, n) in l.iter_mut() {
                    let c = class_of(t);
                    *n = p.logits[c] - (same[c & 255].max(1) as f32).ln();
                }
                l.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
            d.turns = all;
            l
        })
    }

    /// The worth of `s` over `left` more ticks with `inner` turns each. None: time is up.
    fn worth(&self, d: &mut Desk, s: &State, left: u32, inner: usize) -> Option<f64> {
        if let Some(v) = self.over(s) {
            return Some(v);
        }
        let mut one = Vec::new();
        if left == 0 {
            self.judge(d, std::slice::from_ref(s), &mut one);
            return Some(one[0]);
        }
        let k = (same_position(s), left, inner);
        if let Some(v) = self.games[k.0 as usize % PARTS].lock().unwrap().get(&k) {
            return Some(*v as f64);
        }
        if self.late() {
            return None;
        }
        let [mut a, mut b] = self.lists(d, s, false);
        a.truncate(inner);
        b.truncate(inner);
        let (nr, nc) = (a.len(), b.len());
        let mut m = vec![f64::NAN; nr * nc];
        let mut ends: Vec<State> = Vec::new();
        let (v, _, _) = play(nr, nc, (vec![0], vec![0]), NEAR, &mut m, |want, m| {
            if left == 1 {
                ends.clear();
                ends.extend(want.iter().map(|(i, j)| self.after(s, a[*i].0, b[*j].0)));
                self.judge(d, &ends, &mut one);
                for ((i, j), v) in want.iter().zip(&one) {
                    m[i * nc + j] = *v;
                }
                return true;
            }
            for (i, j) in want {
                match self.worth(d, &self.after(s, a[*i].0, b[*j].0), left - 1, inner) {
                    Some(v) => m[i * nc + j] = v,
                    None => return false,
                }
            }
            true
        })?;
        self.games[k.0 as usize % PARTS].lock().unwrap().insert(k, v as f32);
        Some(v)
    }

    /// The first tick, its pairs shared out among the threads.
    #[allow(clippy::type_complexity)]
    fn first(&self, desks: &mut [Desk], s: &State, a: &[RawTurn], b: &[RawTurn], start: (Vec<usize>, Vec<usize>), left: u32, inner: usize) -> Option<(f64, Vec<(usize, f64)>, Vec<(usize, f64)>, Vec<f64>)> {
        let (nr, nc) = (a.len(), b.len());
        let mut m = vec![f64::NAN; nr * nc];
        let got = play(nr, nc, start, NEAR, &mut m, |want, m| {
            let next = AtomicUsize::new(0);
            let take = if left == 1 { TOGETHER } else { 1 };
            let done: Mutex<Vec<(usize, Vec<f64>)>> = Mutex::new(Vec::new());
            let work = |d: &mut Desk| {
                let (mut ends, mut v) = (Vec::new(), Vec::new());
                loop {
                    let at = next.fetch_add(take, Relaxed);
                    if at >= want.len() || self.late() {
                        break;
                    }
                    ends.clear();
                    ends.extend(want[at..want.len().min(at + take)].iter().map(|(i, j)| self.after(s, a[*i], b[*j])));
                    if left == 1 {
                        self.judge(d, &ends, &mut v);
                    } else {
                        v.clear();
                        match self.worth(d, &ends[0], left - 1, inner) {
                            Some(w) => v.push(w),
                            None => break,
                        }
                    }
                    done.lock().unwrap().push((at, v.clone()));
                }
            };
            let (one, more) = desks.split_first_mut().unwrap();
            if want.len() <= take || more.is_empty() {
                work(one);
            } else {
                std::thread::scope(|sc| {
                    for d in more.iter_mut() {
                        sc.spawn(|| work(d));
                    }
                    work(one);
                });
            }
            let done = done.into_inner().unwrap();
            for (at, v) in &done {
                for (n, v) in v.iter().enumerate() {
                    m[want[at + n].0 * nc + want[at + n].1] = *v;
                }
            }
            done.iter().map(|d| d.1.len()).sum::<usize>() == want.len()
        })?;
        Some((got.0, got.1, got.2, m))
    }
}

/// The worth of `s` for fighter `x` over `left` ticks with `inner` turns each, on this thread.
pub fn worth_of(e: &Engine, net: &PvNet, s: &State, x: usize, ask: &Asked, left: u32, inner: usize) -> Option<f64> {
    Kit::new(e, net, x, ask.until).worth(&mut Desk::new(), s, left, inner)
}

/// Solves `s` for fighter `x` until `ask.until`. None: not even one tick was solved in time.
pub fn solve(e: &Engine, net: &PvNet, s: &State, x: usize, ask: &Asked) -> Option<Solve> {
    solve_by(e, net, s, x, ask, &STAGES, |_| ())
}

/// `solve` by these stages, telling each one's answer as it stands.
pub fn solve_by(e: &Engine, net: &PvNet, s: &State, x: usize, ask: &Asked, stages: &[(u32, usize, usize)], mut told: impl FnMut(&Solve)) -> Option<Solve> {
    let t0 = Instant::now();
    let k = Kit::new(e, net, x, ask.until);
    let mut desks: Vec<Desk> = (0..ask.threads.max(1)).map(|_| Desk::new()).collect();
    let [mut ours, theirs] = k.lists(&mut desks[0], s, true);
    if let Some(among) = ask.among.filter(|l| !l.is_empty()) {
        ours.retain(|t| among.contains(&t.0));
        // (the store's lists name every aim that differs; one of a kind stands for the rest)
        let mut kinds: Vec<usize> = ours.iter().map(|o| class_of(&o.0)).collect();
        for t in among {
            if !kinds.contains(&class_of(t)) {
                kinds.push(class_of(t));
                ours.push((*t, f32::MIN));
            }
        }
    }
    let mut best: Option<Solve> = None;
    // every turn's worth against the other's mix in the last solve, best first: ours, theirs
    let mut rank: [Vec<(RawTurn, f64)>; 2] = Default::default();
    for (depth, wide, inner) in stages.iter().copied().filter(|g| g.0 <= ask.most) {
        // half by what the last solve found, the rest by what the network likes
        let pick = |liked: &[(RawTurn, f32)], rank: &[(RawTurn, f64)]| -> Vec<RawTurn> {
            if wide == 0 || liked.len() <= wide {
                return liked.iter().map(|t| t.0).collect();
            }
            let mut l: Vec<RawTurn> = rank.iter().take(wide.div_ceil(2)).map(|r| r.0).collect();
            for t in liked.iter().map(|t| t.0).chain(rank.iter().map(|r| r.0)) {
                if l.len() < wide && !l.contains(&t) {
                    l.push(t);
                }
            }
            l
        };
        let (a, b) = (pick(&ours, &rank[0]), pick(&theirs, &rank[1]));
        let start = |l: &[RawTurn], r: &[(RawTurn, f64)]| vec![r.first().and_then(|t| l.iter().position(|o| *o == t.0)).unwrap_or(0)];
        let Some((worth, xs, ys, m)) = k.first(&mut desks, s, &a, &b, (start(&a, &rank[0]), start(&b, &rank[1])), depth, inner) else { break };
        let nc = b.len();
        let mut ra: Vec<(RawTurn, f64)> = a.iter().enumerate().map(|(i, t)| (*t, ys.iter().map(|(j, w)| w * m[i * nc + j]).sum())).collect();
        let mut rb: Vec<(RawTurn, f64)> = b.iter().enumerate().map(|(j, t)| (*t, -xs.iter().map(|(i, w)| w * m[i * nc + j]).sum::<f64>())).collect();
        ra.sort_by(|p, q| q.1.total_cmp(&p.1));
        rb.sort_by(|p, q| q.1.total_cmp(&p.1));
        let sorted = |l: &[(usize, f64)], t: &[RawTurn]| {
            let mut mix: Vec<(RawTurn, f32)> = l.iter().map(|(i, w)| (t[*i], *w as f32)).collect();
            mix.sort_by(|p, q| q.1.total_cmp(&p.1));
            mix
        };
        let (mix, against) = (sorted(&xs, &a), sorted(&ys, &b));
        let at = t0.elapsed().as_secs_f64();
        let done = a.len() >= ours.len() && b.len() >= theirs.len() && ours.len() * theirs.len() == 1;
        let got = Solve { depth, wide: a.len(), worth, mix, rated: ra.clone(), theirs: against, their_rated: rb.clone(), reads: k.reads.load(Relaxed), secs: at, at };
        told(&got);
        best = Some(got);
        rank = [ra, rb];
        if done && depth == 1 && ours.len() == 1 {
            // nothing to choose
            break;
        }
    }
    best.map(|b| Solve { secs: t0.elapsed().as_secs_f64(), reads: k.reads.load(Relaxed), ..b })
}
