#!/bin/bash
# does the core keep up with fewer positions worked out ahead? 0d9853128, 5 moves a map, alone on the GPU
S=/Users/me/Projects/victris/scratch; cd $S/live/src26/field-marshal
until grep -q '^exit' $S/build26.log; do sleep 1; done
{ echo "0d9853128, Apple M1 Max, $(date)"; uptime; echo "== speed 450 100 1200000 5 2w2048,2k0w2048,3k0w2048,2x1w2048"
  target/release/examples/speed $S/live/nets 450 100 1200000 5 2w2048,2k0w2048,3k0w2048,2x1w2048; echo "exit $?"; uptime; } > $S/live/ahead-0d9853128-m1max.txt 2>&1
