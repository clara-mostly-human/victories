#!/bin/zsh
# round9.sh: columns: r7/col-wide taught on once more, with games that start in misjudged positions in place of sp7's ordinary ones (r8/col-ordinary is the other half)
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r8
r() { echo "== r8/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r8/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-starts data/r7/col-wide.json $C/sp4,$C/sp5,$C/sp6,$C/st1 $XC 40000 0.0005
for g in sp6 sp7 st1; do GPU=1 $PY src/ens.py $C/$g/test.bin data/r7/col-wide.json data/r8/col-ordinary.json data/r8/col-starts.json; done
date +%T
