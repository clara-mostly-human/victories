#!/bin/zsh
# r3.sh TAG [args]: three positions of a minute each at 4 ticks, with the log
cd /Users/me/Projects/victris/race
n=$1; shift; MILL_LOG=1 ./at.sh $n 4 g5.txt r3.txt --mill-solves 16 "$@"; echo done > runs/$n.done
