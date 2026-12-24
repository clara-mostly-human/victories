#!/bin/zsh
# rest5.sh BIN SECONDS: the kdie positions a hanging run had not reached, at 5 ticks, kill rule on, without the strict check
cd /Users/me/Projects/victris/race
MAX=5 T=kdie_rest.ticks ../accel/src/m59.sh m5_rest5.$1 $1 $(($2 - 15)) --win 130 &
for i in $(seq 1 $2); do sleep 1; kill -0 $! 2>/dev/null || exit; done
pkill -f "runs/m5_rest5.$1.jsonl"
