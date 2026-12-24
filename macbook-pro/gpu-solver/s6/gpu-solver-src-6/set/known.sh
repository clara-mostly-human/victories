#!/bin/zsh
# known.sh NAME [EACH] [options]: 741 positions from three maps with the CPU solver's worths at 3, 4 and
# 5 ticks (known/), one in EACH (1), to MAX ticks (5); then every worth against them
cd ${0:A:h}
n=$1; e=${2:-1}; shift; [ $# -gt 0 ] && shift; rm -f runs/$n.jsonl; m=${MILLS:-2}
MILL_LOG=1 ../field-marshal/target-gpu/release/grow3 --list g5.txt --ticks one.txt --positions columns-21=known/columns.jsonl,arena-21=known/arena.jsonl,pillars-21=known/pillars.jsonl --each $e --maxdist 99 --max ${MAX:-5} --bound 1 --slabs 0 --one-bits ${ONES:-25} --near-bits ${NEAR:-24} --entries 6000000 --budget ${BUDGET:-1500} --mills $m --mill-qos ${QOS:-9} --mill-trust 1000 --mill-solves ${SOLVES:-64} --mill-mem $((2700*m+4000)) --mill-duos $((8192/m)) --mill-misses $((32768/m)) --mill-most $((262144/m)) --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err; tail -1 runs/$n.err
python3 figures.py $n; python3 known.py $n
