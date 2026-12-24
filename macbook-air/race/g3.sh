#!/bin/zsh
# g3.sh: sizes and trust of groups on all 108 at 3 ticks
cd /Users/me/Projects/victris/race; rm -f runs/g3.done
for c in "0 0" "8 1000" "8 0.3" "4 1000" "12 1000"; do set -- ${=c}
./at.sh g3_$1_$2 3 g5.txt all108.txt --mill-group $1 --mill-trust $2; done; echo done > runs/g3.done
