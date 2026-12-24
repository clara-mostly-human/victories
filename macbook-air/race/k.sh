#!/bin/zsh
# k.sh NAME BIN MAX SECONDS [args]: the 252 positions from the costliest hits (k252.txt, k252.ticks), to MAX ticks
cd /Users/me/Projects/victris/race; n=$1; b=$2; m=$3; q=$4; shift 4; rm -f runs/$n.jsonl
/usr/bin/time -l bin/fed/$b --list k252.txt --ticks ${T:-k252.ticks} --ticks-order 1 --maxdist 99 --max $m --bound 1 --vs songbirdx_com --budget $q --out runs/$n.jsonl "$@" > /dev/null 2> runs/$n.err
echo EXIT $? >> runs/$n.err
