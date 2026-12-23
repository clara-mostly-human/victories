//! The solver asked for one position: its worth, both best mixes, and by first move what it gives up.

use super::*;
use crate::endworth::{Counted, During, Places};
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

/// First moves: 0 stand, 1 to 8 the steps, 9 to 16 the dashes (as `movemap::GOS`).
pub const GOES: usize = MOVES;

/// What to work out.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// ticks to look ahead, this one counted (3: some thousandths of a second, 5: seconds)
    pub ticks: u32,
    /// the first moves to look at; none: all
    pub goes: &'a [usize],
    /// a number for every attack a move can go with, too
    pub attacks: bool,
    /// the worst single reply to each move, too
    pub worst: bool,
    /// seconds (it can run some tenths over); what is not done by then is marked (`Risk::exact`), and without a worth there is no answer
    pub secs: f64,
    pub threads: usize,
    /// what the places at the end are worth beside what the solver counts for everybody (`Exact::counting`); only for one that counts more than hp
    pub places: Option<&'a Places<'a>>,
}

impl Default for Ask<'_> {
    fn default() -> Self {
        Ask { ticks: 3, goes: &[], attacks: false, worst: false, secs: 1e9, threads: 1, places: None }
    }
}

/// A first move, or one with a certain attack.
#[derive(Clone, Copy, Debug)]
pub struct Risk {
    /// hp it gives up against best play, with its best attack and aim. 0: some best way to play uses it.
    pub gives: f32,
    /// what it gives up against the one best mix of theirs that was found
    pub mixed: f32,
    /// against the best mix of theirs that punishes it most. Else the time was over: against the one best mix that was found,
    /// so it really gives up that much or more.
    pub exact: bool,
    /// its best turn, the one `gives` is for
    pub turn: RawTurn,
    /// what the worst single reply to that turn costs against the position's worth, both playing on well, and that reply. A move
    /// that is right in a guess has a high one too. None: not asked for, or no time left.
    pub worst: Option<(f32, RawTurn)>,
}

#[derive(Clone, Debug)]
pub struct Answer {
    /// hp the asked fighter gets ahead (less than 0: falls behind) when both play best
    pub worth: f32,
    /// a best mix of each, the asked fighter's first
    pub mixes: [Vec<(RawTurn, f32)>; 2],
    /// by first move; None: it can't be made, was not asked for, or the time was over before it had a first number
    pub goes: [Option<Risk>; GOES],
    /// by first move and attack, 0: none, then the attacks by their place in the rules, one further on
    pub attacks: [[Option<Risk>; 4]; GOES],
}

/// The solver for one map, with what it has worked out so far: keep it for the whole match.
pub struct Exact {
    e: &'static Engine,
    rules: OneTick<'static>,
    win: Window<'static>,
    games: Cache,
    worths: Cache,
    bounds: Cache,
    /// what counts beside the places of an `Ask`
    counted: Counted<'static>,
}

/// A move (with an attack) and its turns, the one that loses least against the mix found first.
struct Class {
    go: usize,
    attack: Option<usize>,
    turns: Vec<(f64, RawTurn)>,
}

/// The place of a turn's move in `Answer::goes`.
pub fn go_of(t: &RawTurn) -> usize {
    slot(t)
}

fn attack_of(t: &RawTurn) -> usize {
    if let AttackIn::Named { attack, .. } = t.attack { attack as usize + 1 } else { 0 }
}

impl Exact {
    /// Some hundredths of a second, and 24 MB.
    pub fn new(e: &Engine) -> Exact {
        Exact::counting(e, Counted::HP)
    }

    /// The same where more than hp counts at the last tick.
    pub fn counting(e: &Engine, counted: Counted<'static>) -> Exact {
        let e = kept_engine(e);
        let _now = During::new(counted);
        Exact { e, rules: OneTick::new(e), win: Window::new(e), games: Cache::new(18), worths: Cache::new(18), bounds: Cache::new(18), counted }
    }

    /// In how many parts of an hp it counts.
    pub fn unit(&self) -> i32 {
        self.counted.unit
    }

    /// What `s` is worth with every shortcut of the solver off: each pair of turns stepped by the engine, down to the last tick. To hold `ask` against (two ticks: some
    /// tenths of a second and up).
    pub fn plainly(&self, s: &State, seat: usize, ask: &Ask) -> Option<f32> {
        let counted = Counted { places: ask.places, ..self.counted };
        let _now = During::new(counted);
        let mut c = Ctx { merge: false, waste: false, bound: false, last: None, near: None, ..self.ctx(seat, ask, Instant::now()) };
        let v = value(&mut c, s, ask.ticks);
        (!c.stop).then_some(v as f32 / counted.unit as f32)
    }

    /// Whether every game of the last tick is worked out cell by cell with the engine too; the first that differs is told on stderr.
    pub fn check_last_ticks(on: bool) {
        ONE_CHECK.store(on, Relaxed);
        ONE_KEYS.store(on, Relaxed);
    }

    fn ctx(&self, seat: usize, ask: &Ask, t0: Instant) -> Ctx<'_> {
        Ctx {
            e: self.e, win: &self.win, x: seat, full: false, merge: true, waste: true, bound: true, plain: false,
            pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0, budget: ask.secs,
            max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0,
            fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last: Some(Last { rules: &self.rules, games: &self.games }),
            kill: Default::default(), near: Some(Near { worths: &self.worths, bounds: &self.bounds }), depth: ask.ticks,
        }
    }

    /// What `s` is worth to the fighter `seat`, and what each of its first moves gives up. None: over, or no time for the worth.
    pub fn ask(&self, s: &State, seat: usize, ask: &Ask) -> Option<Answer> {
        if s.result.is_some() || ask.ticks == 0 {
            return None;
        }
        let counted = Counted { places: ask.places, ..self.counted };
        assert!(ask.places.is_none() || self.win.ends(), "a solver that counts hp only");
        let (_now, unit) = (During::new(counted), counted.unit as f32);
        let (r, t0) = (ask.ticks, Instant::now());
        let mut c = self.ctx(seat, ask, t0);
        let v = value(&mut c, s, r);
        if c.stop {
            return None;
        }
        let node = c.memo.get(&key(s, r))?;
        let root = Node { v: node.v, xs: node.xs.clone(), ys: node.ys.clone() };
        let theirs: Vec<(RawTurn, f32)> = root.ys.iter().filter(|t| t.1 > 1e-6).copied().collect();
        let mut out = Answer { worth: v as f32, mixes: [root.xs.clone(), root.ys.clone()], goes: [None; GOES], attacks: [[None; 4]; GOES] };
        // every turn against the mix found
        let mut mine = Vec::new();
        turns(self.e, s, seat, r, &mut mine);
        for (t, _) in &root.xs {
            if !mine.contains(t) {
                mine.push(*t);
            }
        }
        let mut classes: Vec<Class> = Vec::new();
        mine.retain(|t| ask.goes.is_empty() || ask.goes.contains(&slot(t)));
        for t in mine {
            let go = slot(&t);
            let g: f64 = v - theirs.iter().map(|(o, w)| *w as f64 * cell(&mut c, s, r, t, *o)).sum::<f64>();
            // (the time was over on the way: a move with a turn not looked at gets no number at all)
            let g = if c.stop { f64::NAN } else { g };
            for attack in [None, ask.attacks.then(|| attack_of(&t))] {
                if attack.is_none() || ask.attacks {
                    match classes.iter_mut().find(|q| q.go == go && q.attack == attack) {
                        Some(q) => q.turns.push((g, t)),
                        None => classes.push(Class { go, attack, turns: vec![(g, t)] }),
                    }
                }
            }
        }
        classes.retain(|q| q.turns.iter().all(|t| !t.0.is_nan()));
        classes.iter_mut().for_each(|q| q.turns.sort_by(|a, b| a.0.total_cmp(&b.0)));
        // the moves that seem best first: they get the time there is
        classes.sort_by(|a, b| a.turns[0].0.total_cmp(&b.turns[0].0));
        let next = AtomicUsize::new(0);
        let done: Mutex<&mut Answer> = Mutex::new(&mut out);
        let work = |c: &mut Ctx| {
            while let Some(q) = classes.get(next.fetch_add(1, Relaxed)) {
                let found = one(c, s, r, v, q, ask.worst, &theirs);
                let mut out = done.lock().unwrap();
                match q.attack {
                    None => out.goes[q.go] = Some(found),
                    Some(a) => out.attacks[q.go][a] = Some(found),
                }
            }
        };
        if ask.threads > 1 {
            std::thread::scope(|sc| {
                for _ in 1..ask.threads {
                    sc.spawn(|| {
                        let _now = During::new(counted);
                        let mut c = self.ctx(seat, ask, t0);
                        c.memo.insert(key(s, r), Node { v: root.v, xs: root.xs.clone(), ys: root.ys.clone() });
                        work(&mut c);
                    });
                }
                work(&mut c);
            });
        } else {
            work(&mut c);
        }
        // (from parts of an hp)
        out.worth /= unit;
        for r in out.goes.iter_mut().chain(out.attacks.iter_mut().flatten()).flatten() {
            (r.gives, r.mixed) = (r.gives / unit, r.mixed / unit);
            r.worst = r.worst.map(|w| (w.0 / unit, w.1));
        }
        Some(out)
    }
}

/// What the rest is worth to `c.x` after this pair of turns, the hp of the tick with it.
fn cell(c: &mut Ctx, s: &State, r: u32, ours: RawTurn, theirs: RawTurn) -> f64 {
    let st = step(c, s, ours, theirs);
    endworth::gain(c.e, s, &st, r, c.x) as f64 + value(c, &st, r - 1)
}

fn one(c: &mut Ctx, s: &State, r: u32, v: f64, q: &Class, worst: bool, theirs: &[(RawTurn, f32)]) -> Risk {
    let (g, t) = q.turns[0];
    let mut out = Risk { gives: g.max(0.0) as f32, mixed: g.max(0.0) as f32, exact: false, turn: t, worst: None };
    let mut least = f64::MAX;
    for (g, t) in &q.turns {
        // (no turn after it can do better than this)
        if least <= g + 0.01 {
            break;
        }
        let Some(x) = gives_up(c, s, r, *t, v) else { break };
        if x < least {
            (least, out.turn) = (x, *t);
        }
        (out.gives, out.exact) = (least as f32, true);
    }
    // (stopped on the way through its turns: one of those left may be better)
    if c.stop {
        (out.gives, out.exact, out.turn) = (g.max(0.0) as f32, false, t);
        return out;
    }
    if worst {
        let mut l = Vec::new();
        turns(c.e, s, 1 - c.x, r, &mut l);
        let mut low = (f64::MAX, RawTurn::IDLE);
        for o in theirs.iter().map(|t| t.0).chain(l) {
            let x = cell(c, s, r, out.turn, o);
            if x < low.0 {
                low = (x, o);
            }
        }
        if !c.stop {
            out.worst = Some(((v - low.0) as f32, low.1));
        }
    }
    out
}
