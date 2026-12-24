#!/bin/sh
# K gate at live thinking size: A = live playbook + corner and wall shots, B = live playbook,
# both on field-marshal/models/pv, tree_ms 600, tree_iters 195000, tree_pv_ponder 32000, the
# ladder's clock (no ARENA_CLOCK). 60 pairs on seeds 900000, 3 threads; columns-21 then pillars-21.
K=/Volumes/Projects/victris/data/az/kgate
cd $K
for map in columns-21 pillars-21; do
  while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
  t0=$(date +%s)
  env ARENA_MAPS=$map nice -n 15 ./arena --pairs 60 --seed 900000 --threads 3 --a k.json --b live.json > $map.txt 2>&1 < /dev/null
  echo "$map done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
done
