#!/bin/zsh
# round8b.sh: columns: the same lessons as col-ordinary, three times as long at twice the rate
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r8
r() { echo "== r8/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r8/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-long data/r7/col-wide.json $C/sp4,$C/sp5,$C/sp6,$C/sp7 $XC 120000 0.001
GPU=1 $PY src/ens.py $C/sp6/test.bin,$C/sp7/test.bin data/r7/col-wide.json data/r8/col-ordinary.json data/r8/col-long.json
date +%T
