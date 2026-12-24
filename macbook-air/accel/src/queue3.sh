#!/bin/zsh
# queue3.sh: after the match of taught.json: the control, the two networks with three times the share (with and without the
# answers that only say do nothing), the first winner on 500 other starts, and at 3,200 lines a move
cd /Users/me/Projects/victris/accel; S=data/columns.w512x256.s1.json
while pgrep -f "bin/match12 match columns-21 data/exact/r1q/taught.json" > /dev/null; do sleep 2; done
src/match500.sh data/exact/r1q/control.json $S out/m-r1.txt
src/match500.sh data/exact/r2/act-0.1-4000.json $S out/m-r1.txt
src/match500.sh data/exact/r2/all-0.1-4000.json $S out/m-r1.txt
FIRST=250 src/match500.sh data/exact/r1/mix.json $S out/m-r1.txt
src/match500.sh data/exact/r1/mix.json $S out/m-r1.txt 3200 125
