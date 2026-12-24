#!/bin/zsh
# slow.sh NAME SECS QOS MILLS...: how much of the GPU so many feeding threads fill (all 108 at 4 ticks, stopped after SECS)
cd /Users/me/Projects/victris/race; n=$1; s=$2; q=$3; shift 3
for m in "$@"; do ./fill.sh ${n}_q${q}_$m m7 $s all108.txt 32 $m $q --mill-mem $((2700*m+1500)) --mill-duos $((8192/m)) --mill-misses $((32768/m)) --mill-most $((262144/m)); uptime | sed 's/.*load/load/'; done
