#!/bin/sh
# 1) waits for the n219 net gate's arena (pid 63963) to end and records it in ngate/done.txt;
# 2) runs the same gate for columns-c's newest net scored by vkc.sh (ngate2, columns-21);
# 3) then restarts pillars-t and gives columns-c its third thread.
V=/Volumes/Projects/victris/data/az; N=$V/ngate; N2=$V/ngate2
while kill -0 63963 2>/dev/null; do sleep 30; done
echo "columns-21 done $(date -u +%H:%M:%SZ) (n219 gate)" >> $N/done.txt
g=$(tail -1 $V/scratch-c/columns-c/vk.txt | sed 's/^n\([0-9]*\) v K.*/\1/')
cp $V/scratch-c/columns-c/n$g.json $N2/net/columns-21.json
echo "A net = columns-c n$g ($(shasum -a 256 $N2/net/columns-21.json | cut -c1-16)), started $(date -u +%H:%M:%SZ)" > $N2/origin.txt
cd $N2
while [ -e /Volumes/Projects/victris/data/run/batch.pause ]; do sleep 30; done
t0=$(date +%s)
env ARENA_MAPS=columns-21 nice -n 15 ./arena --pairs 60 --seed 900000 --threads 3 --a a.json --b b.json > columns-21.txt 2>&1 < /dev/null
echo "columns-21 done $(date -u +%H:%M:%SZ), $(( $(date +%s) - t0 ))s wall" >> done.txt
rm -f $V/scratch-t/STOP
cd /Volumes/Projects/victris
NOBASE=1 AZ=$V/scratch-t BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $V/scratch-t/fogloop.sh >> $V/scratch-t/run.log 2>&1 < /dev/null &
echo 3 > $V/scratch-c/threads
echo "pillars-t restarted, columns-c back to 3 threads, $(date -u +%H:%M:%SZ)" >> $N2/done.txt
