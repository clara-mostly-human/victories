#!/bin/zsh
# sweep.sh BIN TICKS "ENV=.. ENV=.. [-- args]" ... : each setting once, all test positions together, then when.py of all
unsetopt bgnice; cd /Users/me/Projects/victris/race
export WAVE_THREADS=${WAVE_THREADS:-6} NODES=${NODES:-1.8} LASTS=${LASTS:-0.8} PLANS=${PLANS:-220} TURNS=${TURNS:-60} CELLS=${CELLS:-45} MOST=${MOST:-150} STRIPS=${STRIPS:-2}
B=$1; D=$2; shift 2; i=0; T=()
for c in "$@"; do i=$((i+1)); e=${c%%--*}; a=""; [[ $c == *--* ]] && a="--${c#*--}"
env ${=e} CHECK=0 ./fix.sh $B $D ${N:-59} sw$i ${=a} > /dev/null 2>&1; echo "$i: $c"; python3 when.py sw$i; done
