#!/bin/bash
# the 40 positions of check-272c with solver df8eab5c7, a store of its own; compared with 272c94643's answers
cd "$(dirname "$0")/.."
rm -f check-df8e/new.store* check-df8e/new.jsonl check-df8e/result.txt
t0=$(date +%s)
nice -n 19 ../target-df8e/release/grow3 --list arena-oldest-first.txt --ticks check-272c/ticks-lines.txt --ticks-order 1 --maxdist 6 --max 5 --lists 5 --ties 1 --bound 1 \
  --vs songbirdx_com --entries 6000000 --threads 7 --budget 60 --one-bits 24 --near-bits 24 --store check-df8e/new.store --store-min 4 \
  --store-merge 3000000 --pairs 0 --out check-df8e/new.jsonl > check-df8e/new.log 2>&1
echo "new: code $?, $(( $(date +%s) - t0 )) s, $(wc -l < check-df8e/new.jsonl) positions, $(grep -o 'other worth [0-9]*' check-df8e/new.log | sort | uniq -c | paste -sd, -)" > check-df8e/result.txt
python3 -I check/cmp.py check-272c/new.jsonl check-df8e/new.jsonl >> check-df8e/result.txt
python3 -I check/cmp.py check-272c/old.jsonl check-df8e/new.jsonl >> check-df8e/result.txt
echo ended >> check-df8e/result.txt
