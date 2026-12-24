#!/bin/bash
# yield-some.sh N: N of the fast workers end, those whose jobs began last; else as yield.sh, as fewer.sh (ends the workers on the fast cores at once, their jobs go back to the queue), but a sit9 job keeps the answers it has: they go to part/NAME, and
# job.sh asks only the other positions when the job runs again
cd /Users/me/Projects/victris/scratch/seven/queue
for w in $(for w in $(pgrep -f 'work2.sh (fast|extra)$'); do echo "$(pgrep -P $w -f job.sh | head -1) $w"; done | sort -rn | head -$1 | cut -d' ' -f2); do
  j=$(pgrep -P $w -f 'job.sh'); n=$(ps -o command= -p ${j:-0} | awk '{print $NF}'); kill $w
  for p in $j; do kill -9 $p; for c in $(pgrep -P $p); do :; done; done
  [ -n "$n" ] || continue
  for c in $(pgrep -f "tmp/$n[/ ]"); do kill $c; done; sleep 0.3
  if [ ! -s out/$n.jsonl ]; then
    if head -1 in/$n.q | grep -q '^sit9 '; then python3 -I save.py $n; fi
    rmdir claims/$n && echo "$(date +%T) back in the queue: $n, answers kept $(cat part/$n 2>/dev/null | wc -l)"
  fi
done
