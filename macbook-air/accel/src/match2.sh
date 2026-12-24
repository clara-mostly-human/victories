#!/bin/zsh
# match2.sh A.json B.json PAIRS LINES
cd /Users/me/Projects/victris/accel
target/release/batchplay match arena-21 data/$1 data/$2 $3 14 $4
