#!/bin/zsh
cd /Users/me/Projects/victris/accel
P=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
echo "=== accelerators on"; $P src/mlx_raw.py
echo "=== accelerators off"; MLX_METAL_GPU_ARCH=applegpu_g16g $P src/mlx_raw.py
