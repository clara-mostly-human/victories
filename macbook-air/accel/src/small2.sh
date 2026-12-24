#!/bin/zsh
# small2.sh: 512x256 for live, pillars and open map: taught on with all corrected lessons, half of the target from the wide network of the map
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/s1; O=data/fix-open; XO=data/exact/lay-a1
r() { echo "== s1/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/s1/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
FROM=data/r10/pil-next.json KD=0.5 r pil-half data/r6/pil-a.json $P/sp5,$P/sp6,$P/sp7 $XP 40000 0.0005
for g in $P/sp5/test.bin $P/sp6/test.bin,$P/sp7/test.bin; do GPU=1 $PY src/ens.py $g kit/nets-14/pillars-steps-plain.json data/mix-pil/new.json data/r6/pil-a.json data/s1/pil-half.json data/r10/pil-next.json; done
FROM=data/r8/open-new.json KD=0.5 r open-half data/mix-open/both.json $O/sp5,$O/sp6,$O/deep5,$O/deep6 $XO 40000 0.0005
for g in sp5 sp6 deep5; do GPU=1 $PY src/ens.py $O/$g/test.bin data/next-open/plain.json data/mix-open/both.json data/s1/open-half.json data/r8/open-new.json; done
date +%T
