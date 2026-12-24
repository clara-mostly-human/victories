#!/bin/bash
# swap.sh: each `slow` worker ends after its job, and a `slowly` one takes its place
cd /Users/me/Projects/victris/scratch/seven/queue; touch stop-slow; had=$(pgrep -f 'work2.sh slow$' | wc -l); n=0
while [ $n -lt $had ]; do now=$(pgrep -f 'work2.sh slow$' | wc -l); while [ $((had-now)) -gt $n ]; do nohup ./work2.sh slowly > /dev/null 2>&1 & n=$((n+1)); done; sleep 3; done
mv stop-slow old-stop-slow; echo "$(date +%T) $n slow workers swapped" >> swap.log
