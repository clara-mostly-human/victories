#!/bin/sh
# mini-check-5.sh REPO: what the live mini gets when the core searches as the bots do today (`speed`) and the GPU searches in waves (`waves`), each
# alone and both at the same moments on the same positions. About 3 minutes with nothing else on the GPU (both GPU bots out of matches). Starts no
# bot, uses no token, changes nothing outside the folder it is started from. The programs come from `mini-check-4.sh REPO build`.
# NETS: folder of the networks spy-master plays with. Writes mini-check-5.txt in the folder it is started from.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; HOME_=$PWD
NETS=${NETS:-/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d}; TICKS=${TICKS:-10}
OUT=$HOME_/mini-check-5.txt; BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples; MODELS=$HOME_/ane-of-nets
M="$MODELS/arena-21.whole.v512.mlmodelc,$MODELS/columns-21.whole.v512.mlmodelc,$MODELS/pillars-21.whole.v512.mlmodelc"
cd "$REPO" || exit 1
{ echo; git log -1 --format='%h %s'; date; uptime; } >> "$OUT" 2>&1
core() { GPUSEARCH_BUSY=1 GPUSEARCH_FROM=$1 "$BIN/speed" "$NETS" 450 0 1200000 "$TICKS" 2k0w2048n512 2>&1 | grep -v "^open\|^the games"; }
waves() { WAVES_FROM=$1 WAVES_NEW=1 WAVES_ONLY=moves WAVES_SET=share=0.1,fill=2 "$BIN/waves" "$NETS" 450 0 "$TICKS" 8192 2000000 2>&1; }
nine() { export GPUSEARCH_NINE="$M" GPUSEARCH_NINE_HOW=2:8:16:16384:0; waves "$1"; }
for way in core waves nine "core waves" "core nine"; do
  AT=$(($(date +%s) + 14)); echo "== $way, at once" >> "$OUT"; T=$(mktemp -d); N=0
  for one in $way; do N=$((N + 1)); ( $one $AT > "$T/$N" ) & done
  wait; for f in "$T"/*; do sed "s/^/$(basename "$f"): /" "$f" >> "$OUT"; done; rm -r "$T"
done
uptime >> "$OUT"; grep -c "new lines" "$OUT"
