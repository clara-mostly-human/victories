#!/bin/zsh
# split.sh NAME BIN [args]: 75 known positions at 5 ticks, the hard ones first (ans/split.txt)
cd /Users/me/Projects/victris/race; n=$1; b=$2; shift 2; rm -f runs/$n.jsonl
MILL_LOG=1 bin/fed/$b --list g5.txt --ticks one.txt --positions $(cat ans/split.txt) --each 1 --maxdist 99 --max 5 --bound 1 --slabs 0 --one-bits 24 --near-bits 22 --entries 6000000 --budget 1500 --out runs/$n.jsonl --mills ${MILLS:-1} --mill-qos ${QOS:-9} --mill-solves ${SOLVES:-64} --mill-mem ${MEM:-4000} "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err
