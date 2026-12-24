#!/bin/zsh
# series.sh NAME A B FIRST LAST [THREADS]: seeds FIRST to LAST, on all three maps, seats both ways, one seed and map after the other.
# Waits while race/gpu-long-run is there. Ends when games/stop is there. One file a seed and map; games/table.py adds them up.
cd /Users/me/Projects/victris/split/join/games
export ARENA_THINK=1 VICTRIS_STORE_BITS=22
for seed in {$4..$5}; do for map in columns-21 pillars-21 arena-21; do
  [[ -e stop ]] && exit 0
  o=out/$1-$map-$seed
  [[ -s $o.txt ]] && continue
  while [[ -e /Users/me/Projects/victris/race/gpu-long-run ]]; do sleep 5; done
  ARENA_MAPS=$map ./${ARENA:-arena-1} --pairs 1 --seed $seed --threads ${6:-2} --a $2.json --b $3.json > $o.txt 2> $o.err
done; done
