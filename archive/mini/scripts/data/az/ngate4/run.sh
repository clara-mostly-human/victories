#!/bin/sh
# Net gate 4: gate 3's exact settings (K both sides, live size, ladder clock, columns-21, 3 threads),
# A = K on columns-d n5, B = K on the live net; seeds 900000, 901000, 902000, 60 pairs each.
N=/Volumes/Projects/victris/data/az/ngate4; cd $N
for s in 900000 901000 902000; do
  t0=$(date +%s)
  env ARENA_MAPS=columns-21 nice -n 15 ./arena --pairs 60 --seed $s --threads 3 --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
done
