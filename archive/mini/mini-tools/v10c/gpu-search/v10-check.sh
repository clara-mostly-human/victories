#!/bin/sh
# What has to be true before spy-master plays with the new search (v10), in parts of about a minute each.
# On the live machine, while spy-master is held out of matches. Starts no bot and uses no token.
#
#   sh v10-check.sh REPO PART [MAP arena-21]
#
# REPO: a checkout of claude/project-thread-xg7ap1 at 3786fcc60 or later, not the live bots' folder.
# PART: build  the programs and tests (no GPU; several minutes, any time)
#       gpu    every kernel against the processor, and a search that loses its answers three times a map
#       speed  lines a move on the three maps      ways  the same with 2 batches out and 2,048 lines waiting beside it
#       v10    v10 decides 120 ticks by itself      v12  shock-trooper's search the same way
#       both   the two at once, each in a process of its own, always thinking at the same time
#       lost   v10 while the GPU gives no answers for 0.2 s in every 3
#       games  two whole games on MAP at live time against v9's settings (about 15 minutes)
# PLAYBOOK=spy-master.v11.json in front of it: v11 in v10's place.
# Adds to v10-check-output.txt in the folder it is started from. The settings come from the files beside this script.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; MAP=${3:-arena-21}
OUT=$PWD/v10-check-output.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release; DIR=$(mktemp -d)
say() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; }
run() { say "$*"; "$@" >> "$OUT" 2>&1; say "exit $?"; }
# (the arena reads the settings at the top of a file)
python3 -I - "$HERE" "$DIR" <<'PY'
import json, os, sys
here, out = sys.argv[1:]
for name, file in (("v10", os.environ.get("PLAYBOOK", "spy-master.v10.json")), ("v9", "../spy-master.v9c.json"), ("v12", "../solver-race-loss-shock-trooper-v12-playbook.json")):
    json.dump(json.load(open(f"{here}/{file}"))["default"], open(f"{out}/{name}.json", "w"))
print(json.load(open(f"{out}/v10.json"))["tree_pv_gpu_dir"], file=open(f"{out}/nets", "w"))
PY
NETS=$(cat "$DIR/nets")
{ echo; git -C "$REPO" log -1 --format='%h %s'; uptime; sysctl -n vm.swapusage; } >> "$OUT" 2>&1
# decides: a playbook against an opponent that takes no time, both seats, 60 ticks each
decides() { env ARENA_THINK=1 ARENA_STOP=60 ARENA_MAPS="$MAP" /usr/bin/time -l "$BIN/arena" --pairs 1 --threads 1 --a "$DIR/$1.json" --b-clone 2>&1 | grep -vE "page|swaps|block|messages|signals|switches|average"; }
cd "$REPO" || exit 1
case $PART in
build) run cargo build --release -p victris-gpusearch -p marshal --examples --bins
       run cargo test --release -p victris-gpusearch --no-run
       run cargo test --release -p marshal --test pvflow --no-run ;;
gpu)   run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test metal -- --nocapture ;;
speed) run "$BIN/examples/speed" "$NETS" 450 100 500000 25 3 ;;
ways)  run "$BIN/examples/speed" "$NETS" 450 100 500000 8 3,2w2048 ;;
v10|v12) run decides "$PART" ;;
both)  say "v12 beside it:"; decides v12 > "$DIR/v12.txt" 2>&1 & run decides v10; wait; say "v12, at the same time:"; cat "$DIR/v12.txt" >> "$OUT" ;;
lost)  export ARENA_SILENT=3000,200; run decides v10 ;;
games) run env ARENA_THINK=1 ARENA_MAPS="$MAP" "$BIN/arena" --pairs 1 --threads 1 --a "$DIR/v10.json" --b "$DIR/v9.json" ;;
*) echo "no part $PART"; exit 1 ;;
esac
sysctl -n vm.swapusage >> "$OUT" 2>&1
say "done: $OUT"
