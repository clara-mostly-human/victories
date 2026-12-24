#!/bin/zsh
cd /Users/me/Projects/victris/accel
while pgrep -f "mlx_big.py data/sp-pillars" >/dev/null || pgrep -f "netbench spread arena-21" >/dev/null; do sleep 1; done
/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python src/mlx_big.py data/sp-arena arena-21 data/arena.w512x256.s1.json 512 256 8 1 scout/wide/arena-21.json scout/big/arena-21.json > out/big-arena.txt 2>&1
