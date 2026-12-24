#!/bin/zsh
# comb.sh: columns: the choice of turns and the score taught from the fresh solved positions together, on all three sets of lessons
cd /Users/me/Projects/victris/accel; O=data/comb; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2,data/fix-col/sp3
while pgrep -f "src/share.sh" > /dev/null; do sleep 1; done
export COS=1 AVG=0.99 EPS=1e-8 AFTER=data/exact/col30k/teach-1 HINGE=0.06 RW=0.5
t() { while [ -e out/quiet.on ]; do sleep 2; done; echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/size/long-1e3.json $O/$1.json $N data/exact/lay-f1-$2 $3 ${K:-20000} 0.0007 1 | tail -5
  for g in bl fresh; do $PY src/rank.py data/val/$g $O/$1.json | tail -1; done; $PY src/valq.py data/val/col-m0/test.bin data/val/col-m1/test.bin data/val/col-games.txt data/size/long-1e3.json $O/$1.json | tail -1 | cut -c1-200; }
VW=4 t c0 ties 0
VW=8 t c0-8 ties 0
VW=4 t c10 ties 0.10
VW=4 K=60000 t c10-long ties 0.10
date +%T
