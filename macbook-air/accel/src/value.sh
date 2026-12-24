#!/bin/zsh
# value.sh: columns: which target teaches the score best? The same lessons laid out with other targets, 30,000 batches each; judged by valq.py on 820 unseen games
cd /Users/me/Projects/victris/accel; O=data/value; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; X=data/exact/lay-r2
lay1() { [ -e $O/$1-1/ok ] || { REPAIR=data/columns.w512x256.x2.s1.json nice -n 3 target/release/netbench spread columns-21 $O/$1-1 8 4 data/les-col/*.az && REPAIR=data/night1/exact.json nice -n 3 target/release/netbench spread columns-21 $O/$1-2 8 4 data/cloud/columns2/*.az && touch $O/$1-1/ok; } }
MIX=1 lay1 q; TD=0.95 lay1 td95; date +%T
export COS=1 AVG=0.99 EPS=1e-8
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/night1/exact.json $O/$1.json $2 $X 0 30000 0.001 1 | tail -4 | grep -v "exact answers"; }
H=data/fix-col/sp1,data/fix-col/sp2
t half $H
VW=4 t half-4 $H
t q $O/q-1,$O/q-2
t td95 $O/td95-1,$O/td95-2
VW=4 t td95-4 $O/td95-1,$O/td95-2
$PY src/valq.py data/val/col-m0/test.bin data/val/col-m1/test.bin data/val/col-games.txt data/night1/exact.json $O/half.json $O/half-4.json $O/q.json $O/td95.json $O/td95-4.json; date +%T
