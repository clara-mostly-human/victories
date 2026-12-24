#!/bin/zsh
# n1.sh BIN TICKS FILE: one position of a file (columns-21) in waves, the CPU following; env WAVE_*
export WAVE_METAL=${WAVE_METAL-/Users/me/Projects/victris/air-gpu/field-marshal/crates/gpu/src}
cd /Users/me/Projects/victris/race
WAVE_WHOLE=${WAVE_WHOLE:-0} bin/fed/$1 --list /dev/null --ticks /dev/null --positions ${MAP:-columns-21}=$3 --maxdist 99 --max $2 --wave 1 --one-bits 20 --threads 1 --out runs/n1.out --wave-nodes 0.1 --wave-lasts 0.1 --wave-strips 1 --wave-asked 0.1 --wave-cells 5 --wave-misses 1 --wave-todo 1 --wave-most 100 --wave-tries 2 --wave-eps 0.01 > runs/n1.err 2>&1; cat runs/n1.out
