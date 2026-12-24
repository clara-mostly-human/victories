#!/bin/zsh
# s7.sh NAME BIN SECONDS TICKS [args]: positions of the 7-tick fill on the GPU alone, to 7 ticks, with the kill rule
cd /Users/me/Projects/victris/race/seven; n=$1; b=$2; q=$3; t=$4; shift 4; rm -f ../runs/$n.jsonl
MILL_LOG=1 /usr/bin/time -l ../bin/fed/$b --list list.txt --ticks ../$t --ticks-order 1 --maxdist 99 --max ${MAX:-7} --bound 1 --vs songbirdx_com --budget $q --out ../runs/$n.jsonl "$@" --win 130 --threads 0 --mills 1 --mill-solves 64 --mill-mem 4000 --mill-listers 2 --mill-qos 17 > /dev/null 2> ../runs/$n.err
echo EXIT $? >> ../runs/$n.err
