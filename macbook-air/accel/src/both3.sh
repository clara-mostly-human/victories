#!/bin/zsh
# both3.sh: what the kernel that plays a last tick spends its time on: stopped after the lookup, the shots in the air, the pairs; and without the tiles
cd /Users/me/Projects/victris/accel
out/replay out/cut1 out/cut2 30 out/take/n4 > out/r_c12.txt 2>&1
out/replay out/cut3 out/cut4 30 out/take/n4 > out/r_c34.txt 2>&1
out/replay out/rp7 out/rp7 30 out/take/n4 > out/r_77.txt 2>&1
