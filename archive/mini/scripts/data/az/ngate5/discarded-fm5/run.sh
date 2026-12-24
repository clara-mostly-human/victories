#!/bin/sh
# Gate 5: A = plain live playbook with arena-fm n5 as the arena-21 net, B = the live bot (plain live
# playbook, live nets); arena-21 only; live size (195,000 lines, 600 ms, ponder 32000), ladder clock,
# no wander; the arena binary of gates 2-4. 60 pairs on 900000, 901000, 902000; threads from the
# threads file before each set; replays kept per set (ARENA_REPLAYS).
N=/Volumes/Projects/victris/data/az/ngate5; cd $N
for s in 900000 901000 902000; do
  T=$(head -1 threads | tr -cd 0-9); mkdir -p replays-$s
  t0=$(date +%s); echo "set $s started $(date -u +%H:%M:%SZ) on $T threads" >> done.txt
  env ARENA_MAPS=arena-21 ARENA_REPLAYS=$N/replays-$s nice -n 15 ./arena --pairs 60 --seed $s --threads $T --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
done
