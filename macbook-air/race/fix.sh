#!/bin/zsh
# fix.sh BIN TICKS N TAG [args]: the fixed test set (fixed/fixed60.jsonl), N positions together (or a file of some of them in SET)
unsetopt bgnice
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race; B=$1; D=$2; N=$3; T=$4; shift 4
/usr/bin/time -l bin/fed/$B --list /dev/null --ticks /dev/null --positions ${SET:-columns-21=fixed/columns-21.jsonl,pillars-21=fixed/pillars-21.jsonl,arena-21=fixed/arena-21.jsonl} --maxdist 99 --max $D --wave $N --one-bits 20 --threads 1 --out runs/fx_$T.jsonl --wave-check ${CHECK:-1} --wave-nodes ${NODES:-0.4} --wave-lasts ${LASTS:-0.4} --wave-plans ${PLANS:-60} --wave-turns ${TURNS:-20} --wave-strips ${STRIPS:-1} --wave-asked 0.3 --wave-cells ${CELLS:-30} --wave-misses 2 --wave-todo 4 --wave-from ${FROM:-2} --wave-most ${MOST:-100} --wave-tries ${TRIES:-2} --wave-eps ${EPS:-0.01} $@ > runs/fx_$T.err 2>&1
python3 fix.py $T
