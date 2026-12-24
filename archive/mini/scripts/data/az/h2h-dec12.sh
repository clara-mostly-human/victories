#!/bin/sh
# Head-to-head: loop's newest net vs live net, 3200 lines, one map after another.
cd /Volumes/Projects/victris
B=data/az/bin/azmatch
for map in columns-21 pillars-21 arena-21; do
  n=data/az/$map/n244.json
  [ -f $n ] || n=data/az/$map/n243.json
  echo "$(date -u +%H:%M:%SZ) start $map a=$n" >> data/az/h2h-dec12.log
  AZ_GAMES=1 taskpolicy -b $B --a pvl:$n:3200 --b pvl:field-marshal/models/pv/$map.json:3200 --games 400 --map $map --threads 1 --seed 1 > data/az/h2h-dec12-$map.txt 2>&1
  echo "$(date -u +%H:%M:%SZ) done $map exit=$?" >> data/az/h2h-dec12.log
done
