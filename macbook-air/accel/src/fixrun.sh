#!/bin/zsh
# fixrun.sh NAME MAP SEED A B TIMES: one pair of games after another at fixed lines, results added to out/fx-NAME.txt
cd /Users/me/Projects/victris/accel
for i in $(seq 0 $(($6 - 1))); do
  ARENA_THINK=1 ARENA_MAPS=$2 bin/livearena7 --pairs 1 --seed $(($3 + i)) --threads 1 --a scout/$4.json --b scout/$5.json >> out/fx-$1.txt 2>&1
done
