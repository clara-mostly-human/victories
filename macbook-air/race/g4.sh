#!/bin/zsh
# g4.sh LIST "SIZE TRUST"...: groups at 4 ticks on the positions of a list
cd /Users/me/Projects/victris/race; l=$1; shift; rm -f runs/g4.done
for c in "$@"; do set -- ${=c}
./at.sh g4_${l%.txt}_$1_$2 4 g5.txt $l --mill-group $1 --mill-trust $2; done; echo done > runs/g4.done
