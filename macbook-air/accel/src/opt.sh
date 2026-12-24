#!/bin/zsh
# opt.sh: columns, plain repaired lessons, 20,000 batches: does a better way of stepping learn more? (mlx_tune.py's own way: 1.5537)
cd /Users/me/Projects/victris/accel; O=data/size; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2; X=data/exact/lay-r2
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/night1/exact.json $O/$1.json $N $X 0 ${K:-20000} $2 1 | grep -v "taught ones"; }
COS=1 AVG=0.99 t cos-4e4 0.0004
COS=1 AVG=0.99 EPS=1e-8 t eps8-1e4 0.0001
COS=1 AVG=0.99 EPS=1e-8 t eps8-4e4 0.0004
COS=1 AVG=0.99 EPS=1e-8 t eps8-1e3 0.001
date +%T
