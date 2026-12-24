#!/bin/zsh
# round6m.sh: the averaged pairs (1024x512) taught on as one network, on all corrected lessons, with a slow rate
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); mkdir -p data/r6
r() { echo "== r6/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r6/$1.json $3 $4 0 $5 $6 1 | grep "$5 batches"; }
r col-pair data/merge/c5.json $C/sp4,$C/sp5 $XC 30000 0.0004
$PY src/merge.py data/merge/c6.json data/r6/col-a.json data/merge/other-2.json
GPU=1 $PY src/ens.py $C/sp4/test.bin,$C/sp5/test.bin data/r6/col-pair.json data/merge/c6.json
while pgrep -f "src/round6p.sh" > /dev/null; do sleep 1; done
r pil-pair data/merge/p5.json $P/sp5 $XP 40000 0.0004
GPU=1 $PY src/ens.py $P/sp5/test.bin data/merge/p5.json data/r6/pil-pair.json
date +%T
