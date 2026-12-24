#!/bin/zsh
# mq2.sh: GPU matches one after another: each line of out/m/queue2.txt "NAME MAP A.json B.json FIRST PAIRS LINES_A LINES_B", new lines may be added while it runs.
# The shots as in the live game: columns and pillars LIVE=1 (round corners and ahead), open map LEAD=1 (ahead only)
cd /Users/me/Projects/victris/accel; n=0
while true; do n=$((n+1)); l=$(sed -n "${n}p" out/m/queue2.txt); while [ -z "$l" ] || pgrep -f "bin/match1[23] match" > /dev/null; do sleep 2; l=$(sed -n "${n}p" out/m/queue2.txt); [ -e out/m/stop2 ] && exit; done
a=(${=l}); if [ $a[2] = arena-21 ]; then export LIVE=0 LEAD=1; else export LIVE=1 LEAD=0; fi; FIRST=$a[5] nice -n 3 bin/match13 match $a[2] $a[3] $a[4] $a[6] 6 $a[7] $a[8] > out/m/$a[1].txt 2>&1; done
