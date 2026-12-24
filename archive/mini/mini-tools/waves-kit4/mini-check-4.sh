#!/bin/sh
# mini-check-4.sh REPO PART: how many new lines a move of 450 ms gets on the live mini, with the Neural Engine's steps beside others and more boards
# for it. Starts no bot, uses no token, changes nothing outside the folder it is started from and REPO's build folder.
# REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with this request, not the live bots' folder.
# PART: build   programs, and the Neural Engine's models for NETS if they are not there (no GPU, any time)
#       holds   40 moves on columns, three waves of boards out, every position checked against the engine and the network (about half a minute)
#       ways    the lines (about 5 minutes): with both GPU bots out of matches, nothing else on the GPU
# NETS: folder of the networks spy-master plays with. Writes mini-check-4.txt in the folder it is started from.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); REPO=$(cd "$1" && pwd)/field-marshal; PART=$2; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; ROOM=${ROOM:-3000000}; TICKS=${TICKS:-8}
OUT=$HOME_/mini-check-4.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; MODELS=$HOME_/ane-of-nets
M="$MODELS/arena-21.whole.v512.mlmodelc,$MODELS/columns-21.whole.v512.mlmodelc,$MODELS/pillars-21.whole.v512.mlmodelc"
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
case $PART in
build) nice cargo build --release -p victris-gpusearch --examples >> "$OUT" 2>&1 || { tail -5 "$OUT"; exit 1; }
       [ -d "$MODELS/columns-21.whole.v512.mlmodelc" ] || python3 -I "$HERE/nine_models.py" "$NETS" "$HERE/ane" "$MODELS" >> "$OUT" 2>&1; ls "$MODELS" | tee -a "$OUT" ;;
holds) GPUSEARCH_NINE="$MODELS/columns-21.whole.v512.mlmodelc" GPUSEARCH_NINE_HOW=2:8:16:16384:64 "$BIN/audit" columns-21 "$NETS/columns-21.json" 1 40 150ms w8192k2 400 2>&1 | tail -5 | tee -a "$OUT" ;;
ways)  for round in 1 2; do for way in "gpu lap=0" "gpu lap=1" "nine lap=0" "nine lap=1" "nine lap=1,several=1" "nine+core lap=1" "gpu both=1,pieces=1/1/1/1" "nine both=1,pieces=1/1/1/1"; do
         set -- $way
         case $1 in gpu) N=; H=;; nine) N=$M; H=2:8:16:16384:0;; *) N=$M; H=2:8:16:16384:64;; esac
         echo "== round $round, $1, $2" >> "$OUT"
         if [ -n "$N" ]; then export GPUSEARCH_NINE="$N" GPUSEARCH_NINE_HOW="$H"; else unset GPUSEARCH_NINE GPUSEARCH_NINE_HOW; fi
         WAVES_NEW=1 WAVES_ONLY=moves WAVES_SET=share=0.1,fill=2,$2 "$BIN/waves" "$NETS" 450 0 "$TICKS" 8192 "$ROOM" >> "$OUT" 2>&1
       done; done; uptime >> "$OUT"; grep -c "new lines" "$OUT" ;;
*) echo "no part $PART"; exit 1 ;;
esac
