
/// From `r` ticks to go on the solver looks for an answer it already knows before it searches one.
pub fn audit_peek(r: u32) {
    PEEK.store(r, std::sync::atomic::Ordering::Relaxed);
}

/// Turns looked at so, and those answered by it.
pub fn audit_peeked() -> [u64; 2] {
    PEEKED.each_ref().map(|n| n.load(std::sync::atomic::Ordering::Relaxed))
}

// ---- added by tools/audit/build.sh: a way in for the checker (`bin/audit`) ----
pub struct Desk {
    pub e: &'static Engine,
    pub rules: OneTick<'static>,
    pub win: Window<'static>,
}
pub struct Shelves {
    pub games: Cache,
    pub worths: Cache,
    pub bounds: Cache,
}
pub fn audit_shelves(bits: u32) -> Shelves {
    Shelves { games: Cache::new(bits), worths: Cache::new(bits), bounds: Cache::new(bits) }
}
pub fn audit_desk(e: &Engine) -> Desk {
    let e = kept_engine(e);
    Desk { e, rules: OneTick::new(e), win: Window::new(e) }
}
/// The solver's worth of `s` for fighter `x` over `r` ticks, as a fill asks for it, and both mixes.
pub fn audit_value(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32) -> (f64, Vec<(RawTurn, f32)>, Vec<(RawTurn, f32)>) {
    audit_value_in(k, sh, s, x, r, 1e9).unwrap()
}
/// The same, given up after `budget` seconds.
pub fn audit_value_in(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32, budget: f64) -> Option<(f64, Vec<(RawTurn, f32)>, Vec<(RawTurn, f32)>)> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let v = value(&mut c, s, r);
    if c.stop {
        return None;
    }
    let n = c.memo.remove(&key(s, r));
    let (xs, ys) = n.map(|n| (n.xs, n.ys)).unwrap_or_default();
    Some((v, xs, ys))
}
/// An answer a solve saves on its way: for how many ticks, which fighter's, its worth and turns as
/// they come out of the store again, whether turns had to be left out of it, and the position.
pub struct Saved {
    pub r: u32,
    pub seat: usize,
    pub worth: f64,
    pub mix: Vec<(RawTurn, f32)>,
    pub cut: bool,
    pub s: State,
    pub key: u128,
    pub record: Answer,
}
/// What `grow3 --store P --store-min LEAST` writes when it solves `s` over `r` ticks.
pub fn audit_inside(k: &Desk, sh: &Shelves, s: &State, r: u32, least: u32, budget: f64) -> Option<Vec<Saved>> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: Some(Vec::new()), keep_min: least, keep_states: true, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    // (as a fill does: every depth in turn, the last one with what those before it left)
    for d in 1..=r {
        value(&mut c, s, d);
    }
    // (a solve cut short saves what it had finished)
    let mut all = Vec::new();
    for (key, a, _, dg, st) in c.keep.take().unwrap() {
        let (seat, s) = (dg[57] as usize, *st.unwrap());
        let sym = k.win.key(&s, seat, a.depth as u32).1;
        all.push(Saved { r: a.depth as u32, seat, worth: a.worth as f64, mix: a.mix(s.fighters[seat].pos, sym), cut: a.cut, s, key, record: a });
    }
    Some(all)
}
/// `s` solved over 1 to `r` ticks with a store that holds `had` already (`grow3 --store P --store-min
/// LEAST`): the worth and both mixes, and how many answers came out of the store.
pub fn audit_shelved(k: &Desk, sh: &Shelves, s: &State, x: usize, r: u32, least: u32, budget: f64, had: &[&Saved]) -> Option<((f64, Vec<(RawTurn, f32)>, Vec<(RawTurn, f32)>), u64)> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!("audit-shelf-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut st = Store::open(&path).unwrap();
    for a in had {
        st.put(a.key, &a.record).unwrap();
    }
    let st = std::sync::RwLock::new(st);
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: least, keep_states: false, shelf: Some(&st), store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let mut v = 0.0;
    for d in 1..=r {
        c.depth = d;
        v = value(&mut c, s, d);
    }
    let _ = std::fs::remove_file(format!("{}.log", path.display()));
    if c.stop {
        return None;
    }
    let (xs, ys) = c.memo.remove(&key(s, r)).map(|n| (n.xs, n.ys)).unwrap_or_default();
    Some(((v, xs, ys), c.store_hits as u64))
}

/// What a store of answers has for fighter `seat` at `s` over `r` ticks: worth and turns.
pub fn audit_look(k: &Desk, st: &Store, s: &State, seat: usize, r: u32) -> Option<(f64, Vec<(RawTurn, f32)>)> {
    let (key, sym) = k.win.key(s, seat, r);
    st.get(key).filter(|a| a.depth as u32 == r).map(|a| (a.worth as f64, a.mix(s.fighters[seat].pos, sym)))
}
pub fn audit_open(path: &str) -> Store {
    Store::open(std::path::Path::new(path)).unwrap()
}

pub fn audit_turns(e: &Engine, s: &State, seat: usize, r: u32) -> Vec<RawTurn> {
    let mut v = Vec::new();
    turns(e, s, seat, r, &mut v);
    v
}
/// The list of turns as kept from an earlier position with the same key, and made anew.
pub fn audit_kept(e: &Engine, s: &State, seat: usize, r: u32) -> [Vec<RawTurn>; 2] {
    let mut new = Vec::new();
    every_turn(e, s, seat, r, &mut new);
    [audit_turns(e, s, seat, r), new]
}
pub fn audit_key(k: &Desk, s: &State, x: usize, r: u32) -> u128 {
    k.win.key(s, x, r).0
}
pub fn audit_best(on: bool) {
    BEST.store(on, std::sync::atomic::Ordering::Relaxed);
}
/// The solver's own test of its two-tick shortcut: every pair it answers from another is also
/// played (it prints those that come out other). Returns how many were tested, and how many wrong.
pub fn audit_fold(on: bool) -> [u64; 2] {
    FOLD_CHECK.store(on, std::sync::atomic::Ordering::Relaxed);
    [FOLDED[0].load(std::sync::atomic::Ordering::Relaxed), FOLDED[1].load(std::sync::atomic::Ordering::Relaxed)]
}
/// The solver's test of its bounds two ticks from the end: each is also worked out the long way
/// (it prints SLAB WRONG where they differ).
pub fn audit_slab(on: bool) {
    SLAB_CHECK.store(on, std::sync::atomic::Ordering::Relaxed);
}
/// From how many ticks to go on the solver rules shots out in groups; it then never gives up on it.
pub fn audit_volleys(r: u32) {
    VOLLEYS.store(r, std::sync::atomic::Ordering::Relaxed);
    VOLLEYS_BOUND.store(r, std::sync::atomic::Ordering::Relaxed);
    OFTEN.store(0, std::sync::atomic::Ordering::Relaxed);
}
/// Can fighter `seat` be sure of more than `alpha` over `r` ticks, the other knowing its turn each
/// tick? By the solver's quick bound or by its long one, with nothing remembered.
pub fn audit_bound(k: &Desk, s: &State, seat: usize, r: u32, alpha: i32, quick: bool) -> bool {
    let sh = audit_shelves(8);
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r + 1 };
    SLABS.store(quick, std::sync::atomic::Ordering::Relaxed);
    let v = pure(&mut c, seat, s, r, alpha, alpha + 1);
    SLABS.store(true, std::sync::atomic::Ordering::Relaxed);
    v > alpha
}
/// Every pair of turns of `s` the solver would answer from another pair (one `Fold` code) though
/// what they lead to has another fingerprint, for the caller to compare.
pub fn audit_kids(k: &Desk, s: &State, r: u32, f: &mut dyn FnMut([RawTurn; 2], [RawTurn; 2])) -> [u64; 2] {
    let sh = audit_shelves(8);
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget: 1e9, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r + 1 };
    let (mut ours, mut theirs) = (Vec::new(), Vec::new());
    turns(c.e, s, 0, r, &mut ours);
    turns(c.e, s, 1, r, &mut theirs);
    let mut fold = fold_of(&c, &ours, &theirs, r);
    // (which pair was first, its lead and the fingerprints met)
    let mut got: HashMap<u64, (u32, u32, i32, Vec<u128>)> = HashMap::new();
    let mut n = [0, 0];
    for i in 0..ours.len() {
        for j in 0..theirs.len() {
            let h = fold.code(&mut c, s, i, j);
            let st = step(&mut c, s, ours[i], theirs[j]);
            let key = if st.result.is_some() { 0 } else { c.win.key(&st, 0, r - 1).0 };
            let e = got.entry(h).or_insert_with(|| (i as u32, j as u32, lead(&st, 0), vec![key]));
            n[0] += 1;
            if !e.3.contains(&key) || lead(&st, 0) != e.2 {
                n[1] += 1;
                e.3.push(key);
                f([ours[e.0 as usize], theirs[e.1 as usize]], [ours[i], theirs[j]]);
            }
        }
    }
    n
}
/// The solver's bound on what fighter `i` can take from the other in `r` ticks.
pub fn audit_harm(e: &Engine, s: &State, i: usize, r: u32) -> i32 {
    harm(e, s, i, r).1
}
/// Whether fighter `seat` gets no more than `t` from `s` over `r` ticks when both choose unseen: shown
/// from nothing but `s` itself and the worths that are kept, much sooner than its worth is known.
pub fn audit_no_more(k: &Desk, sh: &Shelves, s: &State, seat: usize, r: u32, t: f64, budget: f64) -> bool {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    limit(&mut c, s, r, seat, t, false).is_some() && !c.stop
}
/// Where the turn `mv` of fighter `seat` can end and where its shot can leave from, as the solver has
/// it and found by playing all 17 moves of the other, with and without its repulsor. `far`: a tile where
/// the other is in nobody's way.
pub fn audit_leaves(e: &Engine, s: &State, seat: usize, mv: RawTurn, far: P) -> [Leaves; 2] {
    let burst = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Burst { .. }));
    let go = |s: &State, t: RawTurn| {
        let mut n = s.clone();
        e.step(&mut n, &if seat == 0 { [mv, t] } else { [t, mv] });
        n.fighters[seat].pos
    };
    let mut away = s.clone();
    away.fighters[1 - seat].pos = far;
    let from = go(&away, RawTurn::IDLE);
    let (mut ends, mut origins) = (vec![from], vec![(from, from)]);
    for t in std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)) {
        let p = go(s, t);
        if !ends.contains(&p) {
            ends.push(p);
        }
        for o in std::iter::once(p).chain(burst.map(|b| go(s, t.with_burst(b as u8)))) {
            if !origins.contains(&(p, o)) {
                origins.push((p, o));
            }
        }
    }
    let a = Aim { e: 0, start: s.fighters[seat].pos, from, you: s.fighters[1 - seat].pos, step: 0, dash: 0, burst: [0, 0], dashes: false, r: 1, best: true };
    let mine = if alone(e, &a) { (vec![from], vec![(from, from)]) } else { leaves_of(e, s, seat, mv, from) };
    [mine, (ends, origins)]
}
