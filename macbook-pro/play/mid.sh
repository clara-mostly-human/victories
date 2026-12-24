#!/bin/bash
# between two pairs of the match (it waits at `hold`): the check with two waves at once, then the positions where the two sides are apart
cd /Users/me/Projects/victris/scratch/play
while pgrep -x play-13 > /dev/null; do sleep 1; done
../timed.sh ../waves/two-at-once.log ../waves/two-at-once.sh
W=2t8h128w2048n512; PLAY_APART=0.015 PLAY_JUDGE=1:400 ./play-17 columns-21 ../live/nets/columns-21.json 1 1 150 w8192k2 $W $W@400 $W@150 w8192k2@400 w8192k2@150 w2048k2@150 > apart1.txt 2> apart1.log
rm -f hold
