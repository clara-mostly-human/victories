#!/bin/bash
# work.sh fast|slow: takes one job after another from in/ until there is none or a file `stop` (or stop-fast, stop-slow) is there. A job that failed keeps its claim and is named in failed.
Q=/Users/me/Projects/victris/scratch/seven/queue; cd $Q; w=$1
how="nice -n 19"; [ $w = slow ] && how="taskpolicy -b"
for f in in/*.q; do n=$(basename $f .q)
  [ -e stop ] || [ -e stop-$w ] && exit
  [ -s out/$n.jsonl ] && continue; mkdir claims/$n 2>/dev/null || continue
  t=$(date +%s); $how ./job.sh $n >> work.log 2>&1 && echo "$(date +%T) $w $n $(( $(date +%s) - t )) s" >> done.log || echo "$(date +%T) $n" >> failed
done
