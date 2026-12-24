#!/bin/bash
# the sixth GPU solver on the quiet machine: which split of CPU and GPU is best (split.sh), 108 positions at 4 ticks with two ways to
# feed the GPU, then 148 positions at 5 ticks against known worths until 35 minutes after the start
S=/Users/me/Projects/victris/scratch
until grep -q '^exit' $S/build-s6.log; do sleep 1; done; tail -1 $S/build-s6.log
cd $S/gpu-solver/s6/gpu-solver-src-6/set || exit 1
t0=$(date +%s); step() { echo "== $(date +%T) $*"; }
echo "e3b6fa1e0, Apple M1 Max, $(date)"; uptime
step "split.sh"; ./split.sh
step "run.sh four (MILLS=2 QOS=9)"; ./run.sh four; python3 -I who.py four 2> /dev/null
step "MILLS=2 QOS=25 run.sh four25"; MILLS=2 QOS=25 ./run.sh four25
left=$((2100 - $(date +%s) + t0)); step "known.sh five 5, $left s left"
if [ $left -gt 60 ]; then
  ./known.sh five 5 & k=$!; ( sleep $left; pkill -f 'runs/five[.]jsonl' ) & w=$!
  wait $k; pkill -P $w; kill $w 2> /dev/null
fi
step "ended"; uptime
