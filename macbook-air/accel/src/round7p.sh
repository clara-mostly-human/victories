#!/bin/zsh
# round7p.sh: pillars: the 1024x512 pair on all corrected positions, the new teacher's among them
cd /Users/me/Projects/victris/accel; while pgrep -f src/open7.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r7
r() { echo "== r7/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r7/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r pil-wide data/r6/pil-pair.json $P/sp5,$P/sp6 $XP 50000 0.0005
for g in sp5 sp6; do GPU=1 $PY src/ens.py $P/$g/test.bin data/mix-pil/new.json data/r6/pil-a.json data/r6/pil-pair.json data/r7/pil-wide.json; done
date +%T
