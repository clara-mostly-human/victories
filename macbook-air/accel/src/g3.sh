#!/bin/zsh
# g3.sh: the way that reads only the rows and columns in use, by size of the nudge
cd /Users/me/Projects/victris/accel; A=games/a1.bin
one() { NUDGE=$1 EXACT=games/x.$7.$8.$3.$4 out/games src/games.metal $2 $3 $4 $5 $6 $A $7 $8 | sed 's/exact worths/exact/'; }
for u in 0.0f 1e-5f 1e-4f 1e-3f; do echo "nudge $u"; one $u by_few 16 16 32 40 1 1; one $u by_few 64 63 64 20 1 1; one $u by_few 16 16 32 20 2 3; one $u by_lane 16 16 32 40 1 1; one $u by_lane 16 16 32 40 2 2;  done
