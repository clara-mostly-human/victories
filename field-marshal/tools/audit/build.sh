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
