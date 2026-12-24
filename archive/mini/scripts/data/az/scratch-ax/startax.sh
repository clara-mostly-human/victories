#!/bin/sh
V=/Volumes/Projects/victris/data/az; AX=$V/scratch-ax
until grep -q "set 900000 done" $V/ngate5/done.txt 2>/dev/null; do sleep 30; done
cd /Volumes/Projects/victris
NOBASE=1 AZ=$AX BIN=$V/scratch-fm/bin LIVE=$AX/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $AX/fogloop.sh > $AX/run.log 2>&1 < /dev/null &
nohup sh $V/scratch/pusheach.sh $AX arena-x x 1 > $AX/pusheach.out 2>&1 < /dev/null &
nohup sh $AX/vkax.sh > $AX/vkax.log 2>&1 < /dev/null &
echo "$(date -u +%H:%M:%SZ) gate 5 set 1 done; arena-x started" >> $AX/start.log
