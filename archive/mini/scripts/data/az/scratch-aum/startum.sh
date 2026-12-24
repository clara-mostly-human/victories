#!/bin/sh
V=/Volumes/Projects/victris/data/az; U=$V/scratch-aum
cd /Volumes/Projects/victris
NOBASE=1 AZ=$U BIN=$V/scratch-fm/bin LIVE=$U/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $U/fogloop.sh > $U/run.log 2>&1 < /dev/null &
nohup sh $V/scratch/pusheach.sh $U arena-um um 1 10 > $U/pusheach.out 2>&1 < /dev/null &
nohup sh $V/scratch/vk2.sh $U arena-um arena-um@G@ "5 10" > $U/vk2.log 2>&1 < /dev/null &
nohup sh $V/scratch/finishrun.sh $U arena-um 10 arena-um10-vlive-nowander > $U/finishrun.out 2>&1 < /dev/null &
echo "$(date -u +%H:%M:%SZ) arena-um started on 3 threads" >> $U/start.log
