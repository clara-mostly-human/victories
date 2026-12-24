#!/bin/zsh
# try.sh BIN TICKS LINES..: one line each, short (settings from the environment)
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race; B=$1; T=$2; shift 2
for k in $@; do ./xs.sh $B $T $k | grep "$T ticks: w" | sed -E 's/ s [0-9.]+ last/ last/; s/hinted.*wrong/wrong/' ; done
