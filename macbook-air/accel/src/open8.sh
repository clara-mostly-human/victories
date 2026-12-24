#!/bin/zsh
# open8.sh: open map: the 1024x512 pair taught on with the second half of the deep lessons
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); O=data/fix-open; XO=data/exact/lay-a1; mkdir -p data/r7
r() { echo "== r7/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r7/$1.json $3 $XO 0 $4 $5 1 | grep "$4 batches"; }
r open-wide data/r6/open-pair.json $O/sp5,$O/deep5,$O/deep6 40000 0.0005
for g in sp5 deep5 deep6; do GPU=1 $PY src/ens.py $O/$g/test.bin data/next-open/plain.json data/mix-open/both.json data/r6/open-pair.json data/r7/open-wide.json; done
date +%T
