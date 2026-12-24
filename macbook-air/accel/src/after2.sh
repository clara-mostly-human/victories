#!/bin/zsh
# after2.sh: columns: the score taught from 8,920 solved positions, gently: only until a good turn stands a set margin above a bad one
cd /Users/me/Projects/victris/accel; O=data/hp; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; X=data/exact/lay-r2; H=data/hp/h8-1,data/hp/h8-2
export COS=1 AVG=0.99 EPS=1e-8 HPW=1 AFTER=data/exact/col30k/teach-1
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/size/long-1e3.json $O/$1.json $H $X 0 ${K:-20000} 0.0007 1 | tail -4 | grep -v "exact answers"
  for g in bl fresh; do $PY src/rank.py data/val/$g $O/$1.json "$O/$1.json+0.5*$O/$1.hp.json" | tail -2; done; $PY src/valq.py data/val/col-m0/test.bin data/val/col-m1/test.bin data/val/col-games.txt data/size/long-1e3.json $O/$1.json | tail -1 | cut -c1-200; }
$PY src/rank.py data/val/fresh data/size/long-1e3.json data/hp/a-05.json
HINGE=0.06 RW=0.5 t b1
HINGE=0.06 RW=0.5 VW=4 t b2
HINGE=0.15 RW=0.5 VW=4 t b3
date +%T
