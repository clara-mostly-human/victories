#!/bin/zsh
# ref.sh NAME MAX THREADS LIST STEP: the CPU's solver (c0df7260e as the fill runs it) on the same positions
cd /Users/me/Projects/victris/race
rm -f runs/$1.jsonl
../fill/grow3-c0df7260e --list $4 --all-ticks $5 --maxdist 6 --max $2 --bound 1 --vs songbirdx_com --one-bits 23 --entries 1500000 --budget 90 --threads $3 --out runs/$1.jsonl > /dev/null 2> runs/$1.err
echo EXIT $? >> runs/$1.err
