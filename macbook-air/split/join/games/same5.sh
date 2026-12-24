#!/bin/zsh
# same5.sh: whole games at 600 lines on the processor by v17's own build and by the merged one with the rule off: they are to be the same games
cd /Users/me/Projects/victris/split/join/games
for n in base new; do for map in columns-21 pillars-21 arena-21; do
  mkdir -p same/$n
  ARENA_REPLAYS=same/$n ARENA_MAPS=$map nice -n 5 ./arena-same-$n --pairs 1 --seed 41 --threads 2 --a fix.json --b fix2.json > same/$n-$map.txt 2> same/$n-$map.err &
done; wait; done
date > same/done
