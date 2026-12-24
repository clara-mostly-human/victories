#!/bin/zsh
# r16.sh NAME [args]: the 16 slowest positions at 4 ticks, together
cd /Users/me/Projects/victris/race; n=$1; shift; MILL_LOG=1 ./at.sh $n 4 g5.txt r16.txt --mill-solves 16 "$@"
