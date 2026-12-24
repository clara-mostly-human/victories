#!/bin/zsh
# share.sh: columns: how large a part of the training the fresh solved positions should have in teaching the choice of turns (3, 10, 20%)
cd /Users/me/Projects/victris/accel; O=data/share; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2,data/fix-col/sp3
while pgrep -f "src/after2.sh" > /dev/null; do sleep 1; done
export COS=1 AVG=0.99 EPS=1e-8
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/size/long-1e3.json $O/$1.json $N data/exact/lay-f1-$2 $3 20000 0.0007 1 | tail -5; }
t t0 ties 0
t t3 ties 0.03
t t10 ties 0.10
t t20 ties 0.20
t h10 hp1 0.10
date +%T
