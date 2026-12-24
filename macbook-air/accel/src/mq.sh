#!/bin/zsh
# mq.sh: GPU matches one after another: each line of out/m/queue.txt "NAME MAP A.json B.json FIRST PAIRS LINES", new lines may be added while it runs
cd /Users/me/Projects/victris/accel; n=0
while true; do n=$((n+1)); l=$(sed -n "${n}p" out/m/queue.txt); while [ -z "$l" ] || pgrep -f "bin/match12 match" > /dev/null; do sleep 2; l=$(sed -n "${n}p" out/m/queue.txt); [ -e out/m/stop ] && exit; done
a=(${=l}); live=1; [ $a[2] = arena-21 ] && live=0; LIVE=$live FIRST=$a[5] nice -n 3 bin/match12 match $a[2] $a[3] $a[4] $a[6] 6 $a[7] $a[8] > out/m/$a[1].txt 2>&1; done
