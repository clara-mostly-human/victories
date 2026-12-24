#!/bin/zsh
# opt2.sh: columns, plain repaired lessons: larger batches and larger rates, the same number of positions as 60,000 batches of 256
cd /Users/me/Projects/victris/accel; O=data/size; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2; X=data/exact/lay-r2
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/night1/exact.json $O/$1.json $N $X 0 ${K:-20000} $2 1 | grep -v "taught ones"; }
export COS=1 AVG=0.99 EPS=1e-8
K=60000 t long-1e3 0.001
B=1024 K=15000 t b1024-2e3 0.002
B=1024 K=15000 t b1024-4e3 0.004
date +%T
