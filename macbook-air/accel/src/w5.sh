#!/bin/zsh
cd /Users/me/Projects/victris/accel
out/wave2 out/rows gpu-last/field-marshal/crates/gpu/games/wave.txt ${REPS:-6} ${=T:-out/take/k6 out/take/k5} 2>&1
echo "exit $?"
