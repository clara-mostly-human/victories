#!/bin/bash
# ready.sh N: waits until N finished jobs are not packed yet (or no worker is left), then packs them
cd /Users/me/Projects/victris/scratch/seven/queue
while [ $(( $(ls out | wc -l) - $(cat packed 2>/dev/null | wc -l) )) -lt $1 ]; do sleep 10; pgrep -f '^/bin/bash (./|/Users/me/Projects/victris/scratch/seven/queue/)(work|work2).sh' > /dev/null || break; done
sleep 2; date +%T; python3 -I pack.py; cat failed 2>/dev/null; awk '{s[$2]+=$4; n[$2]++} END {for (w in n) print w, n[w], "jobs,", s[w]/n[w], "s each"}' done.log; cat ../../play/joint5/go.log
