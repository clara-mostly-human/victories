#!/bin/sh
# arena-p n10 v the live arena net with the cloud's books (no wander), seeds 901000 then 902000,
# 100 pairs each, 2 threads; waits while the load guard's pause file exists.
W=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/debug-vk10; cd $W
for s in 901000 902000; do
  while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
  t0=$(date +%s)
  env ARENA_MAPS=arena-21 ARENA_CLOCK=20 nice -n 15 /Volumes/Projects/victris/data/az/scratch-roam/bin/arena --pairs 100 --seed $s --threads 2 --a p10.json --b liveL.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s" >> sets-done.txt
done
