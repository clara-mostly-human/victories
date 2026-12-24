#!/bin/zsh
# atc.sh NAME MAX LIST TICKS THREADS: the CPU's solver (c4fbdf637, --slabs 0) on listed positions
cd /Users/me/Projects/victris/race/${DIR:-.}
rm -f /Users/me/Projects/victris/race/runs/$1.jsonl
/Users/me/Projects/victris/fill/grow3-c4fbdf637 --list $3 --ticks $4 --ticks-order 1 --maxdist 6 --max $2 --bound 1 --slabs 0 --vs songbirdx_com --one-bits 24 --near-bits 24 --entries 6000000 --budget ${BUDGET:-300} --threads $5 --out /Users/me/Projects/victris/race/runs/$1.jsonl > /dev/null 2> /Users/me/Projects/victris/race/runs/$1.err
echo EXIT $? >> /Users/me/Projects/victris/race/runs/$1.err
