#!/bin/bash
# waves-07: before (353ca1dfe) and after (the new w_split of 19991c306 with w_back without waiting, w_up), in turns, 10 moves a map
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets
echo "M1 Max, big 512x256 networks, room for 4 million positions, two hand-overs out, 2 waves in a hand-over; $(date)"
for k in 1 2; do
  echo; echo "== before, $k"; WAVES_ONLY=moves WAVES_SET=several=2 bin/waves-grow $N 450 100 10 4096,8192 || echo "exit $?"
  echo; echo "== after, $k"; WAVES_ONLY=moves WAVES_SET=several=2 bin/waves-back $N 450 100 10 4096,8192 || echo "exit $?"
done
uptime
