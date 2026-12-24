#!/bin/bash
# forest.sh: the forest tests of 0d6995e31 one after the other (all eight at once took over 5 GB and macOS warned), training stopped meanwhile and on again after
S=/Users/me/Projects/victris/scratch; . $S/env.sh; say() { echo "$(date +%T) $*"; }; O=$S/bundle/check-forest-0d6995e31-m1max.txt
echo 0 > $S/seven/queue/most; (cd $S/seven/queue; ./yield-some.sh 9); (cd $S/gsp11; ./run.sh stop | tail -1); say "training stopped"
cd $S/src-0d69/field-marshal; { time GPUSEARCH_NETS=$S/bundle/nets cargo test --release --locked -p victris-forest -- --nocapture --test-threads 1; } > $O 2>&1 & t=$!; k=0; most=0
while kill -0 $t 2>/dev/null; do sleep .5; [ $(sysctl -n kern.memorystatus_vm_pressure_level) -gt 1 ] && k=$((k+1)) || k=0; q=$(pgrep -f 'build/victris-forest/[0-9a-f]*/out/trees' | head -1); [ -n "$q" ] || continue
  m=$(top -l 1 -pid $q -stats mem 2>/dev/null | tail -1 | awk '{v=$1; f=1; if (v ~ /G/) f=1024; if (v ~ /K/) f=1/1024; printf "%d",(v+0)*f}'); f=$(memory_pressure -Q | sed -n 's/.*percentage: \([0-9]*\)%/\1/p'); [ ${m:-0} -gt $most ] && most=$m
  [ $k -ge 3 ] || [ ${m:-0} -gt 6500 ] || [ $f -lt 15 ] && { say "MEMORY ($m MB, $f% free, $k looks at level 2): the test ends"; kill $q; k=0; sleep 1; }; done
wait $t; say "forest over, exit $?, at most $most MB"; cd $S/gsp11; GAMES=160 ./run.sh; (nohup $S/gsp1/mem.sh >> $S/gsp1/mem.log 2>&1 &); echo 1 > $S/seven/queue/most; say "forest.sh over"
