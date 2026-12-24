#!/bin/zsh
# stall.sh BIN SECONDS TIMES [args]: does a run get stuck?
cd /Users/me/Projects/victris/race; b=$1; t=$2; k=$3; shift 3
for i in $(seq 1 $k); do MILL_TRIPS=${MILL_TRIPS:-50} ./split.sh st_$b$i $b --mill-listers 3 "$@" & me=$!; r=ran; s0=$(date +%s)
  for j in $(seq 1 $((t*2))); do sleep 0.5; kill -0 $me 2>/dev/null || { r=done; break; }; tail -1 runs/st_$b$i.err 2>/dev/null | grep -q ", mixed: 0, games: 0, rounds: 4" && [ $(tail -8 runs/st_$b$i.err | grep -c ", mixed: 0, games: 0, rounds: 4") -ge 6 ] && { r=STUCK; break; }; done
  pkill -P $me; wait $me 2>/dev/null; echo "$b $i: $r after $(($(date +%s)-s0)) s, $(wc -l < runs/st_$b$i.jsonl) of 75"; done
