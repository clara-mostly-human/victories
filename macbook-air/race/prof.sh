#!/bin/zsh
# prof.sh OUT ARGS...: a CPU run, profiled for 8 s after 12 s
o=$1; shift
rm -f runs/p.*(N)
bin/fed/grow3 --all-ticks 1 --maxdist 6 --bound 1 --vs songbirdx_com --store-min 2 --one-bits 23 --near-bits 22 --entries 1500000 --budget 90 --store runs/p.store --out runs/p.jsonl "$@" > runs/p.log 2> runs/p.err &
p=$!; sleep 12; sample $p 8 -mayDie -file $o > /dev/null 2>&1; kill $p; wait $p 2>/dev/null
wc -l runs/p.jsonl
