#!/bin/zsh
# round9b.sh: control for r8/col-ordinary and r8/col-starts: the same 40,000 batches from r7/col-wide with no new lessons at all (sp4, sp5, sp6 only)
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh)
echo "== r8/col-same $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py data/r7/col-wide.json data/r8/col-same.json $C/sp4,$C/sp5,$C/sp6 $XC 0 40000 0.0005 1 | grep "40000 batches"
for g in sp6 sp7 st1; do GPU=1 $PY src/ens.py $C/$g/test.bin data/r7/col-wide.json data/r8/col-same.json data/r8/col-ordinary.json data/r8/col-starts.json; done
$PY src/score.py data/val/games7 data/r7/col-wide.json data/r8/col-same.json data/r8/col-starts.json
date +%T
