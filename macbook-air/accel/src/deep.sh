#!/bin/zsh
# deep.sh H1 H2 SEED: the same training, on the 1,600-line games
cd /Users/me/Projects/victris/accel
/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python src/mlx_train3.py data/deepm.bin data/test128.bin data/d$1x$2.s$3.json $1 $2 12 $3 4
