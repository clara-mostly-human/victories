#!/bin/zsh
# step.sh BIN TICKS LINES..: each position with TICKS to go into an empty shelf, then the next ticks of its game with one less to go each, looked up there
cd /Users/me/Projects/victris/race; B=$1; D=$2; shift 2; export WAVE_SHELF_USE=2 WAVE_SHELF_ROOT=1
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src} WAVE_LAZY=${WAVE_LAZY:-2} WAVE_VEILS=${WAVE_VEILS:-239}
for k in $@; do F=$PWD/runs/st$k.shelf; rm -f $F; r=($(sed -n ${k}p lay.ticks))
for n in 0 1 2; do d=$((D-n)); echo "$r[1] $((r[2]+n)) $r[3]" > runs/tree.s$k; export WAVE_SHELF_FROM=$d
  BIN=$B N=1 ./wall.sh s$k $d runs/tree.s$k --shelf $F --wave-check 1 --wave-nodes ${NODES:-0.4} --wave-lasts 0.3 --wave-strips 1 --wave-asked 0.3 --wave-cells 20 --wave-misses 2 --wave-todo 4 --wave-from 2 --wave-most ${MOST:-100} --wave-tries ${TRIES:-2} --wave-eps ${EPS:-0.01}
  echo "$k +$n $(python3 went.py s$k | grep "$d ticks: w" | sed -E 's/hinted.*wrong/wrong/; s/^s[0-9]* //') $(tail -1 runs/wv_s$k.jsonl | sed -E 's/.*"hi":([-0-9.e]*),"lo":([-0-9.e]*).*/[\2, \1]/') $(ls -l $F | awk '{print $5}')"; done; done
