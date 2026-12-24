#!/bin/bash
# between two pairs of the match: columns start 1, both seats, judged from the first move to the last by today's search with a new tree and 400 ms
cd /Users/me/Projects/victris/scratch/play
while [ $(grep -c GAME widths.txt) -lt 7 ]; do sleep 2; done
touch hold
while pgrep -x play-13 > /dev/null; do sleep 1; done
PLAY_SAY=0.3 PLAY_JUDGE=1:400 ./play-13 columns-21 ../live/nets/columns-21.json 1 1 150 w8192k2 2t8h128w2048n512 2t8h128w2048n512 > judge4.txt 2> judge4.log
rm -f hold
