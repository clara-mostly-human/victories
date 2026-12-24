#!/bin/bash
# waves-06: the game step of new positions in a dispatch of its own again (w_grow), two waves in a hand-over
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets
echo "M1 Max, big 512x256 networks, room for 4 million positions, two hand-overs out; $(date)"
echo; echo "== 2 waves in a hand-over, w_grow apart"; WAVES_SET=several=2 bin/waves-grow $N 450 100 30 4096,8192 || echo "exit $?"
echo; echo "== the same with w_grow in w_lists (as before)"; WAVES_ONLY=moves WAVES_SET=several=2 bin/waves-several $N 450 100 30 4096,8192 || echo "exit $?"
uptime
