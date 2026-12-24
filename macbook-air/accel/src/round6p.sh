#!/bin/zsh
# round6p.sh: pillars on all 1,808,407 corrected positions, two starts
cd /Users/me/Projects/victris/accel; while pgrep -f "src/next10.sh" > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r6
r() { echo "== r6/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r6/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r pil-a data/mix-pil/new-slow.json $P/sp5 $XP 40000 0.0005
r pil-b data/mix-pil/new.json $P/sp5 $XP 40000 0.001
GPU=1 $PY src/ens.py $P/sp5/test.bin data/next-pil/plain.json data/mix-pil/new.json data/mix-pil/new-slow.json data/r6/pil-a.json data/r6/pil-b.json
date +%T
