#!/bin/zsh
# today's way (one position at a time on the CPU) against batches on the GPU, small and big network, taken in turn, twice
cd /Users/me/Projects/victris/accel
B=target/release/batchplay; S=data/w128x64.s1.json; L=data/w512x256.s1.json
for r in 1 2; do
$B cpu arena-21 $S 9 10 0; $B gpu arena-21 $S 9 14 64 400 wide; $B cpu arena-21 $L 9 10 0; $B gpu arena-21 $L 9 14 64 400 wide; $B gpu arena-21 $L 9 14 160 400 wide
done
