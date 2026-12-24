#!/bin/zsh
# hp.sh: columns: a second output that learns how the hp difference changes over the next ticks, beside the score
cd /Users/me/Projects/victris/accel; O=data/hp; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; X=data/exact/lay-r2
lay1() { [ -e $O/$1-1/ok ] || { REPAIR=data/columns.w512x256.x2.s1.json nice -n 3 target/release/netbench spread columns-21 $O/$1-1 8 4 data/les-col/*.az && REPAIR=data/night1/exact.json nice -n 3 target/release/netbench spread columns-21 $O/$1-2 8 4 data/cloud/columns2/*.az && touch $O/$1-1/ok; } }
HP=8 lay1 h8; date +%T
export COS=1 AVG=0.99 EPS=1e-8
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/night1/exact.json $O/$1.json $2 $X 0 30000 0.001 1 | tail -4 | grep -v "exact answers"; }
HPW=1 t h8-1 $O/h8-1,$O/h8-2
HPW=4 VW=2 t h8-4 $O/h8-1,$O/h8-2
date +%T
