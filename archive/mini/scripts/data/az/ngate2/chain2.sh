#!/bin/sh
# Replaces chain.sh's tail: waits for the columns-c n20 net gate's arena (pid 78920) to end,
# records it, gives columns-c its third thread, and starts pillars-c (scratch-pc, 3,200-line
# lessons from pillars-t's newest net) with its v K scorer and pusher. pillars-t stays stopped.
V=/Volumes/Projects/victris/data/az; N2=$V/ngate2; PC=$V/scratch-pc
while kill -0 78920 2>/dev/null; do sleep 30; done
echo "columns-21 done $(date -u +%H:%M:%SZ) (columns-c n20 gate)" >> $N2/done.txt
echo 3 > $V/scratch-c/threads
g=$(ls $V/scratch-t/pillars-t | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
cp $V/scratch-t/pillars-t/n$g.json $PC/pillars-c/n0.json
echo "pillars-c n0 = pillars-t n$g ($(shasum -a 256 $PC/pillars-c/n0.json | cut -c1-16)), $(date -u +%H:%M:%SZ)" > $PC/origin.txt
touch $PC/pillars-c/vk.txt
cd /Volumes/Projects/victris
NOBASE=1 AZ=$PC BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $PC/fogloop.sh > $PC/run.log 2>&1 < /dev/null &
nohup sh $PC/vkpc.sh > $PC/vkpc.log 2>&1 < /dev/null &
nohup sh $PC/pushpc.sh > $PC/pushpc.out 2>&1 < /dev/null &
echo "columns-c to 3 threads, pillars-c started, $(date -u +%H:%M:%SZ)" >> $N2/done.txt
