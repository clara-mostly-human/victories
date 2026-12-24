#!/bin/zsh
# arch.sh: columns, networks of different shapes from nothing on the same lessons, 60,000 batches with the better steps: which shape learns most for its cost?
cd /Users/me/Projects/victris/accel; O=data/arch; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; N=data/fix-col/sp1,data/fix-col/sp2,data/fix-col/sp3; X=data/exact/lay-r2
while pgrep -f "src/next.sh" > /dev/null; do sleep 1; done
export COS=1 AVG=0.99 EPS=1e-8
for h in 512x256 1024x128 768x192 1024x256 1024x512; do echo "== $h $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py new:columns-21:$h $O/$h.json $N $X 0 60000 0.001 1 | grep -v "exact answers"; done; date +%T
