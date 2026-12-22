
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
pub fn audit_turns(e: &Engine, s: &State, seat: usize, r: u32) -> Vec<RawTurn> {
    let mut v = Vec::new();
    turns(e, s, seat, r, &mut v);
    v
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
