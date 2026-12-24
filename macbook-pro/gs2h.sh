#!/bin/bash
# after gs2.sh: 5 ticks on the first 8 positions the Air's fill gave up on, 14 minutes at most for each; then 40 more if those finish
S=/Users/me/Projects/victris/scratch
while pgrep -f 'gs2[.]sh' > /dev/null; do sleep 2; done
cd $S/gpu-solver/s2/gpu-solver-src-2/set
echo "== h, 5 ticks, lines 1 to 8: $(date +%T)"; BUDGET=840 ./hard.sh h 1 8 2>&1
echo "== ended $(date +%T)"
