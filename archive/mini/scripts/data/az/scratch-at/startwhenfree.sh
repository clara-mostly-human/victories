#!/bin/sh
# Start arena-t once arena-fp's loop has stopped (its 2 threads free); then stop the every-gen pushers
# of fp and fm once their loops have stopped and their last nets are out.
V=/Volumes/Projects/victris/data/az; AT=$V/scratch-at
while pgrep -f "scratch-fp/fogloop.sh" >/dev/null; do sleep 30; done
cd /Volumes/Projects/victris
NOBASE=1 AZ=$AT BIN=$V/scratch-fm/bin LIVE=$AT/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $AT/fogloop.sh > $AT/run.log 2>&1 < /dev/null &
nohup sh $V/scratch/pusheach.sh $AT arena-t t 1 > $AT/pusheach.out 2>&1 < /dev/null &
echo "$(date -u +%H:%M:%SZ) arena-fp stopped; arena-t started" >> $AT/start.log
sleep 300; touch $V/scratch-fp/STOPEACH
while pgrep -f "scratch-fm/fogloop.sh" >/dev/null; do sleep 30; done
sleep 300; touch $V/scratch-fm/STOPEACH
echo "$(date -u +%H:%M:%SZ) arena-fm stopped" >> $AT/start.log
