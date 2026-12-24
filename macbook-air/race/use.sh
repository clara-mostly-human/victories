#!/bin/zsh
# use.sh BIN TICKS LINE "USES": solved into an empty shelf, then again from a copy of it with each way to use it (WAVE_SHELF_USE), without the root's answer
cd /Users/me/Projects/victris/race; F=$PWD/runs/us$3.shelf; rm -f $F; export WAVE_SHELF_ROOT=0
SHELF=$F ./xs.sh $1 $2 $3 > /dev/null; python3 went.py x$3 | grep "$2 ticks: w" | sed -E 's/hinted.*wrong/wrong/' | cut -c1-200
for u in ${=4}; do cp $F $F.2; echo "use $u $(WAVE_SHELF_USE=$u SHELF=$F.2 ./xs.sh $1 $2 $3 | grep "$2 ticks: w" | sed -E 's/hinted.*wrong/wrong/' | cut -c1-200)"; done
