#!/bin/zsh
cd /Users/me/Projects/victris/accel
for x in "3e-5f;1e-5f;1e-4f;3e-6f" "1e-5f;3e-6f;3e-5f;1e-4f" "1e-4f;1e-5f;3e-5f;3e-6f"; do echo "== $x"; SAY=1 MACROS=GOES=3,NUDGES=$x out/wave out/rows 10 1 out/take/k6 out/take/k5 2>&1 | grep "none known\|unsolved" | cut -c1-330 | awk 'NR%4==1||NR%4==2'; done
