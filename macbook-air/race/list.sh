#!/bin/zsh
# list.sh: helpers that make lists, 2, 0, 1, 3, on four hard positions
cd /Users/me/Projects/victris/race; rm -f runs/list.done
BUDGET=300 ./at.sh lst3 3 g5.txt all108.txt --mill-solves 32 --mill-trust 1000 --mill-listers 2
for a in 2 0 3; do MILL_LOG=1 BUDGET=300 ./at.sh lst_$a 4 g5.txt q4.txt --mill-solves 4 --mill-trust 1000 --mill-listers $a; done; echo done > runs/list.done
