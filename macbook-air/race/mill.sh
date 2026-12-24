#!/bin/zsh
# mill.sh NAME MAX [grow3 args]: the GPU's solver on every 20th tick of the 5 games
cd /Users/me/Projects/victris/race
n=$1; m=$2; shift 2; rm -f runs/$n.jsonl
bin/fed/grow3-mill --list g5.txt --all-ticks ${STEP:-20} --maxdist 6 --max $m --bound 1 --vs songbirdx_com --one-bits 23 --entries 1500000 --budget ${BUDGET:-90} --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err
