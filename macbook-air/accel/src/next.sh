#!/bin/zsh
# next.sh: pillars and open map with the better steps, on the repaired and the corrected lessons, plain first
cd /Users/me/Projects/victris/accel; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
while pgrep -f "src/opt2.sh" > /dev/null; do sleep 1; done
export COS=1 AVG=0.99 EPS=1e-8
t() { mkdir -p data/$1; echo "== $1/$2 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py $3 data/$1/$2.json $4 $5 $6 ${K:-60000} 0.001 1; }
t next-pil plain data/fix-pil/plain.json data/fix-pil/sp1,data/fix-pil/sp2,data/fix-pil/sp3 data/exact/lay-p1 0
t next-open plain data/fix-open/plain.json data/fix-open/sp,data/fix-open/sp3 data/exact/lay-a1 0
t next-col exact data/size/long-1e3.json data/fix-col/sp1,data/fix-col/sp2,data/fix-col/sp3 data/exact/lay-r2 0.03
t next-pil exact data/fix-pil/plain.json data/fix-pil/sp1,data/fix-pil/sp2,data/fix-pil/sp3 data/exact/lay-p1 0.03
date +%T
