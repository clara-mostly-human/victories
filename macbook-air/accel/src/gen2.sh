#!/bin/zsh
cd /Users/me/Projects/victris/accel
target/release/azgen --out data/train2.az --net ../victories/field-marshal/models/pv/arena-21.json --map arena-21 --games 900 --iters 400 --threads 10 --seed 23
