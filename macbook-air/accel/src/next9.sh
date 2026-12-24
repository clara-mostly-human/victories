#!/bin/zsh
# next9.sh: columns: a second 512x256 with a past of its own (the untaught net trained longest), old and new lessons first, then the new alone
cd /Users/me/Projects/victris/accel; while pgrep -f src/next8.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^t()/p;/^C=/p' src/next2.sh)
K=40000 LR=0.001 t merge other-1 $1 $C/sp1,$C/sp2,$C/sp4 $XC $C/sp4
K=20000 LR=0.0004 t merge other-2 data/merge/other-1.json $C/sp4 $XC $C/sp4
$PY src/merge.py data/merge/c5.json data/mix-col/new-slow-40k.json data/merge/other-2.json; $PY src/ens.py $C/sp4/test.bin data/merge/c5.json | tail -1
date +%T
