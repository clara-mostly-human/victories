#!/bin/sh
V=/Volumes/Projects/victris/data/az; X=$V/scratch-adxm
cd /Volumes/Projects/victris
ARENA_SNIPELOG=1 NOBASE=1 AZ=$X BIN=$X/bin LIVE=$X/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $X/fogloop.sh > $X/run.log 2>&1 < /dev/null &
nohup sh $V/scratch/pusheach.sh $X arena-dxm dxm 1 > $X/pusheach.out 2>&1 < /dev/null &
nohup sh $V/scratch/finishrun.sh $X arena-dxm 10 arena-dxm10-vlive-901000 > $X/finishrun.out 2>&1 < /dev/null &
nohup sh $X/vkdxm.sh > $X/vkdxm.log 2>&1 < /dev/null &
echo "$(date -u +%H:%M:%SZ) arena-dxm started on 4 threads (arena-dm2 10 -> 6)" >> $X/start.log
