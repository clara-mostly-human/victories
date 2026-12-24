#!/bin/zsh
cd /Users/me/Projects/victris/race
echo "use-the-airs-whole-chip: check of the merged build, 45 s" > gpu-long-run
MAX=4 ./g59.sh h2k grow3-w30 40 --win 0
rm -f gpu-long-run
