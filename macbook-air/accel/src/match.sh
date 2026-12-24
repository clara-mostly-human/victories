#!/bin/zsh
# match.sh SEED PAIRS LINES_BIG LINES_SMALL: 512x256 against 128x64 taught by the same positions
cd /Users/me/Projects/victris/accel
target/release/batchplay match arena-21 data/w512x256.s$1.json data/w128x64.s$1.json $2 14 $3 $4
