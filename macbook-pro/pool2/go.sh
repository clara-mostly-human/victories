#!/bin/bash
# go.sh: training stopped (its games are kept), pool2.sh's rounds one after the other (its own list), a memory watch, then the training again
S=/Users/me/Projects/victris/scratch; . $S/env.sh; P=$S/src-2d25/field-marshal/target/release/examples/pool; cd $S/pool2; say() { echo "$(date +%T) $*"; }
until grep -q 'Finished\|^error' build.out; do sleep 1; done; grep -q Finished build.out || { say "no build"; exit 1; }
echo 0 > $S/seven/queue/most; (cd $S/seven/queue; ./yield-some.sh 9); (cd $S/gsp11; ./run.sh stop | tail -1); say "training stopped, $(memory_pressure -Q | sed -n 's/.*percentage: //p') free"; : > pool2-m1max.txt; most=0
for w in "2 512 2 8" "3 512 2 8" "4 512 2 8" "6 512 2 8" "4 512 3 8" "4 512 4 16" "6 512 4 16" "6 512 3 12"; do echo "== $w" >> pool2-m1max.txt; $P nets pillars-21 $w >> pool2-m1max.txt 2>&1 & t=$!; k=0; here=0; ended=
  while kill -0 $t 2>/dev/null; do sleep .5; [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && k=$((k+1)) || k=0
    m=$(top -l 1 -pid $t -stats mem 2>/dev/null | tail -1 | awk '{v=$1; f=1; if (v ~ /G/) f=1024; if (v ~ /K/) f=1/1024; printf "%d",(v+0)*f}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); [ ${m:-0} -gt $here ] && here=$m
    if [ $k -ge 3 ] || [ ${m:-0} -gt 6500 ] || [ $f -lt 15 ]; then say "MEMORY ($m MB, $f% free, $k looks at level 2): round $w ends"; kill $t; ended=" by my memory watch"; break; fi; done
  wait $t 2>/dev/null; x=$?; [ $x -ne 0 ] && echo "ended with $x$ended" >> pool2-m1max.txt; say "$w: exit $x, at most $here MB"; done
(cd $S/gsp11; GAMES=256 ./run.sh); (cd $S/gsp11; nohup $S/gsp1/mem.sh >> $S/gsp1/mem.log 2>&1 &); echo 1 > $S/seven/queue/most; say "training on again"; say "go.sh over"
