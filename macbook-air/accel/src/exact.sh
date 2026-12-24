#!/bin/zsh
# exact.sh TICKS OUT THREADS LIMIT: what our search plays on positions solved to 5 ticks, priced exactly
A=/Users/me/Projects/victris/accel; cd /Users/me/Projects/victris/fill/columns
S=$A/scout/wide/columns-21.json; B=$A/data/columns.w512x256.s1.json; X=$A/data/columns.w512x256.x2.s1.json
exec nice -n 5 $A/bin/exact3 --list columns.txt --ticks $A/$1 --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 3000000 --threads $3 --limit $4 --budget 60 --one-bits 22 --near-bits 22 --store $A/data/exact/columns5.store --store-min 4 --store-merge 3000000 --pairs 0 --out $A/$2 \
  --nets small=$S:20000,small=$S:150000,big=$B:20000,big=$B:150000
