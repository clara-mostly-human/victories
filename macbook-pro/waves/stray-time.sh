#!/bin/bash
# lines a move before (waves-17) and after (waves-18) the mend of the last line of a small group, in turns
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets
{ date
for v in 17 18 17 18; do echo "== waves-$v"; WAVES_ONLY=moves WAVES_SET=both=0,several=2 ./bin/waves-$v $N 150 100 10 2048,4096,8192 3000000 columns-21,pillars-21; done
date; } > stray-time.txt 2>&1
