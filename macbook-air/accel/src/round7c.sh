#!/bin/zsh
# round7c.sh: columns: the 1024x512 pair on all 2,019,659 corrected positions, a third of them from the new teacher
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r7
r() { echo "== r7/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r7/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-wide data/r6/col-pair.json $C/sp4,$C/sp5,$C/sp6 $XC 50000 0.0005
for g in sp4 sp5 sp6; do GPU=1 $PY src/ens.py $C/$g/test.bin data/mix-col/new.json data/r6/col-a.json data/r6/col-pair.json data/r7/col-wide.json; done
date +%T
