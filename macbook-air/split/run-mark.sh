#!/bin/zsh
# 04afea780: the next wave handed over at a mark: GPU alone, at once (early start), after the leaves, after grow, after the walk. PART WIDTH
cd /Users/me/Projects/victris/split; export TOOL=metal-check/wavespeed-k04; B=2:8:16:16384:0
for w in 4096 8192; do SECS=50 MOVES=3 ./run-hold.sh mark$w w${w}a2,n${w}a2h$B:0:1,n${w}a2h$B:-3:1,n${w}a2h$B:-4:1 0:0; done
SECS=50 MOVES=3 ./run-hold.sh core4 w4096a2,n4096a2h2:8:16:16384:0:0:1,n4096a2h2:8:16:16384:64:0:1,n4096a2h2:8:16:16384:64:-3:1 0:0
