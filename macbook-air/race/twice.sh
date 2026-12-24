#!/bin/zsh
# twice.sh BIN TICKS LINE: a position solved into an empty shelf, then again from it
cd /Users/me/Projects/victris/race; F=$PWD/runs/tw$3.shelf; rm -f $F
for n in 1 2; do SHELF=$F ./xs.sh $1 $2 $3 > /dev/null; python3 went.py x$3 | grep "ticks: w\|^x$3 w" | sed -E 's/hinted.*wrong/wrong/' | cut -c1-200; tail -1 runs/wv_x$3.jsonl; ls -l $F | awk '{print $5}'; done
