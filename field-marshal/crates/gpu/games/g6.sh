#!/bin/zsh
# g6.sh: a group of 32 lanes a game, for the full games
cd /Users/mike/Projects/victris/accel
one() { WIDE=1 NUDGE=$1 out/games src/games.metal $2 $3 $4 $5 $6 $A $7 $8; }
A=games/a1.bin; EXACT=games/x.1.1.64.63 one 1e-4f by_few 64 63 64 40 1 1; OVER=1024 one 1e-4f by_few 128 128 64 200 1 1
A=games/b.bin
OVER=1024 one 1e-4f by_few 256 256 64 20 3 2; OVER=1024 CELLS=60000000 one 1e-4f by_few 6000 6000 96 2 3 2;  CELLS=100000000 one 1e-4f by_few 6000 6000 96 1 3 3; K=32 CELLS=100000000 one 1e-4f by_few 6000 6000 128 1 3 3
