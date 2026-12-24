#!/bin/sh
# Do two batches side by side fill the GPU better? About 7 minutes on a Mac, no bot, no token.
#
#   sh side-by-side-check.sh REPO NETS
#
# REPO: a checkout of claude/project-thread-xg7ap1 (the commit that says "side by side"), not the live
# bots' folder. NETS: the folder of the 512x256 networks. Writes side-by-side-output.txt here.
set -u
REPO=$(cd "$1" && pwd); NETS=$(cd "$2" && pwd); OUT=$PWD/side-by-side-output.txt
run() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; "$@" >> "$OUT" 2>&1; echo "exit $?" | tee -a "$OUT"; }
: > "$OUT"
cd "$REPO/field-marshal" || exit 1
{ git log -1 --format='%h %s'; sysctl -n machdep.cpu.brand_string; uptime; } >> "$OUT" 2>&1
run cargo build --release -p victris-gpusearch --example speed
SPEED=${CARGO_TARGET_DIR:-target}/release/examples/speed
# every position of the GPU still as the processor has it, with two and three batches out
run cargo test --release -p victris-gpusearch --test metal -- --nocapture
run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test metal -- --nocapture
# lines a move: batches one after another (as before) and side by side, two and three out
for out in 2 3; do
    run env GPUSEARCH_TRACKED=1 "$SPEED" "$NETS" 450 100 2000000 30 $out
    run "$SPEED" "$NETS" 450 100 2000000 30 $out
done
echo "done: $OUT"
