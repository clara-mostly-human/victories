#!/bin/zsh
# prof4.sh OUT: a 4-tick CPU run on a store that holds the 3-tick layer of the same games, profiled for 10 s after 20 s
rm -rf runs/q.*(N); for f in runs/j-base.store*; do cp -R $f runs/q.store${f#runs/j-base.store}; done
bin/fed/grow3 --all-ticks 1 --maxdist 6 --max 4 --bound 1 --vs songbirdx_com --store-min 2 --one-bits 23 --near-bits 22 --entries 1500000 --budget 90 --store runs/q.store --out runs/q.jsonl --list g5.txt --threads 10 --parts 40 --grade 0 > runs/q.log 2> runs/q.err &
p=$!; sleep 20; sample $p 10 -mayDie -file $1 > /dev/null 2>&1; kill $p; wait $p 2>/dev/null
wc -l runs/q.jsonl
