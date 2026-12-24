#!/bin/sh
# Starts pillars-d once the debug set on seeds 902000 is done and arena-0 has been continued.
V=/Volumes/Projects/victris/data/az; PD=$V/scratch-pd; W=$V/scratch-ap/arena-p/debug-vk10
until grep -q "arena-0 continued" $W/sets-done.txt 2>/dev/null; do sleep 20; done
cd /Volumes/Projects/victris
NOBASE=1 AZ=$PD BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $PD/fogloop.sh > $PD/run.log 2>&1 < /dev/null &
nohup sh $PD/vkpd.sh > $PD/vkpd.log 2>&1 < /dev/null &
nohup sh $PD/pushpd.sh > $PD/pushpd.out 2>&1 < /dev/null &
