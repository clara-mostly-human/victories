#!/bin/zsh
cd /Users/me/Projects/victris/accel
export LOOSE=1
set -e   # a failed step stops the rest
./polite.sh play2 ./src/play2.sh
./polite.sh match1 ./src/match.sh 1 250 400 400
./polite.sh w2s ./src/widths.sh 128 64 12 2
./polite.sh w2b ./src/widths.sh 512 256 12 2
./polite.sh match2 ./src/match.sh 2 250 400 400
./polite.sh match3 ./src/match.sh 1 100 200 1400
