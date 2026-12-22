#!/bin/zsh
# g5.sh: the matrix hardware on the same games
cd /Users/mike/Projects/victris/accel; A=games/a1.bin
one() { EXACT=games/x.$6.$7.$2.$8 out/games src/games_mx.metal $1 $2 $3 $4 $5 $A $6 $7; }
for r in 16 32 64 128; do one by_matrix 16 16 $r 20 1 1 16; done
for r in 32 64 128; do one by_matrix 32 31 $r 10 1 1 31; done
for r in 32 64 128; do one by_matrix 16 16 $r 10 2 3 16; done
