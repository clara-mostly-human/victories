#!/bin/zsh
# g4.sh: least and largest cell given; then the full games (all moves of both sides) of 2 and 3 ticks
cd /Users/mike/Projects/victris/accel; A=games/a1.bin
one() { NUDGE=$1 out/games src/games.metal $2 $3 $4 $5 $6 $A $7 $8; }
one 1e-5f by_lane 8 8 32 200 1 1; one 1e-5f by_lane 16 16 32 100 1 1; one 1e-5f by_lane 16 16 32 40 2 2; one 1e-5f by_lane 16 16 32 60 2 3
one 1e-4f by_few 32 32 48 40 1 1; one 1e-4f by_few 64 64 64 20 1 1; one 1e-4f by_few 128 128 64 20 1 1; one 1e-4f by_few 32 32 48 40 2 3
A=games/b.bin
one 1e-5f by_lane 16 16 32 100 3 2; one 1e-4f by_few 64 64 64 20 3 2; one 1e-4f by_few 256 256 64 10 3 2; CELLS=20000000 one 1e-4f by_few 6000 6000 96 2 3 2;  CELLS=100000000 one 1e-4f by_few 6000 6000 96 1 3 3
