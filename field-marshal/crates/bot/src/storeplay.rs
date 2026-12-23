//! Playing from the store: "what is the best move for this position? x. play x".
//!
//! On a tick with the opponent in sight and near:
//! 1. the position's fingerprint (`Window::key`) is looked up in the stores, deepest first; a
//!    stored answer is played (a mix of turns is drawn by its odds);
//! 2. a position the store does not have (a miss) goes, by `store_miss`, to the learned search
//!    ("net") or is solved here and now by the solver that fills the store ("solve"), as deep as
//!    `store_solve_ms` allows and never deeper than `store_depth`. A solve that does not finish
//!    even `store_least` ticks leaves the tick to the learned search. What was solved is added to
//!    the bot's own store file (`store_own`), so it is met only once;
//! 3. every miss is written to `store_misses`, for the night's fill.
//!
//! What a stored answer says is the best play over the next few ticks, counted in hp. Where
//! neither fighter can hit the other in that time (`Look::act`) every turn is as good as any
//! other and the stored one is just the first of them: those ticks are the learned search's
//! ("quiet"). `store_ties` "net" goes one step further: whenever the learned search's own turn
//! is exactly as good over those ticks as the stored answer, it is played. `store_ties` "any" is
//! the solver by itself: the network has no say with the opponent in sight, quiet or not, and of
//! turns that are equally good any is played, each as likely as the next.
//!
//! With the opponent out of sight there is no position to look up (its tile and timers are part
//! of the fingerprint): those ticks stay with whatever the playbook does when it sees nobody.

use crate::family::FamilyBook;
use crate::idlemask::{cost, count, nothing};
use crate::laidon::{GivesBook, Laid};
use crate::policy::Playbook;
use crate::store::Store;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, RwLock};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// The solver of `src/bin/grow3.rs`, as it is there (see `build.rs`).
#[allow(dead_code, unused_imports, unused_variables, clippy::all)]
pub mod solver {
    include!(concat!(env!("OUT_DIR"), "/grow3_solver.rs"));
    use crate::worked::{spot, Record, Said, Saver};

    /// What the solves of one process share: per map its rules, for all maps the tables.
    struct Kit {
        e: &'static Engine,
        win: Window<'static>,
        rules: OneTick<'static>,
    }
    struct Tables {
        games: Cache,
        worths: Cache,
        bounds: Cache,
    }

    fn kit(e: &Engine) -> &'static Kit {
        static ALL: std::sync::Mutex<Vec<&'static Kit>> = std::sync::Mutex::new(Vec::new());
        let e = kept_engine(e);
        let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(k) = all.iter().find(|k| std::ptr::eq(k.e, e)) {
            return k;
        }
        let k: &'static Kit = Box::leak(Box::new(Kit { e, win: Window::new(e), rules: OneTick::new(e) }));
        all.push(k);
        k
    }

    /// This map's rules, kept for as long as the process runs.
    pub fn lasting(e: &Engine) -> &'static Engine {
        kit(e).e
    }

    fn tables() -> &'static Tables {
        static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
        // 32 bytes an entry; VICTRIS_STORE_BITS=22: 1 << 22 one-tick games, half as many of the others
        T.get_or_init(|| {
            let bits = std::env::var("VICTRIS_STORE_BITS").ok().and_then(|v| v.parse().ok()).unwrap_or(21u32).clamp(10, 26);
            // (a bot lives beside others: with these a game takes 0.5 GB, not 1.9, and the solver gets as deep)
            WHYS_KEPT.store(60_000, std::sync::atomic::Ordering::Relaxed);
            LESS.store(3, std::sync::atomic::Ordering::Relaxed);
            Tables { games: Cache::new(bits), worths: Cache::new(bits - 1), bounds: Cache::new(bits - 1) }
        })
    }

    /// What the first solve on a map would have to make first.
    pub fn warm(e: &Engine) {
        kit(e);
        tables();
    }

    /// The fingerprint, and whether either fighter can hit the other within the `d` ticks.
    pub fn look(e: &Engine, s: &State, x: usize, d: u32) -> (u128, Sym, bool) {
        let k = kit(e);
        let look = k.win.look(s, d);
        let (key, sym) = k.win.key_of(s, x, &look);
        (key, sym, look.act())
    }

    /// The game of this one tick with the network's judgement of where each pair of turns leads
    /// as its worth (-1 lost to 1 won): solved with its true odds over every turn of both. Only
    /// the pairs the solution hangs on are played: from one turn a side, whatever does better
    /// against the other's mix is put in until nothing does.
    pub fn net_end(e: &Engine, net: &victris_engine::pvnet::PvNet, s: &State, x: usize) -> (f64, Vec<(RawTurn, f32)>) {
        let list = |seat: usize| {
            let mut out = Vec::with_capacity(256);
            turns(e, s, seat, 3, &mut out);
            // frost too, which a solve of three ticks has no use for
            let mut all = Vec::with_capacity(256);
            turns_full(e, s, seat, &[None; 3], 2, &mut all);
            for t in all {
                if !out.contains(&t) {
                    out.push(t);
                }
            }
            out
        };
        let (ours, theirs) = (list(x), list(1 - x));
        let (nr, nc) = (ours.len(), theirs.len());
        let mut cell = vec![f64::NAN; nr * nc];
        let mut at = |i: usize, j: usize| {
            if cell[i * nc + j].is_nan() {
                let mut st = *s;
                let mut pair = [RawTurn::IDLE; 2];
                (pair[x], pair[1 - x]) = (ours[i], theirs[j]);
                e.step(&mut st, &pair);
                let v = match st.result {
                    Some(r) => r.winner.map_or(0.0, |w| if w as usize == x + 1 { 1.0 } else { -1.0 }),
                    None => net.eval(e, &st).v0 as f64 * if x == 0 { 1.0 } else { -1.0 },
                };
                cell[i * nc + j] = v;
            }
            cell[i * nc + j]
        };
        let (mut rr, mut cc) = (vec![0usize], vec![0usize]);
        loop {
            let mut m = Vec::with_capacity(rr.len() * cc.len());
            for i in &rr {
                for j in &cc {
                    m.push(at(*i, *j));
                }
            }
            let (v, gx, gy) = lp_game(&m, rr.len(), cc.len());
            let mut best = [(None, v + 1e-6), (None, -v + 1e-6)];
            for i in 0..nr {
                let u: f64 = cc.iter().zip(&gy).filter(|k| *k.1 > 1e-12).map(|(j, w)| w * at(i, *j)).sum();
                if u > best[0].1 && !rr.contains(&i) {
                    best[0] = (Some(i), u);
                }
            }
            for j in 0..nc {
                let u: f64 = rr.iter().zip(&gx).filter(|k| *k.1 > 1e-12).map(|(i, w)| -w * at(*i, j)).sum();
                if u > best[1].1 && !cc.contains(&j) {
                    best[1] = (Some(j), u);
                }
            }
            if best[0].0.is_none() && best[1].0.is_none() {
                return (v, rr.iter().zip(&gx).filter(|k| *k.1 > 1e-9).map(|k| (ours[*k.0], *k.1 as f32)).collect());
            }
            rr.extend(best[0].0);
            cc.extend(best[1].0);
        }
    }

    /// The most fighter `x` could have won in hp lead over the next `theirs.len()` ticks had it
    /// known that the other would send `theirs`: every turn of the solver's lists is played.
    pub fn best_known(e: &Engine, s: &State, x: usize, theirs: &[RawTurn]) -> i32 {
        let win = &kit(e).win;
        let mut best = i32::MIN;
        let mut now = vec![*s];
        for (n, t) in theirs.iter().enumerate() {
            let left = (theirs.len() - n) as u32;
            // where the fighters stand and all that can still matter around them -> the best lead
            let mut next: HashMap<(u128, [i32; 4], P, P), State> = HashMap::new();
            let mut ours = Vec::with_capacity(256);
            for s in &now {
                ours.clear();
                turns(e, s, x, left, &mut ours);
                ours.push(RawTurn::IDLE);
                for m in &ours {
                    let mut st = *s;
                    let mut pair = [RawTurn::IDLE; 2];
                    (pair[x], pair[1 - x]) = (*m, *t);
                    e.step(&mut st, &pair);
                    if left == 1 || st.result.is_some() {
                        best = best.max(lead(&st, x));
                        continue;
                    }
                    let (key, sym) = win.key_of(&st, x, &win.look(&st, left - 1));
                    let at = (key, sym.0, st.fighters[0].pos, st.fighters[1].pos);
                    next.entry(at).and_modify(|o| if lead(&st, x) > lead(o, x) { *o = st }).or_insert(st);
                }
            }
            now = next.into_values().collect();
        }
        best - lead(s, x)
    }

    /// One position being solved, or whose answer is being compared with other turns.
    pub struct Live {
        c: Ctx<'static>,
        s: State,
        comparing: bool,
        /// where what it settles goes (`save_to`)
        saver: Option<Saver>,
    }

    impl Drop for Live {
        fn drop(&mut self) {
            self.hand_over();
        }
    }

    /// Whether the record's answer is that of `s` (see `worked`), and then which fighter is its first.
    pub fn fits(e: &Engine, s: &State, w: &Record) -> Option<usize> {
        let (k, r) = (kit(e), w.ticks as u32);
        let of = |s: &State| {
            let look = k.win.look(s, r);
            [0, 1].map(|f| k.win.key_of(s, f, &look)).into_iter().enumerate().find(|(_, q)| q.0 == w.key).map(|(f, q)| (f, q.1))
        };
        if let Some((first, _)) = of(s) {
            return Some(first);
        }
        let n = s.n_projectiles as usize;
        // all shots left out, or one
        (0..=if n > 1 { n } else { 0 }).filter(|_| n > 0).find_map(|i| {
            let mut t = *s;
            if i == 0 {
                t.n_projectiles = 0;
            } else {
                t.projectiles[i - 1..n].rotate_left(1);
                t.n_projectiles -= 1;
            }
            let (first, sym) = of(&t)?;
            let left = |j: usize| i == 0 || j == i - 1;
            let crosses = s.projectiles().iter().enumerate().filter(|(j, _)| left(*j)).any(|(_, p)| {
                let (whose, you) = (p.owner as usize, 1 - p.owner as usize);
                let (l, from) = (&w.tiles[whose ^ first], s.fighters[you].pos);
                let mut on = false;
                k.win.flight(p, r as i32, |n, t| on |= l.binary_search(&spot(n as usize, sym.v([t[0] - from[0], t[1] - from[1]]))).is_ok());
                on
            });
            // more in the air against the one held down can end the game sooner, and with it what the other would still have got from a pad
            let held: &[usize] = match w.said {
                Said::Worth | Said::Gives => &[0, 1],
                Said::First | Said::FloorFirst => &[0],
                Said::Second | Said::FloorSecond => &[1],
            };
            let sooner = held.iter().map(|z| first ^ z).any(|a| s.fighters[a].hp <= harm(k.e, s, 1 - a, r).1 && pads_near(k.e, s, 1 - a, r, PadKind::Health) > 0);
            (!crosses && !sooner).then_some(first)
        })
    }

    /// The worth of `s` over `r` ticks to fighter `x`, solved afresh within `secs`; what is settled on the way goes to `to`.
    pub fn afresh(e: &Engine, s: &State, x: usize, r: u32, secs: f64, to: &Option<Saver>) -> Option<f64> {
        Live::new(e, s, x, secs, None, false).save_to(to).worth(r)
    }

    /// Whether fighter `x` can guarantee more than `v` over `r` ticks when the other answers knowing its turns, found afresh.
    pub fn guarantees(e: &Engine, s: &State, x: usize, r: u32, v: i32, secs: f64) -> Option<bool> {
        let mut l = Live::new(e, s, x, secs, None, false);
        l.c.depth = r;
        let w = floor_by_itself(&mut l.c, s, r, x, v);
        (!l.c.stop).then_some(w > v)
    }

    /// `m` as it is kept (`worked`). None: a turn that has no place in a record.
    fn record(k: &Kit, m: &Settled) -> Option<Record> {
        let (w, s) = (k.e.map.w, &m.s);
        let look = k.win.look(s, m.r as u32);
        let keys = [0, 1].map(|f| k.win.key_of(s, f, &look));
        let first = (keys[1].0 < keys[0].0) as usize;
        let (key, sym) = keys[first];
        let mut tiles: [Vec<u16>; 2] = [0, 1].map(|z| {
            // (they are on the way of the other)
            let from = s.fighters[first ^ z ^ 1].pos;
            let place = |n: i32| sym.v([n % w - from[0], n / w - from[1]]);
            m.tiles[first ^ z].iter().map(|t| spot((t >> 9) as usize, place((t & 511) as i32))).collect()
        });
        tiles.iter_mut().for_each(|t| t.sort_unstable());
        let mut mix: [Vec<(u32, f32)>; 2] = Default::default();
        for z in 0..2 {
            for (t, p) in &m.mix[first ^ z] {
                mix[z].push((store::pack(t, s.fighters[first ^ z].pos, sym)?, *p));
            }
            mix[z].sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            mix[z].truncate(255);
        }
        let a_first = m.a as usize == first;
        let (said, v) = match (m.kind, a_first) {
            (Kind::Worth, _) => (Said::Worth, if a_first { m.v } else { -m.v }),
            (Kind::AtMost, true) => (Said::First, m.v),
            (Kind::AtMost, false) => (Said::Second, m.v),
            (Kind::Floor, true) => (Said::FloorFirst, m.v),
            (Kind::Floor, false) => (Said::FloorSecond, m.v),
        };
        // (a limit never gets lower by the rounding)
        let v = if said != Said::Worth && ((v as f32) as f64) < v { (v as f32).next_up() } else { v as f32 };
        let other = if said == Said::Worth { (keys[1 - first].0, k.win.gist(s, m.r as u32).unwrap_or(0)) } else { (0, 0) };
        Some(Record { key, ticks: m.r, said, v, mix, tiles, other })
    }

    /// `Live::judge` for one fighter.
    #[derive(Default, Clone, Debug)]
    pub struct Judged {
        /// for each turn asked about, whether it stands
        pub open: Vec<bool>,
        /// and whether it does by itself, not only as an answer to a turn of the other
        pub alone: Vec<bool>,
        /// turns that were not asked about and belong to them
        pub more: Vec<RawTurn>,
        /// of those standing: how many hold against whatever the other plays, and how many are
        /// there only as the answer to a turn of the other
        pub sure: usize,
        pub answers: Vec<RawTurn>,
        /// (of the first) the time the two parts took
        pub secs: [f64; 2],
    }

    impl Judged {
        /// The turns not to be played: those asked about (`list`) that are ruled out, and those there only as the answer to a
        /// turn of the other.
        pub fn out(&self, list: &[RawTurn]) -> Vec<RawTurn> {
            let ruled = list.iter().zip(&self.open).filter(|(_, o)| !**o).map(|(t, _)| t);
            ruled.chain(&self.answers).copied().collect()
        }

        /// Lets `t` stand as the answer to a turn of the other.
        fn join(&mut self, list: &[RawTurn], t: RawTurn) {
            let new = match list.iter().position(|q| *q == t) {
                Some(k) => !std::mem::replace(&mut self.open[k], true),
                None => {
                    let new = !self.more.contains(&t);
                    if new {
                        self.more.push(t);
                    }
                    new
                }
            };
            if new {
                self.answers.push(t);
            }
        }
    }

    pub struct Solved {
        pub depth: u32,
        pub worth: f64,
        pub mix: Vec<(RawTurn, f32)>,
        /// the worth over 1, 2, .. `depth` ticks
        pub worths: Vec<f64>,
    }

    impl Live {
        /// `budget` in seconds, from now.
        pub fn new(e: &Engine, s: &State, x: usize, budget: f64, shelf: Option<&'static std::sync::RwLock<Store>>, keep: bool) -> Live {
            let k = kit(e);
            let t = tables();
            let c = Ctx {
                e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false,
                pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 1_500_000, stop: false,
                keep: keep.then(Vec::new), keep_min: 2, keep_states: false, met: None, shelf, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None,
                last: Some(Last { rules: &k.rules, games: &t.games }), kill: Default::default(), near: Some(Near { worths: &t.worths, bounds: &t.bounds }), depth: 0,
            };
            Live { c, s: *s, comparing: false, saver: None }
        }

        /// Positions with at least this many ticks to go are kept (as built: 3), in all solves of the process.
        pub fn keep_from(ticks: u32) {
            MET_LEAST.store(ticks.max(2), std::sync::atomic::Ordering::Relaxed);
        }

        /// All it settles from now on goes to `to`: what it has whenever it turns to another position, and the rest when it is dropped.
        pub fn save_to(mut self, to: &Option<Saver>) -> Live {
            self.c.met = to.as_ref().map(|_| Vec::new());
            self.saver = to.clone();
            self
        }

        fn hand_over(&mut self) {
            if let (Some(to), Some(met)) = (&self.saver, self.c.met.as_mut().filter(|m| !m.is_empty())) {
                let (met, e) = (std::mem::take(met), self.c.e);
                to.take(met.len(), Box::new(move |put| met.iter().for_each(|m| if let Some(r) = record(kit(e), m) { put(r, &m.s) })));
            }
        }

        /// Solves one tick deeper at a time up to `max`; the deepest answer finished in time.
        pub fn solve(&mut self, max: u32) -> Option<Solved> {
            let (mut best, mut worths) = (None, Vec::new());
            for d in 1..=max {
                self.c.depth = d;
                let worth = value(&mut self.c, &self.s, d);
                if self.c.stop {
                    break;
                }
                let Some(mix) = self.c.memo.get(&key(&self.s, d)).map(|n| n.xs.clone()).filter(|m| !m.is_empty()) else { break };
                worths.push(worth);
                best = Some(Solved { depth: d, worth, mix, worths: worths.clone() });
            }
            best
        }

        /// `budget` seconds more, from now, also after its time ran out: what was solved stays.
        pub fn go_on(&mut self, budget: f64) {
            (self.c.stop, self.c.t0, self.c.budget) = (false, Instant::now(), budget);
        }

        /// Is `t` for certain worth `need` over `d` ticks, whatever the other does? None: not
        /// settled in time.
        /// (Its time is counted from the first such question.)
        pub fn holds_turn(&mut self, t: RawTurn, d: u32, need: f64) -> Option<bool> {
            if !std::mem::replace(&mut self.comparing, true) {
                (self.c.stop, self.c.t0) = (false, Instant::now());
            }
            let (c, s) = (&mut self.c, &self.s);
            c.depth = d + 1;
            let mut theirs = Vec::with_capacity(256);
            turns(c.e, s, 1 - c.x, d, &mut theirs);
            // the turns that hurt at once first: most turns that fail fail against those
            let mut met: Vec<(i32, State)> = theirs
                .iter()
                .map(|o| {
                    let st = step(c, s, t, *o);
                    (crate::endworth::gain(c.e, s, &st, d, c.x), st)
                })
                .collect();
            met.sort_by_key(|m| m.0);
            for (g, st) in &met {
                // the least it is sure of there is far cheaper to find than its worth
                let want = need - *g as f64;
                let low = (want - 1e-6).ceil() as i32;
                if pure(c, c.x, st, d - 1, low - 1, low) >= low && !c.stop {
                    continue;
                }
                let v = value(c, st, d - 1);
                if c.stop {
                    return None;
                }
                if (*g as f64) + v < need {
                    return Some(false);
                }
            }
            Some(true)
        }

        /// One of all the turns for certain worth `need` over `d` ticks, each as likely as the next, and how many were asked
        /// about to find it; `u`: a number in 0..1 for each place in the list, `but`: turns to leave out. None: there is none, or not
        /// settled in time.
        pub fn any_of(&mut self, d: u32, need: f64, u: impl Fn(usize) -> f64, but: impl Fn(&RawTurn) -> bool) -> Option<(RawTurn, usize)> {
            let mut ours = Vec::with_capacity(256);
            turns(self.c.e, &self.s, self.c.x, d, &mut ours);
            if !ours.contains(&RawTurn::IDLE) {
                ours.push(RawTurn::IDLE);
            }
            // (the first in a shuffled list that holds is any of those that hold)
            let mut by: Vec<(f64, RawTurn)> = ours.into_iter().enumerate().map(|(n, t)| (u(n), t)).filter(|t| !but(&t.1)).collect();
            by.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (n, (_, t)) in by.iter().enumerate() {
                if self.holds_turn(*t, d, need)? {
                    return Some((*t, n + 1));
                }
            }
            None
        }

        /// Does fighter `seat`'s turn `t` make sure of the worth over `d` ticks by itself, whatever
        /// the other plays (`v`: the worth to the one this was made for)? None: not settled in time.
        pub fn makes_sure(&mut self, seat: usize, t: RawTurn, d: u32, v: f64) -> Option<bool> {
            let (c, s) = (&mut self.c, self.s);
            c.depth = d;
            let need = if seat == c.x { v } else { -v } - SAME;
            let mut theirs = Vec::with_capacity(256);
            turns(c.e, &s, 1 - seat, d, &mut theirs);
            let mut met: Vec<(i32, State)> = theirs
                .iter()
                .map(|o| {
                    let st = if seat == c.x { step(c, &s, t, *o) } else { step(c, &s, *o, t) };
                    (crate::endworth::gain(c.e, &s, &st, d, seat), st)
                })
                .collect();
            // the replies that hurt at once first: most turns that fail fail against those
            met.sort_by_key(|m| m.0);
            for (g, st) in &met {
                let want = need - *g as f64;
                if d == 1 {
                    if want > 0.0 {
                        return Some(false);
                    }
                    continue;
                }
                let low = (want - 1e-6).ceil() as i32;
                if pure(c, seat, st, d - 1, low - 1, low) >= low && !c.stop {
                    continue;
                }
                let u = value(c, st, d - 1);
                if c.stop {
                    return None;
                }
                if (if seat == c.x { u } else { -u }) < want {
                    return Some(false);
                }
            }
            Some(true)
        }

        /// The best mixes of both over `d` ticks (ours first), after `worth(d)`.
        pub fn best(&self, d: u32) -> Option<[Vec<(RawTurn, f32)>; 2]> {
            let n = self.c.memo.get(&key(&self.s, d))?;
            (!n.xs.is_empty() && !n.ys.is_empty()).then(|| [n.xs.clone(), n.ys.clone()])
        }

        /// What each of `turns` of side `z` (0: the one this was made for) leaves at the end of the `d` ticks beside the hp
        /// (`end_worth`), to that side, against the other's best mix over them; after `worth(d)`.
        pub fn ends(&self, d: u32, z: usize, turns: &[RawTurn]) -> Option<Vec<f64>> {
            let mix = &self.best(d)?[1 - z];
            let all: f64 = mix.iter().map(|m| m.1 as f64).sum();
            let me = if z == 0 { self.c.x } else { 1 - self.c.x };
            let of = |t: &RawTurn| {
                mix.iter()
                    .map(|(o, w)| {
                        let mut st = self.s;
                        self.c.e.step(&mut st, &if me == 0 { [*t, *o] } else { [*o, *t] });
                        *w as f64 / all * crate::end_worth::end_worth(self.c.e, &st, me, d as i32 - 1).sum()
                    })
                    .sum()
            };
            Some(turns.iter().map(of).collect())
        }

        /// What `t` gives up over `d` ticks against best play (after `solve` to `d`, its worth `v`).
        pub fn gives_up(&mut self, d: u32, t: RawTurn, v: f64) -> Option<f64> {
            self.c.depth = d;
            gives_up(&mut self.c, &self.s, d, t, v)
        }

        /// The same solver on another position of the same game, seen by the same fighter: what was
        /// found so far stays.
        pub fn turn_to(&mut self, s: &State) {
            self.hand_over();
            self.s = *s;
            self.comparing = false;
        }

        /// The worth over `d` ticks, with the best mixes of both kept for `judge`.
        pub fn worth(&mut self, d: u32) -> Option<f64> {
            let k = key(&self.s, d);
            // (met on the way to another position: only its worth was kept)
            if self.c.memo.get(&k).is_some_and(|n| n.xs.is_empty() || n.ys.is_empty()) {
                self.c.memo.remove(&k);
            }
            self.c.depth = d;
            let v = value(&mut self.c, &self.s, d);
            (!self.c.stop).then_some(v)
        }

        /// For both fighters (ours first) which of the turns `lists` are as good over `d` ticks as
        /// the best, or give up no more than `margin` hp against the other's best mix (`v`: the
        /// worth, from `worth(d)`; `d` is 3 or more). With them, turns worth looking at that are not in the
        /// lists: those of the best mixes, and the answers that make a turn left standing cost
        /// more than the margin after all. None: not finished in time.
        /// `before`: the word on the same turns over a tick less. What it ruled out stays out and
        /// the answers it found stay, so that only the turns left are asked about.
        /// With `ahead` a turn may give up as much more as the bursts can do that land after the `d`
        /// ticks: those in the air, and its own when it throws one. What they bring is not in the worth.
        /// `more`: for each turn of the lists the hp it may give up on top of the margin (none: empty).
        pub fn judge(&mut self, d: u32, v: f64, lists: [&[RawTurn]; 2], margin: f64, more: [&[f64]; 2], ahead: bool, before: Option<&[Judged; 2]>) -> Option<[Judged; 2]> {
            let late_hp = if ahead { landing(&self.s, d) } else { 0 };
            let (c, s) = (&mut self.c, self.s);
            c.depth = d;
            let node = c.memo.get(&key(&s, d))?;
            let played = [node.xs.clone(), node.ys.clone()];
            // the turns of the solver's own list, those asked about and those of the best mixes
            let mut side = [listed(c.e, &s, c.x, d), listed(c.e, &s, 1 - c.x, d)];
            let own = [side[0].turns.len(), side[1].turns.len()];
            let mut at: [Vec<usize>; 2] = Default::default();
            for z in 0..2 {
                let mut all: Vec<RawTurn> = Vec::new();
                for t in lists[z].iter().chain(played[z].iter().map(|m| &m.0)) {
                    let i = side[z].find(t).or_else(|| all.iter().position(|q| q == t).map(|i| own[z] + i)).unwrap_or_else(|| {
                        all.push(*t);
                        own[z] + all.len() - 1
                    });
                    at[z].push(i);
                }
                if !all.is_empty() {
                    side[z] = std::rc::Rc::new(Listed::new(c.e, side[z].turns.iter().copied().chain(all).collect()));
                }
            }
            let turns = [&side[0].turns[..], &side[1].turns[..]];
            let mut kids = Kids::new(c, &s, side.clone(), d);
            let late = |c: &Ctx| c.stop || c.t0.elapsed().as_secs_f64() > c.budget;
            let mut out: [Judged; 2] = Default::default();
            let from = Instant::now();
            for z in 0..2 {
                let me = if z == 0 { c.x } else { 1 - c.x };
                let worth = if z == 0 { v } else { -v };
                let all: f64 = played[1 - z].iter().map(|m| m.1 as f64).sum();
                let mix: Vec<(f64, usize)> = played[1 - z].iter().zip(&at[1 - z][lists[1 - z].len()..]).map(|(m, i)| (m.1 as f64 / all, *i)).collect();
                // (for a single answer it is enough to ask on which side of the margin it is)
                let how = if mix.len() == 1 { Try::Limits } else { Try::Worths };
                for (n, q) in at[z].iter().enumerate() {
                    if n < lists[z].len() && before.is_some_and(|b| b[z].open.get(n) == Some(&false)) && !played[z].iter().any(|m| m.0 == lists[z][n]) {
                        out[z].open.push(false);
                        continue;
                    }
                    let on: Vec<(f64, usize, usize)> = mix.iter().map(|(w, a)| if z == 0 { (*w, *q, *a) } else { (*w, *a, *q) }).collect();
                    let mut rests = [Why::of(d), Why::of(d)];
                    let may = margin + more[z].get(n).unwrap_or(&0.0) + late_hp as f64 + if ahead { thrown(c.e, &turns[z][*q]) as f64 } else { 0.0 };
                    let open = n >= lists[z].len() || beats_kids(c, &s, turns, &mut kids, me, &on, worth - may - SAME, how, &mut rests).is_some();
                    if late(c) {
                        return None;
                    }
                    if n < lists[z].len() {
                        out[z].open.push(open);
                    } else if !lists[z].contains(&turns[z][*q]) && !out[z].more.contains(&turns[z][*q]) {
                        out[z].more.push(turns[z][*q]);
                    }
                }
            }
            out[0].secs[0] = from.elapsed().as_secs_f64();
            (0..2).for_each(|z| out[z].alone = out[z].open.clone());
            if let Some(b) = before {
                for z in 0..2 {
                    for t in &b[z].answers {
                        out[z].join(lists[z], *t);
                    }
                }
                return Some(out);
            }
            // what makes a turn left standing cost more than the margin, where the other's best mix does not
            for z in 0..2 {
                let other = if z == 0 { 1 - c.x } else { c.x };
                let worth = if z == 0 { v } else { -v };
                let mut answers: Vec<usize> = (0..turns[1 - z].len()).collect();
                let open: Vec<(usize, usize)> = at[z].iter().copied().enumerate().filter(|(n, _)| out[z].open.get(*n).copied().unwrap_or(true)).collect();
                for (n, q) in open {
                    let margin = margin + more[z].get(n).unwrap_or(&0.0);
                    let mut by = None;
                    for (i, a) in answers.iter().enumerate() {
                        let on = [if z == 0 { (1.0, q, *a) } else { (1.0, *a, q) }];
                        let mut rests = [Why::of(d), Why::of(d)];
                        let better = beats_kids(c, &s, turns, &mut kids, other, &on, margin - worth + SAME, Try::Limits, &mut rests).is_some();
                        if late(c) {
                            return None;
                        }
                        if better {
                            by = Some(i);
                            break;
                        }
                    }
                    let Some(i) = by else {
                        out[z].sure += 1;
                        continue;
                    };
                    let t = turns[1 - z][answers[i]];
                    answers[..=i].rotate_right(1);
                    out[1 - z].join(lists[1 - z], t);
                }
            }
            out[0].secs[1] = from.elapsed().as_secs_f64() - out[0].secs[0];
            Some(out)
        }

        pub fn stopped(&self) -> bool {
            self.c.stop
        }

        /// Its own tables hold as much as they should in a solver that stays (about 50 MB): it has to start afresh. What all share stays.
        pub fn full(&self) -> bool {
            self.c.memo.len() + self.c.pure[0].len() + self.c.pure[1].len() > self.c.max_entries / 10
        }

        /// The answers found on the way, for a store: fingerprint and answer.
        pub fn kept(&mut self) -> Vec<(u128, Answer)> {
            self.c.keep.take().unwrap_or_default().into_iter().map(|k| (k.0, k.1)).collect()
        }

        pub fn secs(&self) -> f64 {
            self.c.t0.elapsed().as_secs_f64()
        }
    }

    /// Damage of the bursts in the air at `s` that go off only after the next `d` ticks.
    pub fn landing(s: &State, d: u32) -> i32 {
        s.areas().iter().filter(|a| a.explodes_tick >= s.tick + d as i32).map(|a| a.damage).sum()
    }

    /// Damage of the burst a turn throws; 0 when it throws none.
    pub fn thrown(e: &Engine, t: &RawTurn) -> i32 {
        let AttackIn::Named { attack, .. } = t.attack else { return 0 };
        let a = &e.rules.attacks[attack as usize];
        if matches!(a.kind, AttackKind::Area { .. }) { a.damage } else { 0 }
    }
}

/// What became of the ticks we could act on (summed over the process): see `Stats::line`.
#[derive(Default)]
pub struct Stats {
    /// opponent out of sight, and of those (offline only) the ticks it was within `store_dist`
    pub hidden: AtomicU64,
    pub hidden_near: AtomicU64,
    /// in sight but farther than `store_dist`
    pub far: AtomicU64,
    /// near, but nobody can hit anybody in time
    pub quiet: AtomicU64,
    /// the store had it: by depth 0..=7
    pub hit: [AtomicU64; 8],
    pub own_hit: AtomicU64,
    /// of the hits: the answer is of the position without its shots (or without the frost in the air too), with the shots laid on
    /// top (`laidon`); and the hp these turns gave up in all, in hundredths
    pub laid: AtomicU64,
    pub laid_hp: AtomicU64,
    /// misses solved here, by depth reached (0: not even `store_least` ticks), and their time
    pub solved: [AtomicU64; 8],
    pub solve_us: AtomicU64,
    pub solve_worst_us: AtomicU64,
    pub to_net: AtomicU64,
    /// played answers that were a mix of turns
    pub mixed: AtomicU64,
    /// `store_ties` net: the search's turn was as good, was not, was not settled in time
    pub same: AtomicU64,
    pub other: AtomicU64,
    pub unsure: AtomicU64,
    /// offline only: the fingerprint of what the bot believes differs from the true position's
    pub wrong_belief: AtomicU64,
    pub asked: AtomicU64,
}

pub static STATS: std::sync::LazyLock<Stats> = std::sync::LazyLock::new(Stats::default);

impl Stats {
    /// For the arena: what happened, per 100 ticks we could act on.
    pub fn line(&self) -> Option<String> {
        let g = |a: &AtomicU64| a.load(Relaxed) as f64;
        let hits: f64 = self.hit.iter().map(g).sum();
        let solved: f64 = self.solved[1..].iter().map(g).sum();
        let failed = g(&self.solved[0]);
        let net = g(&self.to_net);
        let asked = hits + solved + failed + net;
        let all = asked + g(&self.hidden) + g(&self.far) + g(&self.quiet);
        if all == 0.0 {
            return None;
        }
        let p = |v: f64| 100.0 * v / all;
        let q = |v: f64| 100.0 * v / asked.max(1.0);
        let by = |l: &[AtomicU64; 8]| (1..8).filter(|d| g(&l[*d]) > 0.0).map(|d| format!("{d} ticks {:.1}%", q(g(&l[d])))).collect::<Vec<_>>().join(", ");
        let n = (solved + failed).max(1.0);
        let laid = g(&self.laid);
        Some(format!(
            "store play, of {all:.0} ticks it could act on: out of sight {:.1}% (really within reach {:.1}%), too far {:.1}%, nobody can hit anybody {:.1}%, asked the store {:.1}%\n\
             of the {asked:.0} asked: the store had {:.1}% ({}; {:.0} from its own file; {:.1}% with the shots laid on top, {:.2} hp given up a turn), solved live {:.1}% ({}; mean {:.0} ms, worst {:.0} ms), solve not finished {:.1}%, to the network {:.1}%; answers that were a mix {:.1}%\n\
             the network's own turn: just as good {:.0}, worse {:.0}, not settled {:.0} | believed position not the true one {:.2}% of {:.0}",
            p(g(&self.hidden)), p(g(&self.hidden_near)), p(g(&self.far)), p(g(&self.quiet)), p(asked),
            q(hits), by(&self.hit), g(&self.own_hit), q(laid), g(&self.laid_hp) / 100.0 / laid.max(1.0), q(solved), by(&self.solved), g(&self.solve_us) / n / 1e3, g(&self.solve_worst_us) / 1e3, q(failed), q(net), q(g(&self.mixed)),
            g(&self.same), g(&self.other), g(&self.unsure), 100.0 * g(&self.wrong_belief) / g(&self.asked).max(1.0), g(&self.asked),
        ))
    }
}

/// The store files this process has open, by path; opened once and kept.
fn shelf(path: &str) -> Option<&'static RwLock<Store>> {
    static ALL: Mutex<Option<HashMap<String, Option<&'static RwLock<Store>>>>> = Mutex::new(None);
    if path.is_empty() {
        return None;
    }
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    *all.get_or_insert_with(HashMap::new).entry(path.to_string()).or_insert_with(|| match Store::open(Path::new(path)) {
        Ok(mut st) => {
            st.merge_at = 200_000;
            Some(Box::leak(Box::new(RwLock::new(st))))
        }
        Err(e) => {
            eprintln!("store {path} cannot be used: {e}");
            None
        }
    })
}

/// What every move gives up beside the answers of the store at `path`: the file `path`.gives, once there is one.
fn gives_of(path: &str) -> Option<&'static GivesBook> {
    static ALL: Mutex<Option<HashMap<String, &'static GivesBook>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    if let Some(b) = all.get(path) {
        return Some(b);
    }
    let file = format!("{path}.gives");
    if !Path::new(&file).exists() {
        return None;
    }
    let b: &'static GivesBook = Box::leak(Box::new(GivesBook::open(&file).ok()?));
    all.insert(path.to_string(), b);
    Some(b)
}

/// The relatives of the solved positions of the store at `path`: the file `path`.kin, once there is one.
fn kin_of(path: &str) -> Option<&'static FamilyBook> {
    static ALL: Mutex<Option<HashMap<String, &'static FamilyBook>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    if let Some(b) = all.get(path) {
        return Some(b);
    }
    let file = format!("{path}.kin");
    if !Path::new(&file).exists() {
        return None;
    }
    let b: &'static FamilyBook = Box::leak(Box::new(FamilyBook::open(&file).ok()?));
    all.insert(path.to_string(), b);
    Some(b)
}

/// The store's answer without the shots in the air, and these laid on top, or that of a relative (`laidon`). `liked`: the search's
/// own turns, most first. Not where we have more at hand than in the solved position: there the search can find better.
fn laid(e: &Engine, s: &State, me: usize, seed: i64, pb: &Playbook, liked: &[RawTurn]) -> Option<Laid> {
    if !pb.store_mask {
        return None;
    }
    crate::laidon::ask(e, s, me, crate::solvedplay::book(pb)?, gives_of(&pb.store_path), kin_of(&pb.store_path), liked, draw(seed, s.tick, me)).filter(Laid::sure)
}

pub fn note_miss(path: &str, line: String) {
    static FILES: Mutex<Option<HashMap<String, std::fs::File>>> = Mutex::new(None);
    if path.is_empty() {
        return;
    }
    let mut all = FILES.lock().unwrap_or_else(|p| p.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    if !all.contains_key(path) {
        let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
        all.insert(path.to_string(), f);
    }
    let _ = writeln!(all.get_mut(path).unwrap(), "{line}");
}

/// A number in 0..1 nobody across the board can foresee: drawn from the match, the tick and a
/// secret of this process (VICTRIS_STORE_SALT fixes it, to play the same game twice).
pub fn draw(seed: i64, tick: i32, me: usize) -> f64 {
    use std::hash::{BuildHasher, Hasher};
    static SALT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let salt = *SALT.get_or_init(|| std::env::var("VICTRIS_STORE_SALT").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| std::collections::hash_map::RandomState::new().build_hasher().finish()));
    let mut z = salt ^ (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((tick as u64) << 1 | me as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    for _ in 0..2 {
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
    }
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn drawn(mix: &[(RawTurn, f32)], u: f64) -> Option<RawTurn> {
    let total: f64 = mix.iter().map(|m| m.1 as f64).sum();
    let mut left = u * total;
    for (t, p) in mix {
        left -= *p as f64;
        if left <= 0.0 {
            return Some(*t);
        }
    }
    mix.last().map(|m| m.0)
}

/// From now on every solve of this process counts at its end, beside the hp, the pads, the power-up and what still has to load
/// (`endworth`, `grow3 --left 50,10,40,25,15 --pads-left 100`). Its worths are in hundredths of an hp.
fn count_all() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::endworth::set([50, 10, 40, 25, 15], 100, 100));
}

/// What the store (or a live solve) says to play.
pub struct Said {
    pub turn: RawTurn,
    pub worth: f64,
    pub note: &'static str,
    depth: u32,
    live: Option<solver::Live>,
    /// an answer without the shots, these laid on top
    laid: bool,
}

/// The answer for `s`, the position fighter `me` believes in, with the opponent in sight. None:
/// the learned search plays this tick.
pub fn ask(e: &Engine, s: &State, me: usize, seed: i64, pb: &Playbook, truth: Option<&State>) -> Option<Said> {
    let st = &*STATS;
    if pb.store_count {
        count_all();
    }
    let add = |a: &AtomicU64| {
        a.fetch_add(1, Relaxed);
    };
    let (a, b) = (s.fighters[me].pos, s.fighters[1 - me].pos);
    let dist = (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    if dist > pb.store_dist {
        add(&st.far);
        return None;
    }
    let (top, sym, act) = solver::look(e, s, me, pb.store_depth);
    // nobody can hit anybody and nothing of theirs is in the air: unless a pad or the zone makes
    // the answer worth something, every turn is as good as any other
    let still = !act && !s.projectiles().iter().any(|p| p.owner as usize != me) && !s.areas().iter().any(|a| a.owner as usize != me);
    if let Some(t) = truth {
        add(&st.asked);
        if solver::look(e, t, me, pb.store_depth).0 != top {
            add(&st.wrong_belief);
        }
    }
    let (big, own) = (shelf(&pb.store_path), shelf(&pb.store_own));
    for d in (pb.store_least.max(1)..=pb.store_depth).rev() {
        let (key, sym) = if d == pb.store_depth { (top, sym) } else { let k = solver::look(e, s, me, d); (k.0, k.1) };
        for (which, sh) in [big, own].into_iter().enumerate() {
            let Some(a) = sh.and_then(|sh| sh.read().unwrap_or_else(|p| p.into_inner()).get(key)) else { continue };
            let mix = a.mix(s.fighters[me].pos, sym);
            let Some(turn) = drawn(&mix, draw(seed, s.tick, me)) else { continue };
            if still && a.worth.abs() < 1e-3 {
                add(&st.quiet);
                return None;
            }
            add(&st.hit[(a.depth as usize).min(7)]);
            if which == 1 {
                add(&st.own_hit);
            }
            if mix.len() > 1 {
                add(&st.mixed);
            }
            return Some(Said { turn, worth: a.worth as f64, note: "store", depth: a.depth as u32, live: None, laid: false });
        }
    }
    if let Some(l) = laid(e, s, me, seed, pb, &[]) {
        // (a relative's answer, and nothing at stake: as above)
        if still && l.least.abs() < 1e-3 {
            add(&st.quiet);
            return None;
        }
        add(&st.hit[(l.depth as usize).min(7)]);
        add(&st.laid);
        st.laid_hp.fetch_add((l.hp * 100.0).max(0.0) as u64, Relaxed);
        // (the answer's worth is that of the position without the shots: it says nothing of this one)
        return Some(Said { turn: l.turn, worth: 0.0, note: "store-laid", depth: l.depth, live: None, laid: true });
    }
    let mut said = None;
    let mut line = serde_json::json!({ "map": e.map.name, "seed": seed, "tick": s.tick, "seat": me + 1, "dist": dist, "key": format!("{top:032x}") });
    if pb.store_miss == "solve" {
        let mut live = solver::Live::new(e, s, me, pb.store_solve_ms as f64 / 1e3, big, own.is_some()).save_to(&crate::worked::Saver::by(e, pb, seed, me));
        let got = live.solve(pb.store_depth).filter(|g| g.depth >= pb.store_least);
        let us = (live.secs() * 1e6) as u64;
        let any = pb.store_ties == "any";
        // what doing nothing costs now
        let idle = if pb.store_idle > 0.0 { cost(pb.store_idle, count(me, seed, s.tick)) } else { 0.0 };
        let unit = crate::endworth::unit() as f64;
        let quiet = !any && still && got.as_ref().is_some_and(|g| g.worth.abs() < 1e-3);
        st.solve_us.fetch_add(us, Relaxed);
        st.solve_worst_us.fetch_max(us, Relaxed);
        add(if quiet { &st.quiet } else { &st.solved[got.as_ref().map(|g| g.depth as usize).unwrap_or(0).min(7)] });
        line["solved"] = serde_json::json!(got.as_ref().map(|g| g.depth).unwrap_or(0));
        line["ms"] = serde_json::json!(us / 1000);
        if let Some(own) = own {
            let mut w = own.write().unwrap_or_else(|p| p.into_inner());
            w.gather = true;
            for (k, a) in live.kept() {
                let _ = w.put(k, &a);
            }
            let _ = w.log_out();
        }
        if quiet {
            return None;
        }
        if let Some(g) = got {
            // (a mix is played as it is: no turn of it is as good by itself)
            if any && g.mix.len() == 1 {
                live.go_on(pb.store_solve_ms as f64 / 1e3);
                let u = |n: usize| draw(seed ^ (n as i64 + 1) << 32, s.tick, me);
                // (the least any turn that does something gives up, in four steps of what doing nothing costs)
                let some = (idle > 0.0).then(|| (0..=4).find_map(|k| live.any_of(g.depth, g.worth - 1e-3 - idle * unit * k as f64 / 4.0, u, nothing))).flatten();
                if let Some((turn, _)) = some.or_else(|| live.any_of(g.depth, g.worth - 1e-3, u, |_| false)) {
                    add(if turn == g.mix[0].0 { &st.same } else { &st.other });
                    return Some(Said { turn, worth: g.worth / unit, note: "solve-any", depth: g.depth, live: None, laid: false });
                }
                add(&st.unsure);
            }
            // (of a mix what does something, by its odds: it gives up nothing)
            let mut mix = g.mix.clone();
            if idle > 0.0 && mix.iter().any(|m| m.1 > 0.0 && !nothing(&m.0)) {
                mix.retain(|m| !nothing(&m.0));
                let all: f32 = mix.iter().map(|m| m.1).sum();
                mix.iter_mut().for_each(|m| m.1 /= all);
            }
            if let Some(turn) = drawn(&mix, draw(seed, s.tick, me)) {
                if g.mix.len() > 1 {
                    add(&st.mixed);
                }
                said = Some(Said { turn, worth: g.worth / unit, note: "solve", depth: g.depth, live: Some(live), laid: false });
            }
        }
    } else if let Some(net) = (pb.store_miss == "net-end").then(|| crate::policy::pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name))).flatten() {
        let t0 = std::time::Instant::now();
        let (worth, mix) = solver::net_end(e, net, s, me);
        let us = t0.elapsed().as_micros() as u64;
        st.solve_us.fetch_add(us, Relaxed);
        st.solve_worst_us.fetch_max(us, Relaxed);
        add(&st.solved[1]);
        if mix.len() > 1 {
            add(&st.mixed);
        }
        said = drawn(&mix, draw(seed, s.tick, me)).map(|turn| Said { turn, worth, note: "net-end", depth: 1, live: None, laid: false });
    } else if let Some(net) = (pb.store_miss == "net-all").then(|| crate::policy::pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name))).flatten() {
        // every turn of both for `store_depth` ticks, the network judging the ends
        let t0 = std::time::Instant::now();
        let asked = crate::netsolve::Asked { among: None, until: t0 + std::time::Duration::from_millis(pb.store_solve_ms), threads: 1, most: pb.store_depth };
        // (the kept engine: its tables of shots off walls are made once)
        let got = crate::netall::All::new(solver::lasting(e), net, me, &asked).solve(s, pb.store_depth);
        let us = t0.elapsed().as_micros() as u64;
        st.solve_us.fetch_add(us, Relaxed);
        st.solve_worst_us.fetch_max(us, Relaxed);
        add(&st.solved[if got.is_some() { (pb.store_depth as usize).min(7) } else { 0 }]);
        if let Some(a) = got {
            if a.mix.len() > 1 {
                add(&st.mixed);
            }
            said = drawn(&a.mix, draw(seed, s.tick, me)).map(|turn| Said { turn, worth: a.worth, note: "net-all", depth: pb.store_depth, live: None, laid: false });
        }
    } else {
        add(&st.to_net);
    }
    note_miss(&pb.store_misses, line.to_string());
    said
}

/// `store_ties` net: of the learned search's turns, most looked at first, the first that is for
/// certain worth as much over the answer's ticks as the answer; else the answer itself.
pub fn among_equals(e: &Engine, s: &State, me: usize, seed: i64, pb: &Playbook, said: Said, liked: &[RawTurn]) -> (RawTurn, &'static str) {
    let st = &*STATS;
    if said.laid {
        let turn = laid(e, s, me, seed, pb, liked).map_or(said.turn, |l| l.turn);
        if liked.contains(&turn) { &st.same } else { &st.other }.fetch_add(1, Relaxed);
        return (turn, said.note);
    }
    let mut live = said.live.unwrap_or_else(|| solver::Live::new(e, s, me, pb.store_solve_ms as f64 / 1e3, shelf(&pb.store_path), false));
    for t in liked {
        match live.holds_turn(*t, said.depth, said.worth - 0.01) {
            Some(true) => {
                st.same.fetch_add(1, Relaxed);
                return (*t, "store-net");
            }
            Some(false) => {}
            None => {
                st.unsure.fetch_add(1, Relaxed);
                return (said.turn, said.note);
            }
        }
    }
    st.other.fetch_add(1, Relaxed);
    (said.turn, said.note)
}

/// A tick with the opponent out of sight that we could act on (for the counts only).
pub fn unseen(me: usize, pb: &Playbook, truth: Option<&State>) {
    STATS.hidden.fetch_add(1, Relaxed);
    if let Some(t) = truth {
        let (a, b) = (t.fighters[me].pos, t.fighters[1 - me].pos);
        if (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) <= pb.store_dist {
            STATS.hidden_near.fetch_add(1, Relaxed);
        }
    }
}
