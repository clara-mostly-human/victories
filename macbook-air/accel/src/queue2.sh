#!/bin/zsh
# queue2.sh: after the match of taught.json: the control, the solver-mix network again on 500 other starts, and at 3,200 lines a move
cd /Users/me/Projects/victris/accel; S=data/columns.w512x256.s1.json; R=data/exact/r1q
while pgrep -f "bin/match12 match columns-21 data/exact/r1q/taught.json" > /dev/null; do sleep 2; done
src/match500.sh $R/control.json $S out/m-r1.txt
FIRST=250 src/match500.sh data/exact/r1/mix.json $S out/m-r1.txt
src/match500.sh data/exact/r1/mix.json $S out/m-r1.txt 3200 125
src/match500.sh $R/dry.json $S out/m-r1.txt
