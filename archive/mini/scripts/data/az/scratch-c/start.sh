#!/bin/sh
# Waits for the live-size K gate to finish both maps, then starts columns-c from columns-b's
# newest net (fogloop, lessons at 3,200 lines, 3 threads) and its v K scorer.
C=/Volumes/Projects/victris/data/az/scratch-c; K=/Volumes/Projects/victris/data/az/kgate
B=/Volumes/Projects/victris/data/az/scratch-b; R=/Volumes/Projects/victris/data/az/scratch-roam
while ! grep -q pillars-21 $K/done.txt 2>/dev/null; do sleep 60; done
g=$(ls $B/columns-b | sed -n 's/^n\([0-9]*\)\.json$/\1/p' | sort -n | tail -1)
cp $B/columns-b/n$g.json $C/columns-c/n0.json
echo "columns-c n0 = columns-b n$g, $(date -u +%H:%M:%SZ)" > $C/origin.txt
cd /Volumes/Projects/victris
NOBASE=1 AZ=$C BIN=$R/bin LIVE=/Volumes/Projects/victris/data/az/scratch/live PAUSE=/Volumes/Projects/victris/data/run/batch.pause nohup nice -n 15 sh $C/fogloop.sh > $C/run.log 2>&1 < /dev/null &
nohup sh $C/vkc.sh > $C/vkc.log 2>&1 < /dev/null &
