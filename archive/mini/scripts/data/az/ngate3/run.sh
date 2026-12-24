#!/bin/sh
# Net gate 3: gate 2's exact settings (A = k.json on columns-c n20, B = k.json on the live net,
# columns-21, tree_iters 195000, tree_ms 600, ponder 32000, ladder clock, 3 threads) on seeds
# 901000 then 902000, 60 pairs each. Then columns-c and pillars-c back to 3 threads and columns-b
# resumed on 1 with its v K scorer.
V=/Volumes/Projects/victris/data/az; N=$V/ngate3; B=$V/scratch-b
cd $N
for s in 901000 902000; do
  while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
  t0=$(date +%s)
  env ARENA_MAPS=columns-21 nice -n 15 ./arena --pairs 60 --seed $s --threads 3 --a a.json --b b.json > set$s.txt 2>&1 < /dev/null
  echo "set $s done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
done
echo 3 > $V/scratch-c/threads; echo 3 > $V/scratch-pc/threads
while pgrep -f "scratch-b/fogloop.sh" >/dev/null || pgrep -f "scratch-b/vk.sh" >/dev/null; do sleep 30; done
rm -f $B/STOP $B/STOPVK
cd /Volumes/Projects/victris
NOBASE=1 AZ=$B BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $B/fogloop.sh >> $B/run.log 2>&1 < /dev/null &
g=$(ls -d $B/columns-b/vk* | sed 's/.*vk//' | grep -E '^[0-9]+$' | sort -n | tail -1)
nohup sh $B/vk.sh $((g+5)) 99999 >> $B/vk.log 2>&1 < /dev/null &
echo "columns-c, pillars-c to 3; columns-b resumed, $(date -u +%H:%M:%SZ)" >> $N/done.txt
echo "resumed $(date -u +%H:%M:%SZ) after gate 3" >> $B/PAUSED-FOR-GATE.txt
