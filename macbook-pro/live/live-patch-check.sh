#!/bin/sh
# Builds and checks the live patch (branch claude/project-thread-xg7ap1) on a Mac, then times it.
#
#   sh live-patch-check.sh REPO NETS PLAYBOOK [PAIRS 1]
#
# REPO: a checkout of the branch, not the live bots' folder. NETS: the folder of the 512x256 networks
# (tree_pv_gpu_dir of the live bot). PLAYBOOK: the live bot's settings (spy-master.v9c.json).
# Writes everything to live-patch-check-output.txt in the folder it is started from. Starts no bot
# and uses no token. About 5 minutes of building and checks, then PAIRS x 6 whole games at the
# playbook's own time a move, one at a time (about 25 minutes for 1).
set -u
REPO=$(cd "$1" && pwd); NETS=$(cd "$2" && pwd); BOOK=$(cd "$(dirname "$3")" && pwd)/$(basename "$3"); PAIRS=${4:-1}
OUT=$PWD/live-patch-check-output.txt; DIR=$(mktemp -d)
say() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; }
run() { say "$*"; "$@" >> "$OUT" 2>&1; echo "exit $?" | tee -a "$OUT"; }
: > "$OUT"
cd "$REPO/field-marshal" || exit 1
{ git log -1 --format='%h %s'; sysctl -n machdep.cpu.brand_string; uptime; } >> "$OUT" 2>&1
run cargo build --release -p victris-gpusearch -p marshal --examples --bins
# 1. every kernel on the GPU against the processor's copy, on the small networks and on the big ones
run cargo test --release -p victris-gpusearch --test metal -- --nocapture
run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test metal -- --nocapture
run cargo test --release -p victris-gpusearch --test flow --test kernels
# 2. lines a move, with the tree kept between moves, thinking while waiting, and time over the limit
run cargo run --release -p victris-gpusearch --example speed -- "$NETS" 450 100 1000000 30
# 3. whole games of the bot with it, and the way back when the GPU is silent
run cargo test --release -p marshal --test pvflow -- --nocapture
# 4. whole games at the live bot's own time a move: the new search v the live settings
python3 - "$BOOK" "$NETS" "$DIR" <<'PY'
import json, sys
book, nets, out = sys.argv[1:]
b = json.load(open(book))
b["tree_pv_gpu_dir"] = nets
for name, more in (("live", {}), ("flow", {"tree_pv_flow": True, "tree_pv_flight": 1024})):
    json.dump({**b, **more}, open(f"{out}/{name}.json", "w"))
PY
run cargo run --release -p marshal --bin arena -- --pairs "$PAIRS" --threads 1 --a "$DIR/flow.json" --b "$DIR/live.json"
say "done: $OUT"
