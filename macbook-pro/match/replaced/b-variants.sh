#!/bin/bash
# the measuring half of the author's run.sh: five versions of the core's way down the tree, twice over, no GPU, nothing else running
S=/Users/me/Projects/victris/scratch; D=$S/live/core-variants
until grep -q '^ALL BUILT\|^BUILD FAILED' $D/build.log; do sleep 1; done
{ date; sysctl -n machdep.cpu.brand_string; uptime
  for again in 1 2; do for v in 0 1 2 3 4; do echo "== v$v"; $D/core$v $S/live/nets 700; echo "(exit $?)"; done; done; uptime; } > $S/live/core-variants-m1max.txt 2>&1
