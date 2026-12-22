#!/bin/sh
# Builds the checker (bin/audit) with the solver exactly as it stands in bin/grow3.rs: its file
# is copied as a module and a way in added at the end (crates/bot/src/bin/audit/glue.rs).
# MINE=1: the solver plays with the checker's own list of turns in place of its own, to look
# for faults that are not in the list.
set -e
cd "$(dirname "$0")/../.."
mkdir -p target/audit
grep -v '^//!' crates/bot/src/bin/grow3.rs > target/audit/solver.rs
cat crates/bot/src/bin/audit/glue.rs >> target/audit/solver.rs
# (a solver from before its two-tick shortcut has no test of it to switch on)
grep -q '^static FOLD_CHECK' crates/bot/src/bin/grow3.rs || cat >> target/audit/solver.rs <<'R'
static FOLD_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FOLDED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];
R
grep -q '^static SLAB_CHECK' crates/bot/src/bin/grow3.rs || echo 'static SLAB_CHECK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);' >> target/audit/solver.rs
grep -q '^static SLABS' crates/bot/src/bin/grow3.rs || echo 'static SLABS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);' >> target/audit/solver.rs
# (nor one from before its groups of shots)
for v in VOLLEYS VOLLEYS_BOUND OFTEN; do
    grep -q "^static $v:" crates/bot/src/bin/grow3.rs || echo "static $v: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);" >> target/audit/solver.rs
done
grep -q '^static PEEK:' crates/bot/src/bin/grow3.rs || cat >> target/audit/solver.rs <<'R'
static PEEK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static PEEKED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];
R
# (its folded pairs take the turns with their parts, or before that the turns alone)
if grep -q '^struct Listed' crates/bot/src/bin/grow3.rs; then
    fold='[ours, theirs].map(|l| std::rc::Rc::new(Listed::new(c.e, l.to_vec())))'
else
    fold='[ours, theirs]'
fi
echo "fn fold_of(c: &Ctx, ours: &[RawTurn], theirs: &[RawTurn], r: u32) -> Fold { Fold::new(c, $fold, r) }" >> target/audit/solver.rs
# (the turns of the last tick as its tables take them, kept and made anew: none where they are `turns`)
if grep -q '^fn last_turns' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
pub fn audit_last(e: &Engine, s: &State, seat: usize) -> Option<(Vec<RawTurn>, u64, i32, bool)> {
    Some(last_turns(e, s, seat, |l| (l.turns.to_vec(), l.digest, l.far, l.pushes)))
}
pub fn audit_list_key(e: &Engine, s: &State, seat: usize, r: u32) -> u128 { list_key(e, s, seat, r) }
R
else
    echo 'pub fn audit_list_key(_: &Engine, _: &State, _: usize, _: u32) -> u128 { 0 }' >> target/audit/solver.rs
    echo 'pub fn audit_last(_: &Engine, _: &State, _: usize) -> Option<(Vec<RawTurn>, u64, i32, bool)> { None }' >> target/audit/solver.rs
fi
# (what a kill counts for on top of the hp left: nothing in a solver from before it could be set)
if grep -q '^pub static KILL:' crates/bot/src/window.rs; then
    echo 'pub fn audit_win(w: i32) { marshal::window::KILL.store(w, std::sync::atomic::Ordering::Relaxed); }' >> target/audit/solver.rs
else
    echo 'pub fn audit_win(w: i32) { if w != 0 { eprintln!("this solver takes a kill for the hp left only") } }' >> target/audit/solver.rs
fi
if grep -q 'pub fn can_die' crates/bot/src/window.rs; then
    echo 'pub fn audit_can_die(k: &Desk, s: &State, r: u32) -> Option<bool> { Some(k.win.can_die(s, r)) }' >> target/audit/solver.rs
else
    echo 'pub fn audit_can_die(_: &Desk, _: &State, _: u32) -> Option<bool> { None }' >> target/audit/solver.rs
fi
# (what it says of the next tick's positions and of the tiles an answer stands on, `grow3 --next 1`)
if grep -q '^fn next_turns' crates/bot/src/bin/grow3.rs; then
    cat >> target/audit/solver.rs <<'R'
/// A position of the next tick, for the fighter named: what the answer says it is sure of there,
/// whether that is all it is worth, and the turns that see to it.
pub type Next = (usize, State, f64, bool, Vec<(RawTurn, f32)>);
/// The worth of `s` to fighter 0, what each side's plan stands on (by side, by tick, the numbers of
/// the tiles), and what the rows of `next_turns` say of the positions they are looked up for, as a
/// bot would: by the fingerprint of each position the first turns can lead to. Two of a fingerprint.
pub fn audit_next(k: &Desk, sh: &Shelves, s: &State, r: u32, budget: f64) -> Option<(f64, Option<[Vec<Vec<usize>>; 2]>, Vec<Next>)> {
    let last = Some(Last { rules: &k.rules, games: &sh.games });
    let near = Some(Near { worths: &sh.worths, bounds: &sh.bounds });
    let mut c = Ctx { e: k.e, win: &k.win, x: 0, full: false, merge: true, waste: true, bound: true, plain: false, pure: [HashMap::new(), HashMap::new()], memo: HashMap::new(), n: Count::default(), t0: Instant::now(), budget, max_entries: 50_000_000, stop: false, keep: None, keep_min: 0, keep_states: false, shelf: None, store_hits: 0, fold: false, fresh: HashMap::new(), fold_hits: 0, gpu: None, last, kill: Default::default(), near, depth: r };
    let v = value(&mut c, s, r);
    if c.stop {
        return None;
    }
    let on = c.kill.whole.clone().map(|w| {
        let l = |q: &Why| q.json()["hit"].as_array().unwrap().iter().map(|t| t.as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as usize).collect()).collect();
        [l(&w[1]), l(&w[0])]
    });
    let mut all = Vec::new();
    for row in next_turns(&mut c, s, r, 0) {
        let seat = row["seat"].as_u64().unwrap() as usize;
        let said: HashMap<String, &serde_json::Value> = row["turns"].as_array().unwrap().iter().map(|t| (t[0].as_str().unwrap().to_string(), t)).collect();
        let Some((mix, _, _)) = known_turn(&c, s, r, seat) else { continue };
        let mut met: HashMap<u128, Vec<State>> = HashMap::new();
        for (m, _) in &mix {
            for t in audit_turns(c.e, s, 1 - seat, r) {
                let st = if seat == 0 { step(&mut c, s, *m, t) } else { step(&mut c, s, t, *m) };
                if st.result.is_some() {
                    continue;
                }
                let (key, sym) = k.win.key(&st, seat, r - 1);
                let of = met.entry(key).or_default();
                let Some(t) = said.get(&format!("{key:032x}")) else { continue };
                if of.len() >= 2 || of.contains(&st) {
                    continue;
                }
                of.push(st);
                let turns = t.as_array().unwrap()[3..].chunks_exact(2).map(|q| (store::unpack(q[0].as_u64().unwrap() as u32, st.fighters[seat].pos, sym), q[1].as_f64().unwrap() as f32)).collect();
                all.push((seat, st, t[1].as_f64().unwrap(), t[2].as_u64() == Some(1), turns));
            }
        }
    }
    Some((v, on, all))
}
R
else
    cat >> target/audit/solver.rs <<'R'
pub type Next = (usize, State, f64, bool, Vec<(RawTurn, f32)>);
pub fn audit_next(_: &Desk, _: &Shelves, _: &State, _: u32, _: f64) -> Option<(f64, Option<[Vec<Vec<usize>>; 2]>, Vec<Next>)> { None }
R
fi
if [ -n "$MINE" ]; then
    sed 's/^fn every_turn(/fn every_turn_own(/' target/audit/solver.rs > target/audit/t.rs && mv target/audit/t.rs target/audit/solver.rs
    cat >> target/audit/solver.rs <<'R'
fn every_turn(e: &Engine, s: &State, seat: usize, r: u32, out: &mut Vec<RawTurn>) {
    crate::plain::list(kept_engine(e), s, seat, r, out)
}
R
fi
# on a branch without the checker's entry in Cargo.toml, add it
grep -q '^audit = \[\]' crates/bot/Cargo.toml || {
    awk '{ print } /^\[features\]$/ { print "audit = []" }' crates/bot/Cargo.toml > target/audit/c.toml && cp target/audit/c.toml crates/bot/Cargo.toml
    printf '\n[[bin]]\nname = "audit"\npath = "src/bin/audit/main.rs"\nrequired-features = ["audit"]\n' >> crates/bot/Cargo.toml
}
cargo build --release -p marshal --features audit --bin audit
