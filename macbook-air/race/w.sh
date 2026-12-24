#!/bin/zsh
# w.sh NAME BIN SECONDS [args]: all 741 known positions at 5 ticks for so long, many at a time: how much is done
cd /Users/me/Projects/victris/race; n=$1; b=$2; t=$3; shift 3
SOLVES=${SOLVES:-256} ./pos.sh $n $b 5 1 --mill-codes 400 --mill-listers 3 "$@" & mine=$!
until grep -q " s: gpu" runs/$n.err 2>/dev/null; do sleep 0.5; done
sleep $((t-10)); pkill -P $mine
grep "s: gpu" runs/$n.err | cut -c1-${W:-330}; wc -l runs/$n.jsonl
