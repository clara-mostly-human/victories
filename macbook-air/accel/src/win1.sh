#!/bin/zsh
cd /Users/me/Projects/victris/accel
./src/tiny.sh | tail -1
./src/live1.sh
for m in w128x64.s1 w512x256.s1; do target/release/batchplay read arena-21 data/$m.json models/$m 0; done
