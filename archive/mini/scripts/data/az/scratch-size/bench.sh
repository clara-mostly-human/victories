#!/bin/sh
S=/Volumes/Projects/victris/data/az/scratch-size; cd $S
for r in 1 2; do for n in live w128 c64; do
  ./pvbench --net $n/arena-21.json --map arena-21 --lines 80000 --ponder 0 --ticks 20 --quiet > bench-$n-$r.txt 2>&1
  echo "$(date -u +%H:%M:%SZ) $n run $r: $(tail -1 bench-$n-$r.txt)" >> bench.log
done; done
