#!/bin/zsh
# mvmap.sh MAP PACK: the settled table of one seeker (every entry checked on the cores), then the search: made-up boards checked,
# real boards timed and their first turn against the search of all positions
cd ~/Projects/victris/movement/field-marshal
R=~/Projects/victris/race/runs; Q=~/Projects/victris/race/quiet.sh; T=~/Projects/victris/movement-data/still
$Q target/release/still $1 $2 $T/${1%-21}-12-both-mix.still > $R/map-$1-still.txt 2>&1
$Q target/release/movegpu $1 --setups $2 --anew --check 0 --games ~/Projects/victris/split/join/corpus/lad2 > $R/map-$1-games.txt 2>&1
$Q target/release/movegpu $1 --setups $2 --check 400000 --at 1,3,6,10 --boards 12 --power 51 --seed 5 --again 1 --lasts 99 > $R/map-$1-check.txt 2>&1
$Q target/release/movegpu $1 --setups $2 --check 0 --again 1 --each 1 --whole --games ~/Projects/victris/split/join/corpus/lad2 > $R/map-$1-whole.txt 2>&1
echo over >> $R/map-$1-whole.txt
