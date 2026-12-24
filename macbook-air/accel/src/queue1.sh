#!/bin/zsh
# queue1.sh: the teaching matches of 2:30 AM one after another, once the first has ended
cd /Users/me/Projects/victris/accel; S=data/columns.w512x256.s1.json; R=data/exact/r1q
while pgrep -f "bin/match12 match columns-21 data/exact/r1/mix.json" > /dev/null; do sleep 2; done
src/match500.sh $R/taught.json $S out/m-r1.txt
src/match500.sh $R/dry.json $S out/m-r1.txt
src/match500.sh $R/control.json $S out/m-r1.txt
