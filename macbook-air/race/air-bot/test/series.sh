#!/bin/sh
# series.sh A B FIRST LAST: a seed at a time (4 games: columns, pillars, both seats), so that stopping it loses one seed. File test/halt ends it.
cd "$(dirname "$0")/.." || exit 1
s=$3
while [ "$s" -le "$4" ] && [ ! -e test/halt ]; do
  mkdir -p test/rep-$1-$2
  ARENA_MAPS=columns-21,pillars-21 ARENA_THINK=1 ARENA_REPLAYS=test/rep-$1-$2 field-marshal/target/release/arena --pairs 1 --seed "$s" --threads 1 --a test/$1.json --b test/$2.json > test/$1-$2-$s.log 2>&1
  echo "$(date +%H:%M:%S) seed $s exit $? $(grep ' - B ' test/$1-$2-$s.log)" >> test/$1-$2.txt
  s=$((s + 1))
done
echo "$(date +%H:%M:%S) series ended" >> test/$1-$2.txt
