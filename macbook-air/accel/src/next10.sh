#!/bin/zsh
# next10.sh START: pillars: a second 512x256 with a past of its own, old and new lessons first, then the new alone; averaged with the best one
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
K=40000 LR=0.001 t merge p-other-1 $1 $P/sp1,$P/sp2,$P/sp4 $XP $P/sp4
K=20000 LR=0.0004 t merge p-other-2 data/merge/p-other-1.json $P/sp4 $XP $P/sp4
$PY src/merge.py data/merge/p5.json data/mix-pil/new-slow.json data/merge/p-other-2.json; $PY src/ens.py $P/sp4/test.bin data/merge/p5.json | tail -1
date +%T
