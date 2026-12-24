#!/bin/zsh
# play.sh BIN TICKS N SEED TAG [args]: N random positions from play that the CPU has solved, in waves (TOGETHER at a time), from 2 ticks up
unsetopt bgnice; cd /Users/me/Projects/victris/race
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
B=$1; D=$2; N=$3; X=$4; T=$5; shift 5; R=$PWD
python3 play.py pick $N $X runs/pl_$T.t; cd seven
/usr/bin/time -l ../bin/fed/$B --list list.txt --ticks ../runs/pl_$T.t --vs songbirdx_com --maxdist 99 --max $D --wave ${TOGETHER:-1} --one-bits 20 --threads 1 --out ../runs/pl_$T.jsonl --wave-check 0 --wave-nodes ${NODES:-0.4} --wave-lasts ${LASTS:-0.4} --wave-plans ${PLANS:-60} --wave-strips ${STRIPS:-1} --wave-asked 0.3 --wave-cells ${CELLS:-20} --wave-misses 2 --wave-turns ${TURNS:-20} --wave-todo 4 --wave-from 2 --wave-most ${MOST:-300} --wave-tries 2 --wave-eps 0.01 $@ > ../runs/pl_$T.err 2>&1
cd $R; python3 play.py look $T
