#!/bin/zsh
# the same 64 positions in one process: do they share their bottom ticks?
cd /Users/me/Projects/victris/race/seven
/usr/bin/time -l ../bin/fed/grow3-543a --list list.txt --ticks ../share.ticks --ticks-order 1 --maxdist 99 --max 7 --bound 1 --vs songbirdx_com --entries 32000000 --threads 1 --budget 20 --growth 4 --one-bits 24 --near-bits 25 --pairs 0 --out ../runs/share.jsonl > /dev/null 2> ../runs/share.err
echo EXIT $? >> ../runs/share.err
