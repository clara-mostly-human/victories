#!/bin/zsh
# widths.sh H1 H2 EPOCHS SEED
cd /Users/me/Projects/victris/accel
/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python src/mlx_train2.py data/train2m.bin data/test.bin data/w$1x$2.s$4.json $1 $2 $3 $4 4
