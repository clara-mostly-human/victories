#!/bin/sh
# Waits for columns-c's loop to stop (STOP), pushes columns-c's last net, then starts columns-d
# from it (12,800-line lessons, 1 thread while gate 3 runs) with its scorer and pusher. Then
# waits for gate 3 to end and gives columns-d 4 threads.
V=/Volumes/Projects/victris/data/az; C=$V/scratch-c; DD=$V/scratch-d
while pgrep -f "scratch-c/fogloop.sh" >/dev/null; do sleep 30; done
touch $C/STOPVK
g=$(ls $C/columns-c | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
sh $C/pushc.sh $g < /dev/null > /dev/null 2>&1 &
pp=$!; sleep 90; touch $C/STOPPUSH; wait $pp
cp $C/columns-c/n$g.json $DD/columns-d/n0.json
echo "columns-d n0 = columns-c n$g ($(shasum -a 256 $DD/columns-d/n0.json | cut -c1-16)), $(date -u +%H:%M:%SZ)" > $DD/origin.txt
cd /Volumes/Projects/victris
NOBASE=1 AZ=$DD BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $DD/fogloop.sh > $DD/run.log 2>&1 < /dev/null &
nohup sh $DD/vkd.sh > $DD/vkd.log 2>&1 < /dev/null &
nohup sh $DD/pushd.sh > $DD/pushd.out 2>&1 < /dev/null &
while ! grep -q "columns-b resumed" $V/ngate3/done.txt 2>/dev/null; do sleep 60; done
echo 4 > $DD/threads
echo "columns-d to 4 threads $(date -u +%H:%M:%SZ)" >> $DD/origin.txt
