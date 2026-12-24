#!/bin/zsh
# caps.sh: games of two ticks only as far as it takes, against worked out in full
cd /Users/me/Projects/victris/race; rm -f runs/caps.done
for c in 1 0; do ./at.sh cap3_$c 3 g5.txt all108.txt --mill-solves 32 --mill-trust 1000 --mill-caps $c; done
for c in 1; do MILL_LOG=1 BUDGET=300 ./at.sh cap4_$c 4 g5.txt q4.txt --mill-solves 4 --mill-trust 1000 --mill-caps $c; done; echo done > runs/caps.done
