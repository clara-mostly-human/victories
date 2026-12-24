#!/bin/zsh
# hard.sh NAME FROM MANY [options]: the GPU solver at 5 ticks on MANY of the 323 columns positions
# the Air's fill gave up on after 60 s (hard5.txt), from line FROM on; then one line for each.
cd ${0:A:h}
n=$1; tail -n +$2 hard5.txt | head -$3 > runs/$n.txt; shift 3; rm -f runs/$n.jsonl
MILL_LOG=1 ../field-marshal/target-gpu/release/grow3 --list columns.txt --ticks runs/$n.txt --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --one-bits 23 --near-bits 23 --entries 6000000 --budget ${BUDGET:-1200} --mills 1 --mill-mem 6000 --mill-qos 25 --mill-solves 8 --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err; tail -1 runs/$n.err
python3 figures.py $n
python3 -c "
import json
for l in open('runs/$n.jsonl'):
    j = json.loads(l); print(j['g'], 'tick', j['t'], [(r['d'], r.get('worth'), round(r.get('secs', 0), 1)) for r in j['rows'] if 'd' in r and r['d'] > 3])"
