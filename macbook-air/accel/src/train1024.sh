#!/bin/zsh
cd /Users/me/Projects/victris/accel
while pgrep -f "^bin/match9 match columns-21" >/dev/null; do sleep 1; done
for m in pillars arena; do
  /private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python src/mlx_big.py data/sp-$m $m-21 data/$m.w1024x512.s1.json 1024 512 8 1 scout/big/$m-21.json > out/big2-$m.txt 2>&1
done
