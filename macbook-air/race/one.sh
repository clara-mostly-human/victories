#!/bin/zsh
# one.sh BIN TICKS TAG [args]: the fixed test set one position at a time, each from 2 ticks up to TICKS; table by one.py. KIND=close|far|hard picks
unsetopt bgnice
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race; B=$1; D=$2; T=$3; shift 3
/usr/bin/time -l bin/fed/$B --list /dev/null --ticks /dev/null --positions ${SET:-columns-21=fixed/columns-21.jsonl,pillars-21=fixed/pillars-21.jsonl,arena-21=fixed/arena-21.jsonl} --maxdist 99 --max $D --wave 1 --one-bits 20 --threads 1 --out runs/on_$T.jsonl --wave-check ${CHECK:-0} --wave-nodes ${NODES:-0.4} --wave-lasts ${LASTS:-0.3} --wave-plans ${PLANS:-60} --wave-strips ${STRIPS:-1} --wave-asked 0.3 --wave-cells ${CELLS:-20} --wave-misses 2 --wave-turns ${TURNS:-20} --wave-todo 4 --wave-from ${FROM:-2} --wave-most ${MOST:-100} --wave-tries ${TRIES:-2} --wave-eps ${EPS:-0.01} $@ > runs/on_$T.err 2>&1
echo "exit $?"; python3 one.py $T
