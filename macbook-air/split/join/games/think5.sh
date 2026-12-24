#!/bin/zsh
# think5.sh ARENA SEED TICKS OUT: st18t against st18, both seats, on columns and pillars, one game at a time; time and lines by kind of turn
cd /Users/me/Projects/victris/split/join/games
export ARENA_THINK=1 ARENA_CHANGED=1 ARENA_SLOW=480
[[ $3 -gt 0 ]] && export ARENA_STOP=$3
for map in columns-21 pillars-21; do
  ARENA_MAPS=$map ./$1 --pairs 1 --seed $2 --threads 1 --a st18t.json --b st18.json > $4-$map.txt 2> $4-$map.err
done
date >> $4-pillars-21.txt
