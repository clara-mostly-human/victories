#!/bin/zsh
# round8a.sh: columns: the 1024x512 network taught on with 525,766 more ordinary positions; the other half of the comparison gets as many from games that start in misjudged positions
cd /Users/me/Projects/victris/accel; while pgrep -f src/open8.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r8
r() { echo "== r8/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r8/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-ordinary data/r7/col-wide.json $C/sp4,$C/sp5,$C/sp6,$C/sp7 $XC 40000 0.0005
for g in sp4 sp5 sp6 sp7; do GPU=1 $PY src/ens.py $C/$g/test.bin data/r7/col-wide.json data/r8/col-ordinary.json; done
GPU=1 $PY src/ens.py data/val/starts0/test.bin data/r7/col-wide.json data/r8/col-ordinary.json
date +%T
