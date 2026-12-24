#!/bin/zsh
# ref4.sh NAME MAX THREADS STEP: the CPU's solver on the positions of mill.sh
cd /Users/me/Projects/victris/race
rm -f runs/$1.jsonl
../fill/grow3-c0df7260e --list g5.txt --all-ticks $4 --maxdist 6 --max $2 --bound 1 --vs songbirdx_com --one-bits 23 --near-bits 21 --entries 1500000 --budget ${BUDGET:-90} --threads $3 --out runs/$1.jsonl > /dev/null 2> runs/$1.err
echo EXIT $? >> runs/$1.err
