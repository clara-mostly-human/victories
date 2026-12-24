#!/bin/zsh
# size.sh: columns, what the network lacks: more steps or more weights? The same repaired lessons, no exact answers
cd /Users/me/Projects/victris/accel; O=data/size; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2; X=data/exact/lay-r2
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune.py $2 $O/$1.json $N $X 0 $3 $4 1 | grep -v "taught ones"; }
t big-24k data/columns.w1024x512.s1.json 24000 0.0004
t same-60k data/night1/exact.json 60000 0.0004
t big-60k data/columns.w1024x512.s1.json 60000 0.0004
date +%T
