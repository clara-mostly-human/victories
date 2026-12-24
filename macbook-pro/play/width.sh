#!/bin/bash
# what the width alone costs: 8,192 against 2,048 lines a wave, the same number of new lines a move, no clock; then the match goes on without 8,192
cd /Users/me/Projects/victris/scratch/play
while pgrep -x play-18 > /dev/null; do sleep 1; done
for k in 1 2; do for m in columns-21 pillars-21; do [ -e stop ] && exit
    ./play-18 $m ../live/nets/$m.json 1 $k 150 w8192k2@300000l w2048k2@300000l 2>> width.log | grep '^GAME' | sed "s/^/w8192k2-v-w2048k2 $m /" >> width.txt
done; done
rm -f hold; exec ./long2.sh
