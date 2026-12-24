#!/bin/zsh
# five.sh BIN SECONDS: 5 ticks against the CPU's answers, kill rule on, strict check; ended after SECONDS if it hangs
cd /Users/me/Projects/victris/race
MAX=5 T=kdie.ticks ../accel/src/m59.sh m5_five.$1 $1 $(($2 - 20)) --win 130 --mill-prove 1 &
for i in $(seq 1 $2); do sleep 1; kill -0 $! 2>/dev/null || exit; done
pkill -f "runs/m5_five.$1.jsonl"
