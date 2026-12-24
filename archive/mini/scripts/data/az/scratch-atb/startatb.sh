#!/bin/sh
V=/Volumes/Projects/victris/data/az; B=$V/scratch-atb
until [ -s $V/scratch-at/arena-t/n10.json ]; do sleep 30; done
cd /Volumes/Projects/victris
NOBASE=1 AZ=$B BIN=$V/scratch-fm/bin LIVE=$B/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $B/fogloop.sh > $B/run.log 2>&1 < /dev/null &
nohup sh $V/scratch/pusheach.sh $B arena-tb tb 1 10 > $B/pusheach.out 2>&1 < /dev/null &
nohup sh $B/vkatb.sh > $B/vkatb.log 2>&1 < /dev/null &
sleep 30; nohup sh $B/finish10.sh > $B/finish10.out 2>&1 < /dev/null &
echo "$(date -u +%H:%M:%SZ) arena-t n10 made; arena-tb started" >> $B/start.log
