#!/bin/zsh
# mixd.sh BIN D LINES..: one entry per position whatever the ticks to go. Each position with D ticks into an empty shelf; with D-1 alone; with D-1 from that shelf
# (deeper answers taken as they are); then the next two ticks of the game with D ticks, alone and from the shelf
cd /Users/me/Projects/victris/race; B=$1; D=$2; shift 2; export WAVE_SHELF_USE=2 WAVE_SHELF_NAME=1 WAVE_LAZY=2 WAVE_VEILS=${WAVE_VEILS:-239}
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
run() { # tag, depth, +n, shelf or -
  echo "$r[1] $((r[2]+$3)) $r[3]" > runs/tree.m$k; export WAVE_SHELF_FROM=$2
  BIN=$B N=1 ./wall.sh m$k $2 runs/tree.m$k $([ $4 = - ] || echo --shelf $4) --wave-check 1 --wave-nodes ${NODES:-0.4} --wave-lasts 0.3 --wave-strips 1 --wave-asked 0.3 --wave-cells 20 --wave-misses 2 --wave-todo 4 --wave-from 2 --wave-most ${MOST:-100} --wave-tries 2 --wave-eps ${EPS:-0.01}
  echo "$k $1 +$3 $(python3 went.py m$k | grep "$2 ticks: w" | sed -E 's/hinted.*wrong/wrong/; s/^m[0-9]* //; s/waves.*nodes/nodes/') $(tail -1 runs/wv_m$k.jsonl | sed -E 's/.*"hi":([-0-9.e]*),"lo":([-0-9.e]*).*/[\2, \1]/')"; }
for k in $@; do F=$PWD/runs/mx$k.shelf; rm -f $F; r=($(sed -n ${k}p lay.ticks))
  WAVE_SHELF_ROOT=1 run fill $D 0 $F; cp $F $F.2; run alone $((D-1)) 0 -; WAVE_SHELF_ROOT=0 run mixed $((D-1)) 0 $F.2
  for n in 1 2; do run alone $D $n -; cp $F $F.2; WAVE_SHELF_ROOT=1 run shelf $D $n $F.2; cp $F.2 $F; done; done
