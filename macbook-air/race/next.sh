#!/bin/zsh
# next.sh BIN TICKS LINE USE ALL: position LINE of lay.ticks and the three ticks after it in its game, each alone and with the shelf the ones before filled
cd /Users/me/Projects/victris/race; D=$2; k=$3; F=$PWD/runs/nx$k.shelf; rm -f $F; export WAVE_SHELF_USE=${4:-0} WAVE_SHELF_ALL=${5:-0} WAVE_SHELF_FROM=$D WAVE_SHELF_ROOT=1
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src} WAVE_LAZY=${WAVE_LAZY:-2} WAVE_VEILS=${WAVE_VEILS:-239}
r=($(sed -n ${k}p lay.ticks))
for n in 0 1 2 3; do echo "$r[1] $((r[2]+n)) $r[3]" > runs/tree.n$k
  for w in alone shelf; do BIN=$1 N=1 ./wall.sh n$k $D runs/tree.n$k $([ $w = shelf ] && echo --shelf $F) --wave-check 1 --wave-nodes ${NODES:-0.4} --wave-lasts 0.3 --wave-strips 1 --wave-asked 0.3 --wave-cells 20 --wave-misses 2 --wave-todo 4 --wave-from 2 --wave-most ${MOST:-100} --wave-tries ${TRIES:-2} --wave-eps ${EPS:-0.01}
  echo "+$n $w $(python3 went.py n$k | grep "$D ticks: w" | sed -E 's/hinted.*wrong/wrong/; s/^n[0-9]* //') $(tail -1 runs/wv_n$k.jsonl | sed -E 's/.*"hi":([-0-9.e]*),"lo":([-0-9.e]*).*/[\2, \1]/') $([ $w = shelf ] && ls -l $F | awk '{print $5}')"; done; done
