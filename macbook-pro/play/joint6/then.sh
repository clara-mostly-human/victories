#!/bin/bash
# then.sh: after the first 30 games: if the joint search is ahead they go on (go.sh does that by itself); if not, they stop and the full grade runs first, both maps
S=/Users/me/Projects/victris/scratch; J=$S/play/joint6; cd $J
while ! grep -q 'pillars-21 6200' go.log; do sleep 1; done
a=$(cat columns-21-6000.out pillars-21-6200.out | awk '/^GAME / {s+=$3; n++} END {print (s > n / 2) ? "ahead" : "behind"}'); echo "$(date +%T) after 30 games: $a" >> go.log
[ $a = ahead ] && exit
touch stop; while pgrep -f 'joint6/go.sh|/go.sh j16384t8' > /dev/null; do sleep 1; done; sleep 2; mv stop old-stop
cd $S/waves/grade7; . $S/env.sh; export NETS=$S/live/nets WAYS="2k0t8h128w2048n512@150 j16384t8@150 j16384t8K0@150"
for m in columns-21 pillars-21; do echo "2603c1aaa, M1 Max, four solvers on the fast cores at the lowest priority" >> full-$m.head; mv grade-$m.txt lines-grade-$m.txt; f=5000; [ $m = pillars-21 ] && f=5100
  sh grade.sh $S/src-2603 grade $m $f > full-$m.out 2>&1 & P=$!
  while kill -0 $P 2>/dev/null; do   # (under 24% free memory the frost solvers go first, their answers kept; under 14% the grade)
    f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
    [ "${f:-100}" -lt 24 ] && pgrep -f 'work2.sh fast$' > /dev/null && { echo "$(date +%T) frost solvers ended with $f% free" >> full.log; $S/seven/queue/yield.sh >> full.log 2>&1; }
    [ "${f:-100}" -lt 14 ] && { echo "$(date +%T) grade ended with $f% free" >> full.log; pkill -P $P; kill $P; }
    sleep 3
  done
  echo "$(date +%T) $m $(grep -c POSITION grade-$m.txt) positions" >> full.log; done; echo "$(date +%T) done" >> full.log
