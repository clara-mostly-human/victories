#!/bin/zsh
# set.sh BIN: the usual checks, short lines
cd /Users/me/Projects/victris/race; export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
for k in 13 34 37 81 146 147 230; do echo "$k $(MOST=${M1:-200} ./batch.sh $1 3 1 runs/s$k.ticks | grep "3 ticks" -A1 | cut -c1-150 | sed -E 's/hinted.*wrong/wrong/' | tr '\n' ' ')"; done
MOST=300 ./batch.sh $1 3 64 share.ticks | grep "3 ticks" | cut -c1-150
MOST=300 ./try.sh $1 4 4 8 9
