#!/bin/zsh
# at.sh NAME MAX LIST TICKS [args]: the GPU's solver on listed positions
cd /Users/me/Projects/victris/race/${DIR:-.}
n=$1; m=$2; l=$3; t=$4; shift 4; rm -f /Users/me/Projects/victris/race/runs/$n.jsonl
/Users/me/Projects/victris/race/bin/fed/${BIN:-grow3-mill} --list $l --ticks $t --ticks-order 1 --maxdist 6 --max $m --bound 1 --slabs 0 --vs songbirdx_com --one-bits ${ONES:-23} --near-bits ${NEAR:-21} --entries 6000000 --budget ${BUDGET:-600} --mills ${MILLS:-1} --mill-qos ${QOS:-0} --out /Users/me/Projects/victris/race/runs/$n.jsonl "$@" > /dev/null 2> /Users/me/Projects/victris/race/runs/$n.err
echo EXIT $? >> /Users/me/Projects/victris/race/runs/$n.err
