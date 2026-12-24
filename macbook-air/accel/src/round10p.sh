#!/bin/zsh
# round10p.sh: pillars: r7/pil-wide (the 59.0% one) taught on with the new teacher's next lessons (sp7)
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r10
while pgrep -f src/open9.sh > /dev/null; do sleep 1; done
echo "== r10/pil-next $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py data/r7/pil-wide.json data/r10/pil-next.json $P/sp5,$P/sp6,$P/sp7 $XP 0 50000 0.0005 1 | grep "50000 batches"
for g in sp5 sp6 sp7; do GPU=1 $PY src/ens.py $P/$g/test.bin data/mix-pil/new.json data/r7/pil-wide.json data/r10/pil-next.json; done
date +%T
