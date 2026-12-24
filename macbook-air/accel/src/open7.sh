#!/bin/zsh
# open7.sh: open map: a second network from a different start, taught the corrected and the 12,800-line lessons, then the pair taught on as one 1024x512 network
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); O=data/fix-open; XO=data/exact/lay-a1; mkdir -p data/r6
nice -n 3 $PY src/mlx_big2.py data/sp-arena arena-21 data/arena.w512x256.s2.json 512 256 8 2 | tail -2
r() { echo "== r6/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r6/$1.json $3 $XO 0 $4 $5 1 | grep "$4 batches"; }
r open-o1 data/arena.w512x256.s2.json $O/sp5,$O/deep5 40000 0.001
r open-o2 data/r6/open-o1.json $O/sp5,$O/deep5 20000 0.0004
$PY src/merge.py data/merge/o5.json data/mix-open/both.json data/r6/open-o2.json
r open-pair data/merge/o5.json $O/sp5,$O/deep5 30000 0.0004
for g in sp5 deep5; do GPU=1 $PY src/ens.py $O/$g/test.bin data/next-open/plain.json data/mix-open/both.json data/r6/open-o2.json data/merge/o5.json data/r6/open-pair.json; done
date +%T
