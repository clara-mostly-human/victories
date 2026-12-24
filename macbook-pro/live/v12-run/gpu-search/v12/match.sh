#!/bin/bash
# The next version of the GPU search against the same one line at a time, whole games at the live bots' 450 ms a move, by the
# bot's own code in both seats, one side thinking at a time.
#
#   bash match.sh REPO NETS OUT_FOLDER [PAIRS 10] [SEED 1]
#
# REPO: a checkout of the release commit (not the live bots' folder). NETS: the three 512x256 networks (NAME-21.json each).
# PAIRS x 6 games: each start on all three maps, seats swapped. Starts no bot, uses no token.
# A: groups of 8, one for every 128 lines, and 12 hand-overs ahead. B: neither. Nothing else differs.
set -eu
REPO=$(cd "$1" && pwd); NETS=$(cd "$2" && pwd); mkdir -p "$3"; OUT=$(cd "$3" && pwd); PAIRS=${4:-10}; SEED=${5:-1}
HERE=$(cd "$(dirname "$0")" && pwd)
cd "$REPO/field-marshal"
cargo build --release -p marshal --bin arena
# (a folder of networks opens its search once, with the settings of whoever asks first: so each side has its own)
for s in a b; do mkdir -p "$OUT/nets-$s"; cp "$NETS"/*-21.json "$OUT/nets-$s/"; done
python3 -I - "$HERE/../spy-master.v10.json" "$OUT" "$PWD/models/pv" <<'PY'
import json, sys
book, out, small = sys.argv[1:]
b = json.load(open(book))["default"]
b.update(tree_pv_dir=small, tree_pv_flow=True, tree_pv_flow_out=2, tree_pv_flow_waiting=2048, tree_pv_flow_ahead=0, tree_pv_flow_known=524288, tree_pv_flow_nodes=1200000)
for name, more in (("a", dict(tree_pv_flow_together=8, tree_pv_flow_heavy=128, tree_pv_flow_armed=12)), ("b", {})):
    json.dump({**b, "tree_pv_gpu_dir": f"{out}/nets-{name}", **more}, open(f"{out}/{name}.json", "w"), indent=1)
PY
{ echo '39a66fac5'; date; uptime; } | tee -a "$OUT/match-seed$SEED.txt"
ARENA_THINK=1 "${CARGO_TARGET_DIR:-target}/release/arena" --pairs "$PAIRS" --seed "$SEED" --threads 1 --a "$OUT/a.json" --b "$OUT/b.json" 2>&1 | tee -a "$OUT/match-seed$SEED.txt"
