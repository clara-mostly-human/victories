#!/bin/zsh
# after.sh: columns: the score taught from solved positions too (a good turn's result above a bad one's), 20,000 batches from columns-steps-plain
cd /Users/me/Projects/victris/accel; O=data/hp; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; X=data/exact/lay-r2; H=data/hp/h8-1,data/hp/h8-2
export COS=1 AVG=0.99 EPS=1e-8 HPW=1 AFTER=data/exact/col30k/teach-a
t() { echo "== $1 $(date +%T)"; nice -n 5 $PY src/mlx_tune2.py data/size/long-1e3.json $O/$1.json $H $X 0 20000 0.0007 1 | grep -v "exact answers"; }
RW=0.5 t a-05
$PY src/rank.py data/val/bl data/size/long-1e3.json data/hp/a-05.json "data/hp/a-05.json+0.5*data/hp/a-05.hp.json"
RW=2 t a-2
$PY src/rank.py data/val/bl data/hp/a-2.json "data/hp/a-2.json+0.5*data/hp/a-2.hp.json"; date +%T
