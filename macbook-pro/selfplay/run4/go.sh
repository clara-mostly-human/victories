#!/bin/bash
# after the two network matches: open-map self-play with batchplay-4 (12,800 lines on a quarter of the positions, 800 on the rest)
S=/Users/me/Projects/victris/scratch; cd $S/selfplay/run4
until grep -q 'NETWORK MATCHES ENDED' $S/match/match3.out; do sleep 1; pgrep -f '[.]/match3[.]sh' > /dev/null || { sleep 3; grep -q 'NETWORK MATCHES ENDED' $S/match/match3.out || { echo "$(date +%T) the matches stopped early: no self-play"; exit 1; }; }; done
echo "$(date +%T) self-play starts"
QUICK=800 MEM=12 ./batchplay lessons arena-21 nets/arena-start.json lessons-arena4 8 256 12800 64000000 4 > lessons-arena4.log 2>&1
echo "$(date +%T) self-play ended, code $?"
