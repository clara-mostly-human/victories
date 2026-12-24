#!/bin/bash
# night.sh: when the mend games are over: the pool trial (guard: 6.5 GB, 15% free, a macOS warning of over a second), then gsp12's training with 256 games, my memory watch, and one frost solver
S=/Users/me/Projects/victris/scratch; . $S/env.sh; P=$S/src-7316/field-marshal; say() { echo "$(date +%T) $*"; }
until grep -q 'mend4.sh over' $S/mend/mend4.out; do sleep 1; done; say "the mend games are over"; until grep -q 'Finished\|^error' $S/pool/build.out; do sleep 1; done
if grep -q Finished $S/pool/build.out; then cd $S/pool; /bin/bash ./pool.sh $P $S/gsp11/nets > pool-m1max.txt 2>&1 & t=$!; w=0; most=0
  while kill -0 $t 2>/dev/null; do sleep .5; [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && w=$((w+1)) || w=0; q=$(pgrep -f '^target/release/examples/pool' | head -1); [ -n "$q" ] || continue
    m=$(top -l 1 -pid $q -stats mem 2>/dev/null | tail -1 | awk '{v=$1; f=1; if (v ~ /G/) f=1024; if (v ~ /K/) f=1/1024; printf "%d",(v+0)*f}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); [ ${m:-0} -gt $most ] && most=$m
    if [ $w -ge 3 ] || [ ${m:-0} -gt 6500 ] || [ $f -lt 15 ]; then say "MEMORY ($m MB, $f% free, $w looks at level 2): this round ends"; kill $q; w=0; sleep 2; fi; done; say "pool over, at most $most MB"
fi
cd $S/gsp11; GAMES=256 ./run.sh; (nohup $S/gsp1/mem.sh >> $S/gsp1/mem.log 2>&1 &); say "training started"; echo 1 > $S/seven/queue/most; say "night.sh over"
