#!/bin/zsh
# ref5.sh NAME MAX THREADS STEP: the CPU's solver as the 5-tick fill runs it (c4fbdf637, --slabs 0)
cd /Users/me/Projects/victris/race
rm -f runs/$1.jsonl
../fill/grow3-c4fbdf637 --list ${LIST:-g5.txt} --all-ticks $4 --maxdist 6 --max $2 --bound 1 --slabs 0 --vs songbirdx_com --one-bits 24 --near-bits 24 --entries 6000000 --budget ${BUDGET:-60} --threads $3 --out runs/$1.jsonl > /dev/null 2> runs/$1.err
echo EXIT $? >> runs/$1.err
