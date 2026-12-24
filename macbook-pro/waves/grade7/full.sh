#!/bin/bash
# full.sh: the full grade of 2603c1aaa (its grade.rs goes on after a silent GPU here), columns then pillars, with nothing else on the fast cores (beside four frost solvers the memory ran short and the GPU fell silent again and again)
S=/Users/me/Projects/victris/scratch; cd $S/waves/grade7; . $S/env.sh; export GRADE_ROOM=2000000,1200000 NETS=$S/live/nets WAYS="2k0t8h128w2048n512@150 j16384t8@150 j16384t8K0@150"
for m in columns-21 pillars-21; do F=5000; [ $m = pillars-21 ] && F=5100
  sh grade.sh $S/src-2603 grade $m $F > full-$m.out 2>&1 & P=$!
  while kill -0 $P 2>/dev/null; do   # (under 24% free memory the frost solvers go first, their answers kept; under 14% the grade)
    f=$(memory_pressure -Q | sed -n 's/.*free percentage: \([0-9]*\)%/\1/p')
    [ "${f:-100}" -lt 24 ] && pgrep -f 'work2.sh fast$' > /dev/null && { echo "$(date +%T) frost solvers ended with $f% free" >> full.log; $S/seven/queue/yield.sh >> full.log 2>&1; }
    [ "${f:-100}" -lt 14 ] && { echo "$(date +%T) grade ended with $f% free" >> full.log; pkill -P $P; kill $P; }
    sleep 3
  done
  echo "$(date +%T) $m $(grep -c POSITION grade-$m.txt) positions, $(grep -c LOST grade-$m.txt) lost" >> full.log
done; echo "$(date +%T) done" >> full.log
