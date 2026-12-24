#!/bin/sh
# Resumes columns-b and its v K scorer when the columns-c net gate (ngate2) is done.
V=/Volumes/Projects/victris/data/az; B=$V/scratch-b
until grep -q "columns-21 done" $V/ngate2/done.txt 2>/dev/null; do sleep 60; done
while pgrep -f "scratch-b/fogloop.sh" >/dev/null || pgrep -f "scratch-b/vk.sh" >/dev/null; do sleep 30; done
rm -f $B/STOP $B/STOPVK
cd /Volumes/Projects/victris
NOBASE=1 AZ=$B BIN=$V/scratch-roam/bin LIVE=$V/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $B/fogloop.sh >> $B/run.log 2>&1 < /dev/null &
g=$(ls -d $B/columns-b/vk* | sed 's/.*vk//' | grep -E '^[0-9]+$' | sort -n | tail -1)
nohup sh $B/vk.sh $((g+5)) 99999 >> $B/vk.log 2>&1 < /dev/null &
echo "resumed $(date -u +%H:%M:%SZ)" >> $B/PAUSED-FOR-GATE.txt
