#!/bin/zsh
# pos.sh NAME BIN MAX EACH [args]: positions with known answers (ans/), one in EACH, to MAX ticks
cd /Users/me/Projects/victris/race; n=$1; b=$2; m=$3; e=$4; shift 4; rm -f runs/$n.jsonl
MILL_LOG=1 bin/fed/$b --list g5.txt --ticks one.txt --positions ${P:-columns-21=ans/columns.jsonl,arena-21=ans/arena.jsonl,pillars-21=ans/pillars.jsonl} --each $e --maxdist 99 --max $m --bound 1 --slabs 0 --one-bits ${ONES:-24} --near-bits ${NEAR:-22} --entries 6000000 --budget ${BUDGET:-1500} --out runs/$n.jsonl --mills ${MILLS:-1} --mill-qos ${QOS:-9} --mill-solves ${SOLVES:-64} --mill-trust 1000 --mill-mem ${MEM:-4000} "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err
