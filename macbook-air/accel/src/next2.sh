#!/bin/zsh
# next2.sh: columns and pillars on the lessons of 6:30 AM: which mix of the old repaired lessons (sp1, sp2) and the new corrected ones (sp4) teaches most
cd /Users/me/Projects/victris/accel; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; W=/private/tmp/claude-502/s/972169237430/scratchpad
export COS=1 AVG=0.99 EPS=1e-8
t() { while [ -e out/quiet.on ]; do sleep 1; done; mkdir -p data/$1; echo "== $1/$2 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $3 data/$1/$2.json $4 $5 0 ${K:-20000} ${LR:-0.001} 1 | grep batches; GPU=1 $PY src/ens.py $6/test.bin data/$1/$2.json | tail -1; }
C=data/fix-col; P=data/fix-pil; XC=data/exact/lay-r2; XP=data/exact/lay-p1
t mix-col all data/size/long-1e3.json $C/sp1,$C/sp2,$C/sp4 $XC $C/sp4
t mix-col new data/size/long-1e3.json $C/sp4 $XC $C/sp4
t mix-col more data/size/long-1e3.json $C/sp1,$C/sp2,$C/sp4,$C/sp4,$C/sp4 $XC $C/sp4
t mix-pil all data/next-pil/plain.json $P/sp1,$P/sp2,$P/sp4 $XP $P/sp4
t mix-pil new data/next-pil/plain.json $P/sp4 $XP $P/sp4
date +%T
