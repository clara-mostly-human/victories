#!/bin/zsh
# both.sh: µs of every kernel of the last tick in saved rounds of the new code, two versions of it at a time; then the 59 positions at 4 ticks
cd /Users/me/Projects/victris/accel
out/replay out/rp4 out/rp5 30 out/take/n4 > out/r_45.txt 2>&1
out/replay out/rp5 out/rp6 30 out/take/n4 > out/r_56.txt 2>&1
out/replay out/rp7 out/rp8 30 out/take/n4 > out/r_78.txt 2>&1
out/replay out/rp4 out/rp6 30 out/take/n3 > out/r_46.txt 2>&1
MAX=4 src/m59.sh m5_t7k m5-7 60 --win 130 --mill-prove 1
MAX=4 src/m59.sh m5_t7z m5-7 60 --win 0 --mill-prove 1
