#!/bin/zsh
# ab1.sh BIN...: one position (oneA.ticks) twice with each program in turn, then once with every 8th trip timed kernel by kernel
cd /Users/me/Projects/victris/race
for k in 1 2; do for b in $@; do T=oneA.ticks ../accel/src/m59.sh m5_$b.$k $b 60; done; done
for b in $@; do VLAST_PROF=8 T=oneA.ticks ../accel/src/m59.sh m5_$b.p $b 60; done
