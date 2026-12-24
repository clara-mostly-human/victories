#!/bin/bash
# run-live.sh PART PARTS POSITIONS THREADS [program]: the first POSITIONS of ticks.txt, this machine's share of them
set -e; cd "$(dirname "$0")"; P=${5:-./exact3}
awk -v p=$1 -v n=$2 -v m=$3 'NR<=m && int((NR-1)/2)%n==p-1' ticks.txt > live$1.txt
exec "$P" --list columns.txt --ticks live$1.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads $4 --budget 300 --one-bits 22 --near-bits 22 --price-top 1 --corner 2 --lead 256 --out live.part$1.jsonl \
  --nets small=nets/small.json:20000,big=nets/big.json:20000,x2=nets/x2.json:20000
