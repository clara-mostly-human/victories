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
run cargo build --release -p victris-gpusearch --example speed --example steps
SPEED=${CARGO_TARGET_DIR:-target}/release/examples/speed
# every position of the GPU still as the processor has it, with two to four batches out
run cargo test --release -p victris-gpusearch --test metal -- --nocapture
run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test metal -- --nocapture
run "$(dirname "$SPEED")/steps" "$NETS" arena-21
# lines a move: 2, 3 and 4 batches out, then with the GPU kept awake
run "$SPEED" "$NETS" 450 100 1000000 12 2,3,4,2s,3s
echo "done: $OUT"
