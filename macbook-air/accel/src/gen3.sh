#!/bin/zsh
# 900 games as gen2.sh plays them, but with 1,600 lines a move
cd /Users/me/Projects/victris/accel
target/release/azgen --out data/deep.az --net ../victories/field-marshal/models/pv/arena-21.json --map arena-21 --games 900 --iters 1600 --threads 10 --seed 37
