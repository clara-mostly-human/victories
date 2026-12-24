#!/bin/bash
# fewer.sh: ends the workers on the fast cores at once (for a grade or a timing); the job each had goes back to the queue. The slow cores go on.
cd /Users/me/Projects/victris/scratch/seven/queue; touch stop-extras
for w in $(pgrep -f 'work2.sh (fast|extra)'); do
  j=$(pgrep -P $w -f 'job.sh'); n=$(ps -o command= -p ${j:-0} | awk '{print $NF}'); kill $w
  for p in $j; do for c in $(pgrep -P $p); do for d in $(pgrep -P $c); do kill $d; done; kill $c; done; kill $p; done
  [ -n "$n" ] && [ ! -s out/$n.jsonl ] && rmdir claims/$n && echo "back in the queue: $n"
done
