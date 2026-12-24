#!/bin/bash
# kit 4 as its run.sh does it, each program ended after 60 s, then today's search on the same positions; the other jobs pause meanwhile
S=/Users/me/Projects/victris/scratch
K=$S/gpu-search/k4/gpu-search-kit4
OUT=$S/gpu-search/kit4-output.txt
go_on() { pkill -CONT -x batchplay; pkill -CONT -x grow3; echo "$(date '+%F %T') both go on" >> $S/kit.state; }
trap go_on EXIT
lim() { perl -e 'alarm shift; exec @ARGV' 60 "$@" 2>&1; c=$?; if [ $c -ne 0 ]; then echo "ENDED WITH CODE $c (142: over 60 s): $*"; fi; }
echo "$(date '+%F %T') paused for kit 4" >> $S/kit.state
pkill -STOP -x batchplay; pkill -STOP -x grow3; sleep 3
cd $K; B=metal/target/release/examples
{
  lim $B/leafcheck arena-21 arena-21.json 32768
  for m in arena-21 columns-21 pillars-21; do
    lim $B/flowrun $m $m.json 4 0.45
    for w in 1 6; do echo "$w at once"; lim $B/walkcost $m $m.json 40000 $w; done
  done
  echo "TODAY'S SEARCH, same positions, one core, idle Mac"
  for m in arena-21 columns-21 pillars-21; do lim $S/target-gpu/release/examples/same $m $m.json 4 0.45 5 512 1024; done
  echo "all done"
} > $OUT
