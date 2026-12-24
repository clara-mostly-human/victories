#!/bin/zsh
cd /Users/me/Projects/victris/accel
one() { NUDGE=1e-4f out/games src/games.metal by_few $1 $2 $3 $4 $5 $6 $7 | cut -c1-400; }
A=games/a1.bin
for f in 100 8 4; do export REFINE=$f; echo refine $f; for K in 16 24; do export K; one 128 128 128 10 $A 1 1; one 256 256 128 5 $A 2 2; one 256 256 128 5 $A 2 3; done; done
WIDE=1 REFINE=8 K=24 CELLS=100000000 one 6000 6000 128 1 games/b.bin 3 3
