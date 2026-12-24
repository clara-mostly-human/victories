#!/bin/sh
# Net gate at live size, columns-21: A = k.json playbook (live + corner + wall shots) on
# columns-b n219 (net/), B = the same playbook on the live net. tree_iters 195000, tree_ms 600,
# tree_pv_ponder 32000, ladder clock, 60 pairs on seeds 900000, 3 threads. When it ends:
# pillars-t restarts (scratch-t) and columns-c goes back to 3 threads.
V=/Volumes/Projects/victris/data/az; N=$V/ngate
cd $N
while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
t0=$(date +%s)
env ARENA_MAPS=columns-21 nice -n 15 ./arena --pairs 60 --seed 900000 --threads 3 --a a.json --b b.json > columns-21.txt 2>&1 < /dev/null
echo "columns-21 done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
rm -f $V/scratch-t/STOP
cd /Volumes/Projects/victris
NOBASE=1 AZ=$V/scratch-t BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $V/scratch-t/fogloop.sh >> $V/scratch-t/run.log 2>&1 < /dev/null &
echo 3 > $V/scratch-c/threads
echo "pillars-t restarted, columns-c back to 3 threads, $(date -u +%H:%M:%SZ)" >> $N/done.txt
