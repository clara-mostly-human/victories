#!/bin/sh
# mini-check-3.sh REPO PART: new lines in 450 ms on the live mini, waves that begin with 8,192, 16,384 and 32,768 lines, each with the GPU alone, with the
# Neural Engine, and with the Neural Engine and the core. Starts no bot, uses no token, changes
# nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with this request, not the live bots' folder.
# PART: build   programs and the Neural Engine's models for NETS, no GPU, any time (several minutes)
#       holds   60 moves on columns with the Neural Engine and the core beside the GPU, every position checked against the engine and the network (about a minute)
#       steps   how long each step of a wave takes, on columns (about half a minute), with nothing else on the GPU
#       ways    the lines, two rounds by turns (about 6 minutes): with spy-master out of matches, nothing else on the GPU
# NETS: folder of the networks spy-master plays with. ROOM: positions in the store (3000000 needs 2.2 GB).
# Writes mini-check-3.txt in the folder it is started from.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; ROOM=${ROOM:-3000000}; TICKS=${TICKS:-5}
OUT=$HOME_/mini-check-3.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; MODELS=$HOME_/ane-of-nets
M="$MODELS/arena-21.whole.v512.mlmodelc,$MODELS/columns-21.whole.v512.mlmodelc,$MODELS/pillars-21.whole.v512.mlmodelc"
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; sysctl -n hw.memsize vm.swapusage; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --examples >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; }
       python3 -I "$HERE/nine_models.py" "$NETS" "$HERE/ane" "$MODELS" >> "$OUT" 2>&1; ls "$MODELS" | tee -a "$OUT" ;;
holds) GPUSEARCH_NINE="$MODELS/columns-21.whole.v512.mlmodelc" GPUSEARCH_NINE_HOW=2:8:16:16384:64 "$BIN/audit" columns-21 "$NETS/columns-21.json" 1 60 150ms w16384k2 400 2>&1 | tail -5 | tee -a "$OUT" ;;
ways)  for round in 1 2; do for w in 8192 16384 32768; do for set in both=0,several=2,share=0.1,fill=2; do for with in gpu nine nine+core; do
         case $with in gpu) N=; H=;; nine) N=$M; H=2:8:16:16384:0;; *) N=$M; H=2:8:16:16384:64;; esac
         echo "== round $round, waves of $w, $set, $with" >> "$OUT"
         if [ -n "$N" ]; then export GPUSEARCH_NINE="$N" GPUSEARCH_NINE_HOW="$H"; else unset GPUSEARCH_NINE GPUSEARCH_NINE_HOW; fi
         WAVES_ONLY=moves WAVES_SET=$set "$BIN/waves" "$NETS" 450 100 "$TICKS" "$w" "$ROOM" >> "$OUT" 2>&1
       done; done; done; done; sysctl -n vm.swapusage >> "$OUT" 2>&1 ;;
steps) WAVES_ONLY=steps WAVES_SET=both=0,several=2,share=0.1,fill=2 "$BIN/waves" "$NETS" 450 100 2 8192,16384,32768 "$ROOM" columns-21 >> "$OUT" 2>&1; tail -45 "$OUT" ;;
*) echo "no part $PART"; exit 1 ;;
esac
