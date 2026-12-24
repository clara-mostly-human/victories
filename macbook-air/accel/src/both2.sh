#!/bin/zsh
# both2.sh: the bench on a big round (rooms of 8, 12 and 16 for mixed games), all answers at 4 ticks with the kill rule on and off, then seconds
cd /Users/me/Projects/victris/accel
out/replay out/rp4 out/rp6 30 out/take/n4 > out/r_46.txt 2>&1
out/replay out/rp7 out/rp8 30 out/take/n4 > out/r_78.txt 2>&1
MAX=4 src/m59.sh m5_t7k m5-7 60 --win 130 --mill-prove 1
MAX=4 src/m59.sh m5_t7z m5-7 60 --win 0 --mill-prove 1
