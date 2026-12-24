#!/bin/zsh
# batch.sh BIN TICKS N FILE [args]: N positions of FILE at once, every shot, small room; time by kernel with VLAST_PROF=1
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race; T=b$3
BIN=$1 N=$3 ./wall.sh $T $2 $4 --wave-nodes ${NODES:-0.2} --wave-lasts ${LASTS:-0.2} --wave-strips 1 --wave-asked 0.1 --wave-cells ${CELLS:-6} --wave-misses 1 --wave-todo 2 --wave-from 2 --wave-most ${MOST:-60} --wave-tries ${TRIES:-2} --wave-check ${CHECK:-0} ${@:5}
python3 went.py $T | cut -c1-${WIDE:-190}; grep -a "%" runs/wv_$T.err | tail -1; grep -a "room\|WRONG\|panick" runs/wv_$T.err | cut -c1-200 | head -3
