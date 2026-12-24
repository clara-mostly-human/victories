#!/bin/zsh
# ab59.sh TICKS SECONDS BIN...: the 59 positions with each build in turn, twice (the first run of a build compiles its GPU programs: `start_ms`)
cd /Users/me/Projects/victris/race; export MAX=$1; s=$2; shift 2
for r in 1 2; do for b in $@; do ../accel/src/m59.sh m5_ab$MAX.$b.$r $b $s; done; done
