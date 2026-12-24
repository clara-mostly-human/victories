#!/bin/zsh
cd /Users/me/Projects/victris/accel
for s in 16 32; do out/games src/games.metal by_lane 8 8 $s 200 games/a.bin 1 1; done
out/games src/games.metal by_lane 16 16 32 100 games/a.bin 1 1
out/games src/games.metal by_lane 32 32 48 40 games/a.bin 1 1
out/games src/games.metal by_lane 16 16 32 40 games/a.bin 2 2
out/games src/games.metal by_lane 16 16 32 60 games/a.bin 2 3
