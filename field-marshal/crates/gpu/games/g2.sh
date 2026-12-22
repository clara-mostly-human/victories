#!/bin/zsh
# g2.sh: both kernels on the noted games, checked against the exact worths
cd /Users/mike/Projects/victris/accel; A=games/a1.bin
one() { W=$1 EXACT=games/x.$7.$8.$3.$4 out/games src/games.metal $2 $3 $4 $5 $6 $A $7 $8; }
one 1 by_lane 8 8 32 200 1 1
one 1 by_lane 16 16 32 100 1 1
one 1 by_group 16 16 32 100 1 1
one 1 by_lane 32 31 48 40 1 1
one 1 by_group 32 31 48 40 1 1
one 2 by_group 64 63 64 40 1 1
one 4 by_group 60 127 64 40 1 1
one 1 by_lane 16 16 32 40 2 2
one 1 by_group 16 16 32 40 2 2
one 1 by_lane 16 16 32 60 2 3
one 1 by_group 32 31 48 60 2 3
one 1 by_lane 16 16 32 400 2 4
