#!/bin/sh
# The search in waves (GPU, Neural Engine and core in one search) on the live mini: does it hold, and how many lines a move.
# Run it while spy-master is held out of matches. Starts no bot, uses no token, changes nothing outside its folder.
#
#   sh mini-check.sh REPO PART
#
# REPO: a checkout of claude/project-thread-xg7ap1 at the newest commit, not the live bots' folder.
# PART: build   the programs and tests, no GPU, several minutes, any time
#       holds   the tree holds together through a game on every map, GPU alone and with the Neural Engine and the core (about a minute)
#       steps   microseconds of each step of a wave (about 20 s)
#       ways    new lines in 450 ms: GPU alone, + core, + Neural Engine, all three; by turns, waves of 4,096 and 8,192 (about 3 minutes)
#       today   the same for the search that is live now (about a minute)
# NETS=folder of the big 512x256 networks (as in spy-master's settings, tree_pv_gpu_dir). ROOM=positions in the store: 3000000 needs 2.2 GB.
# Adds to mini-check-output.txt in the folder it is started from.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; PART=$2
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu}; ROOM=${ROOM:-3000000}; TICKS=${TICKS:-6}
OUT=$PWD/mini-check-output.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release; MODELS=$HERE/ane
say() { echo "== $(date +%H:%M:%S) $*" | tee -a "$OUT"; }
run() { say "$*"; "$@" >> "$OUT" 2>&1; say "exit $?"; }
{ echo; git -C "$REPO" log -1 --format='%h %s'; uptime; sysctl -n hw.memsize vm.swapusage; } >> "$OUT" 2>&1
M="$MODELS/arena-21.whole.v512.mlmodelc,$MODELS/columns-21.whole.v512.mlmodelc,$MODELS/pillars-21.whole.v512.mlmodelc"
cd "$REPO" || exit 1
case $PART in
build) run cargo build --release -p victris-gpusearch --examples
       run cargo test --release -p victris-gpusearch --test ocean --no-run ;;
holds) run env GPUSEARCH_NETS="$NETS" cargo test --release -p victris-gpusearch --test ocean the_tree_holds -- --nocapture
       run env GPUSEARCH_NETS="$NETS" GPUSEARCH_NINE="$M" cargo test --release -p victris-gpusearch --test ocean the_tree_holds -- --nocapture ;;
steps) run env WAVES_ONLY=steps "$BIN/examples/waves" "$NETS" 450 100 "$TICKS" 4096,8192 "$ROOM" ;;
ways)  run "$BIN/examples/corenet"
       for w in 4096 8192; do
       run env WAVES_ONLY=moves "$BIN/examples/waves" "$NETS" 450 100 "$TICKS" $w "$ROOM"
       run env WAVES_ONLY=moves GPUSEARCH_NINE=core "$BIN/examples/waves" "$NETS" 450 100 "$TICKS" $w "$ROOM"
       run env WAVES_ONLY=moves GPUSEARCH_NINE="$M" GPUSEARCH_NINE_HOW=2:8:16:16384:0 "$BIN/examples/waves" "$NETS" 450 100 "$TICKS" $w "$ROOM"
       run env WAVES_ONLY=moves GPUSEARCH_NINE="$M" GPUSEARCH_NINE_HOW=2:8:16:16384:64 "$BIN/examples/waves" "$NETS" 450 100 "$TICKS" $w "$ROOM"
       done ;;
today) run "$BIN/examples/speed" "$NETS" 450 100 500000 "$TICKS" 2w2048 ;;
*) echo "no part $PART"; exit 1 ;;
esac
sysctl -n vm.swapusage >> "$OUT" 2>&1
say "done: $OUT"
