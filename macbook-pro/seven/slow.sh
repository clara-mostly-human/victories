#!/bin/bash
# keeps the solvers named in `slow` (a number, the oldest first) on the two slow cores; new ones start on the fast ones
cd /Users/me/Projects/victris/scratch/seven
while [ -e slow ]; do
  k=0; for p in $(pgrep -x grow3 | sort -n); do k=$((k + 1)); [ $k -le $(cat slow) ] && taskpolicy -b -p $p; done
  sleep 5
done
