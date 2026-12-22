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
# (its folded pairs take the turns with their parts, or before that the turns alone)
if grep -q '^struct Listed' crates/bot/src/bin/grow3.rs; then
    fold='[ours, theirs].map(|l| std::rc::Rc::new(Listed::new(c.e, l.to_vec())))'
else
    fold='[ours, theirs]'
fi
echo "fn fold_of(c: &Ctx, ours: &[RawTurn], theirs: &[RawTurn], r: u32) -> Fold { Fold::new(c, $fold, r) }" >> target/audit/solver.rs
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
