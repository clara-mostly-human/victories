#!/bin/zsh
# three.sh: my 3 minutes: where ones_play spends its time, the 59 positions at 4 ticks with and without my part in turn, and by kernel
cd /Users/me/Projects/victris/accel
src/both3.sh
src/ab59.sh 4 60 m5-prev2 m5-8
export MAX=4; VLAST_PROF=4 src/m59.sh m5_clk8 m5-8 60
