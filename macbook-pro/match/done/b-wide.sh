#!/bin/bash
# what does a wider network cost? 0d9853128 pads today's networks with neurons of no weight, so the search goes the same way
S=/Users/me/Projects/victris/scratch; cd $S/live/src26/field-marshal
until grep -q '^exit' $S/build26.log; do sleep 1; done
{ echo "0d9853128, Apple M1 Max, $(date)"; uptime
  for n in "" 1024x256 1024x512 1024x1024; do
    echo "== GPUSEARCH_SIZE=${n:-(not set, 512x256)} speed 450 100 1200000 6 2w2048,2k0w2048,2k0w2048n512"
    if [ -n "$n" ]; then export GPUSEARCH_SIZE=$n; else unset GPUSEARCH_SIZE; fi
    target/release/examples/speed $S/live/nets 450 100 1200000 6 2w2048,2k0w2048,2k0w2048n512; echo "exit $?"
  done; uptime; } > $S/live/wide-0d9853128-m1max.txt 2>&1
