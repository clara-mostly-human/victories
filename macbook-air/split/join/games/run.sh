#!/bin/zsh
# run.sh OUT A B MAP PAIRS SEED [STOP]: games of two playbooks, one at a time, with the times and lines of every move
cd /Users/me/Projects/victris/split/join/games
export ARENA_THINK=1 ARENA_MAPS=$4 VICTRIS_STORE_BITS=22
[[ -n "$7" ]] && export ARENA_STOP=$7
./${ARENA:-arena-1} --pairs $5 --seed $6 --threads 1 --a $2.json --b $3.json > $1.txt 2> $1.err
echo "ended $?" >> $1.txt
