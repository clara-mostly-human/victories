#!/bin/zsh
cd /Users/me/Projects/victris/accel
P=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
C="--map arena-21 --init data/init.json --data data/train.az --holdout 0 --mirror 0 --epochs 3 --batch 256 --lr 0.001 --eps 0.0001"
echo "== CPU, aztrain, 10 threads"; target/release/aztrain ${=C} --threads 10 --out data/cpu.json
echo "== CPU, aztrain, 4 threads"; target/release/aztrain ${=C} --threads 4 --out data/cpu4.json | grep epoch
echo "== GPU, accelerators on"; $P src/mlx_train.py data/train.bin data/init.json data/gpu.json 3 256
echo "== GPU, accelerators on, batch 2048"; $P src/mlx_train.py data/train.bin data/init.json data/gpu2048.json 3 2048
echo "== GPU, accelerators off"; MLX_METAL_GPU_ARCH=applegpu_g16g $P src/mlx_train.py data/train.bin data/init.json data/gpuoff.json 3 256
target/release/netbench eval arena-21 data/test.az data/init.json data/cpu.json data/gpu.json data/gpu2048.json data/gpuoff.json
