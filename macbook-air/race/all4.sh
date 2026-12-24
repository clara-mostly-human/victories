#!/bin/zsh
# all4.sh NAME SOLVES [args]: all 108 at 4 ticks
cd /Users/me/Projects/victris/race; n=$1; s=$2; shift 2
MILL_LOG=1 ./at.sh $n 4 g5.txt all108.txt --mill-solves $s --mill-trust 1000 "$@"; echo done > runs/$n.done
