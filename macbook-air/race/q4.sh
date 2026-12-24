#!/bin/zsh
# q4.sh TAG "args" ...: four hard positions together at 4 ticks, once for each set of arguments
cd /Users/me/Projects/victris/race; t=$1; shift; rm -f runs/q4.done; k=0
for a in "$@"; do k=$((k+1)); BUDGET=200 ./at.sh q4_$t$k 4 g5.txt q4.txt --mill-solves 4 --mill-trust 1000 ${=a}; done; echo done > runs/q4.done
