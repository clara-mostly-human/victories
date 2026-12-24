#!/bin/zsh
cd /Users/me/Projects/victris/accel
while ! grep -qE "Finished|^error" out/build6.txt; do sleep 1; done
grep -qE "^error" out/build6.txt && { grep -A12 "^error" out/build6.txt; exit 1; }
cp target-live/release/arena bin/livearena6; cp target-live/release/marshal bin/marshal6
for x in "bigger columns-21 901" "big arena-21 902"; do set -- ${=x}
  ARENA_THINK=1 ARENA_MAPS=$2 bin/livearena6 --pairs 1 --seed $3 --threads 1 --a scout/p-$1.json --b scout/p-control.json > out/chk7-$1.txt 2>&1 &
done; wait; date +%T; cat out/chk7-*.txt
