#!/bin/zsh
# mvt.sh: builds the movement search, checks it on made-up boards and times it on the recorded ones (runs/mv5.txt, mv6.txt)
S=/private/tmp/claude-502/s/621602841417/scratchpad
R=~/Projects/victris/race/runs
P=~/Projects/victris/movement-data/kit7/setups-columns-21.jsonl.pack
zsh $S/mvb.sh; tail -1 $S/mvb.txt | grep -q "EXIT 0" || { grep -A8 "^error" $S/mvb.txt; exit 1 }
cd ~/Projects/victris/movement/field-marshal
~/Projects/victris/race/quiet.sh target/release/movegpu columns-21 --setups $P --boards ${1:-4} --check ${2:-4000} > $R/mv5.txt 2>&1
cut -c1-400 $R/mv5.txt | grep -v "^far part" | tail -5
grep -q "all done" $R/mv5.txt || exit 1
~/Projects/victris/race/quiet.sh target/release/movegpu columns-21 --setups $P --check 0 --games ~/Projects/victris/split/join/corpus/lad2 --spread > $R/mv6.txt 2>&1
sed -n 3,60p $R/mv6.txt | cut -c1-280 | grep -v Now
