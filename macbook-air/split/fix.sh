#!/bin/zsh
# fix.sh NAME MAP SEED A B TIMES: pairs of games at fixed lines, one after another, results in out/fx-NAME.txt
cd /Users/me/Projects/victris/split; rm -f out/fx-$1.txt
for i in $(seq 0 $(($6 - 1))); do
  ARENA_THINK=1 ARENA_MAPS=$2 ./bin-arena-fixed --pairs 1 --seed $(($3 + i)) --threads 1 --a nets/fix-$4.json --b nets/fix-$5.json >> out/fx-$1.txt 2>&1
done
echo finished >> out/fx-$1.txt
