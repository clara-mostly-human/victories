#!/bin/zsh
cd /Users/me/Projects/victris/race
for i in {1..200}; do [ -e ../split/gpu-in-use ] || break; sleep 0.5; done
echo "use-the-airs-whole-chip: short checks, 60 s" > gpu-long-run
T=oneA.ticks ./g59.sh h1a grow3-w29 20 --win 0
T=oneA.ticks ./g59.sh h1b grow3-w28 20 --win 0
MAX=4 ./g59.sh h1p grow3-w29 30 --win 0 --mill-check 2 --mill-prove 1
rm -f gpu-long-run
