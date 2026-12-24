#!/bin/bash
# waves-05: one, two, three and four waves in a hand-over; and the version of 40 steps beside it
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets; export WAVES_ONLY=moves
echo "M1 Max, big 512x256 networks, room for 4 million positions, two hand-overs out; $(date)"
for k in 1 2 4; do echo; echo "== $k waves in a hand-over"; WAVES_SET=several=$k bin/waves-several $N 450 100 30 4096,8192 || echo "exit $?"; done
echo; echo "== 40 steps (5c7124fab and the store's move on the GPU), one wave in a hand-over"; WAVES_ONLY= bin/waves-40steps $N 450 100 30 4096,8192 || echo "exit $?"
for k in 1 2 4; do echo; echo "== $k waves in a hand-over, again, waves of 2048 and 8192"; WAVES_SET=several=$k bin/waves-several $N 450 100 30 2048,8192 || echo "exit $?"; done
uptime
