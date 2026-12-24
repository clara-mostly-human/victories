#!/bin/bash
# how busy the GPU is during a move, a59ccfa92, nothing beside
S=/Users/me/Projects/victris/scratch
until grep -q '^exit' $S/build33.log && grep -q '^exit' $S/build32.log; do sleep 1; done
cd $S/live/src33/field-marshal
{ echo "a59ccfa92, Apple M1 Max, $(date)"; uptime
  GPUSEARCH_BUSY=1 GPUSEARCH_AHEAD=0 target/release/examples/speed $S/live/nets 450 100 1200000 10 3w1024,2k0w2048n512,2k0w2048n512t8h128,2k0w2048n512t32h32; echo "(exit $?)"; uptime; } > $S/live/busy-a59ccfa92-m1max.txt 2>&1
