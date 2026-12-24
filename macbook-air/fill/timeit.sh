#!/bin/zsh
# timeit.sh NAME BIN: 8 pillars games, fresh store, 10 threads, README args without grading
cd /Users/me/Projects/victris/fill/pillars
rm -f /tmp/t-$1.store /tmp/t-$1.store.*(N)
/usr/bin/time -p $2 --list time8.txt --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --entries 1500000 --threads 10 --budget 90 --one-bits 23 --near-bits 22 --store /tmp/t-$1.store --store-min 2 --store-merge 3000000 --pairs 0 --out t-$1.jsonl > /dev/null 2> t-$1.err
echo "$1: $(wc -l < t-$1.jsonl) positions, $(grep -E '^(real|user)' t-$1.err | tr '\n' ' ')"
