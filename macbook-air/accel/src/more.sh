#!/bin/zsh
# the same 512x256 columns network on twice the positions, then 500 games at 400 lines against tonight's
cd /Users/me/Projects/victris/accel
PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
$PY src/mlx_big2.py data/sp-columns,data/sp-columns-more columns-21 data/columns.w512x256.x2.s1.json 512 256 8 1 data/columns.w512x256.s1.json > out/x2-columns.txt 2>&1 || exit 1
nice -n 5 bin/match10 match columns-21 data/columns.w512x256.x2.s1.json data/columns.w512x256.s1.json 250 8 400 > out/m-x2-columns.txt 2>&1
