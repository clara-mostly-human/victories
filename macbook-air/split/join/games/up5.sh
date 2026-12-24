#!/bin/zsh
# up5.sh PROGRAM A B: four fresh starts of both programs, 30 s of rest, then the first 20 s of a match: are the first moves late then?
cd /Users/me/Projects/victris/split/join/games
for n in 1 2 3 4; do
  o=up5-$2-$n
  START_WAIT=30000 MAP_FROM=$((1 + n % 2)) VICTRIS_SIM=/Users/me/Projects/victris/split/join/w4/sim/arena-sim.mjs node duel-up.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks $3.book.json --games 1 --workers 1 --seed 9$n --max-load 99 > $o.txt 2> $o.err &
  p=$!; sleep 52; kill $p; sleep 1
done
date > up5.done
