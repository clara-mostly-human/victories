#!/bin/zsh
# lasts.sh: how far the search is off if a power-up counts as there for good that lasts N ticks longer than every wait
cd ~/Projects/victris/movement/field-marshal
P=~/Projects/victris/movement-data/kit7/setups-columns-21.jsonl.pack
for r in 1 8 15 22 31; do echo "== $r"
~/Projects/victris/race/quiet.sh target/release/movegpu columns-21 --setups $P --check 40000 --boards 40 --power 51 --again 1 --at 1 --seed 11 | tail -3 | grep -v done
~/Projects/victris/race/quiet.sh target/release/movegpu columns-21 --setups $P --check 0 --again 2 --games ~/Projects/victris/split/join/corpus/lad2 | sed -n 3,10p | grep "one in ten over\|slowest\|hundred"; done
echo finished
