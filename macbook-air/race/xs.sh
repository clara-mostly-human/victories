#!/bin/zsh
# xs.sh BIN TICKS LINES.. [-- args]: those positions of lay.ticks one by one with every shot, waves with shots in bulk
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
export WAVE_LAZY=${WAVE_LAZY:-2} WAVE_VEILS=${WAVE_VEILS:-239}
cd /Users/me/Projects/victris/race; B=$1; T=$2; shift 2; L=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do L+=$1; shift; done; [ $# -gt 0 ] && shift
for k in $L; do sed -n ${k}p lay.ticks > runs/tree.$k; BIN=$B N=1 ./wall.sh x$k $T runs/tree.$k $@ ${SHELF:+--shelf} ${SHELF:+$SHELF} --wave-check ${CHECK:-1} --wave-nodes ${NODES:-0.3} --wave-lasts 0.3 --wave-strips 1 --wave-asked 0.3 --wave-cells 20 --wave-misses 2 --wave-todo 4 --wave-from ${FROM:-2} --wave-most ${MOST:-60} --wave-tries ${TRIES:-2} --wave-eps ${EPS:-0.01}; python3 went.py x$k; grep -a "no room\|WRONG" runs/wv_x$k.err | cut -c1-300 | head -3; done
