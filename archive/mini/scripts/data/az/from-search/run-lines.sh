#!/bin/zsh
cd $HOME/Projects/victris/data/az/from-search
for k in 0 1 2 3 4 5 6 7; do ARENA_MAPS=arena-21 ARENA_REPLAYS=$HOME/Projects/victris/data/az/from-search/rep-$k taskpolicy -b nice -n 15 ./arena-pv7 --pairs 2 --seed $((7710001 + 7*k)) --threads 4 --a pb-lines-belief.json --b pb-lines-now.json > lines-$k.txt 2>&1; done
echo done > lines-done.txt
